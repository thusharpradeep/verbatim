//! One laptop works, the other is used. The used one keeps its own file dialogs, foot pedal and
//! window, and passes everything else on. See `link.rs` for how the connection is protected.
use crate::app::{App, Reply};
use crate::link::{self, Answer, Ask, Came, Peer, Pipe};
use crate::store::{self, Doc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom, Write};
use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};
type R<T> = Result<T, String>;

/// What belongs to this laptop alone and is never sent to the other.
#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(default)]
pub struct Local {
    pub pedals: Value,
    /// This laptop works for others.
    pub share: bool,
    pub guests: Vec<Peer>,
    /// The laptop that works for this one, and whether it is used now.
    pub server: Option<Peer>,
    pub using: bool,
    /// Transcripts the other laptop made that are kept here, and ones deleted here but not yet there.
    pub copies: HashMap<String, crate::keep::Copy>,
    pub gone: Vec<String>,
    /// Recordings that were sent: the path there, and where each is on this laptop.
    pub sent: HashMap<String, String>,
    /// Settings changed here while the other laptop was off.
    pub prefs_due: bool,
    /// This laptop does not look for updates by itself.
    pub updates_off: bool,
    /// What came out when this laptop's card was compared (see `worker::trial`).
    pub fast: Option<crate::app::FastWay>,
    /// Shortcuts for typing on this laptop.
    pub short: crate::short::List,
}

struct Code {
    digits: String,
    made: Instant,
    /// The code only works while it is on the screen.
    seen: Instant,
    tries: u8,
}
#[derive(Default)]
struct Sending {
    on: bool,
    name: String,
    done: u64,
    total: u64,
    began: Option<Instant>,
    /// Where this connection took over.
    start: u64,
    stop: bool,
}
thread_local! {
    /// The name of the laptop whose request this thread answers. Empty for this one.
    static ASKING: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}
pub fn asking() -> String {
    ASKING.with_borrow(|a| a.clone())
}
#[derive(Default)]
pub struct Lan {
    /// A file that is arriving: from whom, its name, how much of it.
    incoming: Mutex<Option<(String, String, u64, u64)>>,
    pub local: Mutex<Local>,
    host: Mutex<Option<Arc<AtomicBool>>>,
    code: Mutex<Option<Code>>,
    seen: Mutex<HashMap<String, Instant>>,
    busy: AtomicUsize,
    pool: Mutex<Vec<(Pipe, Instant)>>,
    dial: Mutex<Option<Instant>>,
    sending: Mutex<Sending>,
    /// When the other laptop last answered.
    good: Mutex<Option<Instant>>,
    /// Which connection may write each arriving file: the newest. An older one may still hang.
    writer: Mutex<HashMap<PathBuf, u64>>,
    problem: Mutex<String>,
}

pub const LOST: &str = "The other laptop does not answer. Check the cable, and that Verbatim is open there.";
/// What the other laptop may ask for. Nothing that opens a window here or changes the sharing.
const MAY: [&str; 35] = [
    "word-original", "template-bytes",
    "state", "job", "start", "proof", "tidy", "template", "template-info", "template-place", "template-off", "sample", "cancel", "open", "sound", "sound-progress", "film", "film-progress", "film-stop", "deep",
    "deep-start", "deep-stop", "deep-seen", "deep-take", "deep-drop", "save", "delete", "relabel", "settings", "fetch", "fetch-stop", "word-bytes", "export-bytes", "collect", "speed",
];

pub fn my_name() -> String {
    ["COMPUTERNAME", "HOSTNAME"].iter().find_map(|k| std::env::var(k).ok()).filter(|n| !n.is_empty()).unwrap_or_else(|| "Laptop".into())
}
/// A name that is safe as a file name on Windows, whatever was sent.
fn plain(name: &str) -> String {
    let s: String = name.chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '_' } else { c }).collect();
    let (stem, ext) = s.rsplit_once('.').unwrap_or((&s, ""));
    let stem: String = stem.trim().trim_matches('.').chars().take(120).collect();
    let first = stem.split('.').next().unwrap_or("").to_uppercase();
    let odd = stem.is_empty() || ["CON", "PRN", "AUX", "NUL"].contains(&first.as_str()) || (first.len() == 4 && (first.starts_with("COM") || first.starts_with("LPT")));
    let ext: String = ext.chars().filter(|c| c.is_ascii_alphanumeric()).take(8).collect();
    format!("{}{stem}{}{ext}", if odd { "_" } else { "" }, if ext.is_empty() { "" } else { "." })
}
fn lost() -> Reply {
    Reply::json(json!({"error": LOST, "lost": true}))
}
pub fn said(r: R<Value>) -> Reply {
    Reply::json(r.unwrap_or_else(|e| if e == LOST { json!({"error": e, "lost": true}) } else { json!({"error": e}) }))
}
fn bytes(r: R<Vec<u8>>) -> Reply {
    match r {
        Ok(b) => Reply::file("application/octet-stream", &b),
        Err(e) => said(Err(e)),
    }
}

impl App {
    pub fn lan_start(self: &Arc<Self>) {
        *self.lan.local.lock().unwrap() = self.store.local();
        self.carry();
        if self.lan.local.lock().unwrap().share {
            let a = self.clone();
            std::thread::spawn(move || {
                if let Err(e) = a.share(true) {
                    *a.lan.problem.lock().unwrap() = e;
                }
            });
        }
    }
    pub fn local(&self, f: impl FnOnce(&mut Local)) -> R<()> {
        let mut l = self.lan.local.lock().unwrap();
        f(&mut l);
        self.store.set_local(&*l)
    }
    pub fn fast_was(&self) -> Option<crate::app::FastWay> {
        self.lan.local.lock().unwrap().fast.clone()
    }
    pub fn updates_off(&self) -> bool {
        self.lan.local.lock().unwrap().updates_off
    }
    pub fn server(&self) -> Option<Peer> {
        let l = self.lan.local.lock().unwrap();
        l.server.clone().filter(|_| l.using)
    }
    /// Where recordings that the other laptop sent are kept.
    fn received(&self) -> PathBuf {
        self.store.dir.join("received")
    }

    /* ---------- The laptop that works ---------- */

    fn share(self: &Arc<Self>, on: bool) -> R<()> {
        if let Some(s) = self.lan.host.lock().unwrap().take() {
            s.store(false, SeqCst);
            // Let the old one close its door first.
            std::thread::sleep(Duration::from_millis(700));
        }
        self.local(|l| {
            l.share = on;
            l.using &= !on;
        })?;
        self.lan.problem.lock().unwrap().clear();
        if !on {
            return Ok(());
        }
        self.shell.admit()?;
        let (t, u) = link::host()?;
        let live = Arc::new(AtomicBool::new(true));
        *self.lan.host.lock().unwrap() = Some(live.clone());
        let l = live.clone();
        std::thread::spawn(move || {
            let name = my_name();
            while l.load(SeqCst) {
                link::answer(&u, &name);
            }
        });
        let a = self.clone();
        std::thread::spawn(move || {
            // Going to sleep would cut the other laptop off.
            a.shell.awake(true);
            while live.load(SeqCst) {
                match t.accept() {
                    Ok((s, _)) if a.lan.busy.load(SeqCst) < 64 => {
                        let _ = s.set_nonblocking(false);
                        let (a, live) = (a.clone(), live.clone());
                        a.lan.busy.fetch_add(1, SeqCst);
                        std::thread::spawn(move || {
                            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| a.welcome(s, &live)));
                            a.lan.busy.fetch_sub(1, SeqCst);
                        });
                    }
                    _ => std::thread::sleep(Duration::from_millis(8)),
                }
            }
            a.shell.awake(false);
        });
        Ok(())
    }

    fn welcome(self: &Arc<Self>, s: std::net::TcpStream, live: &AtomicBool) -> R<()> {
        let find = |id: &str| self.lan.local.lock().unwrap().guests.iter().find(|g| g.id == id).cloned();
        let who = Mutex::new(String::new());
        let find = |id: &str| {
            *who.lock().unwrap() = id.into();
            find(id)
        };
        // Every try uses up one of five; then a new code is made.
        let code = || {
            let mut c = self.lan.code.lock().unwrap();
            let k = c.as_mut()?;
            if k.tries >= 5 || k.seen.elapsed().as_secs() > 15 || k.made.elapsed().as_secs() > 600 {
                return None;
            }
            k.tries += 1;
            Some(k.digits.clone())
        };
        match link::greet(s, &my_name(), find, code)? {
            Came::New(p) => {
                *self.lan.code.lock().unwrap() = None;
                self.lan.seen.lock().unwrap().insert(p.id.clone(), Instant::now());
                self.local(|l| l.guests.push(p))
            }
            Came::Known(mut p) => {
                let id = who.into_inner().unwrap();
                while live.load(SeqCst) {
                    let a: Ask = p.hear()?;
                    if !self.lan.local.lock().unwrap().guests.iter().any(|g| g.id == id) {
                        return Err("no longer paired".into());
                    }
                    self.lan.seen.lock().unwrap().insert(id.clone(), Instant::now());
                    let name = self.lan.local.lock().unwrap().guests.iter().find(|g| g.id == id).map(|g| g.name.clone()).unwrap_or_default();
                    self.serve(&mut p, a, name)?;
                }
                Ok(())
            }
        }
    }

    fn serve(self: &Arc<Self>, p: &mut Pipe, a: Ask, name: String) -> R<()> {
        if a.m == "PUT" {
            let r = self.receive(p, &a, &name);
            if !matches!(&r, Err(e) if e.starts_with("a newer")) {
                *self.lan.incoming.lock().unwrap() = None;
            }
            return r;
        }
        if a.n > 200 << 20 {
            return Err("too long".into());
        }
        let body = p.take(a.n as usize)?;
        let (me, (tx, rx)) = (self.clone(), mpsc::channel());
        std::thread::spawn(move || {
            ASKING.set(name);
            let _ = tx.send(me.for_guest(&a, &body));
        });
        // Long work, such as reading the sound of a video: say that it goes on.
        let r = loop {
            match rx.recv_timeout(Duration::from_secs(4)) {
                Ok(r) => break r,
                Err(mpsc::RecvTimeoutError::Timeout) => p.tell(&Answer { status: 102, ..Default::default() })?,
                Err(_) => break said(Err("Verbatim could not finish that. Try again.".into())),
            }
        };
        p.tell(&Answer { status: r.status, kind: r.kind.into(), head: r.headers.into_iter().map(|(k, v)| (k.to_string(), v)).collect(), n: r.body.len() as u64 })?;
        p.send(&r.body)
    }

    fn for_guest(self: &Arc<Self>, a: &Ask, body: &[u8]) -> Reply {
        let Some(what) = a.p.strip_prefix("/api/") else {
            return if a.m == "GET" && (a.p.starts_with("/sound/") || a.p.starts_with("/film/")) { self.here(&a.m, &a.p, a.range.as_deref(), body) } else { Reply::missing() };
        };
        if !MAY.contains(&what) {
            return said(Err("Do this on the other laptop.".into()));
        }
        let mut b: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
        // Only files that were sent here can be worked on.
        for k in ["path", "word"] {
            if let Some(f) = b[k].as_str().filter(|f| !f.is_empty()) {
                let real = std::fs::canonicalize(f).ok();
                let ok = [self.received(), self.temp.join("in")].iter().filter_map(|d| std::fs::canonicalize(d).ok()).any(|d| real.as_ref().is_some_and(|r| r.starts_with(d)));
                if !ok {
                    return said(Err("That file could not be found.".into()));
                }
            }
        }
        // Where a transcript comes from is known here and cannot be changed from there.
        if b["doc"].is_object() {
            match self.store.get(b["doc"]["id"].as_str().unwrap_or("")) {
                Ok(d) => {
                    b["doc"]["src"] = json!(d.src);
                    b["doc"]["word"] = json!(d.word);
                }
                Err(e) => return said(Err(e)),
            }
        }
        match what {
            "word-original" => bytes(self.store.word(b["id"].as_str().unwrap_or(""))),
            "template-bytes" => bytes(self.store.template()),
            "word-bytes" => bytes(doc(&b).and_then(|d| self.word_bytes(&d))),
            "export-bytes" => bytes(doc(&b).and_then(|d| self.export_bytes(&d, b["kind"].as_str().unwrap_or("docx"), b["times"] != json!(false)))),
            _ => self.here("POST", &a.p, None, b.to_string().as_bytes()),
        }
    }

    /// A file comes in: `/recording/<id>/<name>` is kept with its transcript, `/word/<id>/<name>` is not.
    pub fn incoming(&self) -> Value {
        self.lan.incoming.lock().unwrap().as_ref().map_or(Value::Null, |(by, name, done, total)| json!({"by": by, "name": name, "done": done, "total": total}))
    }
    fn receive(&self, p: &mut Pipe, a: &Ask, from: &str) -> R<()> {
        let mut it = a.p.splitn(4, '/').skip(1);
        let (kind, id, name) = (it.next().unwrap_or(""), it.next().unwrap_or(""), plain(it.next().unwrap_or("")));
        let no = |p: &mut Pipe, why: &str| p.tell(&Answer { status: 400, kind: why.into(), ..Default::default() });
        if id.len() != 20 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
            return no(p, "Unknown file");
        }
        let dir = if kind == "recording" { self.received() } else { self.temp.join("in") }.join(id);
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let to = dir.join(&name);
        let at = to.to_string_lossy().into_owned();
        if kind == "recording" && std::fs::metadata(&to).is_ok_and(|m| m.len() == a.n) {
            return p.tell(&Answer { status: 200, kind: at, ..Default::default() });
        }
        if crate::models::free_disk(&dir).is_some_and(|f| f < a.n + (1 << 30)) {
            return no(p, "There is not enough free space on the other laptop for this recording.");
        }
        let part = dir.join(format!("{name}.part"));
        let me = u64::from_le_bytes(link::random());
        let (mut f, mut done) = {
            let mut w = self.lan.writer.lock().unwrap();
            let have = std::fs::metadata(&part).map_or(0, |m| m.len());
            let from = if a.resume && have <= a.n { have } else { 0 };
            let mut f = std::fs::OpenOptions::new().create(true).write(true).truncate(from == 0).open(&part).map_err(|e| e.to_string())?;
            f.seek(SeekFrom::Start(from)).map_err(|e| e.to_string())?;
            w.insert(part.clone(), me);
            (f, from)
        };
        p.tell(&Answer { status: 100, n: done, ..Default::default() })?;
        let r = p.pour(a.n - done, |b| {
            let w = self.lan.writer.lock().unwrap();
            if w.get(&part) != Some(&me) {
                return Err("a newer connection took over".into());
            }
            f.write_all(b).map_err(|e| e.to_string())?;
            done += b.len() as u64;
            if kind == "recording" {
                *self.lan.incoming.lock().unwrap() = Some((from.into(), name.clone(), done, a.n));
            }
            Ok(())
        });
        drop(f);
        // What came so far stays, so that it can go on over another connection.
        r?;
        self.lan.writer.lock().unwrap().remove(&part);
        std::fs::rename(&part, &to).map_err(|e| e.to_string())?;
        p.tell(&Answer { status: 200, kind: at, ..Default::default() })
    }

    /// Files that broke off, and recordings no transcript was made from, do not stay.
    pub fn tidy_received(&self) {
        let used: Vec<String> = self.store.list().into_iter().map(|m| m.src).collect();
        for d in std::fs::read_dir(self.received()).into_iter().flatten().flatten() {
            for f in std::fs::read_dir(d.path()).into_iter().flatten().flatten() {
                if !used.contains(&f.path().to_string_lossy().into_owned()) {
                    let _ = std::fs::remove_file(f.path());
                }
            }
            let _ = std::fs::remove_dir(d.path());
        }
    }

    /// The copy of a recording goes with the last transcript made from it.
    pub fn drop_received(&self, src: &str) {
        let p = PathBuf::from(src);
        if p.starts_with(self.received()) && !self.store.list().iter().any(|m| m.src == src) {
            let _ = std::fs::remove_file(&p);
            let _ = p.parent().map(std::fs::remove_dir);
        }
    }

    /* ---------- The laptop that is used ---------- */

    fn pipe(&self, peer: &Peer) -> R<(Pipe, bool)> {
        {
            let mut v = self.lan.pool.lock().unwrap();
            v.retain(|x| x.1.elapsed().as_secs() < 30);
            if let Some((p, _)) = v.pop() {
                return Ok((p, true));
            }
        }
        if let Ok(to) = peer.addr.parse::<SocketAddr>() {
            if let Ok(p) = link::open(peer, to) {
                return Ok((p, false));
            }
        }
        // It may have another address now. One search at a time, and not without a pause.
        let mut last = self.lan.dial.lock().unwrap();
        if last.is_some_and(|t| t.elapsed().as_millis() < 1500) {
            return Err(LOST.into());
        }
        if let Some(p) = self.best(peer) {
            return Ok((p, false));
        }
        *last = Some(Instant::now());
        Err(LOST.into())
    }
    /// Connect over the quickest way there is now, and remember it.
    fn best(&self, peer: &Peer) -> Option<Pipe> {
        for (_, ip) in link::find(Duration::from_millis(400)) {
            let to = SocketAddr::new(ip, link::PORT);
            if let Ok(p) = link::open(peer, to) {
                let _ = self.local(|l| {
                    if let Some(s) = l.server.as_mut().filter(|s| s.id == peer.id) {
                        s.addr = to.to_string();
                    }
                });
                return Some(p);
            }
        }
        None
    }
    /// Wi-Fi may go while the cable stays, or the other way round. As long as the other laptop
    /// answered a moment ago, look for another way to it before giving up.
    fn again(&self, began: Instant, most: u64) -> bool {
        let fresh = self.lan.good.lock().unwrap().is_some_and(|t| t.elapsed().as_secs() < 90);
        let go = fresh && began.elapsed().as_secs() < most;
        if go {
            std::thread::sleep(Duration::from_millis(300));
        }
        go
    }
    pub fn ask(&self, peer: &Peer, m: &str, path: &str, range: Option<&str>, body: &[u8]) -> R<(Answer, Vec<u8>)> {
        let q = Ask { m: m.into(), p: path.into(), range: range.map(String::from), n: body.len() as u64, resume: false };
        let once = ["/api/start", "/api/proof", "/api/relabel", "/api/deep-take"].contains(&path);
        let began = Instant::now();
        // The first page is there without the other laptop too, so it does not wait long.
        let most = if path == "/api/state" { 3 } else { 25 };
        loop {
            let mut p = match self.pipe(&self.server().filter(|s| s.id == peer.id).unwrap_or(peer.clone())) {
                Ok(p) => p.0,
                Err(_) if self.again(began, most) => continue,
                Err(e) => return Err(e),
            };
            let r = p.tell(&q).and_then(|_| p.send(body)).and_then(|_| loop {
                let a: Answer = p.hear()?;
                if a.status != 102 {
                    let b = p.take(a.n as usize)?;
                    break Ok((a, b));
                }
            });
            match r {
                Ok(r) => {
                    *self.lan.good.lock().unwrap() = Some(Instant::now());
                    self.lan.pool.lock().unwrap().push((p, Instant::now()));
                    return Ok(r);
                }
                Err(_) => {
                    // The others went the same way.
                    self.lan.pool.lock().unwrap().clear();
                    if once {
                        // It may have begun although the answer was lost. Do not begin it twice.
                        let (_, j) = self.ask(peer, "POST", "/api/job", None, b"{}")?;
                        let v: Value = serde_json::from_slice(&j).unwrap_or_default();
                        if v["state"] == json!("running") && path != "/api/deep-take" {
                            return Ok((Answer { status: 200, ..Default::default() }, json!({"job": v["n"]}).to_string().into_bytes()));
                        }
                        return Err(LOST.into());
                    }
                    if !self.again(began, most) {
                        return Err(LOST.into());
                    }
                }
            }
        }
    }
    pub fn ask_json(&self, peer: &Peer, what: &str, b: &Value) -> R<Value> {
        let (_, r) = self.ask(peer, "POST", &format!("/api/{what}"), None, b.to_string().as_bytes())?;
        serde_json::from_slice(&r).map_err(|e| e.to_string())
    }
    pub fn ask_bytes(&self, peer: &Peer, what: &str, b: &Value) -> R<Vec<u8>> {
        let (a, r) = self.ask(peer, "POST", &format!("/api/{what}"), None, b.to_string().as_bytes())?;
        if a.kind == "application/octet-stream" {
            return Ok(r);
        }
        let v: Value = serde_json::from_slice(&r).unwrap_or_default();
        Err(v["error"].as_str().unwrap_or("The other laptop could not make the file.").into())
    }

    /// Send a file over and get the path it has there.
    fn hand_over(&self, peer: &Peer, kind: &str, id: &str, name: &str, mut from: impl Read + Seek, n: u64) -> R<String> {
        *self.lan.sending.lock().unwrap() = Sending { on: true, name: name.into(), total: n, began: Some(Instant::now()), ..Default::default() };
        let mut turn = |first: bool| -> R<String> {
            let gone = |_| LOST.to_string();
            let now = self.server().filter(|s| s.id == peer.id).unwrap_or(peer.clone());
            // For a large file, see first whether a cable was plugged in since.
            let mut p = match (n > 50_000_000 || !first).then(|| self.best(&now)).flatten() {
                Some(p) => p,
                None => {
                    self.lan.pool.lock().unwrap().clear();
                    self.pipe(&now)?.0
                }
            };
            p.tell(&Ask { m: "PUT".into(), p: format!("/{kind}/{id}/{name}"), range: None, n, resume: true }).map_err(gone)?;
            let a: Answer = p.hear().map_err(gone)?;
            match a.status {
                200 => return Ok(a.kind),
                100 => {}
                _ => return Err(a.kind),
            }
            let unread = |e| format!("The recording could not be read. {e}");
            from.seek(SeekFrom::Start(a.n)).map_err(unread)?;
            // Small pieces and little patience: going on over another way costs almost nothing.
            p.patience(Duration::from_secs(3));
            let (mut b, mut left) = (vec![0; 256 << 10], n - a.n.min(n));
            {
                let mut s = self.lan.sending.lock().unwrap();
                s.done = a.n;
                s.start = a.n;
                s.began = Some(Instant::now());
            }
            while left > 0 {
                let k = from.read(&mut b).map_err(unread)?.min(left as usize);
                if k == 0 {
                    return Err("The recording changed while it was being sent. Try again.".into());
                }
                p.send(&b[..k]).map_err(gone)?;
                left -= k as u64;
                *self.lan.good.lock().unwrap() = Some(Instant::now());
                let mut s = self.lan.sending.lock().unwrap();
                s.done += k as u64;
                if s.stop {
                    return Err("stopped".into());
                }
            }
            let a: Answer = p.hear().map_err(gone)?;
            p.patience(Duration::from_secs(9));
            self.lan.pool.lock().unwrap().push((p, Instant::now()));
            Ok(a.kind)
        };
        // If the connection breaks, go on over whatever is left, for up to two minutes without any progress.
        let (mut first, mut last, mut since) = (true, 0, Instant::now());
        let r = loop {
            let r = turn(first);
            first = false;
            let (done, stop) = {
                let s = self.lan.sending.lock().unwrap();
                (s.done, s.stop)
            };
            if done > last {
                (last, since) = (done, Instant::now());
            }
            match r {
                Err(e) if e == LOST && !stop && last > 0 && since.elapsed().as_secs() < 120 => std::thread::sleep(Duration::from_millis(700)),
                Err(_) if stop => break Err("stopped".into()),
                r => break r,
            }
        };
        self.lan.sending.lock().unwrap().on = false;
        r
    }
    fn send_recording(&self, peer: &Peer, p: &Path) -> R<String> {
        let id = store::file_id(p)?;
        let f = std::fs::File::open(p).map_err(|_| "That file could not be opened.".to_string())?;
        let n = f.metadata().map_err(|e| e.to_string())?.len();
        let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        self.hand_over(peer, "recording", &id, &name, f, n)
    }
    /// Old .doc files are converted here, where Word is.
    fn send_word(&self, peer: &Peer, p: &Path) -> R<String> {
        let txt = p.extension().is_some_and(|e| e.eq_ignore_ascii_case("txt"));
        let b = if txt { std::fs::read(p).map_err(|_| "That file could not be opened.".to_string())? } else { crate::word::File::open(p)?.0 };
        let name = format!("{}.{}", p.file_stem().and_then(|s| s.to_str()).unwrap_or("Transcript"), if txt { "txt" } else { "docx" });
        let id = link::hex(&link::random::<10>());
        self.hand_over(peer, "word", &id, &name, std::io::Cursor::new(&b), b.len() as u64)
    }

    /// Everything the window asks for while another laptop works.
    pub fn there(self: &Arc<Self>, peer: &Peer, method: &str, path: &str, range: Option<&str>, body: &[u8]) -> Reply {
        if let Some(r) = self.kept(peer, method, path, range, body) {
            return r;
        }
        if method == "GET" {
            return match self.ask(peer, method, path, range, body) {
                Ok((a, b)) => Reply {
                    status: a.status,
                    kind: ["audio/mp4", "video/mp4", "video/webm"].into_iter().find(|k| *k == a.kind).unwrap_or("text/plain"),
                    headers: a.head.into_iter().filter_map(|(k, v)| ["Accept-Ranges", "Content-Range"].into_iter().find(|n| *n == k).map(|n| (n, v))).collect(),
                    body: b,
                },
                Err(_) => Reply { status: 503, kind: "text/plain", headers: vec![], body: vec![] },
            };
        }
        let what = path.strip_prefix("/api/").unwrap_or("");
        let special = ["template-place", "template-off", "start", "proof", "template", "save-word", "export", "get-model", "install-gpu"].contains(&what);
        if !special {
            return match self.ask(peer, method, path, None, body) {
                Ok((_, b)) => Reply { status: 200, kind: "application/json", headers: vec![], body: b },
                Err(_) => lost(),
            };
        }
        let b: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
        said(self.there_special(peer, what, b))
    }
    fn there_special(self: &Arc<Self>, peer: &Peer, what: &str, mut b: Value) -> R<Value> {
        match what {
            "start" | "proof" => {
                if let Some(w) = b["word"].as_str().filter(|w| !w.is_empty()).map(PathBuf::from) {
                    b["word_from"] = json!(w);
                    b["word"] = json!(self.send_word(peer, &w)?);
                }
                if let Some(p) = b["path"].as_str().filter(|p| !p.is_empty()).map(PathBuf::from) {
                    let to = self.send_recording(peer, &p)?;
                    self.local(|l| {
                        l.sent.insert(to.clone(), p.to_string_lossy().into());
                    })?;
                    b["path"] = json!(to);
                }
                self.ask_json(peer, what, &b)
            }
            "template" => {
                let Some(p) = self.shell.pick(true) else { return Ok(json!({"cancelled": true})) };
                let to = self.send_word(peer, &p)?;
                let r = self.ask_json(peer, "template", &json!({"path": to, "name": p.file_name().and_then(|n| n.to_str())}));
                self.mirror(peer);
                r
            }
            "template-place" | "template-off" => {
                let r = self.ask_json(peer, what, &b);
                self.mirror(peer);
                r
            }
            "save-word" => {
                let d = doc(&b)?;
                let out = match self.form_bytes(&d)? { Some(o) => o, None => self.ask_bytes(peer, "word-bytes", &b)? };
                self.keep_word(&d, out, b["again"] == json!(true))
            }
            "export" => {
                let d = doc(&b)?;
                let out = self.ask_bytes(peer, "export-bytes", &b)?;
                self.keep_export(&d, b["kind"].as_str().unwrap_or("docx"), out, b["times"] != json!(false), b["again"] == json!(true))
            }
            _ => Err("Do this on the other laptop.".into()),
        }
    }

    /* ---------- Settings of this laptop ---------- */

    pub fn lan_state(&self, show_code: bool) -> Value {
        let l = self.lan.local.lock().unwrap().clone();
        let on = self.lan.host.lock().unwrap().is_some();
        let code = (show_code && on).then(|| {
            let mut c = self.lan.code.lock().unwrap();
            if c.as_ref().is_none_or(|c| c.tries >= 5 || c.made.elapsed().as_secs() > 540) {
                let n = u64::from_le_bytes(link::random()) % 1_000_000;
                *c = Some(Code { digits: format!("{n:06}"), made: Instant::now(), seen: Instant::now(), tries: 0 });
            }
            let c = c.as_mut().unwrap();
            c.seen = Instant::now();
            c.digits.clone()
        });
        let seen = self.lan.seen.lock().unwrap();
        json!({
            "pedals": l.pedals, "name": my_name(), "share": l.share, "sharing": on, "code": code,
            "addresses": if show_code && on { link::mine() } else { vec![] },
            "guests": l.guests.iter().map(|g| json!({"id": g.id, "name": g.name, "on": seen.get(&g.id).is_some_and(|t| t.elapsed().as_secs() < 20)})).collect::<Vec<_>>(),
            "server": l.server.as_ref().map(|s| &s.name), "using": l.using && l.server.is_some(),
            "problem": *self.lan.problem.lock().unwrap(),
        })
    }

    /// Requests that are always about this laptop. None: not one of them.
    pub fn own(self: &Arc<Self>, what: &str, b: &Value) -> Option<R<Value>> {
        Some((|| match what {
            "pick" => Ok(json!({"path": self.shell.pick(b["word"] == json!(true))})),
            "reveal" => {
                self.reveal();
                Ok(json!({}))
            }
            "pedals" => {
                self.local(|l| l.pedals = b.clone())?;
                Ok(json!({}))
            }
            "now" => Ok(self.now()),
            // The Word file is on the laptop it was saved on.
            "word-back" => self.word_back(b),
            "word-due" => self.due(),
            "word-shut" => self.let_go(b["id"].as_str().unwrap_or("")),
            "word-again" => self.open_again(),
            "form" | "form-pick" | "form-place" | "form-off" => self.form(what, b),
            // Shortcuts belong to the laptop that is typed on.
            "short" => {
                if b["list"].is_object() {
                    let l = crate::short::given(&b["list"]);
                    self.local(|x| x.short = l)?;
                }
                Ok(json!({"list": self.lan.local.lock().unwrap().short}))
            }
            "short-word" | "short-file" => {
                let word = if what == "short-word" { crate::short::from_word()? } else {
                    let Some(p) = self.shell.pick_list() else { return Ok(json!({"cancelled": true})) };
                    crate::short::from_file(&p)?
                };
                let mut r = json!({});
                self.local(|l| r = crate::short::add(&mut l.short, word))?;
                Ok(r)
            }
            // Each laptop keeps itself up to date.
            "update" => Ok(json!({"is": self.update.state(), "version": crate::update::version(), "auto": !self.updates_off(), "can": crate::update::installed(&self.home)})),
            "update-auto" => {
                let off = b["on"] == json!(false);
                self.local(|l| l.updates_off = off)?;
                if off {
                    self.update.forget(&self.store.dir);
                }
                Ok(json!({}))
            }
            "update-look" => {
                self.update.look(&self.store.dir);
                Ok(json!({"is": self.update.state()}))
            }
            "update-now" => self.update_now().map(|_| json!({})),
            // Where the user is in a transcript belongs to the laptop they sit at.
            "seat" => {
                let id = b["id"].as_str().unwrap_or("");
                // Which of these was worked on last, for the top of the first page.
                if let Ok(of) = serde_json::from_value::<Vec<(String, u64)>>(b["of"].clone()) {
                    return Ok(self.store.last_seat(&of).map_or(json!({}), |(id, s)| json!({"id": id, "ms": s.ms})));
                }
                if let Some(row) = b["row"].as_u64() {
                    self.store.set_seat(id, |s| (s.row, s.ms, s.when) = (row as u32, b["ms"].as_i64().unwrap_or(0), crate::store::now()))?;
                }
                let s = self.store.seat(id);
                let file = Path::new(&s.file);
                Ok(json!({"row": s.row, "ms": s.ms, "plain": s.plain, "times": s.times, "form": s.form, "wait": s.wait, "file": if file.is_file() { file.file_name().and_then(|n| n.to_str()).unwrap_or("") } else { "" }}))
            }
            "link" => Ok(self.lan_state(b["code"] == json!(true))),
            "link-share" => {
                self.share(b["on"] == json!(true)).inspect_err(|_| {
                    let _ = self.local(|l| l.share = false);
                })?;
                Ok(self.lan_state(true))
            }
            "link-find" => Ok(json!(link::find(Duration::from_millis(900)).into_iter().fold(vec![], |mut v: Vec<(String, IpAddr)>, x| {
                if !v.iter().any(|y| y.0 == x.0) {
                    v.push(x)
                }
                v
            }).into_iter().filter(|(n, _)| cfg!(feature = "dev") || *n != my_name()).map(|(name, ip)| json!({"name": name, "addr": ip})).collect::<Vec<_>>())),
            "link-pair" => {
                let ip: IpAddr = b["addr"].as_str().unwrap_or("").trim().parse().map_err(|_| "That is not an address. It looks like 192.168.1.20.".to_string())?;
                let code: String = b["code"].as_str().unwrap_or("").chars().filter(char::is_ascii_digit).collect();
                if code.len() != 6 {
                    return Err("The code has six digits.".into());
                }
                let p = link::pair(SocketAddr::new(ip, link::PORT), &code, &my_name()).map_err(|e| if e.starts_with("That code") || e == "pairing failed" { "That code is not right, or it has expired. Look at the other laptop again.".to_string() } else { LOST.into() })?;
                self.share(false)?;
                self.lan.pool.lock().unwrap().clear();
                self.local(|l| {
                    l.server = Some(p);
                    l.using = true;
                })?;
                Ok(self.lan_state(false))
            }
            "link-use" => {
                self.lan.pool.lock().unwrap().clear();
                self.local(|l| l.using = b["on"] == json!(true) && l.server.is_some())?;
                Ok(self.lan_state(false))
            }
            "link-forget" => {
                self.local(|l| match b["id"].as_str() {
                    Some(id) => l.guests.retain(|g| g.id != id),
                    None => {
                        // What is kept here stays, as this laptop's own.
                        l.server = None;
                        l.using = false;
                        l.copies.clear();
                    }
                })?;
                Ok(self.lan_state(false))
            }
            "link-sending" => {
                let s = self.lan.sending.lock().unwrap();
                let secs = s.began.map_or(0.0, |t| t.elapsed().as_secs_f64());
                Ok(json!({"on": s.on, "name": s.name, "done": s.done, "total": s.total, "speed": if secs > 0.5 { s.done.saturating_sub(s.start) as f64 / secs } else { 0.0 }}))
            }
            "link-stop" => {
                self.lan.sending.lock().unwrap().stop = true;
                Ok(json!({}))
            }
            _ => Err(String::from("\0")),
        })())
        .filter(|r| !matches!(r, Err(e) if e == "\0"))
    }
}
fn doc(b: &Value) -> R<Doc> {
    serde_json::from_value(b["doc"].clone()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    #[test]
    fn names_from_outside_stay_in_their_folder() {
        for (a, b) in [("call 1.mp4", "call 1.mp4"), ("../../x.wav", "_.._x.wav"), ("C:\\a\\b.mp3", "C__a_b.mp3"), ("con.wav", "_con.wav"), ("..", "_"), ("x.m p4", "x.mp4"), ("മലയാളം.m4a", "മലയാളം.m4a")] {
            assert_eq!(super::plain(a), b, "{a}");
        }
    }
}
