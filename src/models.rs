//! The model files. `fetch.rs` downloads them when asked to. A file that was downloaded with the
//! browser is found in Downloads, checked and moved into place.
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub struct Spec {
    pub key: &'static str,
    pub file: &'static str,
    pub bytes: u64,
    pub sha: &'static str,
    pub url: &'static str,
    pub title: &'static str,
    pub about: &'static str,
    pub size: &'static str,
    pub required: bool,
}
pub const ALL: &[Spec] = &[
    Spec { key: "words", file: "cohere-transcribe-2-q5_k.gguf", bytes: 1517371360, sha: "f13ebce25f139a2cff7055b185a54238bc63f47f849ca41cedc5592a9761bb41", url: "https://huggingface.co/cstr/cohere-transcribe-2.0-GGUF/resolve/main/cohere-transcribe-2-q5_k.gguf?download=true", title: "Speech to text", about: "Cohere Transcribe 2 writes down the words.", size: "1.5 GB", required: true },
    Spec { key: "speakers", file: "Nemotron-3-Diarization.q8_0.gguf", bytes: 107012128, sha: "08456d9e22cd9a323c0364d98375f3746d6e68507ebb705cd46438c534c7a3a1", url: "https://huggingface.co/nvidia/Nemotron-3-Diarization/resolve/main/Nemotron-3-Diarization.q8_0.gguf?download=true", title: "Who is speaking", about: "NVIDIA Nemotron 3 tells the voices apart.", size: "107 MB", required: true },
    Spec { key: "voices", file: "voxceleb_resnet293_LM.onnx", bytes: 114336285, sha: "dbb1ccc7754caff552ebc46347a51aaee2669bb24efc740e665d1a1133d20e98", url: "https://huggingface.co/Wespeaker/wespeaker-voxceleb-resnet293-LM/resolve/main/voxceleb_resnet293_LM.onnx?download=true", title: "Voice matching", about: "WeSpeaker helps when you set the number of speakers, or more than 8 people talk.", size: "114 MB", required: false },
    Spec { key: "check", file: "ggml-large-v3-turbo-q5_0.bin", bytes: 574041195, sha: "394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2", url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3-turbo-q5_0.bin?download=true", title: "Second listen and more languages", about: "Whisper re-checks short replies, and handles Malayalam, Hindi, Tamil and Kannada.", size: "574 MB", required: false },
    Spec { key: "deep", file: "ggml-dicow-v3.3-large-q8_0.bin", bytes: 1657893107, sha: "6973ac9ba78860c0b50d990a95cb21b38e866247d279c5979f388668ba6bc382", url: "https://huggingface.co/Synapsr/dicow-v3.3-large-ggml/resolve/main/ggml-dicow-v3.3-large-q8_0.bin?download=true", title: "Deep check", about: "DiCoW writes down people who talk over each other.", size: "1.7 GB", required: false },
];

/// Free space on the drive, in bytes, if it is known.
pub fn free_disk(dir: &Path) -> Option<u64> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        #[link(name = "kernel32")]
        extern "system" {
            fn GetDiskFreeSpaceExW(p: *const u16, free: *mut u64, total: *mut u64, all: *mut u64) -> i32;
        }
        let w: Vec<u16> = dir.as_os_str().encode_wide().chain([0]).collect();
        let mut free = 0u64;
        return (unsafe { GetDiskFreeSpaceExW(w.as_ptr(), &mut free, std::ptr::null_mut(), std::ptr::null_mut()) } != 0).then_some(free);
    }
    #[cfg(not(windows))]
    {
        let _ = dir;
        std::env::var("VERBATIM_FREE_DISK").ok()?.parse().ok()
    }
}

/// Memory that programs can still use, in MB.
pub fn free_mb() -> u64 {
    #[cfg(windows)]
    {
        #[repr(C)]
        struct Mem {
            len: u32,
            load: u32,
            v: [u64; 7],
        }
        #[link(name = "kernel32")]
        extern "system" {
            fn GlobalMemoryStatusEx(m: *mut Mem) -> i32;
        }
        let mut m = Mem { len: std::mem::size_of::<Mem>() as u32, load: 0, v: [0; 7] };
        return if unsafe { GlobalMemoryStatusEx(&mut m) } != 0 { m.v[1] >> 20 } else { 0 };
    }
    #[cfg(not(windows))]
    std::env::var("VERBATIM_FREE_MB").ok().and_then(|v| v.parse().ok()).or_else(|| std::fs::read_to_string("/proc/meminfo").ok()?.lines().find(|l| l.starts_with("MemAvailable"))?.split_whitespace().nth(1)?.parse::<u64>().ok().map(|k| k >> 10)).unwrap_or(0)
}

#[derive(Serialize, Clone)]
pub struct Status {
    pub key: &'static str,
    pub title: &'static str,
    pub about: &'static str,
    pub size: &'static str,
    pub bytes: u64,
    pub required: bool,
    /// ready, found (waiting in Downloads), checking, bad, missing
    pub state: &'static str,
}

pub struct Models {
    pub dir: PathBuf,
    seen: Mutex<HashMap<PathBuf, (u64, bool)>>,
    busy: Mutex<Option<&'static str>>,
}

fn sha(p: &Path) -> std::io::Result<String> {
    let mut f = std::fs::File::open(p)?;
    let mut h = Sha256::new();
    let mut b = vec![0u8; 4 << 20];
    loop {
        let n = f.read(&mut b)?;
        if n == 0 {
            break;
        }
        h.update(&b[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

fn downloads() -> Vec<PathBuf> {
    ["USERPROFILE", "HOME"].iter().filter_map(|k| std::env::var_os(k)).map(|p| PathBuf::from(p).join("Downloads")).filter(|p| p.is_dir()).take(1).collect()
}
/// `name.ext`, or `name (1).ext` when the browser had to rename it.
fn copies(dir: &Path, file: &str) -> Vec<PathBuf> {
    let (stem, ext) = file.rsplit_once('.').unwrap();
    let Ok(rd) = std::fs::read_dir(dir) else { return vec![] };
    rd.flatten().map(|e| e.path()).filter(|p| {
        let n = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
        n == file || n.strip_prefix(stem).and_then(|r| r.strip_suffix(&format!(".{ext}"))).map_or(false, |m| m.trim().starts_with('(') && m.ends_with(')') && m.trim()[1..m.trim().len() - 1].bytes().all(|b| b.is_ascii_digit()))
    }).collect()
}

impl Models {
    pub fn new(dir: PathBuf) -> Self {
        let _ = std::fs::create_dir_all(&dir);
        let seen = std::fs::read(dir.join("checked.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Models { dir, seen: Mutex::new(seen), busy: Mutex::new(None) }
    }
    fn good(&self, p: &Path, want: &str) -> bool {
        let Ok(m) = std::fs::metadata(p) else { return false };
        let key = p.to_path_buf();
        if let Some((len, ok)) = self.seen.lock().unwrap().get(&key) {
            if *len == m.len() {
                return *ok;
            }
        }
        let ok = sha(p).map(|h| h == want).unwrap_or(false);
        let mut s = self.seen.lock().unwrap();
        s.insert(key, (m.len(), ok));
        let _ = serde_json::to_vec(&*s).map(|b| std::fs::write(self.dir.join("checked.json"), b));
        ok
    }
    fn known(&self, p: &Path) -> Option<bool> {
        let len = std::fs::metadata(p).ok()?.len();
        self.seen.lock().unwrap().get(p).filter(|x| x.0 == len).map(|x| x.1)
    }
    pub fn path(&self, key: &str) -> Option<PathBuf> {
        let s = ALL.iter().find(|s| s.key == key)?;
        let p = self.dir.join(s.file);
        (p.is_file() && self.known(&p) == Some(true)).then_some(p)
    }
    pub fn status(&self) -> Vec<Status> {
        let busy = *self.busy.lock().unwrap();
        ALL.iter().map(|s| {
            let here = self.dir.join(s.file);
            let state = if busy == Some(s.key) {
                "checking"
            } else if here.is_file() {
                match self.known(&here) {
                    Some(true) => "ready",
                    Some(false) => "bad",
                    None => "found",
                }
            } else if downloads().iter().flat_map(|d| copies(d, s.file)).any(|p| self.known(&p) != Some(false)) {
                "found"
            } else {
                "missing"
            };
            Status { key: s.key, title: s.title, about: s.about, size: s.size, bytes: s.bytes, required: s.required, state }
        }).collect()
    }
    /// Check a finished download and put it in place.
    pub fn accept(&self, s: &Spec, part: &Path) -> bool {
        *self.busy.lock().unwrap() = Some(s.key);
        let ok = sha(part).map_or(false, |h| h == s.sha);
        let here = self.dir.join(s.file);
        let ok = ok && std::fs::rename(part, &here).is_ok();
        if ok {
            let mut seen = self.seen.lock().unwrap();
            seen.insert(here, (s.bytes, true));
            let _ = serde_json::to_vec(&*seen).map(|b| std::fs::write(self.dir.join("checked.json"), b));
        }
        *self.busy.lock().unwrap() = None;
        ok
    }
    /// Check whatever is new, and move finished downloads next to the app.
    pub fn collect(&self) {
        for s in ALL {
            let here = self.dir.join(s.file);
            if self.known(&here) == Some(true) {
                continue;
            }
            *self.busy.lock().unwrap() = Some(s.key);
            if !(here.is_file() && self.good(&here, s.sha)) {
                for p in downloads().iter().flat_map(|d| copies(d, s.file)).collect::<Vec<_>>() {
                    if !self.good(&p, s.sha) {
                        continue;
                    }
                    let tmp = here.with_extension("part");
                    let moved = std::fs::rename(&p, &tmp).is_ok() || std::fs::copy(&p, &tmp).is_ok();
                    if moved && std::fs::rename(&tmp, &here).is_ok() {
                        self.good(&here, s.sha);
                        break;
                    }
                }
            }
        }
        *self.busy.lock().unwrap() = None;
    }
}

/// Optional graphics card engine: a CrispASR Windows package with "vulkan" or "cuda" in its name.
pub fn gpu_package() -> Option<PathBuf> {
    downloads().iter().filter_map(|d| std::fs::read_dir(d).ok()).flat_map(|r| r.flatten()).map(|e| e.path()).find(|p| {
        let n = p.file_name().and_then(|n| n.to_str()).unwrap_or("").to_lowercase();
        n.starts_with("crispasr-") && (n.contains("vulkan") || n.contains("cuda")) && n.ends_with("win_amd64.whl")
    })
}
pub fn install_gpu(engine: &Path) -> Result<(), String> {
    let p = gpu_package().ok_or("The graphics card package was not found in Downloads.")?;
    let er = |e: String| format!("The graphics card package could not be installed: {e}");
    let mut z = zip::ZipArchive::new(std::fs::File::open(&p).map_err(|e| er(e.to_string()))?).map_err(|e| er(e.to_string()))?;
    let tmp = engine.join("gpu-new");
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).map_err(|e| er(e.to_string()))?;
    for i in 0..z.len() {
        let mut f = z.by_index(i).map_err(|e| er(e.to_string()))?;
        let leaf = f.name().rsplit('/').next().unwrap_or("").to_string();
        if leaf.to_lowercase().ends_with(".dll") && leaf != "whisper.dll" {
            let mut o = std::fs::File::create(tmp.join(&leaf)).map_err(|e| er(e.to_string()))?;
            std::io::copy(&mut f, &mut o).map_err(|e| er(e.to_string()))?;
        }
    }
    if !tmp.join("crispasr.dll").is_file() {
        return Err(er("it does not contain the engine".into()));
    }
    for n in ["msvcp140.dll", "vcruntime140.dll", "vcruntime140_1.dll", "vcomp140.dll"] {
        let _ = std::fs::copy(engine.join(n), tmp.join(n));
    }
    let dst = engine.join("gpu");
    let _ = std::fs::remove_dir_all(&dst);
    std::fs::rename(&tmp, &dst).map_err(|e| er(e.to_string()))
}
