//! Pulls the sound out of any audio or video file with the bundled ffmpeg. Local files only.
use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::process::{Child, Command, Stdio};

pub const EXT: &[&str] = &["mp4", "mov", "mkv", "avi", "webm", "wmv", "m4v", "mpg", "mpeg", "ts", "mts", "m2ts", "3gp", "flv", "asf", "vob", "mp3", "wav", "m4a", "aac", "flac", "ogg", "opus", "wma", "aiff", "aif", "amr", "mka", "ac3", "g64x"];

pub fn quiet(c: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    c
}

/// Windows leaves child programs running when their parent is stopped. Tie them together, so the
/// memory is free as soon as the worker is gone.
pub fn tie_children() {
    #[cfg(windows)]
    unsafe {
        use std::ffi::c_void;
        #[link(name = "kernel32")]
        extern "system" {
            fn CreateJobObjectW(a: *const c_void, n: *const u16) -> *mut c_void;
            fn SetInformationJobObject(j: *mut c_void, k: i32, v: *const c_void, n: u32) -> i32;
            fn AssignProcessToJobObject(j: *mut c_void, p: *mut c_void) -> i32;
            fn GetCurrentProcess() -> *mut c_void;
        }
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        // JOBOBJECT_EXTENDED_LIMIT_INFORMATION; the flag word is 16 bytes in: kill on close.
        let mut v = [0u64; 18];
        v[2] = 0x2000;
        if !job.is_null() && SetInformationJobObject(job, 9, v.as_ptr().cast(), 144) != 0 {
            // The handle stays open on purpose: Windows closes it when this process ends.
            AssignProcessToJobObject(job, GetCurrentProcess());
        }
    }
}

/// No window, and lower priority so the computer stays usable.
pub fn background(c: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_4000);
    }
    c
}

pub struct Info {
    pub video: bool,
    pub ms: i64,
    pub streams: usize,
}

pub fn probe(ffmpeg: &Path, src: &Path) -> Result<Info, String> {
    let out = quiet(Command::new(ffmpeg).args(["-hide_banner", "-nostdin", "-protocol_whitelist", "file,pipe,crypto", "-i"]).arg(src)).output().map_err(|e| format!("The media reader could not start: {e}"))?;
    let log = String::from_utf8_lossy(&out.stderr);
    let streams = log.lines().filter(|l| l.trim_start().starts_with("Stream #") && l.contains("Audio:")).count();
    if streams == 0 {
        return Err(if log.contains("Video:") { "This video has no sound track, so there is nothing to transcribe.".into() } else { "This file could not be read. It may be damaged or in an unusual format.".into() });
    }
    let ms = log.lines().find_map(|l| l.trim_start().strip_prefix("Duration: ")).and_then(|l| {
        let t = l.split(',').next()?;
        let mut p = t.split(':');
        Some(((p.next()?.parse::<f64>().ok()? * 3600.0 + p.next()?.parse::<f64>().ok()? * 60.0 + p.next()?.parse::<f64>().ok()?) * 1000.0) as i64)
    }).unwrap_or(0);
    let video = log.lines().any(|l| l.trim_start().starts_with("Stream #") && l.contains("Video:") && !l.contains("attached pic"));
    Ok(Info { ms, streams, video })
}

/// Writes a 16 kHz mono WAV for recognition and an AAC copy for listening, in one pass.
/// `first_pts=0` keeps the clock in step with the video when the sound starts late.
pub fn extract(ffmpeg: &Path, src: &Path, wav: &Path, listen: &Path, info: &Info, hold: impl Fn(Child) -> std::sync::Arc<std::sync::Mutex<Child>>, mut tick: impl FnMut(f32)) -> Result<(), String> {
    let mut graph = String::new();
    if info.streams > 1 {
        for i in 0..info.streams {
            graph += &format!("[0:a:{i}]aresample=async=1:first_pts=0[s{i}];");
        }
        for i in 0..info.streams {
            graph += &format!("[s{i}]");
        }
        graph += &format!("amix=inputs={}:duration=longest,asplit=2[x][y]", info.streams);
    } else {
        graph += "[0:a:0]aresample=async=1:first_pts=0,asplit=2[x][y]";
    }
    let mut c = Command::new(ffmpeg);
    c.args(["-hide_banner", "-nostdin", "-v", "error", "-y", "-progress", "pipe:1", "-protocol_whitelist", "file,pipe,crypto", "-i"]).arg(src)
        .args(["-filter_complex", &graph])
        .args(["-map", "[x]", "-ar", "16000", "-ac", "1", "-c:a", "pcm_s16le", "-rf64", "auto", "-f", "wav"]).arg(wav)
        .args(["-map", "[y]", "-ar", "44100", "-ac", "1", "-c:a", "aac", "-aac_coder", "fast", "-b:a", "112k", "-movflags", "+faststart", "-f", "mp4"]).arg(listen)
        .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = quiet(&mut c).spawn().map_err(|e| format!("The media reader could not start: {e}"))?;
    let out = BufReader::new(child.stdout.take().unwrap());
    let mut err = child.stderr.take().unwrap();
    let errs = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = err.read_to_string(&mut s);
        s
    });
    let child = hold(child);
    for l in out.lines().map_while(Result::ok) {
        if let Some(us) = l.strip_prefix("out_time_us=").and_then(|x| x.parse::<f32>().ok()) {
            if info.ms > 0 {
                tick((us / 1000.0 / info.ms as f32).clamp(0.0, 1.0))
            }
        }
    }
    let ok = child.lock().unwrap().wait().map(|s| s.success()).unwrap_or(false);
    let log = errs.join().unwrap_or_default();
    if !ok {
        return Err(format!("The sound could not be read from this file.\n{}", log.lines().last().unwrap_or("")));
    }
    Ok(())
}

/// A small copy of the picture for formats the window cannot show, such as HEVC or AVI.
pub fn preview(ffmpeg: &Path, src: &Path, out: &Path, ms: i64, hold: impl Fn(Child) -> std::sync::Arc<std::sync::Mutex<Child>>, mut tick: impl FnMut(f32)) -> Result<(), String> {
    let tmp = out.with_extension("part.mp4");
    let mut c = Command::new(ffmpeg);
    c.args(["-hide_banner", "-nostdin", "-v", "error", "-y", "-progress", "pipe:1", "-protocol_whitelist", "file,pipe,crypto", "-i"]).arg(src)
        .args(["-map", "0:v:0", "-an", "-sn", "-vf", "scale=w='min(960,iw)':h=-2,format=yuv420p", "-c:v", "libx264", "-preset", "ultrafast", "-crf", "27", "-g", "30", "-movflags", "+faststart"]).arg(&tmp)
        .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    let mut child = quiet(&mut c).spawn().map_err(|e| e.to_string())?;
    let o = BufReader::new(child.stdout.take().unwrap());
    let child = hold(child);
    for l in o.lines().map_while(Result::ok) {
        if let Some(us) = l.strip_prefix("out_time_us=").and_then(|x| x.parse::<f32>().ok()) {
            tick((us / 1000.0 / ms.max(1) as f32).clamp(0.0, 1.0))
        }
    }
    let ok = child.lock().unwrap().wait().map(|s| s.success()).unwrap_or(false);
    if !ok {
        let _ = std::fs::remove_file(&tmp);
        return Err("The picture could not be prepared for this video. The sound still works.".into());
    }
    std::fs::rename(&tmp, out).map_err(|e| e.to_string())
}

pub fn read_wav(path: &Path) -> Result<Vec<f32>, String> {
    let b = std::fs::read(path).map_err(|e| format!("The extracted sound could not be opened: {e}"))?;
    let i = b.windows(4).take(4096).position(|w| w == b"data").ok_or("The extracted sound is damaged")? + 8;
    Ok(b[i..].chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0).collect())
}

/// Loudness for the waveform: `n` values from 0 to 1.
pub fn peaks(pcm: &[f32], n: usize) -> Vec<f32> {
    if pcm.is_empty() {
        return vec![];
    }
    let n = n.min(pcm.len());
    let v: Vec<f32> = (0..n).map(|i| {
        let s = &pcm[i * pcm.len() / n..((i + 1) * pcm.len() / n).max(i * pcm.len() / n + 1)];
        (s.iter().map(|x| x * x).sum::<f32>() / s.len() as f32).sqrt()
    }).collect();
    let mut o = v.clone();
    o.sort_by(f32::total_cmp);
    let top = o[(n - 1) * 97 / 100].max(1e-3);
    v.iter().map(|x| ((x / top).min(1.0).sqrt() * 100.0).round() / 100.0).collect()
}
