//! Saved transcripts and settings. Everything is encrypted with the Windows account key
//! (DPAPI), so another account or a copied disk cannot read it.
use crate::assign::Row;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use sha2::{Digest, Sha256};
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
    pub speakers: Vec<Speaker>,
    pub rows: Vec<Row>,
}
impl Doc {
    pub fn to_review(&self) -> usize {
        self.rows.iter().filter(|r| !r.done && !r.flags.is_empty()).count()
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Meta {
    pub id: String,
    pub src: String,
    pub name: String,
    pub ms: i64,
    pub updated: u64,
    pub review: usize,
    pub speakers: usize,
    #[serde(default)]
    pub word: bool,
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
}
impl Default for Settings {
    fn default() -> Self {
        Settings { language: "en".into(), check: true, gpu: true, deep: "overlaps".into(), deep_gpu: true, gpu_seen: false, uk: true, strict: true, template: String::new(), plan: None, theme: "system".into() }
    }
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
    pub fn rates(&self) -> std::collections::HashMap<String, f64> {
        self.read(&self.dir.join("rates.vbt")).unwrap_or_default()
    }
    pub fn set_rates(&self, r: &std::collections::HashMap<String, f64>) {
        let _ = self.write(&self.dir.join("rates.vbt"), r);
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
    pub fn has(&self, id: &str) -> bool {
        self.path(id).map(|p| p.is_file()).unwrap_or(false)
    }
    pub fn get(&self, id: &str) -> Result<Doc, String> {
        self.read(&self.path(id)?).map_err(|e| format!("This transcript could not be opened. {e}"))
    }
    pub fn put(&self, d: &mut Doc) -> Result<(), String> {
        d.updated = now();
        self.write(&self.path(&d.id)?, d)?;
        let mut l = self.list();
        l.retain(|m| m.id != d.id);
        l.insert(0, Meta { id: d.id.clone(), src: d.src.clone(), name: d.name.clone(), ms: d.ms, updated: d.updated, review: d.to_review(), speakers: d.speakers.len(), word: d.word.is_some() });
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
        let _ = self.set_found(id, None);
        let _ = std::fs::remove_file(self.extra(id, "turns")?);
        let _ = std::fs::remove_file(self.extra(id, "word")?);
        std::fs::remove_file(self.path(id)?).map_err(|e| e.to_string())?;
        let mut l = self.list();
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
