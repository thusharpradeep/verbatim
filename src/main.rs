#![cfg_attr(windows, windows_subsystem = "windows")]
mod app;
mod assign;
mod deep;
#[cfg(feature = "dev")]
mod dev;
mod engine;
mod eta;
mod export;
mod fetch;
mod lan;
mod link;
mod media;
mod models;
mod pedal;
mod proof;
mod spell;
mod store;
mod voice;
#[cfg(windows)]
mod window;
mod word;
mod worker;
use std::path::{Path, PathBuf};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a.len() > 2 && a[1] == "--worker" {
        std::process::exit(worker::main(Path::new(&a[2])));
    }
    let home = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)).unwrap_or_else(|| PathBuf::from("."));
    if a.len() > 2 && a[1] == "--check" {
        std::process::exit(self_check(&home, Path::new(&a[2])));
    }
    let data = std::env::var_os("VERBATIM_DATA").map(PathBuf::from).or_else(|| std::env::var_os("LOCALAPPDATA").map(|p| PathBuf::from(p).join("Verbatim Studio"))).unwrap_or_else(|| home.join("data"));
    #[cfg(feature = "dev")]
    if a.len() > 1 && a[1] == "--serve" {
        return dev::run(home, data);
    }
    #[cfg(windows)]
    window::run(home, data);
    #[cfg(not(windows))]
    println!("Build with --features dev and run with --serve. {}", data.display());
}

/// `Verbatim.exe --check report.txt` writes whether each bundled part loads on this computer.
fn self_check(home: &Path, out: &Path) -> i32 {
    let e = home.join("engine");
    let (dll, ort, ff) = if cfg!(windows) { ("crispasr.dll", "onnxruntime.dll", "ffmpeg.exe") } else { ("libcrispasr.so", "libonnxruntime.so", "ffmpeg") };
    let speech = engine::Engine::load(&e.join(dll)).and_then(|x| x.backends()).map(|b| ["cohere_v2", "whisper"].iter().all(|n| b.split(',').any(|m| m.trim() == *n)));
    let voice = ort::init_from(e.join(ort).to_string_lossy().into_owned()).commit().map_err(|x| x.to_string());
    let media = media::quiet(std::process::Command::new(e.join(ff)).arg("-version")).output().map(|o| String::from_utf8_lossy(&o.stdout).lines().next().unwrap_or("").to_string());
    let deep = media::quiet(&mut std::process::Command::new(e.join(if cfg!(windows) { "deep.exe" } else { "deep" }))).status().map(|s| s.code() == Some(2));
    let ok = matches!(speech, Ok(true)) && voice.is_ok() && media.is_ok() && matches!(deep, Ok(true));
    let _ = std::fs::write(out, format!("speech {speech:?}\nvoice {voice:?}\nmedia {media:?}\ndeep {deep:?}\nok {ok}\n"));
    !ok as i32
}
