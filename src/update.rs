//! Updates itself. When the program starts it asks GitHub for the newest release, gets the
//! installer in the background and checks it. The next start installs it, or the user does so at
//! once. Nothing about the user or the transcripts is sent: it is a plain download.
//! A release counts when it has a file called `Verbatim-Setup.exe` and a tag such as `v1.2.3`.
use crate::media;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
type R<T> = Result<T, String>;

const ASK: &str = "https://api.github.com/repos/thusharpradeep/verbatim/releases/latest";
const FILES: &str = "https://github.com/thusharpradeep/verbatim/releases/download/";
const SETUP: &str = "Verbatim-Setup.exe";

pub fn version() -> String {
    #[cfg(any(feature = "dev", test))]
    if let Ok(v) = std::env::var("VERBATIM_VERSION") {
        return v;
    }
    env!("CARGO_PKG_VERSION").into()
}
fn number(v: &str) -> Option<[u32; 3]> {
    let p: Vec<u32> = v.trim().trim_start_matches(['v', 'V']).split('.').map(|x| x.parse().ok()).collect::<Option<_>>()?;
    (p.len() == 3).then(|| [p[0], p[1], p[2]])
}
fn newer(a: &str, b: &str) -> bool {
    matches!((number(a), number(b)), (Some(a), Some(b)) if a > b)
}

/// A release that can be installed.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Found {
    pub version: String,
    pub notes: String,
    url: String,
    pub bytes: u64,
    sha: String,
    /// How often it was started to install. Something is wrong if it is still waiting after that.
    #[serde(default)]
    tries: u32,
}
/// Read GitHub's answer. None: nothing in it that could be installed.
fn read(v: &Value) -> Option<Found> {
    if v["draft"] == Value::Bool(true) || v["prerelease"] == Value::Bool(true) {
        return None;
    }
    let tag = v["tag_name"].as_str()?;
    let n = number(tag)?;
    let a = v["assets"].as_array()?.iter().find(|a| a["name"] == SETUP)?;
    let (url, bytes) = (a["browser_download_url"].as_str()?, a["size"].as_u64()?);
    let sha = a["digest"].as_str()?.strip_prefix("sha256:")?.to_lowercase();
    // Only from this project's own releases, and only what can be checked.
    let fine = url == format!("{FILES}{tag}/{SETUP}") && (1 << 20..1 << 30).contains(&bytes) && sha.len() == 64 && sha.bytes().all(|b| b.is_ascii_hexdigit());
    fine.then(|| Found { version: format!("{}.{}.{}", n[0], n[1], n[2]), notes: v["body"].as_str().unwrap_or("").chars().take(3000).collect(), url: url.into(), bytes, sha, tries: 0 })
}
fn sum(p: &Path) -> Option<String> {
    let mut f = std::fs::File::open(p).ok()?;
    let mut h = Sha256::new();
    std::io::copy(&mut f, &mut h).ok()?;
    Some(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

#[derive(Serialize, Clone, Default, Debug)]
pub struct State {
    /// asking, getting, ready, current, problem; empty before the first look
    pub state: String,
    pub version: String,
    pub notes: String,
    pub done: u64,
    pub total: u64,
    pub problem: String,
}
#[derive(Default)]
pub struct Update {
    state: Mutex<State>,
    one: Mutex<()>,
    child: Mutex<Option<std::process::Child>>,
    stop: AtomicBool,
}

fn dir(data: &Path) -> PathBuf {
    data.join("update")
}
fn note(data: &Path) -> PathBuf {
    dir(data).join("update.json")
}
fn file(data: &Path, f: &Found) -> PathBuf {
    dir(data).join(format!("Verbatim-Setup-{}.exe", f.version))
}
fn noted(data: &Path) -> Option<Found> {
    std::fs::read(note(data)).ok().and_then(|b| serde_json::from_slice(&b).ok())
}
/// Throw away everything here but these files.
fn clean(data: &Path, keep: &[&Path]) {
    for e in std::fs::read_dir(dir(data)).into_iter().flatten().flatten() {
        if !keep.contains(&e.path().as_path()) {
            let _ = std::fs::remove_file(e.path());
        }
    }
}
/// The update that is here and waits, checked again. Changes nothing.
fn waiting(data: &Path) -> Option<Found> {
    noted(data).filter(|f| newer(&f.version, &version()) && sum(&file(data, f)).as_ref() == Some(&f.sha))
}
/// Only a program that the installer put there can be replaced by it.
pub fn installed(home: &Path) -> bool {
    home.join("Uninstall.exe").is_file() || cfg!(feature = "dev") && std::env::var_os("VERBATIM_VERSION").is_some()
}
fn launch(home: &Path, data: &Path, mut f: Found) -> R<()> {
    f.tries += 1;
    std::fs::write(note(data), serde_json::to_vec(&f).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let mut c = Command::new(file(data, &f));
    c.arg("/UPDATE");
    // The installer wants the folder last and without quotes, also when it has spaces.
    #[cfg(windows)]
    std::os::windows::process::CommandExt::raw_arg(&mut c, format!("/D={}", home.display()));
    #[cfg(not(windows))]
    c.arg(format!("/D={}", home.display()));
    c.current_dir(data).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    let mut c = c.spawn().map_err(|e| format!("The update could not start. {e}"))?;
    // Stay until its window is there: a second click meanwhile finds this copy and does nothing,
    // and if something stops the installer at once, Verbatim simply opens.
    #[cfg(windows)]
    unsafe {
        #[link(name = "user32")]
        extern "system" {
            fn WaitForInputIdle(p: *mut std::ffi::c_void, ms: u32) -> u32;
        }
        WaitForInputIdle(std::os::windows::io::AsRawHandle::as_raw_handle(&c) as _, 10_000);
    }
    match c.try_wait() {
        Ok(Some(s)) if !s.success() => Err("The update was stopped before it began. An antivirus program may have done that.".into()),
        _ => Ok(()),
    }
}
/// Before the window opens: install what was fetched last time. True: this program must end now.
pub fn at_start(home: &Path, data: &Path) -> bool {
    // The installer opened this copy: never straight into the next installation.
    if std::env::args().any(|a| a == "--updated") || !note(data).is_file() || !installed(home) {
        return false;
    }
    match waiting(data) {
        // If it did not work twice, leave it to the user.
        Some(f) if f.tries < 2 => launch(home, data, f).is_ok(),
        _ => false,
    }
}

impl Update {
    pub fn state(&self) -> State {
        self.state.lock().unwrap().clone()
    }
    fn set(&self, f: impl FnOnce(&mut State)) {
        f(&mut self.state.lock().unwrap())
    }
    /// Look now and then, for as long as the program is open.
    pub fn watch(self: &Arc<Self>, home: PathBuf, data: PathBuf, wanted: impl Fn() -> bool + Send + 'static) {
        if !installed(&home) {
            return;
        }
        let me = self.clone();
        std::thread::spawn(move || {
            let mut bad = 0;
            loop {
                if wanted() {
                    me.look(&data);
                }
                // Without internet at the start, try again soon, then less and less often.
                bad = if me.state().state == "problem" { (bad + 1).min(5) } else { 0 };
                std::thread::sleep(Duration::from_secs(if bad > 0 { (15 * 60) << (bad - 1) } else { 6 * 3600 }));
            }
        });
    }
    /// Ask, and fetch what is new.
    pub fn look(&self, data: &Path) {
        let Ok(_one) = self.one.try_lock() else { return };
        let was = self.state();
        if was.state != "ready" {
            self.set(|s| *s = State { state: "asking".into(), ..Default::default() });
        }
        match self.find(data) {
            Ok(Some(f)) => self.set(|s| *s = State { state: "ready".into(), version: f.version, notes: f.notes, done: f.bytes, total: f.bytes, problem: if f.tries > 0 { "The last try to install it did not work.".into() } else { String::new() } }),
            Ok(None) => self.set(|s| *s = State { state: "current".into(), ..Default::default() }),
            // What is already here can still be installed.
            Err(_) if was.state == "ready" => self.set(|s| *s = was),
            Err(e) => self.set(|s| *s = State { state: "problem".into(), problem: e, ..Default::default() }),
        }
    }
    fn find(&self, data: &Path) -> R<Option<Found>> {
        let have = waiting(data);
        let out = curl(&["--max-time", "30", "--max-filesize", "2000000", "--header", "Accept: application/vnd.github+json", ASK]).output().map_err(|e| e.to_string())?;
        if !out.status.success() {
            return match have {
                Some(f) => Ok(Some(f)),
                None => Err("GitHub could not be reached. Is the internet connected?".into()),
            };
        }
        let v: Value = serde_json::from_slice(&out.stdout).map_err(|_| "GitHub gave an answer that could not be read.".to_string())?;
        let Some(f) = read(&v).filter(|f| newer(&f.version, &version())) else {
            // Also when a release was taken back after it was fetched.
            clean(data, &[]);
            return Ok(None);
        };
        if let Some(h) = have.clone().filter(|h| h.version == f.version && h.sha == f.sha) {
            return Ok(Some(h));
        }
        let mut f = f;
        // The same file again, because something removed it: its failed tries still count.
        f.tries = noted(data).filter(|n| n.sha == f.sha).map_or(0, |n| n.tries);
        std::fs::create_dir_all(dir(data)).map_err(|e| e.to_string())?;
        // An older update that is complete stays until the new one is.
        let (to, part, old) = (file(data, &f), dir(data).join(format!("{}.part", &f.sha[..16])), have.as_ref().map(|h| file(data, h)));
        clean(data, &[&part, &note(data), old.as_deref().unwrap_or(&part)]);
        if crate::models::free_disk(data).is_some_and(|d| d < f.bytes * 6) {
            return Err(format!("Version {} is there, but this drive is almost full.", f.version));
        }
        let size = || std::fs::File::open(&part).and_then(|f| f.metadata()).map_or(0, |m| m.len());
        self.set(|s| *s = State { state: "getting".into(), version: f.version.clone(), notes: f.notes.clone(), total: f.bytes, ..Default::default() });
        for _ in 0..6 {
            if size() >= f.bytes || self.stop.load(SeqCst) {
                break;
            }
            let mut c = curl(&["--speed-limit", "500", "--speed-time", "60", "--max-filesize", &f.bytes.to_string(), "--continue-at", "-", "--output"]);
            *self.child.lock().unwrap() = Some(c.arg(&part).arg(&f.url).stdout(Stdio::null()).spawn().map_err(|e| e.to_string())?);
            let t = Instant::now();
            while self.child.lock().unwrap().as_mut().is_some_and(|c| matches!(c.try_wait(), Ok(None))) {
                std::thread::sleep(Duration::from_millis(300));
                let n = size();
                self.set(|s| s.done = n);
                if t.elapsed().as_secs() > 3 * 3600 {
                    self.child.lock().unwrap().as_mut().map(|c| c.kill());
                }
            }
            *self.child.lock().unwrap() = None;
            if size() < f.bytes {
                std::thread::sleep(Duration::from_secs(3));
            }
        }
        if size() < f.bytes {
            return Err(format!("Version {} is not here completely yet. It carries on later.", f.version));
        }
        if sum(&part).as_ref() != Some(&f.sha) {
            let _ = std::fs::remove_file(&part);
            return Err(format!("Version {} arrived damaged. It is tried again later.", f.version));
        }
        // Antivirus programs hold a new file for a moment.
        let mut n = 0;
        while let Err(e) = std::fs::rename(&part, &to) {
            n += 1;
            if n > 20 {
                return Err(e.to_string());
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        std::fs::write(note(data), serde_json::to_vec(&f).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        clean(data, &[&to, &note(data)]);
        Ok(Some(f))
    }
    /// The program closes: curl would go on alone and write into the same file as the next one.
    pub fn stop(&self) {
        self.stop.store(true, SeqCst);
        if let Some(c) = self.child.lock().unwrap().as_mut() {
            let _ = c.kill();
        }
    }
    /// Updates were turned off: what waits is not installed either.
    pub fn forget(&self, data: &Path) {
        self.stop();
        for _ in 0..30 {
            if let Ok(_one) = self.one.try_lock() {
                clean(data, &[]);
                self.set(|s| *s = State::default());
                break;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        self.stop.store(false, SeqCst);
    }
    /// The user wants it now. After this the program must end.
    pub fn install(&self, home: &Path, data: &Path) -> R<()> {
        let one = self.one.try_lock().map_err(|_| "Verbatim is looking for updates just now. Try again in a moment.")?;
        let f = waiting(data).ok_or("The update is not here yet. Look for updates again.")?;
        launch(home, data, f)?;
        // Nothing may touch the file any more: the program ends now.
        std::mem::forget(one);
        Ok(())
    }
}

fn curl(args: &[&str]) -> Command {
    let mut c = Command::new(crate::fetch::curl());
    c.args(["--fail", "--location", "--silent", "--show-error", "--proto", "=https", "--proto-redir", "=https", "--connect-timeout", "20"]).args(args).stdin(Stdio::null()).stderr(Stdio::null());
    media::quiet(&mut c);
    c
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn release(tag: &str) -> Value {
        json!({"tag_name": tag, "draft": false, "prerelease": false, "body": "New things", "assets": [{"name": "Verbatim-Manual.pdf", "size": 5}, {"name": SETUP, "size": 57_000_000, "digest": format!("sha256:{}", "ab".repeat(32)), "browser_download_url": format!("{FILES}{tag}/{SETUP}")}]})
    }
    #[test]
    fn versions_are_numbers() {
        assert!(newer("1.10.0", "1.9.9") && newer("v2.0.0", "1.9.9") && newer("1.2.1", "1.2.0"));
        assert!(!newer("1.2.0", "1.2.0") && !newer("1.1.9", "1.2.0") && !newer("new", "1.2.0") && !newer("1.3", "1.2.0") && !newer("1.3.0-beta", "1.2.0"));
    }
    #[test]
    fn only_a_checked_file_of_this_project_counts() {
        let f = read(&release("v1.3.0")).unwrap();
        assert_eq!((f.version.as_str(), f.bytes, f.sha.len()), ("1.3.0", 57_000_000, 64));
        let bad = |f: &dyn Fn(&mut Value)| {
            let mut v = release("v1.3.0");
            f(&mut v);
            assert_eq!(read(&v), None, "{v}");
        };
        bad(&|v| v["draft"] = json!(true));
        bad(&|v| v["prerelease"] = json!(true));
        bad(&|v| v["tag_name"] = json!("nightly"));
        bad(&|v| v["assets"][1]["name"] = json!("Setup.exe"));
        bad(&|v| v["assets"][1]["digest"] = Value::Null);
        bad(&|v| v["assets"][1]["digest"] = json!("sha256:12"));
        bad(&|v| v["assets"][1]["size"] = json!(12));
        bad(&|v| v["assets"][1]["browser_download_url"] = json!("https://example.com/Verbatim-Setup.exe"));
        bad(&|v| v["assets"][1]["browser_download_url"] = json!(format!("{FILES}v1.3.0/../../../other/x/{SETUP}")));
        assert_eq!(read(&json!({"message": "Not Found"})), None);
    }
    #[test]
    fn a_damaged_or_old_file_is_never_started() {
        let d = std::env::temp_dir().join(format!("verbatim-update-{}", std::process::id()));
        let put = |v: &str, text: &[u8], right: bool| {
            std::fs::create_dir_all(dir(&d)).unwrap();
            let mut f = Found { version: v.into(), ..Default::default() };
            std::fs::write(file(&d, &f), text).unwrap();
            f.sha = if right { sum(&file(&d, &f)).unwrap() } else { "ab".repeat(32) };
            std::fs::write(note(&d), serde_json::to_vec(&f).unwrap()).unwrap();
        };
        put("99.0.0", b"setup", true);
        assert_eq!(waiting(&d).map(|f| f.version), Some("99.0.0".into()));
        put("99.0.0", b"setup", false);
        assert!(waiting(&d).is_none() && !at_start(&d, &d));
        put("0.9.0", b"setup", true);
        assert!(waiting(&d).is_none() && !at_start(&d, &d));
        // Not put there by the installer: left alone.
        put("99.0.0", b"setup", true);
        assert!(!at_start(&d.join("elsewhere"), &d));
        let _ = std::fs::remove_dir_all(&d);
    }
}
