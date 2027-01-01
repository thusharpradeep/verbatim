//! Shortcuts for typing, such as the ones Word keeps under AutoCorrect: "db" and a space become
//! something longer. They belong to the laptop that is typed on and never leave it.
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::Path;
use std::time::{Duration, Instant};

pub type List = BTreeMap<String, String>;

/// What Word has on this computer. First its files, which works without Word: shortcuts with their own
/// look are in Normal.dotm, all others in MSO1033.acl, where 1033 is the language. If the second kind
/// cannot be read for certain, Word itself is asked.
pub fn from_word() -> Result<List, String> {
    let (list, sure) = std::env::var_os("APPDATA").map(|d| on_disk(&Path::new(&d).join("Microsoft"))).unwrap_or_default();
    if sure {
        return Ok(list);
    }
    match ask_word() {
        Ok(mut w) => {
            w.extend(list);
            Ok(w)
        }
        Err(_) if !list.is_empty() => Ok(list),
        Err(e) => Err(e),
    }
}

/// The lists in Word's own folders, and whether the main one was among them.
fn on_disk(d: &Path) -> (List, bool) {
    let mut files: Vec<_> = std::fs::read_dir(d.join("Office")).into_iter().flatten().flatten().map(|f| f.path()).filter(|p| {
        let n = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
        // 0127 is the list for formulas.
        n.starts_with("mso") && n.ends_with(".acl") && n != "mso0127.acl"
    }).collect();
    files.sort_by_key(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok());
    let (mut list, mut sure) = (List::new(), !files.is_empty());
    for f in files {
        match std::fs::read(&f).ok().and_then(|b| acl(&b)) {
            Some(l) => list.extend(l),
            None => sure = false,
        }
    }
    list.extend(std::fs::read(d.join("Templates").join("Normal.dotm")).ok().and_then(|b| template(b).ok()).unwrap_or_default());
    (list, sure)
}

/// The shortcuts in a file the user chose.
pub fn from_file(p: &Path) -> Result<List, String> {
    let b = std::fs::read(p).map_err(|_| "The file could not be opened. Close Word and try again.".to_string())?;
    if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("acl")) {
        return acl(&b).ok_or("Verbatim could not read this list for certain, so nothing was taken from it.".into());
    }
    let l = template(b)?;
    if l.is_empty() {
        return Err("This file has no shortcuts that Space replaces. Word keeps most of them in another file: MSO1033.acl, in the folder Office beside the folder Templates. Choose that one.".into());
    }
    Ok(l)
}

fn template(b: Vec<u8>) -> Result<List, String> {
    Ok(crate::word::replacing(&b)?.iter().filter_map(|(a, b)| clean(a, b)).collect())
}

/// How a text is kept in the list: how long its length is, what the length counts, and a zero after it.
#[derive(Clone, Copy)]
enum Kind {
    Short { zero: bool },
    Long { zero: bool },
    WithZero,
    Bytes,
    Ended,
}
/// A list in Word's own form. Microsoft never described that form, so nothing is assumed: the pair every
/// English list has ("teh", "the") shows how texts are kept, and the same rule must then explain the
/// whole file. If any text is left over, the answer is None.
fn acl(b: &[u8]) -> Option<List> {
    let wide = |s: &str| s.encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<u8>>();
    let unit = |i: usize| Some(u16::from_le_bytes([*b.get(i)?, *b.get(i + 1)?]));
    let fine = |u: u16| u >= 32 && u != 0x7f && u < 0xfffe || matches!(u, 9 | 10 | 11 | 13);
    // A text that begins at `i`: where its letters are, and where it ends.
    let text = |k: Kind, i: usize| -> Option<(usize, usize, usize)> {
        let (a, n, skip) = match k {
            Kind::Short { zero } => (i + 1, *b.get(i)? as usize, zero as usize * 2),
            Kind::Long { zero } => (i + 2, unit(i)? as usize, zero as usize * 2),
            Kind::WithZero => (i + 2, (unit(i)? as usize).checked_sub(1)?, 2),
            Kind::Bytes => (i + 2, Some(unit(i)? as usize).filter(|n| n % 2 == 0)? / 2, 0),
            Kind::Ended => (i, (0..300).find(|&n| unit(i + n * 2) == Some(0))?, 2),
        };
        let e = a + n * 2;
        let ok = (1..=2000).contains(&n) && e + skip <= b.len() && (0..n).all(|x| unit(a + x * 2).is_some_and(fine)) && (skip == 0 || unit(e) == Some(0));
        ok.then_some((a, e, e + skip))
    };
    let (teh, the) = (wide("teh"), wide("the"));
    let marks: Vec<usize> = (0..b.len().saturating_sub(6)).filter(|&i| b[i..].starts_with(&teh)).collect();
    for k in [Kind::Short { zero: false }, Kind::Short { zero: true }, Kind::Long { zero: false }, Kind::Long { zero: true }, Kind::WithZero, Kind::Bytes, Kind::Ended] {
        let lead = match k { Kind::Short { .. } => 1, Kind::Ended => 0, _ => 2 };
        for (mid, post) in (0..=4).flat_map(|m| (0..=8).map(move |p| (m, p))) {
            let pair = |i: usize| {
                let (a, e, n) = text(k, i).filter(|t| t.1 - t.0 <= 510)?;
                let (x, y, n) = text(k, n + mid)?;
                Some(((a, e), (x, y), n + post))
            };
            let Some(sign) = marks.iter().filter_map(|m| m.checked_sub(lead)).find(|&i| pair(i).is_some_and(|(n, v, _)| b[n.0..n.1] == teh[..] && b[v.0..v.1] == the[..])) else { continue };
            // From the back: how many pairs follow each place, and whether "teh" is among them.
            let mut run = vec![(0u32, false); b.len() + 1];
            for i in (0..b.len()).rev() {
                if let Some((_, _, n)) = pair(i) {
                    let after = run.get(n).copied().unwrap_or_default();
                    run[i] = (after.0 + 1, after.1 || i == sign);
                }
            }
            let first = (0..=sign).filter(|&i| run[i].1).max_by_key(|&i| (run[i].0, usize::MAX - i))?;
            let (mut i, mut l) = (first, List::new());
            let say = |r: (usize, usize)| String::from_utf16_lossy(&b[r.0..r.1].chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>());
            while let Some((n, v, next)) = pair(i) {
                l.extend(clean(&say(n), &say(v)));
                i = next;
            }
            // Three letters in a row outside of the pairs: something was not understood.
            let letters = |r: &[u8]| (0..r.len().saturating_sub(5)).any(|i| (0..3).all(|x| r[i + x * 2].is_ascii_alphabetic() && r[i + x * 2 + 1] == 0));
            if run[first].0 >= 20 && !letters(&b[..first]) && !letters(&b[i.min(b.len())..]) {
                return Some(l);
            }
        }
    }
    None
}

/// Word's own list, read by Word itself. Nothing in Word is changed. If Word is open, that one is asked
/// and stays open.
fn ask_word() -> Result<List, String> {
    const ELSE: &str = "Click “Choose a file…” and pick MSO1033.acl, or add them by hand.";
    if !cfg!(windows) {
        return Err(format!("Word’s list could not be read on this computer. {ELSE}"));
    }
    let out = std::env::temp_dir().join(format!("verbatim-short-{}.txt", std::process::id()));
    let _ = std::fs::remove_file(&out);
    let script = "$ErrorActionPreference='Stop';$own=$false;\
        try{$w=[Runtime.InteropServices.Marshal]::GetActiveObject('Word.Application')}catch{\
        try{$w=New-Object -ComObject Word.Application;$own=$true}catch{[IO.File]::WriteAllText($env:VERBATIM_OUT,'!'+('{0:X8}' -f $_.Exception.HResult));exit 3}};\
        try{if($own){$w.Visible=$false;$w.DisplayAlerts=0;$d=$w.Documents.Add()};\
        $o=New-Object System.Collections.ArrayList;\
        foreach($e in $w.AutoCorrect.Entries){[void]$o.Add([string]$e.Name+[char]31+[string]$e.Value)};\
        [IO.File]::WriteAllText($env:VERBATIM_OUT,($o -join [string][char]30),(New-Object Text.UTF8Encoding($false)))}\
        finally{if($own){try{$d.Close([ref]0)}catch{};try{$w.NormalTemplate.Saved=$true}catch{};$w.Quit([ref]0)}}";
    let mut c = std::process::Command::new("powershell.exe");
    c.args(["-NoProfile", "-NonInteractive", "-Command", script]).env("VERBATIM_OUT", &out);
    c.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    let mut c = crate::media::quiet(&mut c).spawn().map_err(|e| e.to_string())?;
    let began = Instant::now();
    loop {
        match c.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if began.elapsed() < Duration::from_secs(120) => std::thread::sleep(Duration::from_millis(150)),
            _ => {
                let _ = c.kill();
                return Err(format!("Word did not answer. {ELSE}"));
            }
        }
    }
    let text = std::fs::read_to_string(&out);
    let _ = std::fs::remove_file(&out);
    match text {
        Ok(t) if t.starts_with('!') && !t.contains('\u{1f}') => Err(format!("Windows did not let Verbatim ask Word (code {}). {ELSE}", &t[1..])),
        Ok(t) => Ok(read(&t)),
        Err(_) => Err(format!("Word did not give its list. {ELSE}")),
    }
}

fn read(t: &str) -> List {
    t.split('\u{1e}').filter_map(|e| e.split_once('\u{1f}')).filter_map(|(a, b)| clean(a, b)).collect()
}

/// A shortcut is one word, because it is looked for between two spaces. What it becomes is one line.
/// Symbols from Word's own fonts are left out: outside Word they are empty boxes.
fn clean(name: &str, text: &str) -> Option<(String, String)> {
    let name = name.trim();
    let text: String = text.chars().map(|c| if c.is_control() || c == '\u{a0}' { ' ' } else { c }).collect();
    let text = text.trim();
    let ok = !name.is_empty() && !text.is_empty() && name != text && !name.contains(char::is_whitespace) && name.chars().count() <= 40 && text.chars().count() <= 2000;
    (ok && !text.chars().any(|c| ('\u{e000}'..='\u{f8ff}').contains(&c))).then(|| (name.to_string(), text.to_string()))
}

/// The list as the window sends it.
pub fn given(b: &Value) -> List {
    b.as_object().into_iter().flatten().filter_map(|(a, b)| clean(a, b.as_str()?)).take(20_000).collect()
}

/// Word's list added to the one here. Ones with the same name are Word's afterwards.
pub fn add(here: &mut List, word: List) -> Value {
    let new = word.iter().filter(|(k, v)| here.get(*k) != Some(*v)).count();
    let all = word.len();
    here.extend(word);
    json!({"list": here, "found": all, "new": new})
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn words_list() {
        let t = "db\u{1f}.. .. .. . .. .\u{1e}teh\u{1f}the\u{1e}:)\u{1f}\u{f04a}\u{1e}two words\u{1f}x\u{1e}adr\u{1f}12 Main\rStreet\u{1e}same\u{1f}same\u{1e}\u{1f}y\u{1e}(c)\u{1f}©";
        let l = read(t);
        assert_eq!(l.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect::<Vec<_>>(), [("(c)", "©"), ("adr", "12 Main Street"), ("db", ".. .. .. . .. ."), ("teh", "the")]);
        let mut here = given(&json!({"db": "old", "mine": "my own", "bad one": "x", "n": 4}));
        let r = add(&mut here, l);
        assert_eq!((r["found"].as_u64(), r["new"].as_u64(), here.len()), (Some(4), Some(4), 5));
        assert_eq!((here["db"].as_str(), here["mine"].as_str()), (".. .. .. . .. .", "my own"));
    }

    /// A list as Word might keep it: `put` writes one text.
    fn made(put: fn(&mut Vec<u8>, &str), mid: usize, post: usize, head: &[u8]) -> Vec<u8> {
        let mut b = head.to_vec();
        for i in 0..60 {
            let long = "x".repeat(i * 4 + 1);
            for (n, v) in [(format!("wrod{i}"), format!("word {i} {long}"))].into_iter().chain((i == 30).then(|| ("teh".into(), "the".into()))).chain((i == 50).then(|| ("db".into(), ".. .. .. . .. .".into()))) {
                put(&mut b, &n);
                b.extend(vec![0; mid]);
                put(&mut b, &v);
                b.extend(vec![1; post]);
            }
        }
        b
    }
    fn wide(s: &str) -> Vec<u8> {
        s.encode_utf16().flat_map(u16::to_le_bytes).collect()
    }
    #[test]
    fn words_file_in_any_likely_form() {
        let ways: [fn(&mut Vec<u8>, &str); 6] = [
            |b, s| { b.push(s.len() as u8); b.extend(wide(s)) },
            |b, s| { b.extend((s.len() as u16).to_le_bytes()); b.extend(wide(s)) },
            |b, s| { b.extend((s.len() as u16).to_le_bytes()); b.extend(wide(s)); b.extend([0, 0]) },
            |b, s| { b.extend((s.len() as u16 + 1).to_le_bytes()); b.extend(wide(s)); b.extend([0, 0]) },
            |b, s| { b.extend((s.len() as u16 * 2).to_le_bytes()); b.extend(wide(s)) },
            |b, s| { b.extend(wide(s)); b.extend([0, 0]) },
        ];
        for (w, put) in ways.into_iter().enumerate() {
            for (mid, post) in [(0, 0), (0, 2), (2, 4)] {
                for head in [&b""[..], &[4, 1, 0x96, 0, 62, 0, 0, 0], &[0xff; 130]] {
                    let b = made(put, mid, post, head);
                    let l = acl(&b).unwrap_or_else(|| panic!("{w} {mid} {post} {}", head.len()));
                    assert_eq!((l.len(), l["db"].as_str(), l["teh"].as_str()), (62, ".. .. .. . .. .", "the"), "{w} {mid} {post} {}", head.len());
                    assert!((0..60).all(|i| l[&format!("wrod{i}")].starts_with(&format!("word {i} x"))));
                    // Something in between that is kept in another way: nothing is taken.
                    let mut bad = b.clone();
                    let at = b.len() / 3;
                    bad.splice(at..at, [7; 5]);
                    assert!(acl(&bad).is_none_or(|l| l.len() >= 61), "{w} {mid} {post}");
                }
            }
        }
        assert!(acl(b"").is_none() && acl(&[0; 400]).is_none() && acl(&wide("teh the and more of it")).is_none());
    }
    #[test]
    fn words_template() {
        let part = |n: &str, t: &str, x: &str| format!("<w:docPart><w:docPartPr><w:name w:val=\"{n}\"/><w:category><w:name w:val=\"General\"/></w:category><w:types><w:type w:val=\"{t}\"/></w:types></w:docPartPr><w:docPartBody>{x}</w:docPartBody></w:docPart>");
        let p = |t: &str| format!("<w:p><w:r><w:rPr><w:b/></w:rPr><w:t xml:space=\"preserve\">{t}</w:t></w:r></w:p>");
        let x = format!("<w:glossaryDocument><w:docParts>{}{}{}{}</w:docParts></w:glossaryDocument>", part("db", "autoExp", &p(".. .. .. . .. .")), part("q&amp;a", "speller", &format!("{}{}", p("Question &amp;"), p("answer"))), part("Cover", "bbPlcHdr", &p("Title")), part("sig", "normal", &p("Yours")));
        let b = crate::word::tests::zipped(&[("word/document.xml", "<w:document/>"), ("word/glossary/document.xml", &x)]);
        let l = template(b.clone()).unwrap();
        assert_eq!(l.into_iter().collect::<Vec<_>>(), [("db".to_string(), ".. .. .. . .. .".to_string()), ("q&a".into(), "Question & answer".into())]);
        let d = std::env::temp_dir().join(format!("verbatim-short-{}", std::process::id()));
        std::fs::create_dir_all(d.join("Templates")).unwrap();
        std::fs::create_dir_all(d.join("Office")).unwrap();
        std::fs::write(d.join("Templates/Normal.dotm"), &b).unwrap();
        assert_eq!((on_disk(&d).0.len(), on_disk(&d).1), (2, false));
        std::fs::write(d.join("Office/MSO0127.acl"), b"formulas").unwrap();
        std::fs::write(d.join("Office/MSO1033.acl"), made(|b, s| { b.push(s.len() as u8); b.extend(wide(s)) }, 0, 0, &[])).unwrap();
        assert_eq!((on_disk(&d).0.len(), on_disk(&d).1), (63, true));
        assert_eq!(from_file(&d.join("Templates/Normal.dotm")).unwrap().len(), 2);
        std::fs::write(d.join("Templates/Normal.dotm"), crate::word::tests::zipped(&[("word/document.xml", "<w:document/>")])).unwrap();
        assert!(from_file(&d.join("Templates/Normal.dotm")).unwrap_err().contains("MSO1033.acl"));
        std::fs::write(d.join("Templates/Normal.dotm"), b"no zip").unwrap();
        assert!(from_file(&d.join("Templates/Normal.dotm")).is_err());
        let _ = std::fs::remove_dir_all(d);
    }
}
