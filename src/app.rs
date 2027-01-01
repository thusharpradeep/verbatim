//! Everything the interface can ask for. One handler serves the app window and the test server.
use crate::assign::Row;
use crate::deep::{self, Found};
use crate::engine::Turn;
use crate::fetch::Fetch;
use crate::models::{self, Models};
use crate::store::{self, Doc, Settings, Speaker, Store};
use crate::worker::{Outcome, Task};
use crate::{export, media};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Instant;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// Languages Cohere Transcribe 2 was trained on; everything else goes to Whisper.
const COHERE: &[&str] = &["en", "fr", "de", "it", "es", "pt", "el", "nl", "pl", "zh", "ja", "ko", "vi", "ar"];

pub trait Shell: Send + Sync {
    fn pick(&self, word: bool) -> Option<PathBuf>;
    /// Word's list of shortcuts.
    fn pick_list(&self) -> Option<PathBuf>;
    fn save_as(&self, name: &str, ext: &str) -> Option<PathBuf>;
    fn open_url(&self, url: &str);
    fn reveal(&self, p: &Path);
    fn awake(&self, on: bool);
    /// Let laptops on the same network reach this program.
    fn admit(&self) -> R<()>;
}

/// Raised when `words/` or the way it is compared changes: every card is then compared again.
const FAST_PART: u32 = 1;
/// What came out when one clip at a time and several at once were compared on this card.
#[derive(Clone, Serialize, serde::Deserialize, Default, Debug)]
#[serde(default)]
pub struct FastWay {
    pub key: String,
    pub at: u64,
    /// The lead that counts as a close call. None: several at once is not used here.
    pub near: Option<f32>,
    /// Seconds for the same clips, one at a time and together.
    pub old: f64,
    pub new: f64,
    pub same: u32,
    pub of: u32,
    pub rounding: f32,
    pub alone: u32,
    pub why: String,
}

#[derive(Clone, Serialize, Default)]
pub struct Job {
    pub n: u64,
    pub id: String,
    pub name: String,
    pub kind: String,
    pub state: String,
    pub stage: String,
    pub p: f32,
    pub text: Vec<Value>,
    pub problem: String,
    /// What it does just now, in words, if that is not clear from the step.
    pub note: String,
    /// The other laptop that asked for it, if one did.
    pub by: String,
}

/// The deep check runs behind the transcript, one recording at a time.
#[derive(Default)]
struct Behind {
    queue: VecDeque<(String, String)>,
    id: String,
    stage: String,
    ms: i64,
    /// When this stage began, when the worker last spoke, and how much it has done since.
    since: Option<Instant>,
    beat: Option<Instant>,
    done: usize,
    problem: Option<(String, String)>,
    finished: Option<String>,
    child: Option<Arc<Mutex<Child>>>,
    /// Set when it must stop: true = put it back in the queue.
    halt: Option<bool>,
    stuck: bool,
}
impl Behind {
    fn enter(&mut self, stage: &str) {
        self.stage = stage.into();
        self.since = Some(Instant::now());
        self.beat = self.since;
        self.done = 0;
    }
    /// Silent for far longer than the slowest computer would need.
    fn silent(&self) -> bool {
        let limit = if self.stage == "speakers" { 180 + self.ms as u64 / 2000 } else { 600 };
        !self.id.is_empty() && self.beat.map_or(false, |b| b.elapsed().as_secs() > limit)
    }
}
thread_local! {
    /// Whether this thread does the job, and not just a request such as opening another transcript.
    static WORKS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
/// DiCoW and its working memory, with some room for everything else.
const DEEP_MB: u64 = 3500;

pub struct App {
    pub home: PathBuf,
    pub store: Store,
    pub models: Arc<Models>,
    fetch: Arc<Fetch>,
    pub update: Arc<crate::update::Update>,
    pub shell: Box<dyn Shell>,
    pub temp: PathBuf,
    sounds: PathBuf,
    plan: Mutex<Option<(Instant, crate::eta::Plan)>>,
    making: Mutex<()>,
    /// What sound is being made now and how far it is.
    made: Mutex<(String, f32)>,
    pub lan: crate::lan::Lan,
    pub keep: crate::keep::Keep,
    job: Mutex<Job>,
    child: Mutex<Option<Arc<Mutex<Child>>>>,
    cancelled: AtomicBool,
    exported: Mutex<Option<PathBuf>>,
    pub held: Mutex<Option<crate::held::Held>>,
    films: Mutex<HashMap<String, PathBuf>>,
    film_job: Mutex<Option<Arc<Mutex<Child>>>>,
    film_done: Mutex<f32>,
    behind: Mutex<Behind>,
}

pub struct Reply {
    pub status: u16,
    pub kind: &'static str,
    pub headers: Vec<(&'static str, String)>,
    pub body: Vec<u8>,
}
impl Reply {
    pub fn json(v: Value) -> Self {
        Reply { status: 200, kind: "application/json", headers: vec![], body: v.to_string().into_bytes() }
    }
    pub fn file(kind: &'static str, b: &[u8]) -> Self {
        Reply { status: 200, kind, headers: vec![], body: b.to_vec() }
    }
    pub fn missing() -> Self {
        Reply { status: 404, kind: "text/plain", headers: vec![], body: b"Not found".to_vec() }
    }
}

type R<T> = Result<T, String>;
const STOP: &str = "\u{0}cancelled";

/// British spelling everywhere, in suggestions too. Gives what was changed.
fn british(rows: &mut [Row]) -> Vec<(String, String)> {
    let mut all = vec![];
    for r in rows.iter_mut() {
        let n = crate::spell::words(r.words.iter_mut().map(|w| &mut w.t));
        if !n.is_empty() {
            r.text = crate::assign::join(&r.words);
        }
        all.extend(n);
        for a in r.alts.iter_mut().filter(|a| a.kind != "who") {
            for t in [&mut a.say, &mut a.or] {
                *t = t.split(' ').map(|w| crate::spell::uk(w).unwrap_or(w.into())).collect::<Vec<_>>().join(" ");
            }
        }
    }
    all
}

impl App {
    pub fn new(home: PathBuf, data: PathBuf, shell: Box<dyn Shell>) -> Arc<Self> {
        let temp = std::env::temp_dir().join("Verbatim-audio");
        let _ = std::fs::remove_dir_all(&temp);
        let _ = std::fs::create_dir_all(&temp);
        let sounds = data.join("sound");
        let _ = std::fs::create_dir_all(&sounds);
        let a = Arc::new(App { sounds, plan: Default::default(), making: Default::default(), made: Default::default(), models: Arc::new(Models::new(home.join("models"))), fetch: Default::default(), update: Default::default(), store: Store::new(data), home, shell, temp, lan: Default::default(), keep: Default::default(), job: Default::default(), child: Default::default(), cancelled: AtomicBool::new(false), exported: Default::default(), held: Default::default(), films: Default::default(), film_job: Default::default(), film_done: Default::default(), behind: Default::default() });
        a.tidy_sound();
        a.tidy_received();
        a.lan_start();
        let b = a.clone();
        a.update.watch(a.home.clone(), a.store.dir.clone(), move || !b.updates_off());
        let b = a.clone();
        std::thread::spawn(move || {
            b.store.draw_missing();
            b.look_for_card();
            b.models.collect();
        });
        let b = a.clone();
        std::thread::spawn(move || loop {
            std::thread::sleep(std::time::Duration::from_millis(600));
            b.deep_turn();
        });
        let b = a.clone();
        std::thread::spawn(move || loop {
            std::thread::sleep(std::time::Duration::from_secs(5));
            let mut w = b.behind.lock().unwrap();
            if !w.stuck && w.silent() {
                w.stuck = true;
                if let Some(c) = &w.child {
                    let _ = c.lock().map(|mut c| c.kill());
                }
            }
        });
        a
    }
    fn stop_film(&self) {
        if let Some(c) = self.film_job.lock().unwrap().take() {
            let _ = c.lock().map(|mut c| c.kill());
        }
    }
    pub fn close(&self) {
        self.stop();
        self.fetch.stop();
        self.update.stop();
        self.stop_film();
        self.halt(None, false);
        let _ = std::fs::remove_dir_all(&self.temp);
    }

    /// Put the new version in place now. The program ends a moment after the answer.
    pub fn update_now(self: &Arc<Self>) -> R<()> {
        let j = self.job.lock().unwrap();
        if j.state == "running" {
            return Err(format!("Verbatim is working on “{}”. Update when it is finished.", j.name));
        }
        drop(j);
        if !self.incoming().is_null() {
            return Err("The other laptop is sending a recording. Update when it is finished.".into());
        }
        self.update.install(&self.home, &self.store.dir)?;
        let a = self.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(400));
            a.close();
            std::process::exit(0);
        });
        Ok(())
    }

    /// Once per computer: without a separate graphics card, use the processor.
    fn look_for_card(&self) {
        let mut s = self.store.settings();
        if s.gpu_seen {
            return;
        }
        let out = media::quiet(Command::new(self.tool("deep-gpu")).arg("--cards").stdin(Stdio::null())).output();
        // An older helper does not know the question. Then nothing is changed.
        if out.as_ref().is_ok_and(|o| o.status.code() == Some(2)) {
            return;
        }
        let card = out.ok().and_then(|o| String::from_utf8_lossy(&o.stdout).lines().find_map(|l| l.trim().strip_prefix("@@").and_then(|x| serde_json::from_str::<Value>(x).ok()))).and_then(|v| v["card"].as_str().map(String::from)).unwrap_or_default();
        self.log(&format!("graphics card: {}", if card.is_empty() { "none that helps" } else { &card }));
        s.gpu_seen = true;
        if card.is_empty() {
            s.gpu = false;
            s.deep_gpu = false;
        }
        let _ = self.store.set_settings(&s);
    }

    /// Times and steps, for finding faults. Never names or words.
    fn log(&self, line: &str) {
        use std::io::Write;
        let p = self.home.join("log.txt");
        let big = std::fs::metadata(&p).map_or(false, |m| m.len() > 200_000);
        let t = store::now();
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).write(true).append(!big).truncate(big).open(p) {
            let _ = writeln!(f, "{:02}:{:02}:{:02} UTC  {line}\r", t / 3600 % 24, t / 60 % 60, t % 60);
        }
    }

    fn tool(&self, name: &str) -> PathBuf {
        let p = self.home.join("engine").join(if cfg!(windows) { format!("{name}.exe") } else { name.into() });
        if p.is_file() { p } else { name.into() }
    }
    fn ort(&self) -> PathBuf {
        self.home.join("engine").join(if cfg!(windows) { "onnxruntime.dll" } else { "libonnxruntime.so" })
    }
    fn engine(&self, gpu: bool) -> PathBuf {
        let d = self.home.join("engine");
        match (cfg!(windows), gpu) {
            (true, true) => d.join("gpu").join("crispasr.dll"),
            (true, false) => d.join("crispasr.dll"),
            _ => d.join("libcrispasr.so"),
        }
    }
    pub fn sound(&self, id: &str, what: &str) -> PathBuf {
        self.sounds.join(format!("{id}.{what}"))
    }

    pub fn state(&self) -> Value {
        json!({
            "models": self.models.status(),
            "local": self.lan_state(false),
            "fetch": self.fetch.state(),
            // Started by the installer, which already said what will be downloaded.
            "first": std::env::args().any(|a| a == "--first"),
            "gpu": if self.engine(true).is_file() && cfg!(windows) { "ready" } else if models::gpu_package().is_some() { "found" } else { "missing" },
            "settings": self.store.settings(),
            "deep_blocked": self.deep_blocked(),
            "deep_gpu_here": self.tool("deep-gpu").is_file(),
            "fast": self.fast_state(),
            "recent": self.store.list(),
            "exts": media::EXT,
            "style": crate::style::VERSION,
            "version": crate::update::version(),
        })
    }

    fn set(&self, f: impl FnOnce(&mut Job)) {
        f(&mut self.job.lock().unwrap())
    }
    fn plan(&self, f: impl FnOnce(&mut crate::eta::Plan, f64)) {
        if let Some((t, p)) = self.plan.lock().unwrap().as_mut() {
            f(p, t.elapsed().as_secs_f64())
        }
    }
    fn plan_sound(&self, ms: i64) {
        if WORKS.get() && ms > 0 {
            self.plan(|p, _| p.sound(ms as f64 / 1000.0));
        }
    }
    /// What this card's driver is, as far as its files tell. A new one is compared again.
    fn driver() -> String {
        let d = std::env::var_os("SystemRoot").map(|r| PathBuf::from(r).join("System32")).unwrap_or_default();
        ["nvapi64.dll", "atiadlxx.dll", "vulkan-1.dll"].iter().filter_map(|f| {
            let m = std::fs::metadata(d.join(f)).ok()?;
            let t = m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
            Some(format!("{f} {} {t}", m.len()))
        }).collect::<Vec<_>>().join(", ")
    }
    fn fast_key() -> String {
        format!("{FAST_PART}, {}", Self::driver())
    }
    /// Several clips at once on the card: the lead that counts as a close call, 0 when the two ways were
    /// not compared yet, or None when it is not used.
    fn fast_way(&self) -> Option<f32> {
        if !self.store.settings().gpu || !crate::engine::Fast::path(&self.engine(true)).is_file() {
            return None;
        }
        match self.fast_was() {
            Some(f) if f.key == Self::fast_key() && store::now() < f.at + 90 * 86_400 => f.near,
            _ => Some(0.0),
        }
    }
    fn fast_state(&self) -> Value {
        let here = crate::engine::Fast::path(&self.engine(true)).is_file();
        let now = self.fast_was().filter(|f| f.key == Self::fast_key());
        json!({"here": here && self.models.path("words").is_some(), "was": now})
    }
    /// A message of the worker about the two ways.
    fn fast_seen(&self, v: &Value) {
        let n = |k: &str| v[k].as_f64().unwrap_or(0.0);
        let f = FastWay { key: Self::fast_key(), at: store::now(), near: v["near"].as_f64().map(|x| x as f32), old: n("old"), new: n("new"), same: n("same") as u32, of: n("of") as u32, rounding: n("rounding") as f32, alone: n("alone") as u32, why: v["why"].as_str().unwrap_or("").into() };
        self.log(&format!("eight at once: {} of {} the same, one by one {:.1} s, together {:.1} s, {} close calls, rounding {:.4}, {}", f.same, f.of, f.old, f.new, f.alone, f.rounding, if f.near.is_some() { "used" } else { "not used" }));
        if !f.why.is_empty() {
            self.log(&format!("because: {}", f.why));
        }
        let _ = self.local(|l| l.fast = Some(f));
        self.set(|j| j.note.clear());
    }

    /// Which steps are ahead, so that the time they take can be told.
    fn expect(&self, language: &str, steps: &[&str]) {
        let gpu = self.store.settings().gpu && self.engine(true).is_file();
        let steps: Vec<_> = steps.iter().filter(|s| match **s {
            "check" | "second" => self.models.path("check").is_some(),
            "voices" => self.models.path("voices").is_some(),
            _ => true,
        }).map(|s| (*s, self.rate_key(s, gpu, language, gpu && COHERE.contains(&language) && self.fast_way().is_some_and(|n| n > 0.0)))).collect();
        // The first time, older transcripts tell how fast this computer is.
        let old = self.store.list().into_iter().filter(|m| !m.word && m.ms > 180_000).take(3).filter_map(|m| self.store.get(&m.id).ok()).find(|d| d.seconds > 5.0);
        let scale = old.map(|d| d.seconds as f64 / (d.ms as f64 / 1000.0) / crate::eta::Plan::whole());
        *self.plan.lock().unwrap() = Some((Instant::now(), crate::eta::Plan::new(&steps, self.store.rates(), scale)));
    }
    fn rate_key(&self, step: &str, gpu: bool, language: &str, fast: bool) -> String {
        let how = if gpu { "card" } else { "processor" };
        match step {
            "sound" => "sound".into(),
            "words" => format!("words/{how}{}/{}{}", if fast { "+" } else { "" }, if COHERE.contains(&language) { "cohere" } else { "whisper" }, if self.store.settings().check { 2 } else { 1 }),
            s => format!("{s}/{how}"),
        }
    }
    /// The job with the time each step and all of it still takes.
    fn job_view(&self) -> Value {
        let mut v = serde_json::to_value(&*self.job.lock().unwrap()).unwrap();
        if v["state"] == json!("running") {
            self.plan(|p, now| {
                let (steps, left) = p.view(now);
                v["steps"] = json!(steps.iter().map(|s| json!({"name": s.name, "state": s.state, "secs": s.secs})).collect::<Vec<_>>());
                v["left"] = json!(left);
                v["gone"] = json!(now);
            });
        }
        v
    }
    fn stage(&self, s: &str, p: f32) {
        self.set(|j| {
            j.stage = s.into();
            j.p = p
        });
        self.plan(|t, now| t.at(now, s, p as f64));
    }
    fn stop(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
        if let Some(c) = self.child.lock().unwrap().as_ref() {
            if let Ok(mut c) = c.try_lock() {
                let _ = c.kill();
            }
        }
    }
    fn check(&self) -> R<()> {
        if self.cancelled.load(Ordering::SeqCst) { Err(STOP.into()) } else { Ok(()) }
    }

    /// Stop the deep check if it is on `id` (or on anything, with None).
    fn halt(&self, id: Option<&str>, again: bool) {
        let mut b = self.behind.lock().unwrap();
        if !again {
            b.queue.retain(|q| id.map_or(false, |i| q.0 != i));
        }
        if b.id.is_empty() || id.map_or(false, |i| b.id != i) {
            return;
        }
        b.halt = Some(again);
        if let Some(c) = &b.child {
            let _ = c.lock().map(|mut c| c.kill());
        }
    }

    /// Why the deep check cannot run right now, if it cannot.
    fn deep_blocked(&self) -> Option<String> {
        if self.models.path("deep").is_none() {
            return Some("Add the deep check file below first.".into());
        }
        if self.models.path("speakers").is_none() {
            return Some("It needs the “Who is speaking” file.".into());
        }
        // While it runs it holds its own memory, so the free amount says nothing.
        if !self.behind.lock().unwrap().id.is_empty() {
            return None;
        }
        let free = models::free_mb();
        // On the graphics card the model is not in the computer's own memory.
        let card = self.store.settings().deep_gpu && self.tool("deep-gpu").is_file();
        let need = if card { 2000 } else { DEEP_MB };
        (free < need).then(|| format!("Needs {:.1} GB of free memory, and {:.1} GB is free. Close some programs.", need as f32 / 1000.0, free as f32 / 1024.0))
    }

    fn deep_turn(&self) {
        if self.job.lock().unwrap().state == "running" {
            return;
        }
        let (id, mode) = {
            let mut b = self.behind.lock().unwrap();
            let Some(q) = b.queue.pop_front() else { return };
            q
        };
        let r = match self.deep_blocked() {
            Some(why) => Err(why),
            None => {
                {
                    let mut b = self.behind.lock().unwrap();
                    b.id = id.clone();
                    b.enter("start");
                    b.halt = None;
                    b.stuck = false;
                    b.problem = None;
                    b.finished = None;
                }
                self.shell.awake(true);
                let r = self.deep_run(&id, &mode);
                self.shell.awake(false);
                r
            }
        };
        let mut b = self.behind.lock().unwrap();
        b.id.clear();
        b.child = None;
        let (halt, stuck) = (b.halt.take(), std::mem::take(&mut b.stuck));
        self.log(&format!("deep check ended: {}", match (&halt, &r) {
            (Some(true), _) => "stepped aside",
            (Some(false), _) => "stopped by the user",
            (None, Ok(_)) => "finished",
            (None, Err(e)) => if stuck { "no answer for too long" } else { e },
        }));
        match (halt, r) {
            // It may have finished at the very moment it was asked to step aside.
            (Some(true), _) if self.store.found(&id).is_some_and(|f| f.total > 0 && f.todo.is_empty()) => b.finished = Some(id),
            (Some(true), _) => b.queue.push_front((id, mode)),
            (Some(false), _) => {}
            (None, Ok(())) => b.finished = Some(id),
            (None, Err(_)) if stuck => b.problem = Some((id, "The deep check stopped answering, so it was ended.".into())),
            (None, Err(e)) => b.problem = Some((id, e)),
        }
    }

    fn deep_run(&self, id: &str, mode: &str) -> R<()> {
        let d = self.store.get(id)?;
        let wav = self.sound(id, "wav");
        if !wav.is_file() {
            return Err("Open the transcript first, so its sound is ready.".into());
        }
        // Carry on where an interrupted check stopped.
        let left = self.store.found(id).filter(|f| !f.todo.is_empty() && f.mode == mode);
        let turns = left.as_ref().map(|f| f.turns.clone()).or_else(|| self.store.turns(id));
        let cores = std::thread::available_parallelism().map_or(4, |n| n.get());
        let gpu = turns.is_none() && self.store.settings().gpu && self.engine(true).is_file();
        self.log(&format!("deep check starts: {} min, {mode}, speakers {}, {} waiting, {} MB free", d.ms / 60_000, if turns.is_some() { "known" } else if gpu { "on graphics card" } else { "on processor" }, left.as_ref().map_or(0, |f| f.todo.len()), models::free_mb()));
        self.behind.lock().unwrap().ms = d.ms;
        let mut t = Task {
            wav,
            engine: self.engine(gpu),
            main_model: self.models.path("deep").ok_or("The deep check file is missing.")?,
            diar_model: self.models.path("speakers"),
            language: d.language.clone(),
            threads: (cores / 2).clamp(2, 8) as i32,
            rows: Some(d.rows.clone()),
            deep: Some(mode.into()),
            deep_tool: self.tool("deep"),
            deep_gpu: Some(self.tool("deep-gpu")).filter(|p| self.store.settings().deep_gpu && p.is_file()),
            turns,
            todo: left.map(|f| f.todo.into()),
            ..Default::default()
        };
        let mut r = self.deep_spawn(id, mode, &t);
        let again = {
            let b = self.behind.lock().unwrap();
            gpu && r.is_err() && b.halt.is_none() && !b.stuck && b.stage == "speakers"
        };
        if again {
            self.log("speakers failed on the graphics card, trying the processor");
            t.engine = self.engine(false);
            r = self.deep_spawn(id, mode, &t);
        }
        r
    }

    fn deep_spawn(&self, id: &str, mode: &str, t: &Task) -> R<()> {
        self.spawn(&self.sound(id, "deeptask"), t, |c| {
            let mut b = self.behind.lock().unwrap();
            if b.halt.is_some() {
                let _ = c.lock().map(|mut c| c.kill());
            }
            b.child = Some(c);
        }, |v| {
            let mut b = self.behind.lock().unwrap();
            b.beat = Some(Instant::now());
            match v["t"].as_str() {
                Some("stage") => {
                    let s = v["stage"].as_str().unwrap_or("");
                    b.enter(s);
                    self.log(&format!("step: {s}"));
                }
                Some("note") => self.log(v["text"].as_str().unwrap_or("")),
                Some("turns") => {
                    if let Ok(x) = serde_json::from_value::<Vec<Turn>>(v["turns"].clone()) {
                        let _ = self.store.set_turns(id, &x);
                    }
                }
                Some("plan") => {
                    let turns: Vec<Turn> = serde_json::from_value(v["turns"].clone()).unwrap_or_default();
                    let todo: VecDeque<deep::Job> = serde_json::from_value(v["todo"].clone()).unwrap_or_default();
                    self.log(&format!("{} places to listen to", todo.len()));
                    // Lines found earlier and not decided on yet stay on offer.
                    let heard = self.store.found(id).filter(|f| f.turns == turns).map_or(vec![], |f| f.heard);
                    let _ = self.store.set_found(id, Some(&Found { turns, heard, total: todo.len(), todo, mode: mode.into() }));
                }
                Some("heard") => {
                    b.done += 1;
                    if let (Some(mut f), Ok(h)) = (self.store.found(id), serde_json::from_value(v["heard"].clone())) {
                        f.todo.pop_front();
                        f.heard.push(h);
                        if f.todo.len() % 10 == 0 {
                            self.log(&format!("{} of {} done", f.total - f.todo.len().min(f.total), f.total));
                        }
                        let _ = self.store.set_found(id, Some(&f));
                    }
                }
                _ => {}
            }
        })
    }

    /// What this computer is doing right now, for its own screen.
    pub fn now(&self) -> Value {
        let mut job = self.job_view();
        job["text"] = Value::Null;
        let (id, stage, since, done, waiting) = {
            let b = self.behind.lock().unwrap();
            (b.id.clone(), b.stage.clone(), b.since, b.done, b.queue.len())
        };
        let deep = (!id.is_empty()).then(|| {
            let (left, total) = self.store.found(&id).map_or((0, 0), |f| (f.todo.len(), f.total));
            let eta = (stage.starts_with("deep") && done > 1).then(|| since.map_or(0.0, |s| s.elapsed().as_secs_f32()) / done as f32 * left as f32);
            let name = self.store.list().into_iter().find(|m| m.id == id).map(|m| m.name);
            json!({"name": name, "stage": stage, "left": left, "total": total, "eta": eta, "waiting": waiting})
        });
        json!({"job": job, "deep": deep, "incoming": self.incoming()})
    }
    /// The same for the icon in the taskbar: nothing, unknown (-1) or a part of 100.
    pub fn bar(&self) -> Option<i64> {
        {
            let j = self.job_view();
            if j["state"] == json!("running") {
                // All of it if that is known, or this step.
                let p = j["left"].as_f64().zip(j["gone"].as_f64()).map(|(l, g)| g / (g + l).max(1.0)).or(j["p"].as_f64());
                return Some(p.map_or(-1, |p| if p < 0.0 { -1 } else { (p * 100.0) as i64 }));
            }
        }
        let b = self.behind.lock().unwrap();
        (!b.id.is_empty()).then_some(-1)
    }

    fn launch(self: &Arc<Self>, id: &str, name: &str, kind: &str, work: impl FnOnce(&Arc<App>) -> R<()> + Send + 'static) -> R<Value> {
        let mut j = self.job.lock().unwrap();
        if j.state == "running" {
            return Err("Verbatim is already working on a recording.".into());
        }
        let n = j.n + 1;
        *j = Job { n, id: id.into(), name: name.into(), kind: kind.into(), state: "running".into(), stage: "sound".into(), p: 0.0, by: crate::lan::asking(), ..Default::default() };
        drop(j);
        *self.plan.lock().unwrap() = None;
        // The main work goes first; the deep check picks up again afterwards.
        self.halt(None, true);
        self.cancelled.store(false, Ordering::SeqCst);
        let a = self.clone();
        std::thread::spawn(move || {
            a.shell.awake(true);
            WORKS.set(true);
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(&a))).unwrap_or(Err("Something unexpected went wrong.".into()));
            a.shell.awake(false);
            *a.child.lock().unwrap() = None;
            let plan = a.plan.lock().unwrap().take();
            if let (Ok(()), Some((t, mut p))) = (&r, plan) {
                let kind = a.job.lock().unwrap().kind.clone();
                a.log(&format!("{kind}: {}", p.told(t.elapsed().as_secs_f64())));
                a.store.set_rates(&p.learn(t.elapsed().as_secs_f64()));
            }
            a.set(|j| match r {
                Ok(()) => j.state = "done".into(),
                Err(_) if a.cancelled.load(Ordering::SeqCst) => j.state = "cancelled".into(),
                Err(e) => {
                    j.state = "error".into();
                    j.problem = e
                }
            });
        });
        Ok(json!({"job": n}))
    }

    pub fn sound_here(&self, id: &str, src: &str) -> R<Value> {
        let info = || serde_json::from_slice::<Value>(&std::fs::read(self.sound(id, "json")).map_err(|e| e.to_string())?).map_err(|e| e.to_string());
        // Playing needs no more than this.
        if self.sound(id, "m4a").is_file() {
            if let Ok(v) = info() {
                return Ok(v);
            }
        }
        self.cancelled.store(false, Ordering::SeqCst);
        self.prepare(id, Path::new(src))?;
        info()
    }
    /// Get the recording's sound ready, reusing it if this session already did.
    fn prepare(&self, id: &str, src: &Path) -> R<i64> {
        let ready = || -> Option<i64> {
            let v: Value = serde_json::from_slice(&std::fs::read(self.sound(id, "json")).ok()?).ok()?;
            (self.sound(id, "m4a").is_file() && self.sound(id, "wav").is_file()).then(|| v["ms"].as_i64())?
        };
        if let Some(ms) = ready() {
            self.plan_sound(ms);
            return Ok(ms);
        }
        // One at a time: whoever asks second waits, and then finds it done.
        let _one = self.making.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(ms) = ready() {
            return Ok(ms);
        }
        if !src.is_file() {
            return Err("The recording is no longer where it was. Put it back, or open it from its new place.".into());
        }
        let ff = self.tool("ffmpeg");
        let info = media::probe(&ff, src)?;
        self.plan_sound(info.ms);
        let (wav, listen) = (self.sound(id, "wav.part"), self.sound(id, "m4a.part"));
        *self.made.lock().unwrap() = (id.into(), 0.0);
        let r = media::extract(&ff, src, &wav, &listen, &info, |c| {
            let c = Arc::new(Mutex::new(c));
            *self.child.lock().unwrap() = Some(c.clone());
            c
        }, |p| {
            *self.made.lock().unwrap() = (id.into(), p);
            let mut on = false;
            self.set(|j| if WORKS.get() && j.stage == "sound" {
                j.p = p;
                on = j.state == "running"
            });
            if on {
                self.plan(|t, now| t.at(now, "sound", p as f64));
            }
        }).and_then(|_| self.check());
        self.made.lock().unwrap().0.clear();
        if let Err(e) = r {
            let _ = std::fs::remove_file(&wav);
            let _ = std::fs::remove_file(&listen);
            return Err(e);
        }
        let pcm = media::read_wav(&wav)?;
        let ms = pcm.len() as i64 / 16;
        let v = json!({"ms": ms, "video": info.video, "peaks": media::peaks(&pcm, 2400), "src": src});
        for (from, to) in [(&wav, "wav"), (&listen, "m4a")] {
            std::fs::rename(from, self.sound(id, to)).map_err(|e| e.to_string())?;
        }
        std::fs::write(self.sound(id, "json"), v.to_string()).map_err(|e| e.to_string())?;
        Ok(ms)
    }

    /// The sound of recent recordings is kept between starts, so that a long one plays at once.
    /// It goes when the transcript or the recording itself is gone, or when newer ones need the room.
    fn tidy_sound(&self) {
        let mut keep: Vec<(std::time::SystemTime, u64, String)> = vec![];
        let mut sizes: HashMap<String, (std::time::SystemTime, u64)> = HashMap::new();
        for f in std::fs::read_dir(&self.sounds).into_iter().flatten().flatten() {
            let (name, Ok(m)) = (f.file_name().to_string_lossy().into_owned(), f.metadata()) else { continue };
            let (id, kind) = name.split_once('.').unwrap_or((&name, ""));
            if kind == "mp4" || kind.ends_with("part") || !self.store.has(id) {
                let _ = std::fs::remove_file(f.path());
                continue;
            }
            let e = sizes.entry(id.into()).or_insert((std::time::UNIX_EPOCH, 0));
            *e = (e.0.max(m.modified().unwrap_or(std::time::UNIX_EPOCH)), e.1 + m.len());
        }
        for (id, (t, n)) in sizes {
            let src = std::fs::read(self.sound(&id, "json")).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()).and_then(|v| v["src"].as_str().map(PathBuf::from));
            // The sound of a transcript another laptop made may have no recording here.
            let copy = !self.sound(&id, "wav").is_file();
            if copy || src.is_some_and(|s| s.is_file()) { keep.push((t, n, id)) } else { self.drop_sound(&id) }
        }
        keep.sort_by(|a, b| b.0.cmp(&a.0));
        let mut sum = 0;
        for (i, (_, n, id)) in keep.into_iter().enumerate() {
            sum += n;
            if i >= 40 || sum > 6 << 30 {
                self.drop_sound(&id)
            }
        }
    }
    fn drop_sound(&self, id: &str) {
        for k in ["wav", "m4a", "json", "mp4"] {
            let _ = std::fs::remove_file(self.sound(id, k));
        }
    }

    fn work(self: &Arc<Self>, id: &str, language: &str, speakers: usize, rows: Option<Vec<Row>>) -> R<Outcome> {
        let s = self.store.settings();
        let need = |k: &str| self.models.path(k);
        let cohere = COHERE.contains(&language);
        let main = if rows.is_some() {
            PathBuf::new()
        } else if cohere {
            need("words").ok_or("The speech to text file is not set up yet. Open Settings to add it.")?
        } else {
            need("check").ok_or("This language needs the second listen file. Open Settings to add it.")?
        };
        let cores = std::thread::available_parallelism().map_or(4, |n| n.get());
        let mut t = Task {
            wav: self.sound(id, "wav"),
            out: self.sound(id, "result"),
            engine: PathBuf::new(),
            ort: self.ort(),
            main_model: main,
            check_model: if cohere && s.check { need("check") } else { None },
            reread: cohere && s.check,
            diar_model: need("speakers"),
            voice_model: need("voices"),
            language: language.into(),
            deep: None,
            deep_tool: PathBuf::new(),
            deep_gpu: None,
            turns: None,
            todo: None,
            clips: None,
            speakers,
            gpu: false,
            threads: (cores / 2).clamp(2, 8) as i32,
            rows,
            fast: None,
            speed: false,
        };
        let gpu = s.gpu && self.engine(true).is_file();
        let fast = if gpu && cohere && t.rows.is_none() { self.fast_way() } else { None };
        let mut ways = vec![(false, None)];
        if gpu {
            ways.insert(0, (true, None));
        }
        if fast.is_some() {
            ways.insert(0, (true, fast));
        }
        let (mut note, mut blame) = (None, None);
        for (g, f) in ways {
            (t.gpu, t.fast) = (g, f);
            t.engine = self.engine(g);
            self.plan(|p, _| ["words", "speakers", "check", "voices"].iter().for_each(|s| p.key(s, self.rate_key(s, g, language, f.is_some()))));
            match self.run_worker(id, &t) {
                Ok(()) => {
                    // One at a time worked where several at once did not.
                    if let (true, Some(why)) = (g, blame.take()) {
                        self.fast_seen(&json!({"near": null, "why": why}));
                    }
                    let mut o: Outcome = std::fs::read(&t.out).ok().and_then(|b| serde_json::from_slice(&b).ok()).ok_or("The finished transcript could not be read")?;
                    let _ = std::fs::remove_file(&t.out);
                    o.notes.extend(note);
                    return Ok(o);
                }
                Err(e) => {
                    self.check()?;
                    if !g {
                        return Err(e);
                    }
                    self.set(|j| {
                        j.text.clear();
                        j.note.clear();
                    });
                    if f.is_some() {
                        blame = Some(e);
                        continue;
                    }
                    note = Some(format!("The graphics card could not finish, so the processor was used instead. {e}"));
                }
            }
        }
        unreachable!()
    }

    /// The test recording both ways, to show what it saves on this card.
    fn speed(self: &Arc<Self>) -> R<Value> {
        if self.fast_way().is_none() && !self.fast_state()["here"].as_bool().unwrap_or(false) {
            return Err("This needs a graphics card and the speech to text file.".into());
        }
        let src = self.home.join("engine").join("speedtest.ogg");
        if !src.is_file() {
            return Err("The test recording is missing. Install Verbatim again.".into());
        }
        self.launch("speed", "Speed test", "speed", move |a| {
            a.stage("speed", -1.0);
            let (wav, listen) = (a.sound("speed", "wav"), a.sound("speed", "m4a"));
            let ff = a.tool("ffmpeg");
            let info = media::probe(&ff, &src)?;
            media::extract(&ff, &src, &wav, &listen, &info, |c| {
                let c = Arc::new(Mutex::new(c));
                *a.child.lock().unwrap() = Some(c.clone());
                c
            }, |_| ())?;
            let cores = std::thread::available_parallelism().map_or(4, |n| n.get());
            let t = Task { wav: wav.clone(), out: a.sound("speed", "result"), engine: a.engine(true), main_model: a.models.path("words").ok_or("The speech to text file is missing.")?, language: "en".into(), reread: true, threads: (cores / 2).clamp(2, 8) as i32, gpu: true, speed: true, ..Default::default() };
            let r = a.run_worker("speed", &t);
            for f in [&wav, &listen] {
                let _ = std::fs::remove_file(f);
            }
            if let (Err(e), Ok(())) = (&r, a.check()) {
                a.fast_seen(&json!({"near": null, "why": e}));
            }
            r
        })
    }

    fn run_worker(&self, id: &str, t: &Task) -> R<()> {
        self.check()?;
        let r = self.spawn(&self.sound(id, "task"), t, |c| {
            *self.child.lock().unwrap() = Some(c.clone());
            if self.check().is_err() {
                let _ = c.lock().unwrap().kill();
            }
        }, |v| match v["t"].as_str() {
            Some("stage") => self.stage(v["stage"].as_str().unwrap_or(""), v["p"].as_f64().unwrap_or(0.0) as f32),
            Some("trying") => self.set(|j| j.note = "Comparing once with a faster way. It is only used if every word is the same.".into()),
            Some("fast") => self.fast_seen(v),
            _ => self.set(|j| j.text.push(json!({"at": v["at"], "text": v["text"]}))),
        });
        self.check()?;
        r
    }

    /// Run this program again as a worker and pass on its messages.
    fn spawn(&self, file: &Path, t: &Task, hold: impl FnOnce(Arc<Mutex<Child>>), on: impl Fn(&Value)) -> R<()> {
        std::fs::write(file, serde_json::to_vec(t).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        #[cfg(feature = "dev")]
        let exe = std::env::var_os("VERBATIM_WORKER").map_or(exe, PathBuf::from);
        let mut c = Command::new(exe);
        c.arg("--worker").arg(file).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        if t.deep.is_some() { media::background(&mut c) } else { media::quiet(&mut c) };
        let mut child = c.spawn().map_err(|e| format!("The transcriber could not start: {e}"))?;
        let _alive = child.stdin.take();
        let out = BufReader::new(child.stdout.take().unwrap());
        let err = child.stderr.take().unwrap();
        let tail = std::thread::spawn(move || {
            let mut last: Vec<String> = vec![];
            for l in BufReader::new(err).split(b'\n').map_while(Result::ok) {
                last.push(String::from_utf8_lossy(&l).trim().to_string());
                if last.len() > 6 {
                    last.remove(0);
                }
            }
            last.join("\n")
        });
        let child = Arc::new(Mutex::new(child));
        hold(child.clone());
        let mut fail = None;
        for l in out.split(b'\n').map_while(Result::ok) {
            let l = String::from_utf8_lossy(&l).to_string();
            let Some(v) = l.trim().strip_prefix("@@").and_then(|x| serde_json::from_str::<Value>(x).ok()) else { continue };
            match v["t"].as_str() {
                Some("done") => {}
                Some("error") => fail = v["msg"].as_str().map(String::from),
                _ => on(&v),
            }
        }
        let ok = child.lock().unwrap().wait().map(|s| s.success()).unwrap_or(false);
        let _ = std::fs::remove_file(file);
        let log = tail.join().unwrap_or_default();
        match (ok, fail) {
            (true, _) => Ok(()),
            (_, Some(e)) => Err(e),
            _ => Err(format!("The transcriber stopped unexpectedly.\n{log}")),
        }
    }

    fn start(self: &Arc<Self>, b: &Value) -> R<Value> {
        // Again from the same recording, or a new file.
        let src = match b["of"].as_str() {
            Some(id) => PathBuf::from(self.store.get(id)?.src),
            None => PathBuf::from(b["path"].as_str().unwrap_or("")),
        };
        let ext = src.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
        if !media::EXT.contains(&ext.as_str()) {
            return Err("Choose an audio or video file. This type is not supported.".into());
        }
        let id = store::file_id(&src)?;
        if self.store.has(&id) && b["again"] != json!(true) {
            return Ok(json!({"open": id}));
        }
        let st = self.models.status();
        if st.iter().any(|m| m.required && m.state != "ready") {
            return Ok(json!({"setup": true}));
        }
        let name = src.file_stem().and_then(|s| s.to_str()).unwrap_or("Recording").to_string();
        let language = b["language"].as_str().unwrap_or("en").to_string();
        let speakers = b["speakers"].as_u64().unwrap_or(0).min(30) as usize;
        let (i, n) = (id.clone(), name.clone());
        self.launch(&id, &name, "transcribe", move |a| {
            a.expect(&language, &["sound", "words", "speakers", "check", "voices"]);
            a.transcribe(i, &src, n, language, speakers).map(|_| ())
        })
    }

    fn transcribe(self: &Arc<Self>, i: String, src: &Path, n: String, language: String, speakers: usize) -> R<Doc> {
        let ms = self.prepare(&i, src)?;
        let o = self.work(&i, &language, speakers, None)?;
        let turns = o.turns;
        let mut rows = o.rows;
        let st = self.store.settings();
        let spelled = if st.uk { british(&mut rows) } else { vec![] };
        let ort = self.ort();
        crate::style::apply(&mut rows, &language, &mut |w| crate::stops::ask(&ort, w));
        let mut d = Doc { id: i, src: src.to_string_lossy().into(), name: n, ms, created: store::now(), updated: 0, language, method: o.method, notes: o.notes, seconds: o.seconds, mixed: o.mixed, speakers: (1..=o.speakers).map(|k| Speaker { name: format!("Speaker {k}") }).collect(), rows, spelled, style: crate::style::VERSION, house: st.house, ..Default::default() };
        self.store.set_found(&d.id, None)?;
        self.store.set_turns(&d.id, &turns)?;
        self.store.put(&mut d)?;
        let mode = self.store.settings().deep;
        if mode != "off" && d.speakers.len() > 1 && self.models.path("deep").is_some() {
            self.behind.lock().unwrap().queue.push_back((d.id.clone(), mode));
        }
        Ok(d)
    }

    /// Check a Word transcript against a recording, or against a transcript made earlier.
    fn proof(self: &Arc<Self>, b: &Value) -> R<Value> {
        // Pasted text, or a file.
        let pasted = b["text"].as_str().filter(|t| !t.trim().is_empty());
        let file = PathBuf::from(b["word"].as_str().unwrap_or(""));
        let (bytes, plain) = match pasted {
            Some(t) => (crate::word::from_text(t), true),
            None => (crate::word::File::open(&file)?.0, file.extension().is_some_and(|e| e.eq_ignore_ascii_case("txt"))),
        };
        // Sent by the other laptop: it is in memory now and need not lie around.
        let from = b["word_from"].as_str().map(String::from);
        if from.is_some() && file.starts_with(self.temp.join("in")) {
            let _ = std::fs::remove_file(&file);
        }
        crate::word::File::read(bytes.clone())?;
        let st = self.store.settings();
        let fresh = plain || !st.template.is_empty() && b["template"] == json!(true);
        let old = b["id"].as_str().and_then(|i| self.store.get(i).ok());
        let src = old.as_ref().map_or_else(|| PathBuf::from(b["path"].as_str().unwrap_or("")), |d| PathBuf::from(&d.src));
        let ext = src.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
        if !media::EXT.contains(&ext.as_str()) {
            return Err("Choose an audio or video file as the recording.".into());
        }
        let id = old.as_ref().map_or_else(|| store::file_id(&src), |d| Ok(d.id.clone()))?;
        let ms = self.models.status();
        if !self.store.has(&id) && ms.iter().any(|m| m.required && m.state != "ready") {
            return Ok(json!({"setup": true}));
        }
        let pid = store::mix(&format!("{id}{fresh}"), &bytes);
        if self.store.has(&pid) && b["again"] != json!(true) {
            return Ok(json!({"open": pid}));
        }
        let title = || src.file_stem().and_then(|s| s.to_str()).unwrap_or("Recording").to_string();
        let name = if pasted.is_some() { format!("{} (checked)", title()) } else { file.file_stem().and_then(|s| s.to_str()).unwrap_or("Transcript").to_string() };
        let language = b["language"].as_str().unwrap_or("en").to_string();
        let speakers = b["speakers"].as_u64().unwrap_or(0).min(30) as usize;
        let (p, n, is_pasted) = (pid.clone(), name.clone(), pasted.is_some());
        self.launch(&pid, &name, "proof", move |a| {
            a.expect(&language, if a.store.has(&id) { &["sound", "match", "second"] } else { &["sound", "words", "speakers", "check", "voices", "match", "second"] });
            let mut heard = if a.store.has(&id) { a.store.get(&id)? } else {
                let title = src.file_stem().and_then(|s| s.to_str()).unwrap_or("Recording").to_string();
                a.transcribe(id.clone(), &src, title, language, speakers)?
            };
            // The sound is the same: use what is there.
            for k in ["wav", "m4a", "json"] {
                let (from, to) = (a.sound(&id, k), a.sound(&p, k));
                if from.is_file() && !to.is_file() {
                    let _ = std::fs::hard_link(&from, &to).or_else(|_| std::fs::copy(&from, &to).map(|_| ()));
                }
            }
            a.prepare(&p, &src)?;
            // Lines the deep check found count as heard; they are only ever offered.
            if let Some(f) = a.store.found(&id) {
                deep::merge(&mut heard.rows, &mut heard.speakers, &f);
            }
            crate::assign::soften(&mut heard.rows);
            let how = crate::proof::How { strict: st.strict, voices: fresh, marks: st.houses.clone() };
            a.stage("match", 0.0);
            let f = crate::word::File::read(bytes.clone())?;
            let draft = crate::proof::compare(&f, &heard, &how)?;
            let clips: Vec<(i64, i64)> = draft.hunks.iter().map(|h| ((h.s - 1900).max(0), (h.e.min(h.s + 20_000) + 1900).min(heard.ms))).collect();
            let mut notes = vec![];
            let got = match a.models.path("check") {
                Some(m) if !clips.is_empty() => a.relisten(&p, &heard.language, m, clips)?,
                Some(_) => vec![],
                None => {
                    notes.push("Without the second listen file, Verbatim asks about every difference instead of correcting small ones.".into());
                    vec![]
                }
            };
            let (mut rows, speakers) = crate::proof::decide(draft, &got, &how);
            let spelled = if st.uk { british(&mut rows) } else { vec![] };
            let ort = a.ort();
            crate::style::apply(&mut rows, &heard.language, &mut |w| crate::stops::ask(&ort, w));
            let parts = if fresh { vec![] } else { rows.iter().filter_map(|r| r.p.map(|p| p as u32)).collect() };
            let mut d = Doc { id: p, src: heard.src, name: n, ms: heard.ms, created: store::now(), language: heard.language, method: heard.method, notes, speakers, rows, word: Some(if is_pasted { "(pasted text)".into() } else { from.unwrap_or_else(|| file.to_string_lossy().into()) }), parts, fresh, spelled, style: crate::style::VERSION, house: st.house.clone(), ..Default::default() };
            a.store.set_word(&d.id, &bytes)?;
            a.store.put(&mut d)
        })
    }

    fn relisten(self: &Arc<Self>, id: &str, language: &str, model: PathBuf, clips: Vec<(i64, i64)>) -> R<Vec<Vec<crate::engine::Word>>> {
        let cores = std::thread::available_parallelism().map_or(4, |n| n.get());
        let mut t = Task { wav: self.sound(id, "wav"), out: self.sound(id, "second"), check_model: Some(model), language: language.into(), threads: (cores / 2).clamp(2, 8) as i32, clips: Some(clips), ..Default::default() };
        let gpu = self.store.settings().gpu && self.engine(true).is_file();
        let secs: i64 = t.clips.iter().flatten().map(|c| c.1 - c.0).sum();
        self.plan(|p, _| p.units("second", secs as f64 / 1000.0));
        let mut r = Ok(());
        for g in if gpu { vec![true, false] } else { vec![false] } {
            t.gpu = g;
            t.engine = self.engine(g);
            self.plan(|p, _| p.key("second", self.rate_key("second", g, language, false)));
            r = self.run_worker(id, &t);
            self.check()?;
            if r.is_ok() {
                break;
            }
        }
        r?;
        let v = std::fs::read(&t.out).ok().and_then(|b| serde_json::from_slice(&b).ok()).ok_or("The second listen could not be read.".to_string());
        let _ = std::fs::remove_file(&t.out);
        v
    }

    /// The template in use, its lines, and how a question and an answer come out.
    fn template(&self) -> R<Value> {
        let s = self.store.settings();
        if s.template.is_empty() {
            return Ok(json!({"name": ""}));
        }
        self.shown(&s.template, self.store.template()?, s.plan.as_ref())
    }
    fn shown(&self, name: &str, b: Vec<u8>, plan: Option<&crate::word::Plan>) -> R<Value> {
        let f = crate::word::File::template(b)?;
        let show = plan.and_then(|p| {
            let row = |spk, text: &str| Row { spk, text: text.into(), ..Default::default() };
            let d = Doc { rows: vec![row(0, "Are you ready?"), row(1, "Yes, I am.")], speakers: ["QUESTION", "NAME"].map(|n| Speaker { name: n.into() }).to_vec(), ..Default::default() };
            let b = f.fill(p, &d, &self.store.settings().house("")).ok()?;
            Some(crate::word::File::read(b).ok()?.lines().into_iter().map(|l| l.1).collect::<Vec<_>>())
        });
        Ok(json!({"name": name, "lines": f.lines(), "plan": plan, "result": show}))
    }

    /// The template of one transcript: look, choose (`pick`), say where the text goes, or give it up.
    /// It is kept on the laptop the Word file is saved on.
    pub fn form(&self, what: &str, b: &Value) -> R<Value> {
        let id = b["id"].as_str().unwrap_or("");
        match what {
            "form-pick" => {
                let Some(p) = self.shell.pick(true) else { return Ok(json!({"cancelled": true})) };
                let (bytes, f) = crate::word::File::open(&p)?;
                self.store.set_form(id, &bytes)?;
                let name = p.file_name().map_or("Template".into(), |n| n.to_string_lossy().into_owned());
                self.store.set_seat(id, |s| (s.form, s.form_plan) = (name, f.plan()))?;
            }
            "form-place" => {
                let f = crate::word::File::template(self.store.form(id)?)?;
                let (x, y) = (b["first"].as_u64().unwrap_or(0) as usize, b["last"].as_u64().unwrap_or(0) as usize);
                if x.max(y) >= f.paras.len() {
                    return Err("That line is not in the template.".into());
                }
                self.store.set_seat(id, |s| s.form_plan = Some(f.place(x.min(y), x.max(y))))?;
            }
            "form-off" => self.store.set_seat(id, |s| (s.form, s.form_plan) = Default::default())?,
            _ => {}
        }
        let s = self.store.seat(id);
        if what != "form" {
            // Another layout: what stands around the transcript in the old one does not go into it.
            if let (Some(mut w), Ok(b)) = (self.store.paper(id), std::fs::read(&s.file)) {
                let words: Vec<String> = self.store.get(id).map(|d| crate::back::words(&d.rows)).unwrap_or_else(|_| w.toks.iter().filter(|t| !t.who.is_empty()).map(|t| t.t.clone()).collect());
                w.around = crate::word::around(&b, &words, &self.store.settings().houses);
                let _ = self.store.set_paper(id, &w);
            }
        }
        if s.form.is_empty() {
            return Ok(json!({"name": ""}));
        }
        self.shown(&s.form, self.store.form(id)?, s.form_plan.as_ref())
    }
    /// The Word file with the template this transcript has for itself. None: it has none.
    pub fn form_bytes(&self, d: &Doc) -> R<Option<Vec<u8>>> {
        let s = self.store.seat(&d.id);
        if s.form.is_empty() {
            return Ok(None);
        }
        let p = s.form_plan.ok_or("Verbatim does not know yet where the transcript goes in this template. Click the three dots, then “Word template…”.")?;
        let out = crate::word::File::template(self.store.form(&d.id)?)?.fill(&p, d, &self.store.settings().house(&d.house))?;
        crate::word::File::read(out.clone()).map_err(|e| format!("The Word file did not pass its own check, so it was not saved. {e}"))?;
        Ok(Some(out))
    }

    pub fn word_bytes(&self, d: &Doc) -> R<Vec<u8>> {
        if let Some(out) = self.form_bytes(d)? {
            return Ok(out);
        }
        d.word.as_ref().ok_or("This transcript does not come from a Word file.")?;
        let st = self.store.settings();
        let out = match &st.plan {
            Some(p) if d.fresh && !st.template.is_empty() => {
                let b = self.store.template()?;
                let out = crate::word::File::template(b.clone())?.fill(p, d, &st.house(&d.house))?;
                // From now on it is this transcript's own: another template chosen later for new checks
                // does not change the layout of finished work.
                if self.store.set_form(&d.id, &b).is_ok() {
                    let _ = self.store.set_seat(&d.id, |s| (s.form, s.form_plan) = (st.template.clone(), Some(p.clone())));
                }
                out
            }
            _ if d.fresh => {
                self.export_bytes(d, "docx", false)?
            }
            _ => crate::word::File::read(self.store.word(&d.id)?)?.export(d, &st.house(&d.house))?,
        };
        // Never hand over a file that cannot be read back.
        crate::word::File::read(out.clone()).map_err(|e| format!("The corrected file did not pass its own check, so it was not saved. {e}"))?;
        Ok(out)
    }
    /// Save over the Word file made earlier. None: there is none, or it is gone.
    fn over(&self, d: &Doc, out: &[u8]) -> Option<R<Value>> {
        let s = self.store.seat(&d.id);
        let p = PathBuf::from(&s.file);
        if s.file.is_empty() || !p.is_file() {
            return None;
        }
        let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        // What was written around the transcript in Word stays.
        let (words, houses) = (crate::back::words(&d.rows), self.store.settings().houses);
        let fresh = crate::word::around(out, &words, &houses);
        let mut was = self.store.paper(&d.id);
        let base = was.as_ref().and_then(|w| w.around.clone()).or_else(|| if s.plain && s.form.is_empty() { None } else { fresh.clone() });
        let mut joined = None;
        if let (Some(base), Ok(now)) = (base, std::fs::read(&p)) {
            match crate::word::graft(&base, &now, out, &words, &houses) {
                Ok(b) => joined = b,
                Err(()) => if let Some(w) = &mut was {
                    w.left += 1;
                    let _ = self.store.set_paper(&d.id, w);
                },
            }
        }
        let out = joined.as_deref().unwrap_or(out);
        if let Some(copy) = self.replace(&d.id, &p, out, fresh.clone()) {
            self.no_wait(&d.id);
            *self.exported.lock().unwrap() = Some(p);
            return Some(Ok(json!({"saved": name, "over": true, "copy": copy})));
        }
        // A full disk or a folder that is gone is another trouble than a file that is open in Word.
        let try_it = p.with_extension("docx.saving");
        let room = std::fs::write(&try_it, out);
        let _ = std::fs::remove_file(&try_it);
        Some(room.map_err(|e| format!("“{name}” could not be changed. Your work is safe in Verbatim. {e}")).and_then(|_| {
            self.wait_for(&d.id, out, fresh)?;
            Ok(json!({"open": true, "name": name}))
        }))
    }
    /// Written next to it first, so a full disk never leaves half a file. None: it could not be written.
    /// If something from Word found no place here, the file as it was is kept too, and its name is given.
    pub fn replace(&self, id: &str, p: &Path, out: &[u8], around: Option<crate::word::Around>) -> Option<String> {
        let tmp = p.with_extension("docx.saving");
        let was = self.store.paper(id).is_some_and(|w| w.left > 0).then(|| std::fs::read(p).ok()).flatten();
        let ok = crate::held::free(p) && std::fs::write(&tmp, out).and_then(|_| std::fs::rename(&tmp, p)).is_ok();
        if !ok {
            let _ = std::fs::remove_file(&tmp);
            return None;
        }
        self.paper(id, p, out, around);
        let name = format!("{} (as it was in Word).docx", p.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
        Some(was.filter(|b| std::fs::write(p.with_file_name(&name), b).is_ok()).map_or(String::new(), |_| name))
    }
    /// Remember the file as it is now, to know later what was changed in it.
    fn paper(&self, id: &str, p: &Path, b: &[u8], around: Option<crate::word::Around>) {
        if let (Some(stamp), Ok(t)) = (crate::back::stamp(p), crate::back::read(b.to_vec(), &self.store.settings().houses)) {
            let _ = self.store.set_paper(id, &crate::back::Paper { stamp, toks: t, left: 0, around });
        }
    }
    /// Changes made in Word. Without `doc` it only says whether the file is another one than before.
    /// With it, the lines with those changes. `took` says they were used.
    pub fn word_back(&self, b: &Value) -> R<Value> {
        let id = b["id"].as_str().unwrap_or("");
        let p = PathBuf::from(self.store.seat(id).file);
        let (Some(was), Some(stamp)) = (self.store.paper(id), crate::back::stamp(&p)) else { return Ok(json!({"new": false})) };
        if was.stamp == stamp {
            return Ok(json!({"new": false, "left": was.left}));
        }
        if b["doc"].is_null() && b["took"].is_null() {
            return Ok(json!({"new": true, "left": was.left}));
        }
        // Word may still be writing. Then it is looked at again a moment later.
        let houses = self.store.settings().houses;
        let Ok(now) = std::fs::read(&p).map_err(|e| e.to_string()).and_then(|x| crate::back::read(x, &houses)) else { return Ok(json!({"new": false, "left": was.left})) };
        if crate::back::stamp(&p).as_ref() != Some(&stamp) {
            return Ok(json!({"new": false, "left": was.left}));
        }
        if let Some(took) = b["took"].as_str() {
            if took == stamp {
                let left = was.left + b["left"].as_u64().unwrap_or(0) as usize;
                self.store.set_paper(id, &crate::back::Paper { stamp, toks: now, left, around: was.around })?;
            }
            return Ok(json!({}));
        }
        let mut d: Doc = serde_json::from_value(b["doc"].clone()).map_err(|e| e.to_string())?;
        let (n, left) = crate::back::merge(&was.toks, &now, &mut d.rows, &mut d.speakers);
        Ok(json!({"new": true, "rows": d.rows, "speakers": d.speakers, "n": n, "left": left, "stamp": stamp}))
    }
    fn saved_as(&self, d: &Doc, p: &Path, plain: bool, times: bool) {
        if let Ok(b) = std::fs::read(p) {
            self.paper(&d.id, p, &b, crate::word::around(&b, &crate::back::words(&d.rows), &self.store.settings().houses));
        }
        self.no_wait(&d.id);
        let _ = self.store.set_seat(&d.id, |s| (s.file, s.plain, s.times) = (p.to_string_lossy().into(), plain, times));
    }
    pub fn keep_word(&self, d: &Doc, out: Vec<u8>, again: bool) -> R<Value> {
        if let Some(r) = again.then(|| self.over(d, &out)).flatten() {
            return r;
        }
        let was = PathBuf::from(d.word.as_deref().unwrap_or(""));
        let stem = d.name.trim_end_matches(" (checked)").to_string();
        let Some(p) = self.shell.save_as(&format!("{stem} corrected.docx"), "docx") else { return Ok(json!({})) };
        let real = |p: &Path| std::fs::canonicalize(p).unwrap_or(p.into());
        if real(&p) == real(&was) {
            return Err("Choose another name or folder, so that the original file stays as it is.".into());
        }
        std::fs::write(&p, out).map_err(|e| format!("The file could not be saved. If it is open in Word, close it and try again. {e}"))?;
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
        self.saved_as(d, &p, false, false);
        *self.exported.lock().unwrap() = Some(p);
        Ok(json!({"saved": name}))
    }

    pub fn export_bytes(&self, d: &Doc, ext: &str, times: bool) -> R<Vec<u8>> {
        if !["docx", "txt", "srt"].contains(&ext) {
            return Err("Unknown kind of file".into());
        }
        let p = self.temp.join(format!("{}.{ext}", crate::link::hex(&crate::link::random::<8>())));
        export::write(d, &p, times, &self.store.settings().house(&d.house))?;
        let b = std::fs::read(&p).map_err(|e| e.to_string());
        let _ = std::fs::remove_file(&p);
        b
    }
    pub fn keep_export(&self, d: &Doc, ext: &str, out: Vec<u8>, times: bool, again: bool) -> R<Value> {
        if let Some(r) = (again && ext == "docx").then(|| self.over(d, &out)).flatten() {
            return r;
        }
        let Some(mut p) = self.shell.save_as(&format!("{} transcript.{ext}", d.name), ext) else { return Ok(json!({"cancelled": true})) };
        if p.extension().and_then(|e| e.to_str()).map(|e| e.to_lowercase()) != Some(ext.into()) {
            p = PathBuf::from(format!("{}.{ext}", p.display()));
        }
        if p == Path::new(&d.src) {
            return Err("Choose a different name, so the recording is not replaced.".into());
        }
        std::fs::write(&p, out).map_err(|e| format!("The file could not be saved. If it is open in another program, close it and try again. {e}"))?;
        let name = p.file_name().map(|n| n.to_string_lossy().into_owned());
        if ext == "docx" {
            self.saved_as(d, &p, true, times);
        }
        *self.exported.lock().unwrap() = Some(p);
        Ok(json!({"saved": name}))
    }
    pub fn reveal(&self) {
        if let Some(p) = self.exported.lock().unwrap().as_ref() {
            self.shell.reveal(p)
        }
    }

    fn relabel(self: &Arc<Self>, b: &Value) -> R<Value> {
        let mut d: Doc = serde_json::from_value(b["doc"].clone()).map_err(|e| e.to_string())?;
        let n = b["speakers"].as_u64().unwrap_or(0).min(30) as usize;
        let (id, name) = (d.id.clone(), d.name.clone());
        self.launch(&id, &name, "speakers", move |a| {
            a.expect(&d.language, &["sound", "speakers", "voices"]);
            a.prepare(&d.id, Path::new(&d.src))?;
            let o = a.work(&d.id, &d.language, n, Some(d.rows.clone()))?;
            let names = carry_names(&d, &o);
            d.speakers = names;
            d.rows = o.rows;
            d.method = o.method;
            d.notes = o.notes;
            d.mixed = o.mixed;
            a.store.put(&mut d)
        })
    }

    pub fn handle(self: &Arc<Self>, method: &str, path: &str, range: Option<&str>, body: &[u8]) -> Reply {
        let path = path.split('?').next().unwrap_or("");
        if method == "GET" {
            return match path {
                "/" | "/index.html" => Reply::file("text/html; charset=utf-8", include_bytes!("../ui/index.html")),
                "/app.css" => Reply::file("text/css; charset=utf-8", include_bytes!("../ui/app.css")),
                "/app.js" => Reply::file("text/javascript; charset=utf-8", include_bytes!("../ui/app.js")),
                "/fonts/sans.woff2" => Reply::file("font/woff2", include_bytes!("../ui/fonts/instrument-sans-latin-standard-normal.woff2")),
                "/fonts/serif.woff2" => Reply::file("font/woff2", include_bytes!("../ui/fonts/source-serif-4-latin-wght-normal.woff2")),
                _ => match self.server() {
                    Some(p) => self.there(&p, method, path, range, body),
                    None => self.here(method, path, range, body),
                },
            };
        }
        let what = path.strip_prefix("/api/").unwrap_or("");
        if let Some(r) = self.own(what, &serde_json::from_slice(body).unwrap_or(Value::Null)) {
            return Reply::json(r.unwrap_or_else(|e| json!({"error": e})));
        }
        match self.server() {
            Some(p) => self.there(&p, method, path, range, body),
            None => self.here(method, path, range, body),
        }
    }

    /// What this computer does itself.
    pub fn here(self: &Arc<Self>, method: &str, path: &str, range: Option<&str>, body: &[u8]) -> Reply {
        if method == "GET" {
            return match path.strip_prefix("/sound/") {
                    Some(id) if id.bytes().all(|b| b.is_ascii_hexdigit()) => ranged(&self.sound(id, "m4a"), range, "audio/mp4"),
                    _ => match path.strip_prefix("/film/") {
                        Some(id) if id.bytes().all(|b| b.is_ascii_hexdigit()) => self.film(id, range),
                        _ => Reply::missing(),
                    },
            };
        }
        let b: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
        let r = self.api(path.strip_prefix("/api/").unwrap_or(""), &b);
        Reply::json(r.unwrap_or_else(|e| json!({"error": e})))
    }

    /// The recording's own picture, or the small copy if one was needed.
    fn film(&self, id: &str, range: Option<&str>) -> Reply {
        let copy = self.sound(id, "mp4");
        if copy.is_file() {
            return ranged(&copy, range, "video/mp4");
        }
        let known = self.films.lock().unwrap().get(id).cloned();
        let src = match known {
            Some(p) => p,
            None => match self.store.get(id) {
                Ok(d) => {
                    let p = PathBuf::from(d.src);
                    self.films.lock().unwrap().insert(id.into(), p.clone());
                    p
                }
                Err(_) => return Reply::missing(),
            },
        };
        let kind = match src.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase().as_str() {
            "webm" => "video/webm",
            "mp4" | "m4v" | "mov" | "mkv" | "3gp" => "video/mp4",
            _ => return Reply::missing(),
        };
        ranged(&src, range, kind)
    }

    fn api(self: &Arc<Self>, what: &str, b: &Value) -> R<Value> {
        let id = b["id"].as_str().unwrap_or("");
        Ok(match what {
            "state" => self.state(),
            "job" => self.job_view(),
            "start" => return self.start(b),
            "proof" => return self.proof(b),
            "tidy" => {
                let mut d: Doc = serde_json::from_value(b["doc"].clone()).map_err(|e| e.to_string())?;
                let (n, gone, ask) = crate::style::apply(&mut d.rows, &d.language, &mut |w| crate::stops::ask(&self.ort(), w));
                json!({"n": n, "gone": gone, "ask": ask, "rows": d.rows, "style": crate::style::VERSION})
            }
            "template" => {
                let sent = b["path"].as_str().map(PathBuf::from);
                let Some(p) = sent.clone().or_else(|| self.shell.pick(true)) else { return Ok(json!({"cancelled": true})) };
                let opened = crate::word::File::open(&p);
                if sent.is_some() {
                    let _ = std::fs::remove_file(&p);
                }
                let (bytes, f) = opened?;
                self.store.set_template(&bytes)?;
                let mut s = self.store.settings();
                s.template = b["name"].as_str().or(p.file_name().and_then(|n| n.to_str())).unwrap_or("Template").into();
                s.plan = f.plan();
                self.store.set_settings(&s)?;
                return self.template();
            }
            "template-info" => return self.template(),
            "template-place" => {
                let f = crate::word::File::template(self.store.template()?)?;
                let (x, y) = (b["first"].as_u64().unwrap_or(0) as usize, b["last"].as_u64().unwrap_or(0) as usize);
                let (first, last) = (x.min(y), x.max(y));
                if last >= f.paras.len() {
                    return Err("That line is not in the template.".into());
                }
                let mut s = self.store.settings();
                s.plan = Some(f.place(first, last));
                self.store.set_settings(&s)?;
                return self.template();
            }
            "template-off" => {
                let mut s = self.store.settings();
                s.template.clear();
                s.plan = None;
                self.store.set_settings(&s)?;
                let _ = std::fs::remove_file(self.store.dir.join("template.word"));
                json!({})
            }
            "save-word" => {
                let d: Doc = serde_json::from_value(b["doc"].clone()).map_err(|e| e.to_string())?;
                return self.keep_word(&d, self.word_bytes(&d)?, b["again"] == json!(true));
            }
            "sample" => return self.start(&json!({"path": self.home.join("Practice conversation.wav"), "language": "en"})),
            "speed" => return self.speed(),
            "cancel" => {
                self.stop();
                json!({})
            }
            "open" => serde_json::to_value(self.store.get(id)?).unwrap(),
            "sound" => {
                let d = self.store.get(id)?;
                self.sound_here(id, &d.src)?
            }
            "film" => {
                // The window could not show this format: make a small copy it can show.
                let d = self.store.get(id)?;
                let out = self.sound(id, "mp4");
                if !out.is_file() {
                    self.stop_film();
                    *self.film_done.lock().unwrap() = 0.0;
                    media::preview(&self.tool("ffmpeg"), Path::new(&d.src), &out, d.ms, |c| {
                        let c = Arc::new(Mutex::new(c));
                        *self.film_job.lock().unwrap() = Some(c.clone());
                        c
                    }, |p| *self.film_done.lock().unwrap() = p)?;
                }
                json!({})
            }
            "sound-progress" => {
                let m = self.made.lock().unwrap();
                json!({"on": !m.0.is_empty(), "mine": m.0 == id, "p": m.1})
            }
            "film-progress" => json!({"p": *self.film_done.lock().unwrap()}),
            "film-stop" => {
                self.stop_film();
                json!({})
            }
            "deep" => {
                let b = self.behind.lock().unwrap();
                let f = self.store.found(id);
                let (left, total) = f.as_ref().map_or((0, 0), |f| (f.todo.len(), f.total));
                let n = f.filter(|f| !f.heard.is_empty()).and_then(|f| {
                    let mut d = self.store.get(id).ok()?;
                    Some(deep::merge(&mut d.rows, &mut d.speakers, &f))
                }).unwrap_or(0);
                let on = b.id == id;
                let secs = b.since.map_or(0.0, |s| s.elapsed().as_secs_f32());
                let eta = (on && b.stage.starts_with("deep") && b.done > 1).then(|| secs / b.done as f32 * left as f32);
                json!({"running": on, "queued": b.queue.iter().any(|q| q.0 == id), "stage": b.stage, "secs": if on { secs as u32 } else { 0 }, "eta": eta, "left": left, "total": total, "found": n,
                    "problem": b.problem.as_ref().filter(|p| p.0 == id).map(|p| p.1.clone()), "clear": b.finished.as_deref() == Some(id) && n == 0})
            }
            "deep-start" => {
                if let Some(why) = self.deep_blocked() {
                    return Err(why);
                }
                let mode = match b["mode"].as_str() {
                    Some("all") => "all".to_string(),
                    Some("more") => self.store.found(id).map_or("overlaps".into(), |f| f.mode),
                    _ => "overlaps".into(),
                };
                self.halt(Some(id), false);
                let mut q = self.behind.lock().unwrap();
                q.problem = None;
                q.finished = None;
                q.queue.push_back((id.into(), mode));
                json!({})
            }
            "deep-stop" => {
                self.halt(Some(id), false);
                json!({})
            }
            "deep-seen" => {
                let mut b = self.behind.lock().unwrap();
                b.problem = None;
                b.finished = None;
                json!({})
            }
            "deep-take" => {
                let mut d: Doc = serde_json::from_value(b["doc"].clone()).map_err(|e| e.to_string())?;
                // The worker adds to the same file, so hold it off meanwhile.
                let _hold = self.behind.lock().unwrap();
                let mut f = self.store.found(&d.id).ok_or("There is nothing to add.")?;
                let n = if b["add"] == json!(false) { 0 } else { deep::merge(&mut d.rows, &mut d.speakers, &f) };
                f.heard.clear();
                // Lines stay on offer until the transcript that has them is saved.
                self.store.put(&mut d)?;
                self.store.set_found(&d.id, (!f.todo.is_empty()).then_some(&f))?;
                json!({"added": n, "rows": d.rows, "speakers": d.speakers})
            }
            "deep-drop" => {
                self.halt(Some(id), false);
                let _hold = self.behind.lock().unwrap();
                self.store.set_found(id, None)?;
                json!({})
            }
            "save" => {
                let mut d: Doc = serde_json::from_value(b["doc"].clone()).map_err(|e| e.to_string())?;
                self.store.put(&mut d)?;
                json!({"updated": d.updated})
            }
            "delete" => {
                self.halt(Some(id), false);
                let src = self.store.get(id).map(|d| d.src).unwrap_or_default();
                self.store.remove(id)?;
                self.drop_sound(id);
                self.drop_received(&src);
                json!({})
            }
            "relabel" => return self.relabel(b),
            "export" => {
                let d: Doc = serde_json::from_value(b["doc"].clone()).map_err(|e| e.to_string())?;
                let ext = b["kind"].as_str().unwrap_or("docx");
                let times = b["times"] != json!(false);
                return self.keep_export(&d, ext, self.export_bytes(&d, ext, times)?, times, b["again"] == json!(true));
            }
            "settings" => {
                let s: Settings = serde_json::from_value(b.clone()).map_err(|e| e.to_string())?;
                self.store.set_settings(&s)?;
                json!({})
            }
            "get-model" => {
                let u = match id {
                    "gpu" => "https://github.com/CrispStrobe/CrispASR/releases/tag/v0.8.61",
                    k => models::ALL.iter().find(|m| m.key == k).ok_or("Unknown file")?.url,
                };
                self.shell.open_url(u);
                json!({})
            }
            "fetch" => {
                self.fetch.start(self.models.clone(), b["all"] != json!(false));
                json!({})
            }
            "fetch-stop" => {
                self.fetch.stop();
                json!({})
            }
            "collect" => {
                self.models.collect();
                self.state()
            }
            "install-gpu" => {
                models::install_gpu(&self.home.join("engine"))?;
                self.state()
            }
            _ => return Err("Unknown request".into()),
        })
    }
}

/// Keep names the user already gave: each new speaker takes the name of whoever used to hold
/// most of the same speaking time.
fn carry_names(old: &Doc, new: &Outcome) -> Vec<Speaker> {
    let mut used: Vec<i32> = vec![];
    let generic = |s: &str| s.strip_prefix("Speaker ").map_or(false, |n| n.parse::<u32>().is_ok());
    (0..new.speakers as i32).map(|k| {
        let mut t: Vec<(i64, i32)> = vec![];
        for b in new.rows.iter().filter(|b| b.spk == k) {
            for a in &old.rows {
                let same = b.e.min(a.e) - b.s.max(a.s);
                if same > 0 {
                    match t.iter_mut().find(|x| x.1 == a.spk) {
                        Some(x) => x.0 += same,
                        None => t.push((same, a.spk)),
                    }
                }
            }
        }
        t.sort_by(|a, b| b.0.cmp(&a.0));
        if let Some((_, o)) = t.first() {
            if let Some(s) = old.speakers.get(*o as usize) {
                if !generic(&s.name) && !used.contains(o) {
                    used.push(*o);
                    return s.clone();
                }
            }
        }
        Speaker { name: format!("Speaker {}", k + 1) }
    }).collect()
}

fn ranged(p: &Path, range: Option<&str>, kind: &'static str) -> Reply {
    let Ok(mut f) = std::fs::File::open(p) else { return Reply::missing() };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    let mut h = vec![("Accept-Ranges", "bytes".to_string())];
    let (a, b, status) = match range.and_then(|r| r.strip_prefix("bytes=")).and_then(|r| r.split_once('-')) {
        Some((a, b)) => {
            let (a, b) = match (a.parse::<u64>().ok(), b.parse::<u64>().ok()) {
                (Some(a), Some(b)) => (a, b),
                (Some(a), None) => (a, len.saturating_sub(1)),
                (None, Some(n)) => (len.saturating_sub(n), len.saturating_sub(1)),
                _ => (0, len.saturating_sub(1)),
            };
            if a >= len {
                return Reply { status: 416, kind: "text/plain", headers: vec![("Content-Range", format!("bytes */{len}"))], body: vec![] };
            }
            (a, b.min(len - 1).min(a + (4 << 20) - 1), 206)
        }
        None => (0, len.saturating_sub(1), 200),
    };
    let mut body = vec![0; (b + 1 - a) as usize];
    if f.seek(SeekFrom::Start(a)).and_then(|_| f.read_exact(&mut body)).is_err() {
        return Reply::missing();
    }
    if status == 206 {
        h.push(("Content-Range", format!("bytes {a}-{b}/{len}")));
    }
    Reply { status, kind, headers: h, body }
}
