//! The house style of a finished transcript. Everything here works on the words alone, so older
//! transcripts can be put into it without listening again. Doing it twice changes nothing.
//! `ends` and the three sentences of a paragraph are also in `app.js`: keep them the same.
use crate::assign::{join, Alt, Row};
use crate::engine::Word;
use crate::stops::Ask;
use crate::store::Doc;
use std::collections::{HashMap, HashSet};

/// Goes up when the rules grow: transcripts with a lower number are offered the new ones once.
pub const VERSION: u32 = 2;
pub const OVER: &str = "[overtalk]";
/// Sentences in a paragraph.
pub const MOST: usize = 3;

/// How one kind of file writes what cannot be heard.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize, PartialEq)]
#[serde(default)]
pub struct House {
    pub name: String,
    pub unclear: String,
    pub over: String,
}
impl Default for House {
    fn default() -> Self {
        House { name: "Standard".into(), unclear: ".. .. .. . .. .".into(), over: "(over talk)".into() }
    }
}
impl House {
    pub fn show(&self, t: &str) -> String {
        t.replace(crate::assign::INAUDIBLE, &self.unclear).replace(OVER, &self.over)
    }
}

/// The marks a file uses become the app's own: a row of dots, "(over talk)", or what a kind of file
/// in the settings writes.
pub fn fold(words: Vec<Word>, houses: &[House]) -> Vec<Word> {
    let mut known: Vec<(Vec<String>, &str)> = vec![];
    for h in houses {
        for (m, own) in [(&h.unclear, crate::assign::INAUDIBLE), (&h.over, OVER)] {
            let v: Vec<String> = m.split_whitespace().map(String::from).collect();
            if !v.is_empty() && v.concat() != own {
                known.push((v, own));
            }
        }
    }
    let mut out: Vec<Word> = vec![];
    let mut i = 0;
    while i < words.len() {
        let t = |k: usize| words.get(k).map_or("", |w| w.t.as_str());
        let dots = (i..words.len()).take_while(|&k| t(k).chars().all(|c| c == '.')).count();
        let over = low(&format!("{}{}", t(i), t(i + 1)));
        let hit = if dots >= 3 { Some((dots, crate::assign::INAUDIBLE)) } else { known.iter().find(|(v, _)| v.iter().enumerate().all(|(k, x)| t(i + k) == x)).map(|(v, own)| (v.len(), *own)) };
        let hit = hit.or((t(i).starts_with(['(', '[']) && low(t(i)) == "overtalk").then_some((1, OVER))).or((t(i).starts_with(['(', '[']) && over == "overtalk").then_some((2, OVER)));
        match hit {
            Some((n, own)) => {
                // "(over talk)." keeps its full stop.
                let end = if own == OVER { t(i + n - 1).rsplit_once([')', ']']).map(|x| x.1).filter(|e| e.len() < 3 && !e.contains(char::is_alphanumeric)).unwrap_or("") } else { "" };
                out.push(Word { t: format!("{own}{end}"), e: words[i + n - 1].e, ..words[i].clone() });
                i += n;
            }
            None => {
                out.push(words[i].clone());
                i += 1;
            }
        }
    }
    out
}

pub const SOUNDS: &[&str] = &["um", "umm", "uhm", "uh", "uhh", "er", "erm", "ah", "eh", "hm", "hmm", "mm", "mmm"];
/// Written small in the middle of a sentence, whatever the speech model made of them.
const SMALL: &[&str] = &["the", "a", "an", "and", "but", "so", "or", "it", "it's", "that", "that's", "he", "he's", "she", "she's", "we", "we're", "they", "they're", "you", "you're", "there", "there's", "this", "these", "those", "what", "when", "where", "who", "why", "how", "because", "yeah", "yes", "no", "well", "just", "like", "my", "your", "his", "her", "our", "their", "in", "on", "at", "to", "for", "from", "with", "of", "if", "is", "was", "were", "are", "do", "did", "does", "then", "not", "maybe", "some", "one", "okay", "right", "actually", "basically", "probably", "can", "could", "would", "should", "have", "had", "has", "about", "as", "let's", "don't", "didn't"];
/// No sentence ends with these.
const HANG: &[&str] = &["the", "a", "an", "my", "your", "our", "their", "and", "because", "if", "or", "but", "every", "into", "than", "i", "we're", "they're", "you're", "i'm", "he's", "she's", "it's"];
const SHORT: &[&str] = &["mr", "mrs", "ms", "dr", "st", "prof", "sgt", "cst", "insp", "cpl", "det", "supt", "lt", "col", "gen", "capt", "jr", "sr", "vs", "approx", "ave", "blvd", "rd", "dept", "apt", "ext", "inc", "ltd", "corp", "e.g", "i.e", "ph.d"];

fn low(t: &str) -> String {
    t.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase().replace('\u{2019}', "'")
}
fn sound(t: &str) -> bool {
    !t.starts_with(['[', '(']) && !short_form(t) && SOUNDS.contains(&low(t).as_str())
}
/// "the ER" is a place, not a sound.
pub fn short_form(t: &str) -> bool {
    t.chars().filter(|c| c.is_alphabetic()).count() > 1 && !t.chars().any(char::is_lowercase)
}
fn big(t: &str) -> bool {
    t.chars().find(|c| c.is_alphabetic()).is_some_and(char::is_uppercase)
}
fn recase(t: &str, up: bool) -> String {
    match t.char_indices().find(|c| c.1.is_alphanumeric()) {
        Some((i, c)) if c.is_alphabetic() => {
            let n: String = if up { c.to_uppercase().collect() } else { c.to_lowercase().collect() };
            format!("{}{n}{}", &t[..i], &t[i + c.len_utf8()..])
        }
        _ => t.into(),
    }
}
/// The end of a sentence, not "Mr." or "J." or a row of dots.
pub fn ends(t: &str, next: Option<&str>) -> bool {
    let k = t.trim_end_matches(['"', '”', '\'', '’', ')']);
    if k.ends_with(['?', '!']) {
        return k.len() > 1;
    }
    let Some(b) = k.strip_suffix('.').filter(|b| !b.ends_with('.') && b.chars().any(char::is_alphanumeric)) else { return false };
    let w = low(b);
    let letter = w.chars().count() == 1 && w.chars().all(char::is_alphabetic) && w != "i" && big(b);
    let digit = next.is_some_and(|n| n.starts_with(|c: char| c.is_ascii_digit()));
    if SHORT.contains(&w.as_str()) || letter && next.is_some() || w == "no" && digit {
        return false;
    }
    // "5 p.m. on Monday" goes on, "5 p.m. He left" does not.
    let dotted = w.contains('.') && w.split('.').all(|p| p.chars().count() == 1 && p.chars().all(char::is_alphabetic));
    !((dotted || w == "etc") && next.is_some_and(|n| !big(n)))
}

/// "was—did", "was-" and "was --" all become "was - did". "well-known" stays.
fn dashes(r: &mut Row) -> usize {
    let long = |c: char| c == '\u{2014}' || c == '\u{2015}';
    let mut out: Vec<Word> = Vec::with_capacity(r.words.len());
    let mut map = vec![0; r.words.len() + 1];
    let mut n = 0;
    for (i, w) in r.words.iter().enumerate() {
        map[i] = out.len();
        let t = w.t.as_str();
        if t.starts_with(['[', '(']) || t == "-" {
            out.push(w.clone());
            continue;
        }
        if !t.is_empty() && t.chars().all(|c| long(c) || c == '-' || c == '\u{2013}') {
            out.push(Word { t: "-".into(), ..w.clone() });
            n += 1;
            continue;
        }
        let cs: Vec<char> = t.chars().collect();
        let mut parts = vec![String::new()];
        let mut k = 0;
        while k < cs.len() {
            let c = cs[k];
            let next = cs.get(k + 1).copied();
            let prev = k.checked_sub(1).map(|p| cs[p]);
            let edge = k > 0 && next.is_none_or(|n| !n.is_alphanumeric()) || k == 0 && next.is_some_and(char::is_alphabetic);
            let cut = long(c) || c == '-' && (next == Some('-') || edge) || c == '\u{2013}' && !(prev.is_some_and(|c| c.is_ascii_digit()) && next.is_some_and(|c| c.is_ascii_digit()));
            if cut {
                while cs.get(k + 1).is_some_and(|c| *c == '-' || long(*c) || *c == '\u{2013}') {
                    k += 1;
                }
                parts.push(String::new());
            } else {
                parts.last_mut().unwrap().push(c);
            }
            k += 1;
        }
        if parts.len() == 1 {
            out.push(w.clone());
            continue;
        }
        n += 1;
        let m = parts.len() as i64;
        let real = parts.iter().filter(|p| p.chars().any(char::is_alphanumeric)).count();
        for (j, p) in parts.iter().enumerate() {
            let j = j as i64;
            // A dash in front of the word takes the first moment of it.
            let front = !parts[0].chars().any(char::is_alphanumeric);
            let (s, e) = if real < 2 { if front && j > 0 { (w.s + 1, w.e.max(w.s + 2)) } else { (w.s, w.e) } } else { (w.s + (w.e - w.s) * j / m, w.s + (w.e - w.s) * (j + 1) / m) };
            let p = p.trim_matches(|c: char| c.is_whitespace());
            // A mark that stood behind the dash ("was-,") goes with it.
            if p.chars().any(char::is_alphanumeric) {
                out.push(Word { t: if j + 1 < m { p.trim_end_matches([',', ';']) } else { p }.into(), s, e, p: w.p });
            } else if j > 0 && p.contains(['?', '!', '"', '”']) {
                if let Some(l) = out.last_mut().filter(|_| out_is_dash(&parts, j)) {
                    l.t.push_str(p);
                }
            }
            if j + 1 < m {
                let at = if front && j == 0 { s } else { (e - 1).max(s + 1) };
                out.push(Word { t: "-".into(), s: at, e: at + 1, p: 1.0 });
            }
        }
    }
    map[r.words.len()] = out.len();
    if n > 0 || out.len() != r.words.len() {
        // Corrections cover a number of words: keep them on the same ones.
        for a in r.alts.iter_mut() {
            if let Some(i) = r.words.iter().position(|w| w.s == a.at) {
                let z = (i + a.n).min(r.words.len());
                let x = (map[i]..map[i + 1]).find(|&k| !a.before && out[k].t != "-").unwrap_or(map[i]);
                a.at = out[x].s;
                if a.n > 0 {
                    a.n = map[z] - x;
                }
            }
        }
        r.words = out;
    }
    // No comma before the dash.
    for i in 1..r.words.len() {
        if r.words[i].t == "-" && r.words[i - 1].t.ends_with([',', ';']) {
            r.words[i - 1].t.pop();
            n += 1;
        }
    }
    n
}
fn out_is_dash(parts: &[String], j: i64) -> bool {
    parts.get(j as usize).is_some_and(|p| !p.is_empty())
}

/// The next word of the same person, in this row or the one right after it.
fn after(rows: &[Row], i: usize, k: usize) -> Option<(usize, usize)> {
    if k + 1 < rows[i].words.len() {
        return Some((i, k + 1));
    }
    let n = rows.get(i + 1).filter(|n| n.spk == rows[i].spk && !n.words.is_empty())?;
    (n.words[0].s - rows[i].words[k].e < 4000).then_some((i + 1, 0))
}

/// "the uh park" becomes "the, uh, park": a comma on both sides, only after it at the start of a
/// sentence, only before it at the end.
fn commas(rows: &mut [Row]) -> usize {
    let mut n = 0;
    let mut prev: Option<(usize, usize)> = None;
    for i in 0..rows.len() {
        for k in 0..rows[i].words.len() {
            let before = if k > 0 { Some((i, k - 1)) } else { prev.filter(|p| after(rows, p.0, p.1) == Some((i, 0))) };
            prev = Some((i, k));
            let t = rows[i].words[k].t.clone();
            if !sound(&t) {
                continue;
            }
            let next = after(rows, i, k);
            let text = |p: (usize, usize)| rows[p.0].words[p.1].t.clone();
            let (b, a) = (before.map(text), next.map(text));
            // "a 9 mm pistol"
            if low(&t) == "mm" && b.as_deref().is_some_and(|b| b.ends_with(|c: char| c.is_ascii_digit())) {
                continue;
            }
            // "uh huh" and "uh oh" are words.
            if a.as_deref().is_some_and(|a| matches!(low(a).as_str(), "huh" | "oh") || low(&t) == "mm" && low(a) == "hmm") || low(&t) == "hmm" && b.as_deref().is_some_and(|b| low(b) == "mm") {
                continue;
            }
            let mut new = t.clone();
            match &b {
                Some(b) if b == "-" || b.starts_with(['[', '(']) => new = recase(&new, false),
                Some(b) if ends(b, (k > 0).then_some(t.as_str())) => new = recase(&new, true),
                Some(b) if b.ends_with([',', ';', ':', '.', '\u{2026}']) => new = recase(&new, false),
                Some(b) => {
                    let (x, y) = before.unwrap();
                    rows[x].words[y].t = format!("{b},");
                    new = recase(&new, false);
                    n += 1;
                }
                None => {}
            }
            let bare = new.ends_with(char::is_alphanumeric);
            if let Some(a) = a.filter(|a| bare && a != "-") {
                new.push(',');
                let (x, y) = next.unwrap();
                if big(&a) && SMALL.contains(&low(&a).as_str()) {
                    rows[x].words[y].t = recase(&a, false);
                }
            }
            if new != t {
                rows[i].words[k].t = new;
                n += 1;
            }
        }
    }
    n
}

/// A capital after every full stop, and for I.
fn capitals(rows: &mut [Row], english: bool) -> usize {
    let mut n = 0;
    let mut open: HashMap<i32, bool> = HashMap::new();
    for r in rows.iter_mut() {
        let mut start = !open.get(&r.spk).copied().unwrap_or(false);
        let len = r.words.len();
        for k in 0..len {
            let t = r.words[k].t.clone();
            let l = low(&t);
            let mark = t.starts_with(['[', '(']) || t == "-";
            let own = english && (l == "i" || l.starts_with("i'") && matches!(&l[2..], "m" | "ll" | "ve" | "d"));
            if !mark && (start || own) && !t.chars().any(char::is_uppercase) && t.chars().any(char::is_alphabetic) {
                let new = recase(&t, true);
                if new != t {
                    r.words[k].t = new;
                    n += 1;
                }
            }
            let next = r.words.get(k + 1).map(|w| w.t.as_str());
            start = ends(&t, next);
        }
        if len > 0 {
            open.insert(r.spk, !start);
        }
    }
    n
}

/// Everything that needs no second opinion. Gives the number of places changed.
pub fn tidy(rows: &mut [Row]) -> usize {
    neat(rows, true)
}
/// "um" is a word in Portuguese and German, "er" in German and Dutch, "i" in Italian and Polish.
fn neat(rows: &mut [Row], english: bool) -> usize {
    let whole: Vec<bool> = rows.iter().map(|r| !r.words.is_empty() && join(&r.words) == r.text).collect();
    let keep: Vec<Option<Row>> = rows.iter().zip(&whole).map(|(r, ok)| (!ok && !r.words.is_empty()).then(|| r.clone())).collect();
    let mut n = rows.iter_mut().zip(&whole).filter(|x| *x.1).map(|(r, _)| dashes(r)).sum::<usize>();
    if english {
        n += settle(rows) + crate::assign::soften(rows) + commas(rows);
    }
    n += capitals(rows, english);
    for (r, k) in rows.iter_mut().zip(keep) {
        match k {
            Some(k) => *r = k,
            None if !r.words.is_empty() => r.text = join(&r.words),
            None => {}
        }
    }
    n
}

/// Ums that were heard without doubt and are missing go in without a question. Only ums heard the
/// same way twice ever become a question, so those that wait are the sure ones.
fn settle(rows: &mut [Row]) -> usize {
    let mut n = 0;
    for r in rows.iter_mut().filter(|r| !r.done) {
        for x in 0..r.alts.len() {
            let a = &r.alts[x];
            if a.kind != "ask" || a.done || a.n > 0 || a.say.is_empty() || !a.say.split(' ').all(sound) {
                continue;
            }
            let Some(i) = r.words.iter().position(|w| w.s == a.at) else { continue };
            let i = if a.before { i } else { i + 1 };
            let say: Vec<String> = a.say.split(' ').map(|t| low(t)).collect();
            let from = if a.before { r.words[i].s - say.len() as i64 * 2 - 1 } else { a.at + 1 };
            let to = r.words.get(i).map_or(a.e.max(from + 2), |w| w.s).max(from + say.len() as i64);
            let m = say.len() as i64;
            let new: Vec<Word> = say.iter().enumerate().map(|(k, t)| Word { t: if a.before && k == 0 { recase(t, true) } else { t.clone() }, s: from + (to - from) * k as i64 / m, e: from + (to - from) * (k as i64 + 1) / m, p: 1.0 }).collect();
            let first = new[0].s;
            let a = &mut r.alts[x];
            a.kind = "fixed".into();
            (a.at, a.n, a.before, a.was) = (first, say.len(), false, String::new());
            a.say = say.join(" ");
            if i < r.words.len() && i == 0 {
                let t = &r.words[0].t;
                if SMALL.contains(&low(t).as_str()) {
                    r.words[0].t = recase(t, false);
                }
            }
            r.words.splice(i..i, new);
            n += 1;
        }
        unflag(r);
    }
    n
}
/// A line with nothing left to ask is not marked any more.
fn unflag(r: &mut Row) {
    if !r.alts.iter().any(|a| matches!(a.kind.as_str(), "ask" | "who" | "stop") && !a.done) {
        r.flags.retain(|f| f != "ask");
    }
}

/// Full stops in the middle of a sentence. The plain ones go; the others become questions. Gives
/// the number of each.
pub fn stops(rows: &mut [Row], read: &mut Ask) -> Result<(usize, usize), String> {
    let seen: HashSet<String> = rows.iter().flat_map(|r| r.words.iter()).filter(|w| w.t.starts_with(char::is_lowercase)).map(|w| low(&w.t)).collect();
    let (mut fixed, mut asked) = (0, 0);
    let mut runs: Vec<(Vec<(usize, usize)>, Vec<String>)> = vec![];
    let mut i = 0;
    while i < rows.len() {
        // Everything one person says in a row.
        let mut z = i + 1;
        while z < rows.len() && rows[z].spk == rows[i].spk {
            z += 1;
        }
        let at: Vec<(usize, usize)> = (i..z).filter(|&r| join(&rows[r].words) == rows[r].text).flat_map(|r| (0..rows[r].words.len()).map(move |k| (r, k))).collect();
        i = z;
        let words: Vec<String> = at.iter().map(|&(r, k)| rows[r].words[k].t.clone()).collect();
        // A full stop at the very end is only looked at after words no sentence ends with.
        if !words.iter().enumerate().any(|(x, w)| w.ends_with(['.', '?']) && (x + 1 < words.len() || HANG.contains(&low(w).as_str()))) {
            continue;
        }
        runs.push((at, words));
    }
    let all: Vec<Vec<String>> = runs.iter().map(|r| r.1.clone()).collect();
    if all.is_empty() {
        return Ok((0, 0));
    }
    for ((at, words), g) in runs.into_iter().zip(read(&all)?) {
        let mut long = 0; // words in this sentence so far
        for x in 0..at.len() {
            long += 1;
            let (r, k) = at[x];
            let t = &words[x];
            let next = words.get(x + 1).map(String::as_str);
            if !ends(t, next) {
                continue;
            }
            let n = std::mem::take(&mut long);
            let base = t.strip_suffix(['.', '?']).unwrap_or(t).to_string();
            // The pause after an um is dealt with by `soften`.
            if rows[r].done || base == *t || !base.ends_with(char::is_alphanumeric) || !g[x].known || sound(t) {
                continue;
            }
            let hang = HANG.contains(&low(t).as_str());
            let w = rows[r].words[k].clone();
            // Another question about the same word comes first.
            let busy = |r: usize, k: usize| rows[r].alts.iter().any(|a| a.kind != "who" && !(a.done || a.kind == "fixed") && rows[r].words.iter().position(|w| w.s == a.at).is_some_and(|i| a.n == 0 && i == k || i <= k && k < i + a.n));
            if busy(r, k) || rows[r].alts.iter().any(|a| a.kind == "stop" && a.at == w.s) {
                continue;
            }
            let ask = |say: String, or: String, next: String| Alt { at: w.s, n: 1, say, or, next, kind: "stop".into(), s: (w.s - 900).max(0), e: w.e + 1500, ..Default::default() };
            let Some(next) = next else {
                // Cut off by the other person.
                if hang && n > 1 {
                    rows[r].alts.push(ask(format!("{base} -"), base, String::new()));
                    rows[r].flag("ask");
                    asked += 1;
                }
                continue;
            };
            let (nr, nk) = at[x + 1];
            if rows[nr].words[nk].t.starts_with(['[', '(']) || next == "-" {
                continue;
            }
            let end = g[x].stop + g[x].ask;
            let pause = rows[nr].words[nk].s - w.e;
            let few = at.len() - x - 1 < 3;
            // Written as a full stop, clearly a question.
            if t.ends_with('.') && g[x].ask > 0.85 && g[x].stop < 0.1 && n > 2 {
                rows[r].alts.push(ask(format!("{base}?"), String::new(), String::new()));
                rows[r].flag("ask");
                asked += 1;
                continue;
            }
            let sure = hang && end < 0.05 && !few;
            if !sure && (n < 3 && !hang || end > if pause > 2500 || few { 0.005 } else { 0.02 }) {
                continue;
            }
            let l = low(next);
            let small = big(next) && l != "i" && !l.starts_with("i'") && (SMALL.contains(&l.as_str()) || sound(next) || seen.contains(&l) || g[x + 1].known && g[x + 1].small > 0.8);
            let tail = if small { recase(next, false) } else { next.to_string() };
            let comma = sound(next) || !hang && g[x].comma > 0.5;
            let say = if comma { format!("{base},") } else { base.clone() };
            if sure && !busy(nr, nk) && !rows[nr].done {
                let same = nr == r;
                let was = if same { format!("{t} {next}") } else { t.clone() };
                let now = if same { format!("{say} {tail}") } else { say.clone() };
                rows[r].words[k].t = say;
                rows[nr].words[nk].t = tail;
                rows[r].alts.push(Alt { at: w.s, n: 1 + same as usize, say: now, was, kind: "fixed".into(), s: w.s, e: w.e, ..Default::default() });
                fixed += 1;
            } else {
                rows[r].alts.push(ask(say, format!("{base} -"), tail));
                rows[r].flag("ask");
                asked += 1;
            }
        }
    }
    for r in rows.iter_mut() {
        if !r.words.is_empty() && r.alts.iter().any(|a| a.kind == "fixed" || a.kind == "stop") {
            r.alts.sort_by_key(|a| a.at);
            r.text = join(&r.words);
        }
    }
    Ok((fixed, asked))
}

/// The whole style for one transcript: places changed, full stops taken away, full stops to ask.
pub fn apply(rows: &mut [Row], language: &str, read: &mut Ask) -> (usize, usize, usize) {
    let mut n = rows.iter_mut().map(|r| if join(&r.words) == r.text && !r.words.is_empty() { let n = dashes(r); r.text = join(&r.words); n } else { 0 }).sum::<usize>();
    let mut s = (0, 0);
    if language == "en" {
        // Without it the rest still works.
        s = stops(rows, read).unwrap_or_default();
    }
    n += neat(rows, matches!(language, "en" | ""));
    (n, s.0, s.1)
}

/* ---------- On paper ---------- */

/// A paragraph: who, when it begins, whether it is the first of the turn, and its words.
pub struct Piece {
    pub spk: i32,
    pub s: i64,
    pub first: bool,
    pub text: String,
}
/// Words as they are printed: two spaces after a sentence, unless it is the last of a paragraph.
/// A new paragraph after every third sentence.
pub fn paragraphs(text: &str, h: &House) -> Vec<String> {
    let w: Vec<&str> = text.split_whitespace().collect();
    let mut out = vec![String::new()];
    let mut n = 0;
    for (i, t) in w.iter().enumerate() {
        out.last_mut().unwrap().push_str(&h.show(t));
        let Some(next) = w.get(i + 1) else { break };
        let end = ends(t, Some(next));
        n += end as usize;
        if n == MOST {
            n = 0;
            out.push(String::new());
        } else {
            out.last_mut().unwrap().push_str(if end { "  " } else { " " });
        }
    }
    out
}
/// The transcript in paragraphs. Lines nobody confirmed are left out.
pub fn pieces(d: &Doc, h: &House) -> Vec<Piece> {
    let mut out = vec![];
    let rows: Vec<&Row> = d.rows.iter().filter(|r| r.counts() && !r.text.trim().is_empty()).collect();
    let mut i = 0;
    while i < rows.len() {
        let z = (i..rows.len()).take_while(|&k| rows[k].spk == rows[i].spk).last().unwrap() + 1;
        // Enter begins a new paragraph, and the sentences are counted from there.
        for (g, turn) in rows[i..z].chunk_by(|_, b| !b.br).enumerate() {
            // When each word of the turn was said.
            let times: Vec<i64> = turn.iter().flat_map(|r| {
                let n = r.text.split_whitespace().count();
                (0..n).map(move |k| if r.words.len() == n { r.words[k].s } else if k == 0 { r.s } else { -1 })
            }).collect();
            let text = turn.iter().map(|r| r.text.as_str()).collect::<Vec<_>>().join(" ");
            let words: Vec<&str> = text.split_whitespace().collect();
            let mut at = 0;
            for (k, p) in paragraphs(&text, h).into_iter().enumerate() {
                let s = times[at..].iter().copied().find(|t| *t >= 0).unwrap_or(turn[0].s);
                out.push(Piece { spk: turn[0].spk, s: if k == 0 { turn[0].s } else { s }, first: g + k == 0, text: p });
                let mut n = 0;
                while at < words.len() && n < MOST {
                    n += ends(words[at], words.get(at + 1).copied()) as usize;
                    at += 1;
                }
            }
        }
        i = z;
    }
    out
}

/// "13th" in two parts, the second one raised. Gives where the letters begin and end.
pub fn raised(t: &str) -> Vec<(usize, usize)> {
    let b = t.as_bytes();
    let mut v = vec![];
    for i in 1..b.len().saturating_sub(1) {
        let s = b[i..i + 2].to_ascii_lowercase();
        if b[i - 1].is_ascii_digit() && matches!(&s[..], b"st" | b"nd" | b"rd" | b"th") && !b.get(i + 2).is_some_and(|c| c.is_ascii_alphanumeric() || *c >= 128) {
            v.push((i, i + 2));
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stops::{Guess, Reader};
    pub fn row(spk: i32, s: i64, t: &str) -> Row {
        let words: Vec<Word> = t.split(' ').enumerate().map(|(i, t)| Word { t: t.into(), s: s + i as i64 * 300, e: s + i as i64 * 300 + 250, p: 1.0 }).collect();
        Row { spk, s, e: words.last().unwrap().e, text: t.into(), words, ..Default::default() }
    }
    fn go(t: &[&str]) -> Vec<String> {
        let mut r: Vec<Row> = t.iter().enumerate().map(|(i, t)| row(t.starts_with('|') as i32, i as i64 * 9000, t.trim_start_matches('|'))).collect();
        for i in 1..r.len() {
            let (d, n) = (r[i - 1].e + 300 - r[i].s, r[i].words.len());
            (0..n).for_each(|k| { r[i].words[k].s += d; r[i].words[k].e += d });
            r[i].s += d;
            r[i].e += d;
        }
        tidy(&mut r);
        let once: Vec<String> = r.iter().map(|r| r.text.clone()).collect();
        assert_eq!(tidy(&mut r), 0, "{once:?}");
        assert!(r.iter().all(|r| join(&r.words) == r.text));
        once
    }
    #[test]
    fn commas_around_ums() {
        assert_eq!(go(&["I went to the uh amusement park."]), ["I went to the, uh, amusement park."]);
        assert_eq!(go(&["Um I went there uh."]), ["Um, I went there, uh."]);
        assert_eq!(go(&["I went. uh The park um, uh was shut, um."]), ["I went. Uh, the park, um, uh, was shut, um."]);
        assert_eq!(go(&["I was, Uh, there. Uh-huh. Uh huh. Um."]), ["I was, uh, there. Uh-huh. Uh huh. Um."]);
        // Over two lines of one person, and not into the line of another.
        assert_eq!(go(&["I saw the", "uh car there", "|uh yes um"]), ["I saw the,", "uh, car there", "Uh, yes, um"]);
        assert_eq!(go(&["He was [inaudible] uh there - um - gone uh?"]), ["He was [inaudible] uh, there - um - gone, uh?"]);
    }
    #[test]
    fn dashes_stand_alone() {
        assert_eq!(go(&["I was at— did you see—him, -- well-known 9–5 wh- what I-I mean it was-"]), ["I was at - did you see - him - well-known 9–5 wh - what I-I mean it was -"]);
        assert_eq!(go(&["It was -5 and the up-to-date one, — so—"]), ["It was -5 and the up-to-date one - so -"]);
        let mut r = row(0, 0, "we saw the—the red car go");
        r.alts.push(Alt { at: 600, n: 2, say: "a blue".into(), kind: "ask".into(), ..Default::default() });
        r.alts.push(Alt { at: 1200, n: 1, say: "van".into(), kind: "ask".into(), ..Default::default() });
        dashes(&mut r);
        assert_eq!(join(&r.words), "we saw the - the red car go");
        assert_eq!((r.alts[0].n, r.alts[1].n), (4, 1));
    }
    #[test]
    fn capitals_after_full_stops() {
        assert_eq!(go(&["i was there. he saw Mr. smith at 5 p.m. on Monday. then i'm gone", "and back.", "|yes. J. Smith did? okay"]), ["I was there. He saw Mr. smith at 5 p.m. on Monday. Then I'm gone", "and back.", "Yes. J. Smith did? Okay"]);
    }
    #[test]
    fn sure_ums_need_no_question() {
        let mut r = vec![row(0, 0, "I went to the park. He came.")];
        r[0].flags = vec!["ask".into()];
        r[0].alts = vec![Alt { at: 900, say: "uh".into(), kind: "ask".into(), ..Default::default() }, Alt { at: 1500, say: "um".into(), kind: "ask".into(), ..Default::default() }];
        tidy(&mut r);
        assert_eq!(r[0].text, "I went to the, uh, park. He, um, came.");
        assert!(r[0].flags.is_empty() && r[0].alts.iter().all(|a| a.kind == "fixed"));
        for a in &r[0].alts {
            let i = r[0].words.iter().position(|w| w.s == a.at).unwrap();
            assert!(sound(&r[0].words[i].t));
        }
        let mut r = vec![row(0, 0, "The park was shut.")];
        r[0].alts = vec![Alt { at: 0, say: "uh".into(), before: true, kind: "ask".into(), ..Default::default() }, Alt { at: 300, n: 1, say: "car".into(), kind: "ask".into(), ..Default::default() }];
        r[0].flags = vec!["ask".into()];
        tidy(&mut r);
        assert_eq!((r[0].text.as_str(), r[0].flags.len()), ("Uh, the park was shut.", 1));
    }
    #[test]
    fn wrong_full_stops() {
        let g = |v: &[(usize, f32)]| {
            let v = v.to_vec();
            move |w: &[Vec<String>]| Ok(w.iter().enumerate().map(|(k, w)| (0..w.len()).map(|i| { let s = v.iter().find(|x| x.0 == i).map_or(0.9, |x| x.1); Guess { none: 1.0 - s, stop: s, known: true, small: 0.9, ..Default::default() } }).map(|g| if k == 0 { g } else { Guess { stop: 0.9, none: 0.1, ..g } }).collect()).collect())
        };
        let mut r = vec![row(0, 0, "I went to the. Store with my brother. In Edmonton that day. He came.")];
        assert_eq!(stops(&mut r, &mut g(&[(3, 0.01), (7, 0.01)])).unwrap(), (1, 1));
        assert_eq!(r[0].text, "I went to the store with my brother. In Edmonton that day. He came.");
        let a = r[0].alts.iter().find(|a| a.kind == "stop").unwrap();
        assert_eq!((a.say.as_str(), a.or.as_str(), a.next.as_str(), a.at), ("brother", "brother -", "in", 2100));
        let f = r[0].alts.iter().find(|a| a.kind == "fixed").unwrap();
        assert_eq!((f.say.as_str(), f.was.as_str(), f.n), ("the store", "the. Store", 2));
        // Asked once only.
        assert_eq!(stops(&mut r, &mut g(&[(7, 0.01)])).unwrap(), (0, 0));
        // Into the next line, and cut off by the other person.
        let mut r = vec![row(0, 0, "He said he saw the."), row(0, 1700, "Car and then my."), row(1, 4000, "Okay.")];
        assert_eq!(stops(&mut r, &mut g(&[(4, 0.01)])).unwrap(), (1, 1));
        assert_eq!((r[0].text.as_str(), r[1].text.as_str()), ("He said he saw the", "car and then my."));
        assert_eq!(r[1].alts[0].say, "my -");
    }
    #[test]
    fn with_the_real_model() {
        let Some(lib) = std::env::var_os("VERBATIM_ORT") else { return };
        let mut r = vec![row(0, 0, "I was working at a restaurant. In Edmonton with my cousin and uh I saw him at the. Store that day. He told me the car was not his. I did not believe him at all."), row(1, 20000, "Okay. Did he say why")];
        let t = std::time::Instant::now();
        let mut m = Reader::new(std::path::Path::new(&lib)).unwrap();
        let mut read = |v: &[Vec<String>]| v.iter().map(|w| m.read(&w.iter().map(String::as_str).collect::<Vec<_>>())).collect::<Result<Vec<_>, String>>();
        let n = apply(&mut r, "en", &mut read);
        println!("{n:?} {:?}", t.elapsed());
        assert_eq!(r[0].text, "I was working at a restaurant. In Edmonton with my cousin and, uh, I saw him at the store that day. He told me the car was not his. I did not believe him at all.");
        let ask: Vec<_> = r[0].alts.iter().filter(|a| a.kind == "stop").map(|a| (a.say.as_str(), a.next.as_str())).collect();
        assert_eq!(ask, [("restaurant", "in")]);
        // A long transcript is done in seconds.
        let mut r: Vec<Row> = (0..600).map(|i| row(i % 2, i as i64 * 9000, "He told me the car was not his. I did not believe him at all. We went to the, store with my brother in the morning.")).collect();
        let t = std::time::Instant::now();
        let n = apply(&mut r, "en", &mut read);
        println!("{n:?} {:?}", t.elapsed());
        assert!(n.2 < 30, "{n:?}");
    }
    #[test]
    fn marks_of_a_file_become_the_apps_own() {
        let f = |t: &str| join(&fold(row(0, 0, t).words, &[House { name: "x".into(), unclear: "<not clear>".into(), over: "//".into() }]));
        assert_eq!(f("He was .. .. .. . .. . there (over talk). Then <not clear> and // so. Wait .. no"), "He was [inaudible] there [overtalk]. Then [inaudible] and [overtalk] so. Wait .. no");
    }
    #[test]
    fn three_sentences_and_two_spaces() {
        let h = House::default();
        assert_eq!(paragraphs("One. Two? Three. Four [inaudible] Mr. Five. Six. [overtalk]", &h), ["One.  Two?  Three.", "Four .. .. .. . .. . Mr. Five.  Six.  (over talk)"]);
        assert_eq!(paragraphs("One. Two. Three.", &h), ["One.  Two.  Three."]);
        let mut d = Doc { rows: vec![row(0, 0, "One. Two it"), row(0, 1000, "goes on. Three. Four."), row(1, 5000, "Yes.")], ..Default::default() };
        d.rows.push(Row { flags: vec!["new".into()], ..row(1, 6000, "No.") });
        let p = pieces(&d, &h);
        assert_eq!(p.iter().map(|p| (p.spk, p.s, p.first, p.text.as_str())).collect::<Vec<_>>(), [(0, 0, true, "One.  Two it goes on.  Three."), (0, 1900, false, "Four."), (1, 5000, true, "Yes.")]);
        assert_eq!(raised("the 13th, 1st 2nds 22nd"), [(6, 8), (11, 13), (21, 23)]);
    }
}

#[cfg(test)]
#[path = "hard_style.rs"]
mod hard;
