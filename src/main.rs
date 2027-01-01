#![cfg_attr(windows, windows_subsystem = "windows")]
mod app;
mod assign;
mod back;
mod deep;
#[cfg(feature = "dev")]
mod dev;
mod engine;
mod eta;
mod export;
mod fetch;
mod held;
mod keep;
mod lan;
mod link;
mod media;
mod models;
mod pedal;
mod proof;
mod short;
mod spell;
mod stops;
mod store;
mod style;
mod update;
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
    if a.len() > 2 && a[1] == "--stops" {
        std::process::exit(stops::answer(Path::new(&a[2])));
    }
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
    // Runs the voice library too, on a sentence with a full stop too many.
    let stops = stops::ask(&e.join(ort), &[["I", "was", "at", "the.", "Store", "when", "he", "came", "in", "there."].map(String::from).to_vec()]).map(|g| g[0][3].none > 0.9);
    let media = media::quiet(std::process::Command::new(e.join(ff)).arg("-version")).output().map(|o| String::from_utf8_lossy(&o.stdout).lines().next().unwrap_or("").to_string());
    let deep = media::quiet(&mut std::process::Command::new(e.join(if cfg!(windows) { "deep.exe" } else { "deep" }))).status().map(|s| s.code() == Some(2));
    // Only where a graphics card can be used, so it does not count for the result.
    let many = engine::Fast::path(&e.join("gpu").join(dll)).is_file();
    let ok = matches!(speech, Ok(true)) && matches!(stops, Ok(true)) && media.is_ok() && matches!(deep, Ok(true));
    let _ = std::fs::write(out, format!("speech {speech:?}\nfull stops {stops:?}\neight at once {many}\nmedia {media:?}\ndeep {deep:?}\nok {ok}\n"));
    !ok as i32
}
