//! Saved transcripts and settings. Everything is encrypted with the Windows account key
//! (DPAPI), so another account or a copied disk cannot read it.
use crate::assign::Row;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Speaker {
    pub name: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct Doc {
    pub id: String,
    pub src: String,
    pub name: String,
    pub ms: i64,
    #[serde(default)]
    pub created: u64,
    #[serde(default)]
    pub updated: u64,
    #[serde(default)]
    pub language: String,
    #[serde(default)]
    pub method: String,
    #[serde(default)]
    pub notes: Vec<String>,
    #[serde(default)]
    pub seconds: f32,
    /// Index of a speaker who may really be two people.
    #[serde(default)]
    pub mixed: Option<i32>,
    /// The Word file being checked, if this is a check. Its paragraphs in use are in `parts`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub word: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<u32>,
    /// The lines are new (from plain text, or for a template), not the paragraphs of a Word file.
    #[serde(default)]
    pub fresh: bool,
    /// Words whose spelling was changed, before and after.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub spelled: Vec<(String, String)>,
    /// The version of the writing rules it follows (`style::VERSION`).
    #[serde(default)]
    pub style: u32,
    /// The kind of file it is, by name. Empty: the one in use in the settings.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub house: String,
    pub speakers: Vec<Speaker>,
    pub rows: Vec<Row>,
}
impl Doc {
    pub fn to_review(&self) -> usize {
        self.rows.iter().map(Row::open).sum()
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Seat {
    /// The line that was being worked on, and the time in the recording.
    pub row: u32,
    pub ms: i64,
    /// The Word file last saved, whether it has times, and whether it is the corrected file or an
    /// export.
    pub file: String,
    pub times: bool,
    pub plain: bool,
    /// When the user was there.
    pub when: u64,
    /// The Word template of this transcript alone, and where the transcript goes in it.
    pub form: String,
    pub form_plan: Option<crate::word::Plan>,
    /// The file was open in Word when it was to be written. `<id>.wait` goes in when it is free.
    pub wait: bool,
    /// The state of the file that `<id>.wait` was made for.
    pub wait_for: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Meta {
    pub id: String,
    pub src: String,
    pub name: String,
    pub ms: i64,
    pub updated: u64,
    pub review: usize,
    /// All corrections, answered or not.
    #[serde(default)]
    pub total: usize,
    pub speakers: usize,
    #[serde(default)]
    pub word: bool,
    /// Who speaks when, how much is said, and where something is left to check (see `shape`).
    #[serde(default)]
    pub shape: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub language: String,
    pub check: bool,
    pub gpu: bool,
    /// off, overlaps or all
    pub deep: String,
    pub deep_gpu: bool,
    /// Whether this computer's graphics card was looked at yet
    pub gpu_seen: bool,
    /// British spelling
    pub uk: bool,
    /// Keep every um and repeated word when a transcript is checked
    pub strict: bool,
    /// The Word template in use: its name and where the transcript goes
    pub template: String,
    pub plan: Option<crate::word::Plan>,
    pub theme: String,
    /// Kinds of files and how each writes what cannot be heard. The first is the usual one.
    pub houses: Vec<crate::style::House>,
    /// The kind in use for new transcripts.
    pub house: String,
}
impl Settings {
    pub fn house(&self, name: &str) -> crate::style::House {
        let by = |n: &str| self.houses.iter().find(|h| h.name == n);
        by(name).or_else(|| by(&self.house)).or(self.houses.first()).cloned().unwrap_or_default()
    }
}
impl Default for Settings {
    fn default() -> Self {
        Settings { language: "en".into(), check: true, gpu: true, deep: "overlaps".into(), deep_gpu: true, gpu_seen: false, uk: true, strict: true, template: String::new(), plan: None, theme: "system".into(), houses: vec![Default::default()], house: String::new() }
    }
}

/// A small picture of a recording in 180 parts: the speaker of each part, how much is said in it
/// (1 to 9), and the kind of correction that waits there. Three texts of the same length.
pub fn shape(d: &Doc) -> String {
    const N: usize = 180;
    if d.ms <= 0 {
        return String::new();
    }
    let at = |ms: i64| ((ms.max(0) as i128 * N as i128 / d.ms as i128) as usize).min(N - 1);
    let mut said = vec![HashMap::<i32, usize>::new(); N];
    let mut left = vec!['.'; N];
    for r in &d.rows {
        if r.words.is_empty() {
            for b in &mut said[at(r.s)..=at(r.e.max(r.s))] {
                *b.entry(r.spk).or_default() += 4;
            }
        }
        for w in &r.words {
            let (from, to) = (at(w.s), at((w.e - 1).max(w.s)));
            for b in &mut said[from..=to] {
                *b.entry(r.spk).or_default() += w.t.chars().count() / (to - from + 1) + 1;
            }
        }
        if r.open() > 0 {
            let kind = |k: &str| match k { "who" => 'p', "stop" => 's', _ => 'w' };
            for a in r.alts.iter().filter(|a| !a.done && matches!(a.kind.as_str(), "ask" | "who" | "stop")) {
                left[at(a.s)] = if a.kind == "ask" && a.n == 0 { 'm' } else { kind(&a.kind) };
            }
            if r.flags.iter().any(|f| f != "ask") {
                left[at(r.s)] = if r.flags.iter().all(|f| matches!(f.as_str(), "ask" | "speaker" | "overlap")) { 'p' } else if r.flags.iter().any(|f| f == "new") { 'm' } else { 'w' };
            }
        }
    }
    let most = said.iter().flat_map(|b| b.values()).copied().max().unwrap_or(1).max(1);
    let (mut who, mut much) = (String::new(), String::new());
    for b in &said {
        match b.iter().max_by_key(|(k, n)| (**n, -**k)) {
            Some((k, n)) => {
                who.push(char::from_digit((*k).clamp(0, 35) as u32, 36).unwrap_or('0'));
                much.push(char::from_digit((1 + n * 8 / most) as u32, 10).unwrap_or('9'));
            }
            None => {
                who.push('.');
                much.push('0');
            }
        }
    }
    format!("{who}|{much}|{}", left.into_iter().collect::<String>())
}

pub fn now() -> u64 {
    std::time::SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// The same untouched file always opens the same transcript.
pub fn file_id(p: &Path) -> Result<String, String> {
    let m = std::fs::metadata(p).map_err(|_| "That file could not be found.".to_string())?;
    let t = m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos());
    let h = Sha256::digest(format!("{}|{}|{}", p.display(), m.len(), t));
    Ok(h[..10].iter().map(|b| format!("{b:02x}")).collect())
}

/// A check belongs to one recording and one exact Word file.
pub fn mix(id: &str, bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(id);
    h.update(bytes);
    h.finalize()[..10].iter().map(|b| format!("{b:02x}")).collect()
}

/// The list of transcripts is written by one at a time.
static LIST: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub struct Store {
    pub dir: PathBuf,
}
fn safe(id: &str) -> Result<&str, String> {
    if id.len() == 20 && id.bytes().all(|b| b.is_ascii_hexdigit()) { Ok(id) } else { Err("Unknown transcript".into()) }
}
impl Store {
    pub fn new(dir: PathBuf) -> Self {
        let _ = std::fs::create_dir_all(dir.join("transcripts"));
        Store { dir }
    }
    fn read<T: DeserializeOwned>(&self, p: &Path) -> Result<T, String> {
        let b = std::fs::read(p).map_err(|e| e.to_string())?;
        serde_json::from_slice(&unlock(&b)?).map_err(|e| e.to_string())
    }
    fn write<T: Serialize>(&self, p: &Path, v: &T) -> Result<(), String> {
        let b = lock(&serde_json::to_vec(v).map_err(|e| e.to_string())?)?;
        let tmp = p.with_extension(format!("{}.tmp", p.extension().and_then(|e| e.to_str()).unwrap_or("")));
        std::fs::write(&tmp, b).and_then(|_| std::fs::rename(&tmp, p)).map_err(|e| format!("Your changes could not be saved: {e}"))
    }
    fn path(&self, id: &str) -> Result<PathBuf, String> {
        Ok(self.dir.join("transcripts").join(format!("{}.vbt", safe(id)?)))
    }
    pub fn settings(&self) -> Settings {
        self.read(&self.dir.join("settings.vbt")).unwrap_or_default()
    }
    pub fn set_settings(&self, s: &Settings) -> Result<(), String> {
        self.write(&self.dir.join("settings.vbt"), s)
    }
    /// How fast this computer is at each step.
    pub fn rates(&self) -> HashMap<String, f64> {
        self.read(&self.dir.join("rates.vbt")).unwrap_or_default()
    }
    pub fn set_rates(&self, r: &HashMap<String, f64>) {
        let _ = self.write(&self.dir.join("rates.vbt"), r);
    }
    /// Where the user was in each transcript, and the Word file it was saved as on this computer.
    pub fn seat(&self, id: &str) -> Seat {
        self.read::<HashMap<String, Seat>>(&self.dir.join("places.vbt")).ok().and_then(|mut m| m.remove(id)).unwrap_or_default()
    }
    /// The transcript worked on last among these (id, last change), also when it was only listened to.
    pub fn last_seat(&self, of: &[(String, u64)]) -> Option<(String, Seat)> {
        let mut m: HashMap<String, Seat> = self.read(&self.dir.join("places.vbt")).unwrap_or_default();
        let (id, _) = of.iter().rev().max_by_key(|(id, t)| m.get(id).map_or(0, |s| s.when).max(*t))?;
        Some((id.clone(), m.remove(id).unwrap_or_default()))
    }
    pub fn set_seat(&self, id: &str, f: impl FnOnce(&mut Seat)) -> Result<(), String> {
        static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _one = ONE.lock();
        let p = self.dir.join("places.vbt");
        let mut m: HashMap<String, Seat> = self.read(&p).unwrap_or_default();
        f(m.entry(safe(id)?.into()).or_default());
        self.write(&p, &m)
    }
    pub fn local<T: DeserializeOwned + Default>(&self) -> T {
        self.read(&self.dir.join("local.vbt")).unwrap_or_default()
    }
    pub fn set_local<T: Serialize>(&self, l: &T) -> Result<(), String> {
        self.write(&self.dir.join("local.vbt"), l)
    }
    pub fn list(&self) -> Vec<Meta> {
        self.read(&self.dir.join("index.vbt")).unwrap_or_default()
    }
    fn meta(d: &Doc) -> Meta {
        Meta { id: d.id.clone(), src: d.src.clone(), name: d.name.clone(), ms: d.ms, updated: d.updated, review: d.to_review(), total: d.rows.iter().map(Row::all).sum(), speakers: d.speakers.len(), word: d.word.is_some(), shape: shape(d) }
    }
    /// Lists made before the pictures had none. Nothing else about them changes.
    pub fn draw_missing(&self) {
        for m in self.list().into_iter().filter(|m| m.shape.is_empty() && m.ms > 0) {
            let Ok(d) = self.get(&m.id) else { continue };
            let (shape, total) = (shape(&d), d.rows.iter().map(Row::all).sum());
            let _one = LIST.lock();
            let mut l = self.list();
            if let Some(x) = l.iter_mut().find(|x| x.id == m.id && x.shape.is_empty()) {
                x.shape = shape;
                x.total = total;
                let _ = self.write(&self.dir.join("index.vbt"), &l);
            }
        }
    }
    /// The list before it is written again. If it cannot be read, it is made from the transcripts,
    /// so that none of them is forgotten.
    fn listed(&self) -> Vec<Meta> {
        self.read(&self.dir.join("index.vbt")).unwrap_or_else(|_| {
            let all = std::fs::read_dir(self.dir.join("transcripts")).into_iter().flatten().flatten().map(|f| f.path());
            all.filter(|p| p.extension().is_some_and(|e| e == "vbt")).filter_map(|p| self.read::<Doc>(&p).ok()).map(|d| Self::meta(&d)).collect()
        })
    }
    pub fn has(&self, id: &str) -> bool {
        self.path(id).map(|p| p.is_file()).unwrap_or(false)
    }
    pub fn get(&self, id: &str) -> Result<Doc, String> {
        self.read(&self.path(id)?).map_err(|e| format!("This transcript could not be opened. {e}"))
    }
    pub fn put(&self, d: &mut Doc) -> Result<(), String> {
        let _one = LIST.lock();
        d.updated = now();
        self.write(&self.path(&d.id)?, d)?;
        let mut l = self.listed();
        l.retain(|m| m.id != d.id);
        l.insert(0, Self::meta(d));
        self.write(&self.dir.join("index.vbt"), &l)
    }
    fn extra(&self, id: &str, what: &str) -> Result<PathBuf, String> {
        Ok(self.dir.join("transcripts").join(format!("{}.{what}", safe(id)?)))
    }
    /// What the deep check found and the user has not decided on yet.
    pub fn found(&self, id: &str) -> Option<crate::deep::Found> {
        self.read(&self.extra(id, "found").ok()?).ok()
    }
    pub fn template(&self) -> Result<Vec<u8>, String> {
        unlock(&std::fs::read(self.dir.join("template.word")).map_err(|_| "The template is missing. Choose it again.".to_string())?)
    }
    pub fn set_template(&self, b: &[u8]) -> Result<(), String> {
        std::fs::write(self.dir.join("template.word"), lock(b)?).map_err(|e| e.to_string())
    }
    /// The Word file being checked, as it was when the check began.
    pub fn word(&self, id: &str) -> Result<Vec<u8>, String> {
        unlock(&std::fs::read(self.extra(id, "word")?).map_err(|_| "The Word file of this check is missing.".to_string())?)
    }
    pub fn set_word(&self, id: &str, b: &[u8]) -> Result<(), String> {
        std::fs::write(self.extra(id, "word")?, lock(b)?).map_err(|e| e.to_string())
    }
    /// The Word file it was saved as, as it was last written or read.
    pub fn paper(&self, id: &str) -> Option<crate::back::Paper> {
        self.read(&self.extra(id, "paper").ok()?).ok()
    }
    pub fn set_paper(&self, id: &str, p: &crate::back::Paper) -> Result<(), String> {
        self.write(&self.extra(id, "paper")?, p)
    }
    pub fn wait(&self, id: &str) -> Result<Vec<u8>, String> {
        unlock(&std::fs::read(self.extra(id, "wait")?).map_err(|e| e.to_string())?)
    }
    pub fn set_wait(&self, id: &str, b: Option<&[u8]>) -> Result<(), String> {
        let p = self.extra(id, "wait")?;
        match b {
            Some(b) => std::fs::write(p, lock(b)?).map_err(|e| e.to_string()),
            None => {
                let _ = std::fs::remove_file(p);
                Ok(())
            }
        }
    }
    /// What stands around the transcript in the file that waits.
    pub fn next(&self, id: &str) -> Option<crate::word::Around> {
        self.read(&self.extra(id, "next").ok()?).ok().flatten()
    }
    pub fn set_next(&self, id: &str, a: &Option<crate::word::Around>) -> Result<(), String> {
        self.write(&self.extra(id, "next")?, a)
    }
    /// The transcripts whose Word file still has to be written.
    pub fn waits(&self) -> Vec<String> {
        let m: HashMap<String, Seat> = self.read(&self.dir.join("places.vbt")).unwrap_or_default();
        m.into_iter().filter(|(_, s)| s.wait).map(|(id, _)| id).collect()
    }
    pub fn form(&self, id: &str) -> Result<Vec<u8>, String> {
        unlock(&std::fs::read(self.extra(id, "form")?).map_err(|_| "The template of this transcript is missing. Choose it again.".to_string())?)
    }
    pub fn set_form(&self, id: &str, b: &[u8]) -> Result<(), String> {
        std::fs::write(self.extra(id, "form")?, lock(b)?).map_err(|e| e.to_string())
    }
    /// Who speaks when, as Nemotron heard it. Kept so the deep check need not work it out again.
    pub fn turns(&self, id: &str) -> Option<Vec<crate::engine::Turn>> {
        self.read(&self.extra(id, "turns").ok()?).ok()
    }
    pub fn set_turns(&self, id: &str, t: &[crate::engine::Turn]) -> Result<(), String> {
        self.write(&self.extra(id, "turns")?, &t)
    }
    pub fn set_found(&self, id: &str, f: Option<&crate::deep::Found>) -> Result<(), String> {
        let p = self.extra(id, "found")?;
        match f {
            Some(f) => self.write(&p, f),
            None => {
                let _ = std::fs::remove_file(p);
                Ok(())
            }
        }
    }
    pub fn remove(&self, id: &str) -> Result<(), String> {
        let _one = LIST.lock();
        let _ = self.set_found(id, None);
        let _ = std::fs::remove_file(self.extra(id, "turns")?);
        let _ = std::fs::remove_file(self.extra(id, "word")?);
        let _ = std::fs::remove_file(self.extra(id, "paper")?);
        let _ = std::fs::remove_file(self.extra(id, "form")?);
        let _ = self.set_wait(id, None);
        let _ = std::fs::remove_file(self.extra(id, "next")?);
        if self.seat(id).wait {
            let _ = self.set_seat(id, |s| s.wait = false);
        }
        std::fs::remove_file(self.path(id)?).map_err(|e| e.to_string())?;
        let mut l = self.listed();
        l.retain(|m| m.id != id);
        self.write(&self.dir.join("index.vbt"), &l)
    }
}

#[cfg(not(windows))]
fn lock(b: &[u8]) -> Result<Vec<u8>, String> {
    Ok(b.to_vec())
}
#[cfg(not(windows))]
fn unlock(b: &[u8]) -> Result<Vec<u8>, String> {
    Ok(b.to_vec())
}
#[cfg(windows)]
mod dpapi {
    use std::ffi::c_void;
    #[repr(C)]
    pub struct Blob {
        pub len: u32,
        pub data: *mut u8,
    }
    type N = *const c_void;
    #[link(name = "crypt32")]
    extern "system" {
        pub fn CryptProtectData(i: *const Blob, d: N, e: N, r: N, p: N, f: u32, o: *mut Blob) -> i32;
        pub fn CryptUnprotectData(i: *const Blob, d: N, e: N, r: N, p: N, f: u32, o: *mut Blob) -> i32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        pub fn LocalFree(p: *mut c_void) -> *mut c_void;
    }
    pub fn run(b: &[u8], enc: bool) -> Result<Vec<u8>, String> {
        unsafe {
            let i = Blob { len: b.len() as u32, data: b.as_ptr() as *mut u8 };
            let mut o = Blob { len: 0, data: std::ptr::null_mut() };
            let n = std::ptr::null();
            let ok = if enc { CryptProtectData(&i, n, n, n, n, 1, &mut o) } else { CryptUnprotectData(&i, n, n, n, n, 1, &mut o) };
            if ok == 0 {
                return Err("Windows could not unlock this file for your account.".into());
            }
            let v = std::slice::from_raw_parts(o.data, o.len as usize).to_vec();
            LocalFree(o.data as *mut c_void);
            Ok(v)
        }
    }
}
#[cfg(windows)]
fn lock(b: &[u8]) -> Result<Vec<u8>, String> {
    dpapi::run(b, true)
}
#[cfg(windows)]
fn unlock(b: &[u8]) -> Result<Vec<u8>, String> {
    dpapi::run(b, false)
}

#[cfg(test)]
mod shape_tests {
    use super::*;
    use crate::assign::Alt;
    use crate::engine::Word;
    #[test]
    fn a_picture_of_who_speaks() {
        let w = |t: &str, s: i64| Word { t: t.into(), s, e: s + 100, p: 1.0 };
        let row = |spk, s: i64, words: Vec<Word>| Row { spk, s, e: s + 900, words, ..Default::default() };
        let mut d = Doc { ms: 180_000, rows: vec![row(0, 0, vec![w("Hello", 0), w("there", 500)]), row(1, 90_000, vec![w("Yes", 90_000)]), row(11, 179_500, vec![])], ..Default::default() };
        d.rows[1].alts = vec![Alt { kind: "stop".into(), s: 90_000, ..Default::default() }];
        d.rows[1].flags = vec!["ask".into()];
        d.rows[2].flags = vec!["speaker".into()];
        let s = shape(&d);
        let p: Vec<&str> = s.split('|').collect();
        assert!(p.len() == 3 && p.iter().all(|x| x.len() == 180), "{s}");
        let at = |k: usize, i: usize| p[k].as_bytes()[i] as char;
        assert_eq!((at(0, 0), at(0, 1), at(0, 90), at(0, 179)), ('0', '.', '1', 'b'));
        assert_eq!((at(1, 0), at(1, 1), at(2, 90), at(2, 179), at(2, 0)), ('9', '0', 's', 'p', '.'));
        assert_eq!(shape(&Doc::default()), "");
    }
    #[test]
    fn the_one_worked_on_last() {
        let dir = std::env::temp_dir().join(format!("verbatim-last-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let s = Store::new(dir.clone());
        let of = |a: u64, b: u64| vec![("a".repeat(20), a), ("b".repeat(20), b)];
        assert!(s.last_seat(&[]).is_none());
        assert_eq!(s.last_seat(&of(5, 5)).unwrap().0, "a".repeat(20));
        s.set_seat(&"b".repeat(20), |x| (x.ms, x.when) = (700, 9)).unwrap();
        let (id, at) = s.last_seat(&of(5, 5)).unwrap();
        assert_eq!((id, at.ms), ("b".repeat(20), 700));
        assert_eq!(s.last_seat(&of(12, 5)).unwrap().0, "a".repeat(20));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
