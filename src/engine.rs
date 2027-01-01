//! Loads the CrispASR library and exposes the two things we need from it:
//! timed words from a speech model, and speaker turns from Nemotron 3.
use libloading::Library;
use std::ffi::{c_char, c_float, c_int, c_void, CStr, CString};
use std::path::Path;

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize, PartialEq)]
pub struct Word {
    pub t: String,
    pub s: i64,
    pub e: i64,
    pub p: f32,
}

#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize, PartialEq)]
pub struct Turn {
    pub s: i64,
    pub e: i64,
    pub spk: i32,
}

#[repr(C)]
struct OpenParams {
    abi_version: c_int,
    n_threads: c_int,
    use_gpu: c_int,
    verbosity: c_int,
    flash_attn: c_int,
    n_gpu_layers: c_int,
    reserved: [c_int; 6],
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct SegAbi {
    t0_cs: i64,
    t1_cs: i64,
    speaker: i32,
    _pad: i32,
}
#[repr(C)]
struct DiarOpts {
    method: i32,
    n_threads: i32,
    slice_t0_cs: i64,
    model_path: *const c_char,
    embedder_path: *const c_char,
    min_speakers: i32,
    max_speakers: i32,
    num_speakers: i32,
    _pad2: i32,
}
const SORTFORMER: i32 = 5;

type P = *mut c_void;
pub struct Engine {
    lib: Library,
}

fn cpath(p: &Path) -> Result<CString, String> {
    CString::new(p.to_string_lossy().as_bytes()).map_err(|e| e.to_string())
}

impl Engine {
    pub fn load(path: &Path) -> Result<Self, String> {
        #[cfg(windows)]
        let lib = unsafe {
            // LOAD_WITH_ALTERED_SEARCH_PATH: find the library's neighbours next to it.
            libloading::os::windows::Library::load_with_flags(path, 0x8).map(Library::from)
        };
        #[cfg(not(windows))]
        let lib = unsafe { Library::new(path) };
        lib.map(|lib| Engine { lib })
            .map_err(|e| format!("The speech engine could not be loaded: {e} ({})", path.display()))
    }

    unsafe fn f<T: Copy>(&self, name: &str) -> Result<T, String> {
        self.lib
            .get::<T>(name.as_bytes())
            .map(|s| *s)
            .map_err(|_| format!("The speech engine is missing {name}"))
    }

    pub fn backends(&self) -> Result<String, String> {
        unsafe {
            let f: unsafe extern "C" fn(*mut c_char, c_int) -> c_int = self.f("crispasr_session_available_backends")?;
            let mut b = vec![0u8; 8192];
            f(b.as_mut_ptr() as *mut c_char, b.len() as c_int);
            Ok(CStr::from_ptr(b.as_ptr() as *const c_char).to_string_lossy().into_owned())
        }
    }

    pub fn open(&self, model: &Path, threads: i32, gpu: bool) -> Result<Session<'_>, String> {
        let path = cpath(model)?;
        let params = OpenParams { abi_version: 2, n_threads: threads, use_gpu: gpu as c_int, verbosity: 0, flash_attn: 1, n_gpu_layers: -1, reserved: [0; 6] };
        unsafe {
            let f: unsafe extern "C" fn(*const c_char, *const c_char, *const OpenParams) -> P = self.f("crispasr_session_open_with_params")?;
            let h = f(path.as_ptr(), std::ptr::null(), &params);
            if h.is_null() {
                return Err(format!("The model could not be opened: {}", model.display()));
            }
            Ok(Session { eng: self, h })
        }
    }

    /// Speaker turns over the whole recording. Nemotron handles overlap, so turns may intersect.
    pub fn turns(&self, pcm: &[f32], model: &Path, threads: i32) -> Result<Vec<Turn>, String> {
        let path = cpath(model)?;
        let opts = DiarOpts { method: SORTFORMER, n_threads: threads, slice_t0_cs: 0, model_path: path.as_ptr(), embedder_path: std::ptr::null(), min_speakers: 0, max_speakers: 0, num_speakers: 0, _pad2: 0 };
        let mut segs = [SegAbi { t0_cs: 0, t1_cs: pcm.len() as i64 / 160, speaker: -1, _pad: 0 }];
        type F = unsafe extern "C" fn(*const c_float, *const c_float, i32, i32, *mut SegAbi, i32, *const DiarOpts, *mut SegAbi, i32, *mut i32) -> c_int;
        unsafe {
            let f: F = self.f("crispasr_diarize_segments_turns_abi")?;
            let mut cap = pcm.len() / 8000 + 64;
            for _ in 0..2 {
                let mut out = vec![SegAbi::default(); cap];
                let mut n = 0i32;
                let rc = f(pcm.as_ptr(), pcm.as_ptr(), pcm.len() as i32, 0, segs.as_mut_ptr(), 1, &opts, out.as_mut_ptr(), cap as i32, &mut n);
                if rc == 2 && n as usize > cap {
                    cap = n as usize;
                    continue;
                }
                if rc != 0 {
                    return Err(format!("Speaker detection failed (code {rc})"));
                }
                let mut v: Vec<Turn> = out[..(n.max(0) as usize).min(cap)].iter().map(|t| Turn { s: t.t0_cs * 10, e: t.t1_cs * 10, spk: t.speaker }).filter(|t| t.e > t.s && t.spk >= 0).collect();
                v.sort_by_key(|t| (t.s, t.e));
                return Ok(v);
            }
            Err("Speaker detection returned too many turns".into())
        }
    }
}

pub struct Session<'a> {
    eng: &'a Engine,
    h: P,
}
impl Drop for Session<'_> {
    fn drop(&mut self) {
        unsafe {
            if let Ok(f) = self.eng.f::<unsafe extern "C" fn(P)>("crispasr_session_close") {
                f(self.h)
            }
        }
    }
}

impl Session<'_> {
    /// Transcribe one clip (under 30 s). Times come back relative to `offset` ms.
    pub fn words(&self, pcm: &[f32], lang: Option<&str>, offset: i64) -> Result<Vec<Word>, String> {
        let e = self.eng;
        let lang_c = lang.map(|l| CString::new(l).unwrap());
        unsafe {
            let run: unsafe extern "C" fn(P, *const c_float, c_int, *const c_char) -> P = e.f("crispasr_session_transcribe_lang")?;
            let res = run(self.h, pcm.as_ptr(), pcm.len() as c_int, lang_c.as_ref().map_or(std::ptr::null(), |c| c.as_ptr()));
            if res.is_null() {
                return Err("The speech model could not read this part of the recording".into());
            }
            type I1 = unsafe extern "C" fn(P) -> c_int;
            type I2 = unsafe extern "C" fn(P, c_int) -> c_int;
            type T2 = unsafe extern "C" fn(P, c_int) -> i64;
            type S2 = unsafe extern "C" fn(P, c_int) -> *const c_char;
            type T3 = unsafe extern "C" fn(P, c_int, c_int) -> i64;
            type S3 = unsafe extern "C" fn(P, c_int, c_int) -> *const c_char;
            type F3 = unsafe extern "C" fn(P, c_int, c_int) -> c_float;
            let nseg: I1 = e.f("crispasr_session_result_n_segments")?;
            let nword: I2 = e.f("crispasr_session_result_n_words")?;
            let (st0, st1): (T2, T2) = (e.f("crispasr_session_result_segment_t0")?, e.f("crispasr_session_result_segment_t1")?);
            let stext: S2 = e.f("crispasr_session_result_segment_text")?;
            let (wt0, wt1): (T3, T3) = (e.f("crispasr_session_result_word_t0")?, e.f("crispasr_session_result_word_t1")?);
            let wtext: S3 = e.f("crispasr_session_result_word_text")?;
            let wp: F3 = e.f("crispasr_session_result_word_p")?;
            let free: unsafe extern "C" fn(P) = e.f("crispasr_session_result_free")?;
            let txt = |p: *const c_char| if p.is_null() { String::new() } else { CStr::from_ptr(p).to_string_lossy().trim().to_string() };
            let clip = pcm.len() as i64 / 16;
            let mut out: Vec<Word> = vec![];
            for i in 0..nseg(res) {
                let (a, b) = ((st0(res, i) * 10).clamp(0, clip), (st1(res, i) * 10).clamp(0, clip));
                let n = nword(res, i);
                let mut seg: Vec<Word> = vec![];
                for j in 0..n {
                    let t = txt(wtext(res, i, j));
                    if t.is_empty() {
                        continue;
                    }
                    let p = wp(res, i, j);
                    seg.push(Word { t, s: wt0(res, i, j) * 10, e: wt1(res, i, j) * 10, p: if p < 0.0 { 1.0 } else { p } });
                }
                out.extend(finish(seg, &txt(stext(res, i)), a, if b > a { b } else { clip }));
            }
            free(res);
            for w in &mut out {
                w.s += offset;
                w.e += offset;
            }
            Ok(out)
        }
    }
}

/// The words of a stretch of sound, or its text when the model gave no words.
fn finish(mut seg: Vec<Word>, text: &str, a: i64, b: i64) -> Vec<Word> {
    if seg.is_empty() {
        seg = text.split_whitespace().map(|t| Word { t: t.into(), s: -10, e: -10, p: 1.0 }).collect();
    }
    fill_times(&mut seg, a, b);
    seg
}

/// Reads several clips in one go with the same model (`words/`), for graphics cards. What it gives for
/// a clip is what `Session::words` gives for it.
pub struct Fast {
    lib: Library,
    h: P,
}
/// As many clips as are decoded together.
pub const TOGETHER: usize = 8;
impl Fast {
    pub fn path(engine: &Path) -> std::path::PathBuf {
        engine.with_file_name(if cfg!(windows) { "words.dll" } else { "libwords.so" })
    }
    /// `engine` is the library `Engine::load` was given: both use the parts next to it.
    pub fn open(engine: &Path, model: &Path, threads: i32, gpu: bool) -> Result<Self, String> {
        let lib = Engine::load(&Self::path(engine))?.lib;
        let m = cpath(model)?;
        unsafe {
            let open: unsafe extern "C" fn(*const c_char, c_int, c_int) -> P = *lib.get(b"words_open").map_err(|e| e.to_string())?;
            let h = open(m.as_ptr(), threads, gpu as c_int);
            if h.is_null() {
                return Err(format!("The model could not be opened: {}", model.display()));
            }
            Ok(Fast { lib, h })
        }
    }
    fn call<T: Copy>(&self, name: &str) -> Result<T, String> {
        unsafe { self.lib.get::<T>(name.as_bytes()).map(|s| *s).map_err(|e| e.to_string()) }
    }
    fn lists(clips: &[Vec<f32>]) -> (Vec<*const c_float>, Vec<c_int>) {
        (clips.iter().map(|c| c.as_ptr()).collect(), clips.iter().map(|c| c.len() as c_int).collect())
    }
    /// A clip where the best word leads by less than this is decoded alone.
    pub fn near_tie(&self, v: f32) {
        if let Ok(f) = self.call::<unsafe extern "C" fn(P, c_float)>("words_near_tie") {
            unsafe { f(self.h, v) }
        }
    }
    /// How many clips were decoded alone because of that.
    pub fn alone(&self) -> i32 {
        self.call::<unsafe extern "C" fn(P) -> c_int>("words_alone").map_or(0, |f| unsafe { f(self.h) })
    }
    /// How much such a lead changes at most when these clips are decoded together.
    pub fn rounding(&self, clips: &[Vec<f32>], lang: Option<&str>) -> Option<f32> {
        let l = lang.map(|l| CString::new(l).unwrap());
        let (p, n) = Self::lists(clips);
        let f: unsafe extern "C" fn(P, *const *const c_float, *const c_int, c_int, *const c_char) -> c_float = self.call("words_rounding").ok()?;
        let v = unsafe { f(self.h, p.as_ptr(), n.as_ptr(), clips.len() as c_int, l.as_ref().map_or(std::ptr::null(), |c| c.as_ptr())) };
        (v >= 0.0).then_some(v)
    }
    /// The words of each clip, with times from its own start. `tick` hears how many were listened to.
    pub fn read(&self, clips: &[Vec<f32>], lang: Option<&str>, mut tick: &mut dyn FnMut(usize)) -> Result<Vec<Vec<Word>>, String> {
        type Tick<'a> = &'a mut dyn FnMut(usize);
        unsafe extern "C" fn on(ud: *mut c_void, n: c_int) {
            (*(ud as *mut Tick))(n as usize)
        }
        let l = lang.map(|l| CString::new(l).unwrap());
        let (p, n) = Self::lists(clips);
        let f: unsafe extern "C" fn(P, *const *const c_float, *const c_int, c_int, *const c_char, unsafe extern "C" fn(*mut c_void, c_int), *mut c_void) -> *mut c_char = self.call("words_read")?;
        let free: unsafe extern "C" fn(*mut c_char) = self.call("words_free")?;
        let all = unsafe {
            let r = f(self.h, p.as_ptr(), n.as_ptr(), clips.len() as c_int, l.as_ref().map_or(std::ptr::null(), |c| c.as_ptr()), on, &mut tick as *mut Tick as *mut c_void);
            if r.is_null() {
                return Err("The speech model could not read these parts together".into());
            }
            let s = CStr::from_ptr(r).to_string_lossy().into_owned();
            free(r);
            s
        };
        let out: Vec<Vec<Word>> = all.split_terminator('\u{1d}').zip(clips).map(|(c, pcm)| {
            let clip = pcm.len() as i64 / 16;
            let mut parts = c.split('\u{1e}');
            let text = parts.next().unwrap_or("").trim();
            let seg = parts.filter_map(|w| {
                let mut f = w.splitn(3, '\u{1f}');
                let (s, e) = (f.next()?.parse::<i64>().ok()?, f.next()?.parse::<i64>().ok()?);
                Some(Word { s: s * 10, e: e * 10, t: f.next()?.trim().to_string(), p: 1.0 })
            }).filter(|w| !w.t.is_empty()).collect();
            let end = (pcm.len() as i64 * 100 / 16000 * 10).min(clip);
            finish(seg, text, 0, if end > 0 { end } else { clip })
        }).collect();
        if out.len() == clips.len() { Ok(out) } else { Err("The speech model lost a part".into()) }
    }
}
impl Drop for Fast {
    fn drop(&mut self) {
        if let Ok(f) = self.call::<unsafe extern "C" fn(P)>("words_close") {
            unsafe { f(self.h) }
        }
    }
}

/// Words without a measured time are spread evenly between their neighbours; times never run backwards.
pub fn fill_times(seg: &mut [Word], a: i64, b: i64) {
    let n = seg.len();
    let mut i = 0;
    while i < n {
        if seg[i].s >= 0 && seg[i].e >= seg[i].s {
            i += 1;
            continue;
        }
        let mut j = i;
        while j < n && !(seg[j].s >= 0 && seg[j].e >= seg[j].s) {
            j += 1;
        }
        let lo = if i > 0 { seg[i - 1].e } else { a };
        let hi = if j < n { seg[j].s } else { b.max(lo) };
        let step = (hi - lo).max(0) / (j - i) as i64;
        for (k, w) in seg[i..j].iter_mut().enumerate() {
            w.s = lo + step * k as i64;
            w.e = w.s + step;
        }
        i = j;
    }
    let mut last = i64::MIN;
    for k in 0..n {
        seg[k].s = seg[k].s.max(last);
        // Some models report a start only: let the word run up to the next one.
        if seg[k].e < seg[k].s + 60 {
            let next = if k + 1 < n { seg[k + 1].s } else { b };
            seg[k].e = (seg[k].s + 350).min(next).max(seg[k].s + 20);
        }
        last = seg[k].s;
    }
}
