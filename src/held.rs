//! The Word file while it is open in Word. Word lets nobody else write to it. So what was to be written
//! waits here and goes in when the file is free. If the user asks for it at once, Word itself is asked
//! to save and close that one document, and to open it again afterwards.
use crate::app::App;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// Word, waiting to open the document again.
pub struct Held {
    child: Child,
    note: PathBuf,
}

/// Nobody keeps others from writing to it.
pub fn free(p: &Path) -> bool {
    !(cfg!(any(test, feature = "dev")) && p.with_extension("held").exists()) && std::fs::OpenOptions::new().write(true).open(p).is_ok()
}
/// Word puts a small file next to each document it has open: "~$" in place of the first letters.
fn in_word(p: &Path) -> bool {
    let n: Vec<char> = p.file_name().map(|n| n.to_string_lossy().chars().collect()).unwrap_or_default();
    (0..=2.min(n.len())).any(|k| p.with_file_name(format!("~${}", n[k..].iter().collect::<String>())).exists())
}

/// The window comes back in the same place, at the same words. Nothing is asked in Word.
const SCRIPT: &str = "$ErrorActionPreference='Stop';$p=$env:VERBATIM_IN;$note=$env:VERBATIM_OUT;\
    try{$d=[Runtime.InteropServices.Marshal]::BindToMoniker($p);$w=$d.Application;if($d.ReadOnly){exit 4}}catch{exit 3};\
    $at=0;$st=$null;$box=$null;try{$v=$d.ActiveWindow;$at=$v.Selection.Start;$st=$v.WindowState;if($st -eq 0){$box=@($v.Left,$v.Top,$v.Width,$v.Height)}}catch{};\
    $al=$w.DisplayAlerts;$w.DisplayAlerts=0;$shut=$false;\
    try{if(-not $d.Saved){$d.Save()};try{$w.ScreenUpdating=$false}catch{};$d.Close([ref]0);$shut=$true;[IO.File]::WriteAllText($note,'shut');\
    for($i=0;$i -lt 300 -and -not (Test-Path -LiteralPath ($note+'.go'));$i++){Start-Sleep -Milliseconds 50}}\
    finally{if($shut){for($k=0;$k -lt 5;$k++){try{$n=$w.Documents.Open($p);break}catch{Start-Sleep -Milliseconds 300}};\
    try{$v=$n.ActiveWindow;if($box){$v.WindowState=0;$v.Left=$box[0];$v.Top=$box[1];$v.Width=$box[2];$v.Height=$box[3]}elseif($st -ne $null){$v.WindowState=$st};$v.Selection.SetRange($at,$at);$v.ScrollIntoView($v.Selection.Range)}catch{}};\
    try{$w.ScreenUpdating=$true}catch{};$w.DisplayAlerts=$al}";

impl App {
    fn seat_file(&self, id: &str) -> Option<PathBuf> {
        Some(self.store.seat(id).file).filter(|f| !f.is_empty()).map(PathBuf::from)
    }
    /// What could not be written now.
    pub fn wait_for(&self, id: &str, b: &[u8], around: Option<crate::word::Around>) -> Result<(), String> {
        self.store.set_next(id, &around)?;
        self.store.set_wait(id, Some(b))?;
        let now = self.seat_file(id).and_then(|p| crate::back::stamp(&p)).unwrap_or_default();
        self.store.set_seat(id, |s| (s.wait, s.wait_for) = (true, now))
    }
    pub fn no_wait(&self, id: &str) {
        if self.store.seat(id).wait {
            let _ = self.store.set_wait(id, None);
            let _ = self.store.set_seat(id, |s| s.wait = false);
        }
    }
    /// Writes what waits, where the file is free and nobody changed it since. `done`: written now.
    /// `changed`: saved in Word in the meantime. Those changes must be taken over first and what waits made
    /// again, and that needs the transcript to be open.
    pub fn due(&self) -> Result<Value, String> {
        let (mut done, mut changed, mut waiting) = (vec![], vec![], 0);
        for id in self.store.waits() {
            let Some(p) = self.seat_file(&id).filter(|p| p.is_file()) else {
                self.no_wait(&id);
                continue;
            };
            waiting += 1;
            // Saved in Word since: what waits does not have those changes and must not go over them.
            if Some(self.store.seat(&id).wait_for) != crate::back::stamp(&p) {
                changed.push(id);
                continue;
            }
            if !free(&p) {
                continue;
            }
            let Ok(b) = self.store.wait(&id) else {
                self.no_wait(&id);
                continue;
            };
            if let Some(copy) = self.replace(&id, &p, &b, self.store.next(&id)) {
                self.no_wait(&id);
                waiting -= 1;
                done.push(json!({"id": id, "name": p.file_name().map(|n| n.to_string_lossy().into_owned()), "copy": copy}));
            }
        }
        Ok(json!({"waiting": waiting, "done": done, "changed": changed}))
    }

    /// Word saves and closes the document, and keeps itself ready to open it again.
    pub fn let_go(&self, id: &str) -> Result<Value, String> {
        const BY_HAND: &str = "Close the document in Word. Then it is updated by itself.";
        let p = self.seat_file(id).ok_or("There is no Word file yet.")?;
        if free(&p) {
            return Ok(json!({}));
        }
        let stand_in = std::env::var_os("VERBATIM_WORDSH").filter(|_| cfg!(feature = "dev"));
        if stand_in.is_none() && (!cfg!(windows) || !in_word(&p)) {
            return Err(format!("Verbatim could not reach Word. {BY_HAND}"));
        }
        let note = std::env::temp_dir().join(format!("verbatim-held-{}.txt", crate::link::hex(&crate::link::random::<8>())));
        let mut c = Command::new(stand_in.as_deref().unwrap_or("powershell.exe".as_ref()));
        if stand_in.is_none() {
            c.args(["-NoProfile", "-NonInteractive", "-Command", SCRIPT]);
        }
        c.env("VERBATIM_IN", &p).env("VERBATIM_OUT", &note);
        c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        let child = crate::media::quiet(&mut c).spawn().map_err(|e| e.to_string())?;
        let mut h = Held { child, note };
        let began = Instant::now();
        loop {
            if h.note.exists() {
                *self.held.lock().unwrap() = Some(h);
                return Ok(json!({"shut": true}));
            }
            match h.child.try_wait() {
                Ok(None) if began.elapsed() < Duration::from_secs(20) => std::thread::sleep(Duration::from_millis(100)),
                Ok(None) => {
                    // It may have closed the document just now: then it also has to open it again.
                    let _ = std::fs::write(h.note.with_extension("txt.go"), b"");
                    return Err(format!("Word did not answer. {BY_HAND}"));
                }
                _ => return Err(format!("Verbatim could not reach Word. {BY_HAND}")),
            }
        }
    }
    /// The document is opened in Word again.
    pub fn open_again(&self) -> Result<Value, String> {
        let Some(mut h) = self.held.lock().unwrap().take() else { return Ok(json!({})) };
        let go = h.note.with_extension("txt.go");
        let _ = std::fs::write(&go, b"");
        let began = Instant::now();
        while matches!(h.child.try_wait(), Ok(None)) && began.elapsed() < Duration::from_secs(30) {
            std::thread::sleep(Duration::from_millis(100));
        }
        let _ = std::fs::remove_file(&h.note);
        let _ = std::fs::remove_file(go);
        Ok(json!({}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn words_own_mark() {
        let d = std::env::temp_dir().join(format!("verbatim-held-test-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("My interview.docx");
        std::fs::write(&p, b"x").unwrap();
        assert!(free(&p) && !in_word(&p));
        std::fs::write(d.join("~$ interview.docx"), b"").unwrap();
        assert!(in_word(&p));
        std::fs::write(d.join("My interview.held"), b"").unwrap();
        assert!(!free(&p));
        let _ = std::fs::remove_dir_all(d);
    }
}
