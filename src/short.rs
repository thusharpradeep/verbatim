//! Shortcuts for typing, such as the ones Word keeps under AutoCorrect: "db" and a space become
//! something longer. They belong to the laptop that is typed on and never leave it.
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

pub type List = BTreeMap<String, String>;

/// Word's own list, read by Word itself: where it is kept and how it is written differ from version to
/// version. Nothing in Word is changed.
pub fn from_word() -> Result<List, String> {
    if !cfg!(windows) {
        return Err("Word was not found on this computer.".into());
    }
    let out = std::env::temp_dir().join(format!("verbatim-short-{}.txt", std::process::id()));
    let _ = std::fs::remove_file(&out);
    let script = "$ErrorActionPreference='Stop';\
        try{$w=New-Object -ComObject Word.Application}catch{exit 3};\
        try{$w.Visible=$false;$w.DisplayAlerts=0;$d=$w.Documents.Add();\
        $o=New-Object System.Collections.ArrayList;\
        foreach($e in $w.AutoCorrect.Entries){[void]$o.Add([string]$e.Name+[char]31+[string]$e.Value)};\
        [IO.File]::WriteAllText($env:VERBATIM_OUT,($o -join [string][char]30),(New-Object Text.UTF8Encoding($false)));\
        $d.Close([ref]0)}finally{try{$w.NormalTemplate.Saved=$true}catch{};$w.Quit([ref]0)}";
    let mut c = std::process::Command::new("powershell.exe");
    c.args(["-NoProfile", "-NonInteractive", "-Command", script]).env("VERBATIM_OUT", &out);
    c.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    let mut c = crate::media::quiet(&mut c).spawn().map_err(|e| e.to_string())?;
    let began = Instant::now();
    let code = loop {
        match c.try_wait() {
            Ok(Some(s)) => break s.code(),
            Ok(None) if began.elapsed() < Duration::from_secs(120) => std::thread::sleep(Duration::from_millis(150)),
            _ => {
                let _ = c.kill();
                return Err("Word did not answer. Open Word once, close any message it shows, close Word, and try again.".into());
            }
        }
    };
    let text = std::fs::read_to_string(&out);
    let _ = std::fs::remove_file(&out);
    match (text, code) {
        (Ok(t), _) => Ok(read(&t)),
        (_, Some(3)) => Err("Word was not found on this computer.".into()),
        _ => Err("Word did not give its list. Close Word and try again.".into()),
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
}
