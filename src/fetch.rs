//! Downloads the speech files. (`update.rs` is the only other use of the internet.) Only when the user asks, only from the fixed
//! addresses in `models::ALL`, with the curl that is part of Windows. Every file must match its
//! SHA-256 before it is used. Interrupted downloads carry on where they stopped.
use crate::media;
use crate::models::{self, Models, Spec};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Serialize, Clone, Default)]
pub struct State {
    pub running: bool,
    /// The file being downloaded, and how many bytes of it are here.
    pub key: String,
    pub done: u64,
    pub total: u64,
    /// Everything still to come after this file.
    pub rest: u64,
    /// Bytes per second.
    pub speed: u64,
    pub problem: String,
}
#[derive(Default)]
pub struct Fetch {
    state: Mutex<State>,
    child: Mutex<Option<Child>>,
    stop: std::sync::atomic::AtomicBool,
}

pub fn curl() -> PathBuf {
    if let Some(p) = std::env::var_os("VERBATIM_CURL").filter(|_| cfg!(any(feature = "dev", test))) {
        return p.into();
    }
    // The full path: a curl.exe lying next to the app must not be picked up.
    std::env::var_os("SystemRoot").map(|r| PathBuf::from(r).join("System32").join("curl.exe")).filter(|p| p.is_file()).unwrap_or_else(|| "curl".into())
}
/// The size in a folder listing lags behind while a file is being written; the open file is right.
fn size(p: &Path) -> u64 {
    std::fs::File::open(p).and_then(|f| f.metadata()).map_or(0, |m| m.len())
}

impl Fetch {
    pub fn state(&self) -> State {
        self.state.lock().unwrap().clone()
    }
    pub fn stop(&self) {
        self.stop.store(true, std::sync::atomic::Ordering::SeqCst);
        if let Some(c) = self.child.lock().unwrap().as_mut() {
            let _ = c.kill();
        }
    }
    fn stopped(&self) -> bool {
        self.stop.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// Get what is missing: the needed files, or all of them.
    pub fn start(self: &Arc<Self>, models: Arc<Models>, all: bool) {
        {
            let mut s = self.state.lock().unwrap();
            if s.running {
                return;
            }
            *s = State { running: true, ..Default::default() };
        }
        self.stop.store(false, std::sync::atomic::Ordering::SeqCst);
        let me = self.clone();
        std::thread::spawn(move || {
            let r = me.run(&models, all);
            let mut s = me.state.lock().unwrap();
            s.running = false;
            s.key.clear();
            if let (Err(e), false) = (r, me.stopped()) {
                s.problem = e;
            }
        });
    }

    fn run(&self, models: &Models, all: bool) -> Result<(), String> {
        // Files that are already in Downloads need not come again.
        models.collect();
        let want: Vec<&Spec> = models::ALL.iter().filter(|s| (all || s.required) && models.path(s.key).is_none()).collect();
        let part = |s: &Spec| models.dir.join(format!("{}.download", s.file));
        let left: u64 = want.iter().map(|s| s.bytes.saturating_sub(size(&part(s)))).sum();
        if let Some(free) = models::free_disk(&models.dir).filter(|f| *f < left + (500 << 20)) {
            return Err(format!("There is not enough space on this drive. {:.1} GB is needed and {:.1} GB is free.", (left + (500 << 20)) as f64 / 1e9, free as f64 / 1e9));
        }
        for (i, s) in want.iter().enumerate() {
            let rest = want[i + 1..].iter().map(|s| s.bytes.saturating_sub(size(&part(s)))).sum();
            self.one(models, s, &part(s), rest)?;
        }
        Ok(())
    }

    fn one(&self, models: &Models, s: &Spec, part: &Path, rest: u64) -> Result<(), String> {
        let mut tries = 0;
        let mut whole_again = false;
        loop {
            if self.stopped() {
                return Ok(());
            }
            let before = size(part);
            if before < s.bytes {
                *self.state.lock().unwrap() = State { running: true, key: s.key.into(), done: before, total: s.bytes, rest, ..Default::default() };
                let problem = self.pull(s, part)?;
                if self.stopped() {
                    return Ok(());
                }
                if size(part) < s.bytes {
                    // Any progress starts the count again: slow lines drop often.
                    tries = if size(part) > before { 1 } else { tries + 1 };
                    if tries > 5 {
                        return Err(format!("The download stopped. Check the internet connection and try again; it carries on from here. {problem}"));
                    }
                    for _ in 0..tries * 10 {
                        std::thread::sleep(Duration::from_millis(200));
                        if self.stopped() {
                            return Ok(());
                        }
                    }
                    continue;
                }
            }
            self.state.lock().unwrap().done = s.bytes;
            if models.accept(s, part) {
                return Ok(());
            }
            let _ = std::fs::remove_file(part);
            if whole_again {
                return Err(format!("“{}” arrived damaged twice, so it was not used. Try again later.", s.title));
            }
            whole_again = true;
        }
    }

    /// One run of curl. Gives its own words about what went wrong.
    fn pull(&self, s: &Spec, part: &Path) -> Result<String, String> {
        let mut c = Command::new(curl());
        c.args(["--fail", "--location", "--silent", "--show-error", "--proto", "=https", "--proto-redir", "=https", "--connect-timeout", "30", "--speed-limit", "500", "--speed-time", "60", "--max-filesize"]).arg(s.bytes.to_string()).args(["--continue-at", "-", "--output"]).arg(part).arg(s.url);
        #[cfg(any(feature = "dev", test))]
        if let Some(base) = std::env::var_os("VERBATIM_MIRROR") {
            c = Command::new(curl());
            c.args(["--fail", "--silent", "--show-error", "--limit-rate", "300k", "--continue-at", "-", "--output"]).arg(part).arg(format!("{}/{}", base.to_string_lossy(), s.file));
        }
        c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped());
        let mut child = media::quiet(&mut c).spawn().map_err(|e| format!("The download could not start: {e}"))?;
        let err = child.stderr.take();
        *self.child.lock().unwrap() = Some(child);
        let (mut t, mut last, mut speed) = (Instant::now(), size(part), 0f64);
        loop {
            std::thread::sleep(Duration::from_millis(400));
            let over = self.child.lock().unwrap().as_mut().map_or(true, |c| !matches!(c.try_wait(), Ok(None)));
            let now = size(part);
            let v = now.saturating_sub(last) as f64 / t.elapsed().as_secs_f64().max(0.01);
            speed = if speed == 0.0 { v } else { speed * 0.85 + v * 0.15 };
            (t, last) = (Instant::now(), now);
            {
                let mut s = self.state.lock().unwrap();
                s.done = now;
                s.speed = speed as u64;
            }
            if over {
                break;
            }
        }
        *self.child.lock().unwrap() = None;
        let mut m = String::new();
        if let Some(mut e) = err {
            let _ = std::io::Read::read_to_string(&mut e, &mut m);
        }
        Ok(m.lines().last().unwrap_or("").trim().to_string())
    }
}
