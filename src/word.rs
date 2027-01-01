//! Reads a Word transcript and writes a corrected copy. Only the words that changed are touched:
//! fonts, layout, headers, tables and everything else in the file stay byte for byte as they were.
use crate::store::Doc;
use crate::style::{self, House};
use std::collections::HashMap;
use std::io::{Cursor, Read, Write};

#[derive(Debug, Clone)]
struct Node {
    tag: (usize, usize),
    body: (usize, usize),
    /// Where this piece begins in the paragraph's text. Tabs and line breaks have no body.
    at: usize,
    text: String,
}
#[derive(Debug, Clone, Default)]
pub struct Para {
    span: (usize, usize),
    pub text: String,
    nodes: Vec<Node>,
    table: bool,
    /// The table row it is in.
    tr: Option<(usize, usize)>,
    section: bool,
    /// Where the spoken words begin; before it are line numbers, times and the speaker.
    pub from: usize,
    /// The speaker's name: which paragraph it is in, and where.
    pub label: Option<(usize, usize, usize)>,
    pub speaker: Option<String>,
    pub spoken: bool,
}
pub struct File {
    bytes: Vec<u8>,
    part: String,
    xml: String,
    pub paras: Vec<Para>,
}

fn decode(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    let mut r = s;
    while let Some(i) = r.find('&') {
        o.push_str(&r[..i]);
        r = &r[i..];
        let Some(j) = r.find(';').filter(|j| *j < 12) else {
            o.push('&');
            r = &r[1..];
            continue;
        };
        match &r[1..j] {
            "amp" => o.push('&'),
            "lt" => o.push('<'),
            "gt" => o.push('>'),
            "quot" => o.push('"'),
            "apos" => o.push('\''),
            x => {
                let n = x.strip_prefix("#x").and_then(|h| u32::from_str_radix(h, 16).ok()).or_else(|| x.strip_prefix('#')?.parse().ok());
                match n.and_then(char::from_u32) {
                    Some(c) => o.push(c),
                    None => o.push_str(&r[..=j]),
                }
            }
        }
        r = &r[j + 1..];
    }
    o + r
}
fn encode(s: &str) -> String {
    s.chars().filter(|c| *c >= ' ' || *c == '\t').collect::<String>().replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn scan(xml: &str) -> Vec<Para> {
    let b = xml.as_bytes();
    let mut out: Vec<Para> = vec![];
    let (mut i, mut hide, mut cell) = (0, 0i32, 0i32);
    let mut row = (0, 0); // where the row began, and the first paragraph in it
    let mut cur: Option<Para> = None;
    let mut open: Option<(usize, usize)> = None; // a <w:t> waiting for its end
    while let Some(k) = xml[i..].find('<') {
        let a = i + k;
        if xml[a..].starts_with("<!--") {
            i = xml[a..].find("-->").map_or(xml.len(), |e| a + e + 3);
            continue;
        }
        // A '>' inside a quoted attribute does not end the tag.
        let (mut z, mut q) = (a + 1, 0u8);
        while z < b.len() && (q != 0 || b[z] != b'>') {
            if q != 0 {
                if b[z] == q {
                    q = 0
                }
            } else if b[z] == b'"' || b[z] == b'\'' {
                q = b[z]
            }
            z += 1;
        }
        let z = (z + 1).min(b.len());
        let t = &xml[a..z];
        i = z;
        let end = t.starts_with("</");
        let alone = t.ends_with("/>");
        let name = t.trim_start_matches(['<', '/']).split(|c: char| c.is_whitespace() || c == '>' || c == '/').next().unwrap_or("");
        match name {
            // Text boxes are stored twice, and deleted text is not part of the transcript.
            "w:txbxContent" | "mc:Fallback" | "w:del" | "w:moveFrom" if !alone => hide += if end { -1 } else { 1 },
            _ if hide > 0 => {}
            "w:tr" if !end && cell == 0 => row = (a, out.len()),
            "w:tr" if end && cell == 0 => {
                let n = row.1.min(out.len());
                out[n..].iter_mut().for_each(|p| p.tr = Some((row.0, z)));
            }
            "w:tc" if !alone => cell += if end { -1 } else { 1 },
            "w:p" if alone => out.push(Para { span: (a, z), table: cell > 0, ..Default::default() }),
            "w:p" if !end => cur = Some(Para { span: (a, z), table: cell > 0, ..Default::default() }),
            "w:p" => {
                if let Some(mut p) = cur.take() {
                    p.span.1 = z;
                    out.push(p);
                }
            }
            "w:sectPr" => {
                if let Some(p) = &mut cur {
                    p.section = true;
                }
            }
            "w:t" if !end && !alone => open = Some((a, z)),
            "w:t" if end => {
                if let (Some(tag), Some(p)) = (open.take(), &mut cur) {
                    let text = decode(&xml[tag.1..a]);
                    p.nodes.push(Node { tag, body: (tag.1, a), at: p.text.len(), text: text.clone() });
                    p.text += &text;
                }
            }
            "w:tab" | "w:br" | "w:cr" if !end => {
                // <w:tab> also appears inside <w:tabs>, where it is a setting and has w:val.
                if let Some(p) = cur.as_mut().filter(|_| name != "w:tab" || !t.contains("w:pos")) {
                    p.text.push(if name == "w:tab" { '\t' } else { '\n' });
                }
            }
            "w:noBreakHyphen" => {
                if let Some(p) = &mut cur {
                    p.text.push('\u{2011}');
                }
            }
            _ => {}
        }
    }
    out
}

/// 1:23, 01:02:03, 00:01:02.345, with or without brackets.
pub fn is_time(t: &str) -> bool {
    let t = t.trim_matches(|c| "[](){}<>,;-–—".contains(c));
    let p: Vec<&str> = t.split(':').collect();
    (2..=4).contains(&p.len()) && p.iter().enumerate().all(|(i, x)| {
        let x = if i + 1 == p.len() { x.split(['.', ',']).next().unwrap_or("") } else { x };
        (1..=3).contains(&x.len()) && x.bytes().all(|c| c.is_ascii_digit())
    }) && p[1].len() >= 2
}
fn skip_ws(s: &str, i: usize) -> usize {
    i + s[i..].len() - s[i..].trim_start().len()
}
/// Past any times (and the dashes between them) at `i`.
fn skip_times(s: &str, mut i: usize) -> usize {
    loop {
        let a = skip_ws(s, i);
        let e = a + s[a..].find(char::is_whitespace).unwrap_or(s.len() - a);
        let t = &s[a..e];
        if t.is_empty() || !(is_time(t) || (a > 0 && i > 0 && matches!(t, "-" | "–" | "—" | "-->"))) {
            return if i == 0 && a == e { a } else { i.max(0) };
        }
        i = e;
    }
}
fn name_key(s: &str) -> String {
    s.split_whitespace().filter(|t| !is_time(t)).collect::<Vec<_>>().join(" ").trim_matches(|c: char| ":.,[]()".contains(c)).to_lowercase()
}
/// A possible "NAME:" at `i`: where the name ends and where the speech begins.
fn colon(s: &str, i: usize) -> Option<(usize, usize)> {
    let r = &s[i..];
    let mut from = 0;
    while let Some(k) = r[from..].find([':', '\u{ff1a}']) {
        let k = from + k;
        let w = r[k..].chars().next().unwrap().len_utf8();
        let next = r[k + w..].chars().next();
        if next.map_or(true, char::is_whitespace) {
            let n = r[..k].trim();
            let words = n.split_whitespace().filter(|t| !is_time(t)).count();
            let ok = !n.is_empty() && n.len() <= 48 && (1..=5).contains(&words) && !n.contains(['?', '!', ';', ',']) && n.chars().next().is_some_and(|c| c.is_uppercase() || c.is_numeric() || !c.is_ascii());
            return ok.then_some((i + r[..k].trim_end().len(), i + k + w));
        }
        from = k + w;
    }
    None
}
const REPLIES: &[&str] = &["yes", "no", "yeah", "okay", "ok", "right", "sure", "nope", "yep", "uh-huh", "mm-hmm", "what", "correct", "exactly", "thank you", "i don't know"];

/// Work out, for every paragraph, who speaks and where the speech begins.
fn read_layout(ps: &mut [Para]) {
    let full: Vec<usize> = (0..ps.len()).filter(|&i| !ps[i].text.trim().is_empty()).collect();
    let numbered = |s: &str| {
        let a = skip_ws(s, 0);
        let n = s[a..].bytes().take_while(u8::is_ascii_digit).count();
        (1..=3).contains(&n).then(|| a + n).filter(|e| s[*e..].starts_with(char::is_whitespace))
    };
    // Court style: every line has a number.
    let lines = full.iter().filter(|&&i| numbered(&ps[i].text).is_some()).count() * 10 > full.len() * 6 && full.len() > 5;
    for &i in &full {
        let s = ps[i].text.clone();
        let a = if lines { numbered(&s).unwrap_or(0) } else { 0 };
        ps[i].from = skip_ws(&s, skip_times(&s, a));
    }
    let mut seen: HashMap<String, usize> = HashMap::new();
    let mut alone: HashMap<String, usize> = HashMap::new();
    let mut qa = 0;
    for &i in &full {
        let (s, a) = (&ps[i].text, ps[i].from);
        if let Some((e, _)) = colon(s, a) {
            *seen.entry(name_key(&s[a..e])).or_default() += 1;
        } else if let Some(k) = s[a..].find('\t').filter(|k| *k > 0) {
            *seen.entry(name_key(&s[a..a + k])).or_default() += 1;
        }
        let t = s[a..].split_whitespace().next().unwrap_or("");
        qa += matches!(t, "Q" | "A" | "Q." | "A." | "Q:" | "A:") as usize;
        *alone.entry(name_key(&s[a..])).or_default() += 1;
    }
    let mut head: Option<(usize, usize, usize)> = None;
    let mut who: Option<String> = None;
    for &i in &full {
        let s = ps[i].text.clone();
        let a = ps[i].from;
        let mut label = None;
        let first = s[a..].split_whitespace().next().unwrap_or("");
        let after = a + first.len();
        if qa >= 3 && (matches!(first, "Q." | "A." | "Q:" | "A:") || (matches!(first, "Q" | "A") && s[after..].starts_with(['\t', '\n']) || matches!(first, "Q" | "A") && s[after..].starts_with("  "))) {
            label = Some((a, a + 1, after));
        } else if let Some((e, z)) = colon(&s, a) {
            let n = &s[a..e];
            let k = name_key(n);
            let caps = n.chars().any(char::is_alphabetic) && !n.chars().any(char::is_lowercase);
            if seen.get(&k).map_or(0, |c| *c) >= 2 || caps || k.starts_with("speaker") {
                label = Some((a, e, z));
            }
        } else if let Some(k) = s[a..].find('\t').filter(|k| *k > 0) {
            let n = name_key(&s[a..a + k]);
            if seen.get(&n).map_or(0, |c| *c) >= 3 && n.split(' ').count() <= 4 && n.chars().any(char::is_alphabetic) {
                label = Some((a, a + k, a + k));
            }
        }
        let whole = s[a..].trim();
        let k = name_key(whole);
        let header = label.is_none() && k.chars().any(char::is_alphabetic) && whole.split_whitespace().filter(|t| !is_time(t)).count() <= 4 && !whole.ends_with(['.', '?', '!', ',']) && !REPLIES.contains(&k.as_str()) && (alone.get(&k).map_or(0, |c| *c) >= 3 || k.starts_with("speaker "));
        if let Some((x, y, z)) = label {
            // The name without a time written after it ("Speaker 1 (00:12):").
            let y = x + s[x..y].split_whitespace().take_while(|t| !is_time(t)).last().map_or(y - x, |t| t.as_ptr() as usize - s[x..].as_ptr() as usize + t.len());
            who = Some(s[x..y].trim().to_string());
            head = Some((i, x, y));
            ps[i].from = skip_ws(&s, skip_times(&s, z));
        } else if header {
            let y = a + whole.split_whitespace().take_while(|t| !is_time(t)).last().map_or(whole.len(), |t| t.as_ptr() as usize - s[a..].as_ptr() as usize + t.len());
            who = Some(s[a..y].trim().to_string());
            head = Some((i, a, y));
            ps[i].from = s.len();
        }
        ps[i].speaker = who.clone();
        ps[i].spoken = s[ps[i].from..].chars().any(char::is_alphanumeric);
        if ps[i].spoken {
            ps[i].label = head.take();
        }
    }
}

impl File {
    pub fn read(bytes: Vec<u8>) -> Result<Self, String> {
        let f = Self::template(bytes)?;
        if !f.paras.iter().any(|p| p.spoken) {
            return Err("There is no text in this file.".into());
        }
        Ok(f)
    }
    /// A template may have no text at all.
    pub fn template(bytes: Vec<u8>) -> Result<Self, String> {
        let bad = |_| "This Word file could not be read. If it is an older .doc file, open it in Word and save it as .docx first.".to_string();
        let mut z = zip::ZipArchive::new(Cursor::new(&bytes[..])).map_err(|e| bad(e.to_string()))?;
        let mut get = |n: &str| -> Result<String, String> {
            let mut s = String::new();
            z.by_name(n).map_err(|e| e.to_string())?.take(300 << 20).read_to_string(&mut s).map_err(|e| e.to_string())?;
            Ok(s)
        };
        let part = get("_rels/.rels").ok().and_then(|r| {
            let t = r.split('<').find(|t| t.contains("/officeDocument\""))?.to_string();
            let a = t.find("Target=\"")? + 8;
            Some(t[a..a + t[a..].find('"')?].trim_start_matches('/').to_string())
        }).unwrap_or("word/document.xml".into());
        let xml = get(&part).map_err(bad)?;
        let mut paras = scan(&xml);
        read_layout(&mut paras);
        Ok(File { bytes, part, xml, paras })
    }

    /// A .docx, or plain text put into one. Also gives the bytes to keep.
    pub fn open(p: &std::path::Path) -> Result<(Vec<u8>, Self), String> {
        let b = std::fs::read(p).map_err(|_| "The file could not be opened. If it is open in Word, close it and try again.".to_string())?;
        let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
        let b = match ext.as_str() {
            "txt" => from_text(&text_of(&b)),
            "docx" => b,
            "doc" => old_word(p)?,
            _ => return Err("Choose a Word file or a text file.".into()),
        };
        Ok((b.clone(), Self::template(b)?))
    }

    /// Replace pieces of a paragraph's text. New words take the look of the words they replace.
    fn edit(&self, p: &Para, edits: &[(usize, usize, String)]) -> Vec<((usize, usize), String)> {
        let mut text: Vec<String> = p.nodes.iter().map(|n| n.text.clone()).collect();
        let mut out = vec![];
        // The look of raised letters, if this piece is that.
        let high = |n: &Node| {
            let x = &self.xml[..n.tag.0];
            let x = &x[x.rfind("<w:r>").max(x.rfind("<w:r "))?..];
            let look = &x[x.find("<w:rPr>")?..x.rfind("</w:rPr>")? + 8];
            look.contains("\"superscript\"").then_some(look)
        };
        for (a, b, new) in edits.iter().rev() {
            let (a, b) = (*a, *b);
            let holds = |n: &Node| if a == b { n.at < a && a <= n.at + n.text.len() } else { n.at <= a && a < n.at + n.text.len() };
            let home = p.nodes.iter().position(holds).or_else(|| p.nodes.iter().position(|n| n.at <= a && a <= n.at + n.text.len())).or_else(|| p.nodes.iter().rposition(|n| n.at <= a)).or((!p.nodes.is_empty()).then_some(0));
            // Words put after "1st" are not raised like its letters.
            if let Some(n) = home.map(|i| &p.nodes[i]).filter(|n| a == b && a == n.at + n.text.len()) {
                if let Some(look) = high(n) {
                    let e = n.body.1 + "</w:t>".len();
                    out.push(((e, e), format!("</w:r><w:r>{}<w:t xml:space=\"preserve\">{}</w:t></w:r><w:r>{look}", look.replace("<w:vertAlign w:val=\"superscript\"/>", ""), encode(new))));
                    continue;
                }
            }
            for (i, n) in p.nodes.iter().enumerate().rev() {
                // Edits run from the back, so positions up to `b` still hold.
                let (x, y) = (a.clamp(n.at, n.at + n.text.len()) - n.at, b.clamp(n.at, n.at + n.text.len()) - n.at);
                if y > x {
                    text[i].replace_range(x..y, "");
                }
                if home == Some(i) {
                    text[i].insert_str(x, new);
                }
            }
        }
        for (n, t) in p.nodes.iter().zip(text) {
            if t != n.text {
                let tag = &self.xml[n.tag.0..n.tag.1];
                let tag = if tag.contains("xml:space") { tag.to_string() } else { tag.replacen("<w:t", "<w:t xml:space=\"preserve\"", 1) };
                out.push(((n.tag.0, n.body.1), tag + &encode(&t)));
            }
        }
        out
    }

    /// Line and page breaks among the words of a paragraph, and the end of a section: a copy has none.
    fn breaks(&self, p: &Para, all: bool) -> Vec<((usize, usize), String)> {
        let from = if all { p.span.0 } else { p.nodes.iter().find(|n| n.at + n.text.len() > p.from).map_or(p.span.1, |n| n.tag.0) };
        let mut v = vec![];
        for (open, close, at) in [("<w:br", ">", from), ("<w:cr", ">", from), ("<w:sectPr", "</w:sectPr>", p.span.0)] {
            let mut i = at;
            while let Some(a) = self.xml[i..p.span.1].find(open).map(|k| i + k) {
                let Some(b) = self.xml[a..p.span.1].find(close).map(|k| a + k + close.len()) else { break };
                v.push(((a, b), String::new()));
                i = b;
            }
        }
        v
    }
    /// The paragraph `like` again, with other words.
    fn copy(&self, like: &Para, text: &str, name: Option<&str>) -> String {
        let mut e = vec![];
        if let (Some(n), Some(l)) = (name, like.label) {
            e.push((l.1, l.2, n.to_string()));
        }
        e.push((like.from, like.text.len(), text.to_string()));
        let mut x = self.xml[like.span.0..like.span.1].to_string();
        let mut c = self.edit(like, &e);
        c.extend(self.breaks(like, false));
        c.sort_by_key(|c| c.0);
        for ((a, b), new) in c.into_iter().rev() {
            x.replace_range(a - like.span.0..b - like.span.0, &new);
        }
        once(x)
    }

    /// The same document with the words of `d`. Lines nobody confirmed are left as they were.
    pub fn export(&self, d: &Doc, h: &House) -> Result<Vec<u8>, String> {
        let mut out: Vec<((usize, usize), String)> = vec![];
        let name = |i: i32| d.speakers.get(i.max(0) as usize).map(|s| s.name.clone());
        let mut kept = vec![false; self.paras.len()];
        let rows: Vec<&crate::assign::Row> = d.rows.iter().filter(|r| r.counts()).collect();
        let mut first = usize::MAX;
        // Whom a reader takes the next line without a name to be.
        let mut said: Option<String> = None;
        for (n, r) in rows.iter().enumerate() {
            let mut text = style::paragraphs(&r.text, h);
            let own = r.p.filter(|&p| p < self.paras.len() && !kept[p]);
            if let Some(p) = own {
                kept[p] = true;
                let q = &self.paras[p];
                first = first.min(q.label.map_or(q.span.0, |l| self.paras[l.0].span.0.min(q.span.0)));
                if q.section || q.nodes.is_empty() || q.text[q.from..].contains('\n') {
                    // A section ends in this paragraph: it must stay the last one.
                    text = vec![text.join("  ")];
                }
                let mut e = vec![];
                let (was, now) = (q.speaker.clone(), name(r.spk));
                match (&now, q.label) {
                    (Some(now), Some((lp, a, b))) if was.as_ref() != Some(now) => {
                        if lp == p { e.push((a, b, now.clone())) } else { out.extend(self.edit(&self.paras[lp], &[(a, b, now.clone())])) }
                    }
                    (Some(now), None) if was.is_some() && said.as_ref().or(was.as_ref()) != Some(now) => e.push((q.from, q.from, format!("{now}: "))),
                    _ => {}
                }
                said = now;
                e.extend(changes(&q.text, q.from, &text[0]));
                out.extend(self.edit(q, &e));
                // An empty line between paragraphs is the file's spacing.
                let gap = self.paras.get(p + 1).filter(|g| g.text.trim().is_empty() && !g.table && !q.table && !g.section && g.span.0 - q.span.1 < 9).map(|g| once(self.xml[g.span.0..g.span.1].to_string())).unwrap_or_default();
                for t in &text[1..] {
                    out.push(((q.span.1, q.span.1), format!("{gap}{}", self.more(q, t))));
                }
                continue;
            }
            // A line the file did not have: written like the nearest line of the same person.
            let near = |ok: &dyn Fn(&crate::assign::Row, usize) -> bool| {
                let fits = |x: &&&crate::assign::Row| x.p.is_some_and(|p| p < self.paras.len() && ok(x, p));
                rows[..n].iter().rev().find(fits).or_else(|| rows[n + 1..].iter().find(fits)).and_then(|x| x.p)
            };
            let own = |p: usize| self.paras[p].label.is_some_and(|l| l.0 == p);
            let Some(like) = near(&|x, p| x.spk == r.spk && own(p)).or_else(|| near(&|_, p| own(p))).or_else(|| near(&|x, p| x.spk == r.spk && self.paras[p].label.is_some())).or_else(|| near(&|_, p| self.paras[p].label.is_some())).or_else(|| near(&|_, _| true)) else { continue };
            let after = rows[..n].iter().rev().find_map(|x| x.p.filter(|&p| p < self.paras.len()));
            let q = &self.paras[like];
            let now = name(r.spk).unwrap_or_default();
            // The name stands in its own paragraph, or in another cell of the table row.
            let apart = q.label.filter(|l| l.0 != like).map(|l| &self.paras[l.0]);
            let cells = apart.is_some_and(|l| l.tr.is_some() && l.tr == q.tr);
            // The same person going on in a line of their own needs no name.
            let goes_on = said.as_ref() == Some(&now) && !(cells && rows[n - 1].p.is_none());
            let at = match after {
                Some(p) => self.paras[p].tr.filter(|_| cells && !goes_on).map_or(self.paras[p].span.1, |t| t.1),
                None => apart.map_or(q.span.0, |l| if cells { q.tr.unwrap().0 } else { l.span.0.min(q.span.0) }),
            };
            first = first.min(at);
            let new: Vec<String> = if goes_on { text.iter().map(|t| self.more(q, t)).collect() } else if apart.is_some() { self.turn(like, &now, &text) } else {
                let head = if q.label.is_none() && !now.is_empty() { format!("{now}: {}", text[0]) } else { text[0].clone() };
                let who = Some(now.as_str()).filter(|n| Some(*n) != q.speaker.as_deref());
                std::iter::once(self.copy(q, &head, who)).chain(text[1..].iter().map(|t| self.more(q, t))).collect()
            };
            out.extend(new.into_iter().map(|t| ((at, at), t)));
            said = Some(now);
        }
        for (i, p) in self.paras.iter().enumerate() {
            if p.spoken && !kept[i] && d.parts.contains(&(i as u32)) {
                first = first.min(p.span.0);
                if p.table || p.section || p.label.map_or(true, |l| l.0 != i) && p.label.is_some() {
                    out.extend(self.edit(p, &[(p.from, p.text.len(), String::new())]));
                } else {
                    out.push((p.span, String::new()));
                }
            }
        }
        // Later places first; of several new lines at one place, the last one first.
        let mut order: Vec<usize> = (0..out.len()).collect();
        order.sort_by_key(|&i| (out[i].0 .0, out[i].0 .1, i));
        let mut xml = self.xml.clone();
        for &i in order.iter().rev() {
            let ((a, b), new) = &out[i];
            xml.replace_range(*a..*b, new);
        }
        // Nothing before the first line changed, so that place is still the same.
        if first < xml.len() {
            let t = raise(&xml[first..]);
            xml.replace_range(first.., &t);
            xml = even(xml, first);
        }
        self.pack(&xml)
    }

    /// The paragraph `like` again without its name: the same person goes on.
    fn more(&self, like: &Para, text: &str) -> String {
        let mut e = vec![];
        if like.from > 0 {
            e.push((0, like.from, String::new()));
        }
        e.push((like.from, like.text.len(), text.to_string()));
        let mut x = self.xml[like.span.0..like.span.1].to_string();
        let mut c = self.edit(like, &e);
        c.extend(self.breaks(like, true));
        c.sort_by_key(|c| c.0);
        for ((a, b), new) in c.into_iter().rev() {
            x.replace_range(a - like.span.0..b - like.span.0, &new);
        }
        once(x)
    }

    /// The same file with another main document.
    fn pack(&self, xml: &str) -> Result<Vec<u8>, String> {
        let mut z = zip::ZipArchive::new(Cursor::new(&self.bytes[..])).map_err(|e| e.to_string())?;
        let mut w = zip::ZipWriter::new(Cursor::new(vec![]));
        for i in 0..z.len() {
            let f = z.by_index_raw(i).map_err(|e| e.to_string())?;
            if f.name() == self.part {
                let n = f.name().to_string();
                drop(f);
                w.start_file(n, zip::write::SimpleFileOptions::default()).map_err(|e| e.to_string())?;
                w.write_all(xml.as_bytes()).map_err(|e| e.to_string())?;
            } else {
                w.raw_copy_file(f).map_err(|e| e.to_string())?;
            }
        }
        Ok(w.finish().map_err(|e| e.to_string())?.into_inner())
    }
}

/// Text files come from many programs: UTF-8, UTF-16 or the old Windows alphabet.
pub fn text_of(b: &[u8]) -> String {
    let wide = |f: fn([u8; 2]) -> u16| String::from_utf16_lossy(&b[2..].chunks_exact(2).map(|c| f([c[0], c[1]])).collect::<Vec<_>>());
    match b {
        [0xff, 0xfe, ..] => wide(u16::from_le_bytes),
        [0xfe, 0xff, ..] => wide(u16::from_be_bytes),
        _ => match std::str::from_utf8(b) {
            Ok(s) => s.trim_start_matches('\u{feff}').into(),
            Err(_) => b.iter().map(|&c| match c { 0x91 => '\u{2018}', 0x92 => '\u{2019}', 0x93 => '\u{201c}', 0x94 => '\u{201d}', 0x96 => '\u{2013}', 0x97 => '\u{2014}', 0x85 => '\u{2026}', c => c as char }).collect(),
        },
    }
}

/// A plain document with one paragraph for each line of text.
pub fn from_text(s: &str) -> Vec<u8> {
    const NS: &str = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"";
    let body: String = s.lines().map(|l| format!("<w:p>{}</w:p>", l.split('\t').map(|t| format!("<w:r><w:t xml:space=\"preserve\">{}</w:t></w:r>", encode(t))).collect::<Vec<_>>().join("<w:r><w:tab/></w:r>"))).collect();
    let head = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>";
    let mut z = zip::ZipWriter::new(Cursor::new(vec![]));
    for (n, x) in [
        ("[Content_Types].xml", format!("{head}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/></Types>")),
        ("_rels/.rels", format!("{head}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"word/document.xml\"/></Relationships>")),
        ("word/document.xml", format!("{head}<w:document {NS}><w:body>{body}<w:sectPr/></w:body></w:document>")),
    ] {
        // Writing to memory does not fail.
        let _ = z.start_file(n, zip::write::SimpleFileOptions::default());
        let _ = z.write_all(x.as_bytes());
    }
    z.finish().map(|c| c.into_inner()).unwrap_or_default()
}

/// The old .doc format: let Word itself, if it is installed, save a copy as .docx.
fn old_word(p: &std::path::Path) -> Result<Vec<u8>, String> {
    let help = "This is an old .doc file. Open it in Word, choose Save As and pick “Word Document (.docx)”, then choose that file here.".to_string();
    if !cfg!(windows) {
        return Err(help);
    }
    let out = std::env::temp_dir().join("Verbatim-audio").join("from-doc.docx");
    let _ = std::fs::create_dir_all(out.parent().unwrap());
    let _ = std::fs::remove_file(&out);
    // The paths travel as variables, never as part of the command. Macros in the file stay off.
    let script = "$ErrorActionPreference='Stop';$w=New-Object -ComObject Word.Application;try{$w.Visible=$false;$w.DisplayAlerts=0;$w.AutomationSecurity=3;$d=$w.Documents.Open($env:VERBATIM_IN,$false,$true,$false);$d.SaveAs2($env:VERBATIM_OUT,16);$d.Close($false)}finally{$w.Quit()}";
    let mut c = std::process::Command::new("powershell.exe");
    c.args(["-NoProfile", "-NonInteractive", "-Command", script]).env("VERBATIM_IN", p).env("VERBATIM_OUT", &out);
    let _ = crate::media::quiet(&mut c).output();
    let b = std::fs::read(&out).map_err(|_| help);
    let _ = std::fs::remove_file(&out);
    b
}

/// How a template wants the transcript written.
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Plan {
    /// Paragraphs that are replaced by the transcript: first and last.
    pub first: usize,
    pub last: usize,
    /// Sample lines to imitate: one of an interviewer, one of somebody else.
    pub ask: Option<usize>,
    pub tell: Option<usize>,
}
pub fn asks(name: &str) -> bool {
    let n = name.trim().to_lowercase();
    n == "q" || n.starts_with("question")
}

impl File {
    /// Find the sample lines of a template: the block of lines with speaker names.
    pub fn plan(&self) -> Option<Plan> {
        let named: Vec<usize> = (0..self.paras.len()).filter(|&i| self.paras[i].spoken && self.paras[i].label.is_some()).collect();
        // "File number: 123" looks like a name too. A question is the sure sign of a sample.
        let name = |i: usize| self.paras[i].speaker.as_deref().unwrap_or("");
        let ask = named.iter().copied().find(|&i| asks(name(i)))?;
        let first = ask;
        // With names in front of the words, a line under an empty name is not one more sample.
        let own = |i: usize| self.paras[i].label.is_some_and(|l| l.0 == i);
        let named: Vec<usize> = named.into_iter().filter(|&i| !own(ask) || own(i)).collect();
        let tell = named.iter().copied().find(|&i| i > ask && !asks(name(i)));
        // The block ends where a longer stretch without names begins.
        let mut last = ask;
        for &i in named.iter().filter(|&&i| i > ask) {
            let between = (last + 1..i).filter(|&k| self.paras[k].spoken).count();
            if between > 3 {
                break;
            }
            last = i;
        }
        let head = self.paras[first].label.map_or(first, |l| l.0.min(first));
        Some(Plan { first: head, last: self.tail(last), ask: Some(ask), tell })
    }
    /// A sample often ends with a name that has no words yet ("QUESTION:"). It belongs to it.
    fn tail(&self, last: usize) -> usize {
        let mut end = last;
        for i in last + 1..self.paras.len() {
            let p = &self.paras[i];
            let t = p.text.trim();
            if t.is_empty() {
                continue;
            }
            let name = !p.spoken && !p.table && t.ends_with(':') && (asks(t.trim_end_matches(':')) || self.paras[..=last].iter().any(|q| q.spoken && q.label.is_some() && q.speaker.as_deref().is_some_and(|s| name_key(s) == name_key(t))));
            if !name {
                break;
            }
            end = i;
        }
        end
    }
    /// The user says which lines to replace. Names among them still show how to write a turn.
    pub fn place(&self, first: usize, last: usize) -> Plan {
        let named = |want: bool| (first..=last).find(|&i| self.paras[i].spoken && self.paras[i].label.is_some() && asks(self.paras[i].speaker.as_deref().unwrap_or("")) == want);
        Plan { first, last, ask: named(true), tell: named(false) }
    }
    pub fn lines(&self) -> Vec<(usize, String)> {
        self.paras.iter().enumerate().map(|(i, p)| (i, p.text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(90).collect())).collect()
    }

    /// One turn in paragraphs, written like the sample line.
    fn turn(&self, like: usize, name: &str, texts: &[String]) -> Vec<String> {
        let text = texts[0].as_str();
        let p = &self.paras[like];
        let Some((lp, a, b)) = p.label else {
            // No sample with a name: use the look of this line, and write "NAME:<tab>words".
            let x = &self.xml[p.span.0..p.span.1];
            let take = |open: &str, close: &str| x.find(open).and_then(|i| x[i..].find(close).map(|j| x[i..i + j + close.len()].to_string())).unwrap_or_default();
            let (pp, rp) = (take("<w:pPr>", "</w:pPr>"), x.find("<w:r>").or(x.find("<w:r ")).map_or(String::new(), |i| x[i..].find("<w:rPr>").and_then(|k| x[i + k..].find("</w:rPr>").map(|j| x[i + k..i + k + j + 8].to_string())).unwrap_or_default()));
            let pp = match (pp.find("<w:sectPr"), pp.find("</w:sectPr>")) { (Some(i), Some(j)) => pp[..i].to_string() + &pp[j + 11..], _ => pp };
            let mut v = vec![format!("<w:p>{pp}<w:r>{rp}<w:t xml:space=\"preserve\">{}:</w:t></w:r><w:r>{rp}<w:tab/></w:r><w:r>{rp}<w:t xml:space=\"preserve\">{}</w:t></w:r></w:p>", encode(name), encode(text))];
            v.extend(texts[1..].iter().map(|t| format!("<w:p>{pp}<w:r>{rp}<w:tab/></w:r><w:r>{rp}<w:t xml:space=\"preserve\">{}</w:t></w:r></w:p>", encode(t))));
            return v;
        };
        if lp == like {
            let mut v = vec![self.copy(p, text, Some(name))];
            v.extend(texts[1..].iter().map(|t| self.more(p, t)));
            return v;
        }
        // The name stands in its own paragraph, or in another cell of the same table row.
        let h = &self.paras[lp];
        let (from, to) = match (h.tr, p.tr) {
            (Some(x), Some(y)) if x == y => x,
            _ => (h.span.0, p.span.1),
        };
        let mut c = self.edit(h, &[(a, b, name.to_string())]);
        c.extend(self.edit(p, &[(p.from, p.text.len(), text.to_string())]));
        c.push(((p.span.1, p.span.1), texts[1..].iter().map(|t| self.more(p, t)).collect()));
        // Other cells of the row (a time, a number) are left empty.
        for q in self.paras.iter().filter(|q| q.span.0 >= from && q.span.1 <= to && q.span != h.span && q.span != p.span) {
            c.extend(self.edit(q, &[(0, q.text.len(), String::new())]));
        }
        c.sort_by_key(|c| c.0);
        let mut x = self.xml[from..to].to_string();
        for ((i, j), new) in c.into_iter().rev() {
            x.replace_range(i - from..j - from, &new);
        }
        vec![once(x)]
    }

    /// The template with the transcript in place of its sample lines.
    pub fn fill(&self, plan: &Plan, d: &Doc, h: &House) -> Result<Vec<u8>, String> {
        let n = self.paras.len();
        if plan.first >= n || plan.last >= n || plan.first > plan.last {
            return Err("The template has changed. Choose it again.".into());
        }
        let name = |i: i32| d.speakers.get(i.max(0) as usize).map_or("Unknown", |s| s.name.as_str());
        let mut turns: Vec<(i32, Vec<String>)> = vec![];
        for p in style::pieces(d, h) {
            if p.first {
                turns.push((p.spk, vec![]));
            }
            turns.last_mut().unwrap().1.push(p.text);
        }
        // Empty lines between the samples are the template's spacing.
        let a = plan.ask.unwrap_or(plan.first);
        let gap: String = (a + 1..=plan.last).take_while(|&i| self.paras[i].text.trim().is_empty() && self.paras[i].tr.is_none()).map(|i| plain(once(self.xml[self.paras[i].span.0..self.paras[i].span.1].to_string()))).collect();
        let body: Vec<String> = turns.iter().flat_map(|(s, t)| {
            let who = name(*s);
            let like = if asks(who) { plan.ask.or(plan.tell) } else { plan.tell.or(plan.ask) }.unwrap_or(plan.first);
            self.turn(like, who, t)
        }).collect();
        let (f, l) = (&self.paras[plan.first], &self.paras[self.tail(plan.last)]);
        if f.table != l.table {
            return Err("Choose lines of the template that are all in the table, or all outside it.".into());
        }
        // Whole table rows are replaced only where name and words have their own cells.
        let cells = [plan.ask, plan.tell].into_iter().flatten().any(|i| self.paras[i].label.is_some_and(|x| x.0 != i && self.paras[x.0].tr.is_some() && self.paras[x.0].tr == self.paras[i].tr));
        let (from, to) = if cells { (f.tr.map_or(f.span.0, |t| t.0), l.tr.map_or(l.span.1, |t| t.1)) } else { (f.span.0, l.span.1) };
        let mut xml = self.xml.clone();
        // A section break kept in one of the sample lines must survive.
        let sect: String = (plan.first..=plan.last).filter(|&i| self.paras[i].section).filter_map(|i| {
            let x = &self.xml[self.paras[i].span.0..self.paras[i].span.1];
            let (a, b) = (x.find("<w:sectPr")?, x.find("</w:sectPr>")? + 11);
            Some(format!("<w:p><w:pPr>{}</w:pPr></w:p>", &x[a..b]))
        }).collect();
        xml.replace_range(from..to, &(raise(&body.join(&gap)) + &sect));
        self.pack(&xml)
    }
}
/// The look of the lines from `first` on: where some names are bold, all are, and the empty lines between
/// them are not.
fn even(mut xml: String, first: usize) -> String {
    let mut ps = scan(&xml);
    read_layout(&mut ps);
    let named: Vec<usize> = (0..ps.len()).filter(|&i| ps[i].span.0 >= first && ps[i].spoken && ps[i].label.is_some_and(|l| l.0 == i)).collect();
    let (Some(&a), Some(&z)) = (named.first(), (0..ps.len()).filter(|&i| ps[i].spoken).collect::<Vec<_>>().last()) else { return xml };
    let run = |x: &str, at: usize| x[..at].rfind("<w:r>").max(x[..at].rfind("<w:r "));
    let look = |x: &str, at: usize| run(x, at).map_or(String::new(), |i| x[i..at].to_string());
    let bold = |l: &str| ["<w:b/>", "<w:b w:val=\"1\"/>", "<w:b w:val=\"true\"/>", "<w:b w:val=\"on\"/>"].iter().any(|b| l.contains(b));
    // The pieces of text a name is written in.
    let pieces = |p: &Para| -> Vec<(Node, usize)> { let l = p.label.unwrap(); p.nodes.iter().filter(|n| !n.text.is_empty() && n.at < l.2 && n.at + n.text.len() > l.1).map(|n| (n.clone(), (p.from.min(n.at + n.text.len())) - n.at)).collect() };
    let some = named.iter().any(|&i| pieces(&ps[i]).iter().any(|n| bold(&look(&xml, n.0.tag.0))));
    for i in (a..=z).rev() {
        let p = &ps[i];
        if p.text.trim().is_empty() && !p.table && p.nodes.is_empty() {
            let t = plain(xml[p.span.0..p.span.1].to_string());
            xml.replace_range(p.span.0..p.span.1, &t);
        } else if some && named.contains(&i) {
            for (n, to) in pieces(p).into_iter().rev() {
                let Some(from) = run(&xml, n.tag.0) else { continue };
                let (l, Some(end)) = (xml[from..n.tag.0].to_string(), xml[n.body.1..].find("</w:r>").map(|k| n.body.1 + k + 6)) else { continue };
                if bold(&l) || to == 0 {
                    continue;
                }
                let strong = heavy(&l);
                // The name and the words can be written in one piece.
                let (name, rest) = n.text.split_at(to);
                let cut = name.trim_end().len();
                if rest.trim().is_empty() {
                    xml.replace_range(from..n.tag.0, &strong);
                } else if xml[from..end].matches("<w:t").count() == 1 && l.matches("<w:tab/>").count() == 0 {
                    let t = |s: &str| format!("<w:t xml:space=\"preserve\">{}</w:t></w:r>", encode(s));
                    xml.replace_range(from..end, &format!("{strong}{}{l}{}", t(&name[..cut]), t(&n.text[cut..])));
                }
            }
        }
    }
    xml
}
/// The beginning of a piece of text, bold.
fn heavy(l: &str) -> String {
    const B: &str = "<w:b/><w:bCs/>";
    let mut l = l.to_string();
    for t in ["<w:b w:val=\"0\"/>", "<w:bCs w:val=\"0\"/>", "<w:b w:val=\"false\"/>", "<w:bCs w:val=\"false\"/>", "<w:bCs/>"] {
        l = l.replace(t, "");
    }
    let Some(i) = l.find("<w:rPr>").map(|i| i + 7) else {
        let z = l.find('>').map_or(l.len(), |z| z + 1);
        l.insert_str(z, &format!("<w:rPr>{B}</w:rPr>"));
        return l;
    };
    // Word wants them after the style and the font.
    let mut at = i;
    for t in ["<w:rStyle", "<w:rFonts"] {
        if l[at..].starts_with(t) {
            at += l[at..].find('>').map_or(0, |z| z + 1);
        }
    }
    l.insert_str(at, B);
    l
}
/// An empty line that is not bold. Only names are, and on an empty line it shows as a fat paragraph mark.
fn plain(mut x: String) -> String {
    for t in ["<w:b/>", "<w:bCs/>", "<w:b w:val=\"1\"/>", "<w:bCs w:val=\"1\"/>", "<w:b w:val=\"true\"/>", "<w:bCs w:val=\"true\"/>", "<w:b w:val=\"on\"/>", "<w:bCs w:val=\"on\"/>"] {
        x = x.replace(t, if t.contains("bCs") { "<w:bCs w:val=\"0\"/>" } else { "<w:b w:val=\"0\"/>" });
    }
    x
}
/// Remove marks that may exist only once in a document.
fn once(mut x: String) -> String {
    for (open, close) in [("<w:bookmarkStart", ">"), ("<w:bookmarkEnd", ">"), ("<w:commentRangeStart", ">"), ("<w:commentRangeEnd", ">"), ("<w:commentReference", ">"), (" w14:paraId=\"", "\""), (" w14:textId=\"", "\"")] {
        while let Some(a) = x.find(open) {
            let from = a + open.len();
            let Some(b) = x[from..].find(close) else { break };
            x.replace_range(a..from + b + close.len(), "");
        }
    }
    x
}

/// The smallest edits that turn the speech in `old` (from `from` on) into `new`, word by word, so
/// double spaces and line breaks between unchanged words survive.
/// Where `new` has two spaces after a sentence, `old` gets them.
fn changes(old: &str, from: usize, new: &str) -> Vec<(usize, usize, String)> {
    let a: Vec<(usize, usize)> = tokens(old, from);
    let bt = tokens(new, 0);
    let b: Vec<&str> = bt.iter().map(|&(x, y)| &new[x..y]).collect();
    let t = |i: usize| &old[a[i].0..a[i].1];
    let mut lo = 0;
    while lo < a.len() && lo < b.len() && t(lo) == b[lo] {
        lo += 1;
    }
    let mut hi = 0;
    while hi < a.len() - lo && hi < b.len() - lo && t(a.len() - 1 - hi) == b[b.len() - 1 - hi] {
        hi += 1;
    }
    let (n, m) = (a.len() - lo - hi, b.len() - lo - hi);
    let mut pairs = vec![];
    if n * m <= 25_000_000 {
        let w = m + 1;
        let mut l = vec![0u16; (n + 1) * w];
        for i in (0..n).rev() {
            for j in (0..m).rev() {
                l[i * w + j] = if t(lo + i) == b[lo + j] { l[(i + 1) * w + j + 1] + 1 } else { l[(i + 1) * w + j].max(l[i * w + j + 1]) };
            }
        }
        let (mut i, mut j) = (0, 0);
        while i < n && j < m {
            if t(lo + i) == b[lo + j] {
                pairs.push((lo + i, lo + j));
                i += 1;
                j += 1;
            } else if l[(i + 1) * w + j] >= l[i * w + j + 1] {
                i += 1
            } else {
                j += 1
            }
        }
    }
    // Gaps in front of words that stay.
    let mut gaps = vec![];
    for (x, y) in (0..lo).map(|i| (i, i)).chain(pairs.iter().copied()).chain((0..hi).map(|i| (a.len() - hi + i, b.len() - hi + i))) {
        if x == 0 || y == 0 {
            continue;
        }
        let (was, now) = (&old[a[x - 1].1..a[x].0], &new[bt[y - 1].1..bt[y].0]);
        if was == " " && now == "  " {
            gaps.push((a[x].0, a[x].0, " ".to_string()));
        } else if was == "  " && now == " " && style::ends(t(x - 1), Some(t(x))) && t(x - 1) != b[y - 1] {
            gaps.push((a[x - 1].1, a[x - 1].1 + 1, String::new()));
        }
    }
    pairs.push((a.len() - hi, b.len() - hi));
    let mut out = vec![];
    let (mut i, mut j) = (lo, lo);
    for (x, y) in pairs {
        let text = if y > j { &new[bt[j].0..bt[y - 1].1] } else { "" };
        if x > i {
            let (mut s, mut e) = (a[i].0, a[x - 1].1);
            if text.is_empty() {
                // Take one of the two gaps along with the removed words.
                if i > 0 { s = a[i - 1].1 } else if x < a.len() { e = a[x].0 }
            }
            if i > 0 && j > 0 && y > j && &old[a[i - 1].1..a[i].0] == " " && &new[bt[j - 1].1..bt[j].0] == "  " {
                gaps.push((a[i].0, a[i].0, " ".to_string()));
            }
            out.push((s, e, text.to_string()));
        } else if y > j {
            if i > 0 {
                out.push((a[i - 1].1, a[i - 1].1, format!("{}{text}", &new[bt[j - 1].1..bt[j].0])));
            } else {
                let s = a.first().map_or(old.len(), |t| t.0);
                out.push((s, s, format!("{text}{}", if a.is_empty() { "" } else { &new[bt[y - 1].1..bt[y].0] })));
            }
        }
        i = x + 1;
        j = y + 1;
    }
    // A removed piece may have taken the gap with it.
    gaps.retain(|g| !out.iter().any(|o| o.0 < o.1 && o.0 <= g.0 && g.0 <= o.1 && o.2.is_empty()));
    out.extend(gaps);
    out.sort_by_key(|e| (e.0, e.1));
    out
}
/// Raise the letters of 1st and 13th. Each run keeps its look.
fn raise(xml: &str) -> String {
    let mut out = String::with_capacity(xml.len());
    let mut from = 0;
    let mut at = 0;
    while let Some(i) = xml[at..].find("<w:t").map(|i| at + i) {
        let Some(open) = xml[i..].find('>').map(|k| i + k + 1) else { break };
        at = open;
        // Not <w:tab/>, <w:tbl> or an empty one.
        if !matches!(xml.as_bytes()[i + 4], b' ' | b'>') || xml[..open].ends_with("/>") {
            continue;
        }
        let Some(close) = xml[open..].find("</w:t>").map(|k| open + k) else { break };
        at = close;
        let marks = style::raised(&xml[open..close]);
        let run = xml[..i].rfind("<w:r>").max(xml[..i].rfind("<w:r "));
        let Some(run) = run.filter(|_| !marks.is_empty()) else { continue };
        let head = &xml[run..i];
        let look = head.find("<w:rPr>").and_then(|a| head.rfind("</w:rPr>").map(|b| &head[a + 7..b])).unwrap_or("");
        if look.contains("w:vertAlign") {
            continue;
        }
        let plain = if look.is_empty() { String::new() } else { format!("<w:rPr>{look}</w:rPr>") };
        let k = ["<w:rtl", "<w:cs/", "<w:cs ", "<w:em ", "<w:lang", "<w:eastAsianLayout", "<w:specVanish", "<w:oMath", "<w:rPrChange"].iter().filter_map(|t| look.find(t)).min().unwrap_or(look.len());
        let high = format!("<w:rPr>{}<w:vertAlign w:val=\"superscript\"/>{}</w:rPr>", &look[..k], &look[k..]);
        out += &xml[from..i];
        let mut x = open;
        for (a, b) in marks {
            out += &format!("<w:t xml:space=\"preserve\">{}</w:t></w:r><w:r>{high}<w:t>{}</w:t></w:r><w:r>{plain}", &xml[x..open + a], &xml[open + a..open + b]);
            x = open + b;
        }
        out += &format!("<w:t xml:space=\"preserve\">{}</w:t>", &xml[x..close]);
        from = close + 6;
    }
    out + &xml[from..]
}
/// What a file says around the transcript: before it, after it, beside it in the same table, and at the
/// top and bottom of the pages.
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Around {
    head: String,
    tail: String,
    beside: String,
    pages: Vec<String>,
}
fn said_in(p: &[Para]) -> String {
    p.iter().flat_map(|p| p.text.split_whitespace()).collect::<Vec<_>>().join(" ")
}
impl File {
    /// The pieces the document is made of: paragraphs, tables. The last setting of the page is not one.
    fn children(&self) -> Vec<(usize, usize)> {
        let x = &self.xml;
        let Some(mut i) = x.find("<w:body>").map(|i| i + 8) else { return vec![] };
        let (mut out, mut deep, mut from) = (vec![], 0, 0);
        while let Some(a) = x[i..].find('<').map(|k| i + k) {
            if x[a..].starts_with("<!--") {
                i = x[a..].find("-->").map_or(x.len(), |e| a + e + 3);
                continue;
            }
            let mut q = None;
            let Some(z) = x[a..].char_indices().find_map(|(k, c)| match (q, c) {
                (Some(o), _) => { if o == c { q = None } None }
                (None, '"' | '\'') => { q = Some(c); None }
                (None, '>') => Some(a + k + 1),
                _ => None,
            }) else { break };
            let (end, alone) = (x[a..].starts_with("</"), x[..z].ends_with("/>"));
            if end {
                if deep == 0 {
                    break;
                }
                deep -= 1;
            } else {
                if deep == 0 {
                    from = a;
                }
                deep += !alone as usize;
            }
            i = z;
            if deep == 0 {
                out.push((from, z));
            }
        }
        if out.last().is_some_and(|c| x[c.0..].starts_with("<w:sectPr")) {
            out.pop();
        }
        out
    }
    /// The pieces with the transcript: first and last, and its first and last paragraph.
    fn middle(&self, c: &[(usize, usize)], toks: &[crate::back::Tok], words: &[String]) -> Option<(usize, usize, usize, usize)> {
        let (p, q) = crate::back::span(toks, words)?;
        // A name can stand in a paragraph of its own before the words.
        let p = self.paras[p].label.map_or(p, |l| l.0.min(p));
        let of = |p: usize| c.iter().position(|c| c.0 <= self.paras[p].span.0 && self.paras[p].span.1 <= c.1);
        Some((of(p)?, of(q)?, p, q))
    }
    fn pages(&self) -> Vec<String> {
        let Ok(mut z) = zip::ZipArchive::new(Cursor::new(&self.bytes[..])) else { return vec![] };
        let names: Vec<String> = z.file_names().filter(|n| n.starts_with("word/header") || n.starts_with("word/footer")).map(String::from).collect();
        // Numbers of pages are worked out by Word and change by themselves.
        let mut v: Vec<String> = names.iter().filter_map(|n| {
            let mut s = String::new();
            z.by_name(n).ok()?.take(50 << 20).read_to_string(&mut s).ok()?;
            Some(said_in(&scan(&s)).split(' ').filter(|t| t.parse::<u32>().is_err()).collect::<Vec<_>>().join(" "))
        }).filter(|t| !t.is_empty()).collect();
        v.sort();
        v.dedup();
        v
    }
    fn around(&self, c: &[(usize, usize)], m: (usize, usize, usize, usize)) -> Around {
        let (a, b) = (c[m.0].0, c[m.1].1);
        let part = |f: &dyn Fn(usize, &Para) -> bool| said_in(&self.paras.iter().enumerate().filter(|(i, p)| f(*i, p)).map(|(_, p)| p.clone()).collect::<Vec<_>>());
        Around {
            head: part(&|_, p| p.span.1 <= a),
            tail: part(&|_, p| p.span.0 >= b),
            beside: part(&|i, p| p.span.0 >= a && p.span.1 <= b && (i < m.2 || i > m.3)),
            pages: self.pages(),
        }
    }
}
pub fn around(b: &[u8], words: &[String], houses: &[House]) -> Option<Around> {
    let f = File::template(b.to_vec()).ok()?;
    let c = f.children();
    let m = f.middle(&c, &crate::back::read(b.to_vec(), houses).ok()?, words)?;
    Some(f.around(&c, m))
}
/// The new file, with what was changed in Word around the transcript since it was last made (`was`).
/// `now` is the file as it is. Ok(None): nothing was changed there. Err: it was, and it cannot be kept.
pub fn graft(was: &Around, now: &[u8], new: &[u8], words: &[String], houses: &[House]) -> Result<Option<Vec<u8>>, ()> {
    let open = |b: &[u8]| -> Option<_> {
        let f = File::template(b.to_vec()).ok()?;
        let c = f.children();
        let m = f.middle(&c, &crate::back::read(b.to_vec(), houses).ok()?, words)?;
        let a = f.around(&c, m);
        Some((f, c, m, a))
    };
    let (w, wc, wm, wa) = open(now).ok_or(())?;
    if wa == *was {
        return Ok(None);
    }
    let (n, nc, nm, na) = open(new).ok_or(())?;
    if wa.beside != was.beside {
        return Err(());
    }
    let tied = |s: &str| [" r:id=\"", " r:embed=\"", " r:link=\"", "<w:sectPr"].iter().any(|t| s.contains(t));
    let body = &n.xml[nc[nm.0].0..nc[nm.1].1];
    if tied(body) {
        return Err(());
    }
    // A side nobody touched in Word is the new one, for it can say how much is still to check.
    let pick = |same: bool, differs: bool, old: &str, fresh: &str| if same && differs && !tied(old) && !tied(fresh) { fresh.to_string() } else { old.to_string() };
    let (ws, we) = (wc[0].0, wc[wc.len() - 1].1);
    let head = pick(wa.head == was.head, na.head != wa.head, &w.xml[ws..wc[wm.0].0], &n.xml[nc[0].0..nc[nm.0].0]);
    let tail = pick(wa.tail == was.tail, na.tail != wa.tail, &w.xml[wc[wm.1].1..we], &n.xml[nc[nm.1].1..nc[nc.len() - 1].1]);
    let mut top = w.xml[..ws].to_string();
    let middle = head + body + &tail;
    // Every prefix that is used must be known to the file.
    let root = |x: &str| x.find("<w:document").and_then(|a| Some((a, a + x[a..].find('>')?)));
    let (a, z) = root(&n.xml).ok_or(())?;
    for d in n.xml[a..z].split_whitespace().filter(|d| d.starts_with("xmlns:")) {
        let (name, _) = d.split_once('=').ok_or(())?;
        let (x, y) = root(&top).ok_or(())?;
        if !top[x..y].contains(&format!("{name}=")) && middle.contains(&format!("{}:", &name[6..])) {
            top.insert_str(y, &format!(" {d}"));
        }
    }
    let out = w.pack(&(top + &middle + &w.xml[we..])).map_err(|_| ())?;
    let back = crate::back::read(out.clone(), houses).map_err(|_| ())?;
    (crate::back::span(&back, words).is_some()).then_some(Some(out)).ok_or(())
}

/// The entries of a Word template that replace their name while typing, with their text. Word calls them
/// formatted AutoCorrect entries.
pub fn replacing(b: &[u8]) -> Result<Vec<(String, String)>, String> {
    let bad = |_| "This is not a Word template Verbatim can read. Choose Normal.dotm or MSO1033.acl.".to_string();
    let mut z = zip::ZipArchive::new(Cursor::new(b)).map_err(bad)?;
    let mut xml = String::new();
    match z.by_name("word/glossary/document.xml") {
        Ok(f) => f.take(300 << 20).read_to_string(&mut xml).map_err(|_| "This Word file is damaged.".to_string())?,
        Err(_) => return Ok(vec![]),
    };
    Ok(xml.split("<w:docPart>").skip(1).filter_map(|p| {
        let (head, body) = p.split_once("<w:docPartBody")?;
        let val = |tag: &str| head.split(tag).nth(1)?.split("w:val=\"").nth(1)?.split('"').next().map(decode);
        let kind = ["\"autoExp\"", "\"speller\""].iter().any(|k| head.contains(k));
        let text = scan(body).iter().map(|p| p.text.trim().to_string()).filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" ");
        kind.then_some((val("<w:name ")?, text))
    }).collect())
}

pub fn tokens(s: &str, from: usize) -> Vec<(usize, usize)> {
    let mut v = vec![];
    let mut a = None;
    for (i, c) in s[from..].char_indices() {
        match (c.is_whitespace(), a) {
            (true, Some(x)) => {
                v.push((x, from + i));
                a = None;
            }
            (false, None) => a = Some(from + i),
            _ => {}
        }
    }
    if let Some(x) = a {
        v.push((x, s.len()));
    }
    v
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::assign::Row;
    use crate::store::Speaker;
    pub fn pack(body: &str) -> Vec<u8> {
        let mut z = zip::ZipWriter::new(Cursor::new(vec![]));
        let o = zip::write::SimpleFileOptions::default();
        for (n, x) in [("[Content_Types].xml", "<Types/>".to_string()), ("_rels/.rels", "<Relationships><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"word/document.xml\"/></Relationships>".into()), ("word/document.xml", format!("<?xml version=\"1.0\"?><w:document><w:body>{body}<w:sectPr/></w:body></w:document>")), ("word/styles.xml", "<w:styles a='>'/>".into())] {
            z.start_file(n, o).unwrap();
            z.write_all(x.as_bytes()).unwrap();
        }
        z.finish().unwrap().into_inner()
    }
    pub fn zipped(files: &[(&str, &str)]) -> Vec<u8> {
        let mut z = zip::ZipWriter::new(Cursor::new(vec![]));
        for (n, t) in files {
            z.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap();
            std::io::Write::write_all(&mut z, t.as_bytes()).unwrap();
        }
        z.finish().unwrap().into_inner()
    }
    pub fn p(t: &str) -> String {
        format!("<w:p w14:paraId=\"1A\"><w:pPr><w:tabs><w:tab w:val=\"left\" w:pos=\"900\"/></w:tabs></w:pPr>{}</w:p>", t.split('|').map(|r| match r.strip_prefix('*') {
            Some(b) => format!("<w:r><w:rPr><w:b/></w:rPr><w:t>{}</w:t></w:r>", encode(b)),
            None if r == "~" => "<w:r><w:tab/></w:r>".into(),
            None => format!("<w:r><w:t xml:space=\"preserve\">{}</w:t></w:r>", encode(r)),
        }).collect::<String>())
    }
    fn layout(lines: &[&str]) -> Vec<(Option<String>, String)> {
        File::read(pack(&lines.iter().map(|l| p(l)).collect::<String>())).unwrap().paras.iter().filter(|p| p.spoken).map(|p| (p.speaker.clone(), p.text[p.from..].to_string())).collect()
    }
    fn s(x: &str) -> Option<String> {
        Some(x.into())
    }
    #[test]
    fn finds_speakers_in_common_layouts() {
        assert_eq!(layout(&["Interview 12", "*DET. SMITH:| Where were you?", "*WITNESS:| At home: in bed.", "And then I slept."]), [(None, "Interview 12".into()), (s("DET. SMITH"), "Where were you?".into()), (s("WITNESS"), "At home: in bed.".into()), (s("WITNESS"), "And then I slept.".into())]);
        assert_eq!(layout(&["Q.|~|Did you go?", "A.|~|A man came.", "Q.|~|Who?", "A.|~|Him."])[1], (s("A"), "A man came.".into()));
        assert_eq!(layout(&["[00:00:05] Speaker 1: Hi there.", "[00:00:09] Speaker 2: It was 10:30 then."]), [(s("Speaker 1"), "Hi there.".into()), (s("Speaker 2"), "It was 10:30 then.".into())]);
        assert_eq!(layout(&["Speaker 1  00:05", "Hello there.", "Speaker 2  00:09", "Yes.", "Speaker 1  00:12", "Good."]), [(s("Speaker 1"), "Hello there.".into()), (s("Speaker 2"), "Yes.".into()), (s("Speaker 1"), "Good.".into())]);
        let court = ["1  Q.  Did you go", "2       to the house?", "3  A.  Yes.", "4  Q.  When?", "5  A.  At nine.", "6  Q.  And then?"];
        assert_eq!(layout(&court)[1], (s("Q"), "to the house?".into()));
        assert_eq!(layout(&court)[2], (s("A"), "Yes.".into()));
    }
    fn doc(f: &File) -> Doc {
        let mut speakers: Vec<Speaker> = vec![];
        let rows = f.paras.iter().enumerate().filter(|x| x.1.spoken).map(|(i, p)| {
            let n = p.speaker.clone().unwrap_or("?".into());
            let spk = speakers.iter().position(|s| s.name == n).unwrap_or_else(|| {
                speakers.push(Speaker { name: n });
                speakers.len() - 1
            }) as i32;
            Row { id: i as u32 + 1, spk, text: p.text[p.from..].split_whitespace().collect::<Vec<_>>().join(" "), p: Some(i), ..Default::default() }
        }).collect::<Vec<_>>();
        Doc { parts: rows.iter().filter_map(|r| r.p.map(|p| p as u32)).collect(), rows, speakers, ..Default::default() }
    }
    fn texts(b: Vec<u8>) -> Vec<String> {
        File::read(b).unwrap().paras.iter().map(|p| p.text.clone()).collect()
    }
    #[test]
    fn an_unchanged_transcript_gives_the_same_document() {
        let f = File::read(pack(&(p("*Q:| Was it 5 < 6  &|  why?") + "<w:p/>" + &p("*A:| Yes.")))).unwrap();
        let out = f.export(&doc(&f), &House::default()).unwrap();
        assert_eq!(File::read(out).unwrap().xml, f.xml);
    }
    #[test]
    fn changes_only_the_words_that_changed() {
        let f = File::read(pack(&[p("*DET. LEE:| Where |*did| you  go?"), p("*MAX:| I went to the shop."), p("*DET. LEE:| Why?"), p("*MAX:| No reason.")].concat())).unwrap();
        let mut d = doc(&f);
        d.rows[0].text = "Where did they go then?".into();
        d.rows[1].text = "I never went the shop.".into();
        d.rows[2].spk = 1;
        d.rows.insert(2, Row { id: 9, spk: 0, text: "Okay & then?".into(), flags: vec!["new".into()], done: true, ..Default::default() });
        d.rows.insert(3, Row { id: 10, spk: 1, text: "Unconfirmed.".into(), flags: vec!["new".into()], ..Default::default() });
        d.rows.pop();
        let out = f.export(&d, &House::default()).unwrap();
        let g = File::read(out.clone()).unwrap();
        assert_eq!(texts(out), ["DET. LEE: Where did they go then?", "MAX: I never went the shop.", "DET. LEE: Okay & then?", "MAX: Why?"]);
        assert!(g.xml.contains("<w:rPr><w:b/></w:rPr><w:t>did</w:t>") && g.xml.matches("w14:paraId").count() == 3);
    }
    fn said(rows: &[(i32, &str)], names: &[&str]) -> Doc {
        Doc { rows: rows.iter().enumerate().map(|(i, r)| Row { id: i as u32, spk: r.0, text: r.1.into(), ..Default::default() }).collect(), speakers: names.iter().map(|n| Speaker { name: n.to_string() }).collect(), ..Default::default() }
    }
    #[test]
    fn fills_a_template_with_sample_lines() {
        let f = File::read(pack(&[p("*File Number:| 000"), p("STATEMENT"), p("*QUESTION:|~|Sample question?"), "<w:p/>".into(), p("*JOHN DOE:|~|Sample | answer."), "<w:p/>".into(), p("*QUESTION:|~|More."), p("End of statement")].concat())).unwrap();
        let plan = f.plan().unwrap();
        assert_eq!(plan, Plan { first: 2, last: 6, ask: Some(2), tell: Some(4) });
        let d = said(&[(0, "Ready & able?"), (1, "Um, yes."), (1, "I am."), (2, "Why?")], &["QUESTION", "JO LEE", "QUESTION 1"]);
        let out = f.fill(&plan, &d, &House::default()).unwrap();
        assert_eq!(texts(out.clone()), ["File Number: 000", "STATEMENT", "QUESTION:\tReady & able?", "", "JO LEE:\tUm, yes.  I am.", "", "QUESTION 1:\tWhy?", "End of statement"]);
        assert_eq!(File::read(out).unwrap().xml.matches("<w:b/>").count(), 4);
    }
    #[test]
    fn writes_the_house_style_into_the_file() {
        let f = File::read(pack(&[p("*Q:|~|The 2nd floor. Yes? Good.  Fine: |*ok| 13th. Then  we went."), "<w:p/>".into(), p("*A:|~|At the. Store on May 3rd |.. .. .. . .. .| then. [inaudible] no."), p("End.")].concat())).unwrap();
        let mut d = doc(&f);
        d.rows[1].text = "At the store on May 3rd [inaudible] then. [inaudible] no.".into();
        let out = f.export(&d, &House::default()).unwrap();
        let g = File::read(out.clone()).unwrap();
        assert_eq!(texts(out), ["Q:\tThe 2nd floor.  Yes?  Good.", "", "\tFine: ok 13th.  Then we went.", "", "A:\tAt the store on May 3rd .. .. .. . .. . then.  .. .. .. . .. . no.", "End."]);
        let high = |t: &str| format!("<w:rPr><w:vertAlign w:val=\"superscript\"/></w:rPr><w:t>{t}</w:t>");
        assert!(g.xml.contains(&high("nd")) && g.xml.contains(&high("th")) && g.xml.contains(&high("rd")), "{}", g.xml);
        assert_eq!(raise("<w:tab/><w:r><w:rPr><w:b/><w:lang w:val=\"x\"/></w:rPr><w:t>1st</w:t><w:tab/></w:r>"), "<w:tab/><w:r><w:rPr><w:b/><w:lang w:val=\"x\"/></w:rPr><w:t xml:space=\"preserve\">1</w:t></w:r><w:r><w:rPr><w:b/><w:vertAlign w:val=\"superscript\"/><w:lang w:val=\"x\"/></w:rPr><w:t>st</w:t></w:r><w:r><w:rPr><w:b/><w:lang w:val=\"x\"/></w:rPr><w:t xml:space=\"preserve\"></w:t><w:tab/></w:r>");
        // Saved and read again, nothing more changes.
        let again = g.export(&doc(&g), &House::default()).unwrap();
        assert_eq!(texts(again), texts(g.export(&doc(&g), &House::default()).unwrap()));
        // A long answer in a template.
        let t = File::read(pack(&[p("*QUESTION:|~|Sample?"), "<w:p/>".into(), p("*DOE:|~|Answer."), "<w:p/>".into()].concat())).unwrap();
        let o = t.fill(&t.plan().unwrap(), &said(&[(0, "One? Two?"), (1, "A. B is. C is."), (1, "D is. E is.")], &["QUESTION", "LEE"]), &House::default()).unwrap();
        assert_eq!(texts(o), ["QUESTION:\tOne?  Two?", "", "LEE:\tA. B is.  C is.  D is.", "", "\tE is.", ""]);
    }
    #[test]
    fn a_name_without_words_belongs_to_the_sample() {
        let b = |end: &str| File::read(pack(&[p("Cover: text"), p("*QUESTION:|~|(Who asks)"), "<w:p/>".into(), p("*INTERVIEWEE:|~|(Who answers)"), "<w:p/>".into(), p("*QUESTION:|~"), "<w:p/>".into(), p(end)].concat())).unwrap();
        let d = said(&[(0, "One?"), (1, "Two.")], &["QUESTION", "LEE"]);
        let f = b("End of statement");
        assert_eq!(f.plan().unwrap().last, 5);
        // Also with a plan that was remembered before.
        for last in [3, 5] {
            assert_eq!(texts(f.fill(&Plan { last, ..f.plan().unwrap() }, &d, &House::default()).unwrap()), ["Cover: text", "QUESTION:\tOne?", "", "LEE:\tTwo.", "", "End of statement"]);
        }
        assert_eq!(b("Signed:").plan().unwrap().last, 5);
    }
    #[test]
    fn fills_tables_and_templates_without_samples() {
        let c = |t: &str| format!("<w:tc>{}</w:tc>", p(t));
        let r = |a: &str, b: &str, d: &str| format!("<w:tr>{}{}{}</w:tr>", c(a), c(b), c(d));
        let f = File::read(pack(&format!("{}<w:tbl>{}{}{}{}</w:tbl>", p("Title"), r("Time", "Name", "Words"), r("00:00:01", "QUESTION:", "Hello there."), r("00:00:05", "DOE:", "Hi, me."), r("00:00:07", "QUESTION:", "Good one.")))).unwrap();
        let plan = f.plan().unwrap();
        let t = texts(f.fill(&plan, &said(&[(0, "One?"), (1, "Two.")], &["QUESTION", "LEE"]), &House::default()).unwrap());
        assert_eq!(t, ["Title", "Time", "Name", "Words", "", "QUESTION:", "One?", "", "LEE:", "Two."]);
        let f = File::read(pack(&[p("Heading"), p("*Type here"), p("Footer")].concat())).unwrap();
        assert_eq!(f.plan(), None);
        let t = texts(f.fill(&Plan { first: 1, last: 1, ask: None, tell: None }, &said(&[(0, "One?"), (1, "Two.")], &["QUESTION", "LEE"]), &House::default()).unwrap());
        assert_eq!(t, ["Heading", "QUESTION:\tOne?", "LEE:\tTwo.", "Footer"]);
    }
    #[test]
    fn reads_plain_text() {
        let t = "Speaker A: Hi there, it is 8:36.\r\n\r\nSpeaker B: Um, yes\u{2014} sure.\r\n";
        for b in [t.as_bytes().to_vec(), [vec![0xff, 0xfe], t.encode_utf16().flat_map(u16::to_le_bytes).collect()].concat(), t.replace('\u{2014}', "~").bytes().map(|c| if c == b'~' { 0x97 } else { c }).collect()] {
            let f = File::read(from_text(&text_of(&b))).unwrap();
            let v: Vec<_> = f.paras.iter().filter(|p| p.spoken).map(|p| (p.speaker.clone().unwrap(), p.text[p.from..].to_string())).collect();
            assert_eq!(v, [("Speaker A".to_string(), "Hi there, it is 8:36.".to_string()), ("Speaker B".to_string(), "Um, yes\u{2014} sure.".to_string())]);
        }
    }
    #[test]
    fn small_edits() {
        let go = |old: &str, new: &str| {
            let mut s = old.to_string();
            for (a, b, t) in changes(old, 3, new).into_iter().rev() {
                s.replace_range(a..b, &t);
            }
            s
        };
        assert_eq!(go("A: one  two three", "one two three"), "A: one  two three");
        assert_eq!(go("A: one  two three", "zero one three"), "A: zero one three");
        assert_eq!(go("A: one two", "two"), "A: two");
        assert_eq!(go("A: one two", "one"), "A: one");
        assert_eq!(go("A: one", ""), "A: ");
        assert_eq!(go("A: ", "one"), "A: one");
    }
    #[test]
    fn names_are_bold_and_empty_lines_are_not() {
        let empty = "<w:p><w:pPr><w:rPr><w:b/><w:bCs/><w:sz w:val=\"24\"/></w:rPr></w:pPr></w:p>";
        // The second name is not bold, once in a piece of its own and once with the words.
        let b = pack(&format!("{empty}{}{empty}{}{empty}{}{empty}{}{empty}{}", p("*QUESTION:|~|Are you ready?"), p("BAKER:|~|Yes."), p("*QUESTION:|~|And now?"), p("BAKER: No, sir."), p("End.")));
        let f = File::read(b).unwrap();
        let at: Vec<usize> = (0..f.paras.len()).filter(|&i| f.paras[i].label.is_some()).collect();
        let mut d = said(&[(0, "Are you ready?"), (1, "Yes, I am."), (0, "And now?"), (1, "No, sir.")], &["QUESTION", "BAKER"]);
        d.rows.iter_mut().zip(&at).for_each(|(r, i)| r.p = Some(*i));
        let out = f.export(&d, &House::default()).unwrap();
        let g = File::read(out).unwrap();
        assert_eq!(g.paras.iter().filter(|p| !p.text.is_empty()).map(|p| p.text.as_str()).collect::<Vec<_>>(), ["QUESTION:\tAre you ready?", "BAKER:\tYes, I am.", "QUESTION:\tAnd now?", "BAKER: No, sir.", "End."]);
        for q in g.paras.iter().filter(|p| p.label.is_some()) {
            let first = &q.nodes[0];
            let l = &g.xml[q.span.0..first.tag.0];
            assert!(l.contains("<w:b/>") && first.text.trim_end().ends_with(':'), "{l} {}", first.text);
            let last = q.nodes.last().unwrap();
            assert!(!g.xml[g.xml[..last.tag.0].rfind("<w:r>").unwrap()..last.tag.0].contains("<w:b/>"));
        }
        let gaps: Vec<&str> = g.paras.iter().filter(|p| p.text.is_empty()).map(|p| &g.xml[p.span.0..p.span.1]).collect();
        // The line above the transcript is not touched.
        assert!(gaps[0].contains("<w:b/>") && gaps[1..].iter().all(|g| g.contains("<w:b w:val=\"0\"/>") && !g.contains("<w:b/>")), "{gaps:?}");
    }
    /// What Word wrote around the transcript stays when it is written again.
    #[test]
    fn headings_from_word_stay() {
        let tpl = pack(&[p("*FILE: "), p("QUESTION:|~|Sample?"), p(""), p("ANSWER:|~|Sample."), p(""), p("*THE END")].concat());
        let f = File::template(tpl).unwrap();
        let plan = f.plan().unwrap();
        let hs = [House::default()];
        let mut d = said(&[(0, "Are you ready?"), (1, "Yes, I am ready now.")], &["QUESTION", "ANSWER"]);
        for r in &mut d.rows {
            r.words = r.text.split(' ').enumerate().map(|(i, t)| crate::engine::Word { t: t.into(), s: i as i64, e: i as i64 + 1, p: 1.0 }).collect();
        }
        let w = crate::back::words(&d.rows);
        let one = f.fill(&plan, &d, &hs[0]).unwrap();
        let was = around(&one, &w, &hs).unwrap();
        assert_eq!(graft(&was, &one, &one, &w, &hs), Ok(None));
        let edit = |b: &[u8], a: &str, c: &str| { let f = File::template(b.to_vec()).unwrap(); let x = f.xml.replace(a, c); assert_ne!(x, f.xml); f.pack(&x).unwrap() };
        let now = edit(&one, "FILE: ", "FILE: 12 made up");
        d.rows[1].text = "Yes, I am ready.".into();
        d.rows[1].words.pop();
        let w = crate::back::words(&d.rows);
        let new = f.fill(&plan, &d, &hs[0]).unwrap();
        let text = |b: &[u8]| File::template(b.to_vec()).unwrap().paras.iter().map(|p| p.text.clone()).filter(|t| !t.is_empty()).collect::<Vec<_>>();
        let out = graft(&was, &now, &new, &w, &hs).unwrap().unwrap();
        assert_eq!(text(&out), ["FILE: 12 made up", "QUESTION:\tAre you ready?", "ANSWER:\tYes, I am ready.", "THE END"]);
        // Again and again, also with a change after the transcript.
        let more = edit(&out, "THE END", "THE END, made up");
        let was = around(&new, &w, &hs).unwrap();
        assert_eq!(text(&graft(&was, &more, &new, &w, &hs).unwrap().unwrap()), ["FILE: 12 made up", "QUESTION:\tAre you ready?", "ANSWER:\tYes, I am ready.", "THE END, made up"]);
    }
    /// For a look at a template on this computer: VERBATIM_TPL=in.docx VERBATIM_TPL_OUT=out.docx.
    #[test]
    fn look_at_a_template() {
        let (Ok(a), Ok(b)) = (std::env::var("VERBATIM_TPL"), std::env::var("VERBATIM_TPL_OUT")) else { return };
        let f = File::template(std::fs::read(a).unwrap()).unwrap();
        let d = said(&[(0, "Are you ready? I am. Good. Then we begin now."), (1, "Yes, sir."), (2, "Hey there."), (0, "And now?"), (1, "No.")], &["QUESTION", "BAKER", "Speaker 2"]);
        let p = f.plan().unwrap();
        println!("{p:?}");
        std::fs::write(b, f.fill(&p, &d, &House::default()).unwrap()).unwrap();
    }
}
#[cfg(test)]
#[path = "hard_word.rs"]
mod hard;
