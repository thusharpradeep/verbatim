//! A made-up "other laptop" in the same process, whose answers each test decides.
use super::*;
use crate::app::Shell;
use crate::assign::Row;
use crate::link::{greet, hex, Answer, Ask, Came};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering::SeqCst};
struct Nothing;
impl Shell for Nothing {
    fn pick(&self, _: bool) -> Option<PathBuf> { None }
    fn pick_list(&self) -> Option<PathBuf> { None }
    fn save_as(&self, _: &str, _: &str) -> Option<PathBuf> { None }
    fn open_url(&self, _: &str) {}
    fn reveal(&self, _: &Path) {}
    fn awake(&self, _: bool) {}
    fn admit(&self) -> R<()> { Ok(()) }
}
type Said = Arc<dyn Fn(&str, Value) -> Value + Send + Sync>;
fn two(say: Said) -> (Arc<App>, Peer) {
    static N: AtomicU32 = AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!("verbatim-test-{}-{}", std::process::id(), N.fetch_add(1, SeqCst)));
    let a = App::new(dir.join("home"), dir.join("data"), Box::new(Nothing));
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let peer = Peer { id: hex(&[7; 16]), key: hex(&[9; 32]), name: "OLD".into(), addr: l.local_addr().unwrap().to_string() };
    let know = peer.clone();
    std::thread::spawn(move || {
        for s in l.incoming().flatten() {
            let (know, say) = (know.clone(), say.clone());
            std::thread::spawn(move || {
                let Ok(Came::Known(mut p)) = greet(s, "OLD", |_| Some(know.clone()), || None) else { return };
                while let Ok(q) = p.hear::<Ask>() {
                    let b = p.take(q.n as usize).unwrap();
                    let v = say(q.p.trim_start_matches("/api/"), serde_json::from_slice(&b).unwrap_or(Value::Null));
                    let b = v.to_string().into_bytes();
                    if p.tell(&Answer { status: 200, n: b.len() as u64, ..Default::default() }).and_then(|_| p.send(&b)).is_err() { return }
                }
            });
        }
    });
    let p = peer.clone();
    a.local(|l| { l.server = Some(p); l.using = true }).unwrap();
    (a, peer)
}
const ID: &str = "00112233445566778899";
const ID2: &str = "aa112233445566778899";
fn doc(id: &str, text: &str, updated: u64) -> Doc {
    Doc { id: id.into(), name: "made up".into(), src: format!("/x/received/{id}/a.wav"), updated, rows: vec![Row { id: 1, text: text.into(), ..Default::default() }], ..Default::default() }
}
fn meta(d: &Doc) -> Meta {
    Meta { id: d.id.clone(), src: d.src.clone(), name: d.name.clone(), ms: 0, updated: d.updated, review: 0, total: 0, speakers: 0, word: false, shape: String::new() }
}
fn state(l: Vec<Meta>) -> Value {
    json!({"recent": l, "settings": Settings::default()})
}
fn call(a: &Arc<App>, what: &str, b: Value) -> Value {
    serde_json::from_slice(&a.handle("POST", &format!("/api/{what}"), None, b.to_string().as_bytes()).body).unwrap()
}
fn until(s: u64, f: impl Fn() -> bool) -> bool {
    let t = Instant::now();
    while t.elapsed().as_secs() < s { if f() { return true } std::thread::sleep(Duration::from_millis(50)) }
    false
}
/// The other laptop's store, with the same answers as the real one.
#[derive(Default)]
struct There { docs: std::collections::BTreeMap<String, Doc>, refuse_delete: bool, refuse_save: u32, log: Vec<String> }
fn real(t: Arc<Mutex<There>>) -> Said {
    Arc::new(move |what, b| {
        let mut t = t.lock().unwrap();
        let id = b["id"].as_str().or(b["doc"]["id"].as_str()).unwrap_or("").to_string();
        t.log.push(format!("{what} {id}"));
        match what {
            "state" => state(t.docs.values().map(meta).collect()),
            "open" => t.docs.get(&id).map_or(json!({"error": "gone"}), |d| json!(d)),
            "save" if t.refuse_save > 0 => { t.refuse_save -= 1; json!({"error": "Your changes could not be saved: disk full"}) }
            "save" => match serde_json::from_value::<Doc>(b["doc"].clone()) { Ok(mut d) if t.docs.contains_key(&id) => { d.src = t.docs[&id].src.clone(); d.updated = crate::store::now(); let u = d.updated; t.docs.insert(id, d); json!({"updated": u}) } _ => json!({"error": "This transcript could not be opened."}) },
            "delete" if t.refuse_delete => json!({"error": "access denied"}),
            "delete" => { t.docs.remove(&id); json!({}) }
            _ => json!({"error": "no"}),
        }
    })
}
fn there(d: Vec<Doc>) -> Arc<Mutex<There>> {
    Arc::new(Mutex::new(There { docs: d.into_iter().map(|d| (d.id.clone(), d)).collect(), ..Default::default() }))
}
fn ids(a: &Arc<App>) -> Vec<String> {
    call(a, "state", json!({}))["recent"].as_array().unwrap().iter().map(|m| m["id"].as_str().unwrap().to_string()).collect()
}
#[test]
#[ignore = "takes half a minute"]
fn deleted_after_pairing_again() {
    let t = there(vec![doc(ID, "one", 100)]);
    let (a, peer) = two(real(t.clone()));
    assert!(until(30, || a.store.has(ID)), "copied");
    call(&a, "link-forget", json!({}));
    a.local(|l| { l.server = Some(peer); l.using = true }).unwrap();
    call(&a, "delete", json!({"id": ID}));
    println!("listed right after deleting: {:?}", ids(&a));
    println!("came back to this laptop: {}", until(30, || a.store.has(ID)));
}
#[test]
#[ignore = "takes half a minute"]
fn delete_refused_there() {
    let t = there(vec![doc(ID, "one", 100)]);
    let (a, _) = two(real(t.clone()));
    assert!(until(30, || a.store.has(ID)), "copied");
    t.lock().unwrap().refuse_delete = true;
    call(&a, "delete", json!({"id": ID}));
    println!("refused once: came back {}", until(30, || a.store.has(ID)));
}
#[test]
#[ignore = "takes half a minute"]
fn save_refused_there_once() {
    let t = there(vec![doc(ID, "one", 100)]);
    let (a, _) = two(real(t.clone()));
    assert!(until(30, || a.store.has(ID)), "copied");
    std::thread::sleep(Duration::from_millis(1100));
    t.lock().unwrap().refuse_save = 1;
    let mut d = a.store.get(ID).unwrap();
    d.rows[0].text = "edited here".into();
    call(&a, "save", json!({"doc": d}));
    println!("after one refused save the other laptop ever gets the edit: {}", until(25, || t.lock().unwrap().docs[ID].rows[0].text == "edited here"));
    println!("still linked: {}", a.copies(|l| l.copies.contains_key(ID)));
}
#[test]
#[ignore = "takes half a minute"]
fn edit_while_a_newer_one_is_fetched() {
    let t = there(vec![doc(ID, "one", 100)]);
    let slow = Arc::new(AtomicU32::new(0));
    let (r, s) = (real(t.clone()), slow.clone());
    let (a, _) = two(Arc::new(move |w, b| { let v = r(w, b); if w == "open" { std::thread::sleep(Duration::from_millis(s.load(SeqCst) as u64)) } v }));
    assert!(until(30, || a.store.has(ID)), "copied");
    std::thread::sleep(Duration::from_millis(1500));
    t.lock().unwrap().docs.insert(ID.into(), doc(ID, "two, from there", crate::store::now() + 5));
    ids(&a);
    slow.store(3000, SeqCst);
    let b = a.clone();
    let h = std::thread::spawn(move || call(&b, "open", json!({"id": ID})));
    std::thread::sleep(Duration::from_millis(800));
    let mut d = a.store.get(ID).unwrap();
    d.rows[0].text = "typed here meanwhile".into();
    println!("save: {}", call(&a, "save", json!({"doc": d})));
    h.join().unwrap();
    println!("kept text: {}", a.store.get(ID).unwrap().rows[0].text);
}
#[test]
#[ignore = "takes half a minute"]
fn opening_a_kept_one_while_another_is_copied() {
    let t = there(vec![doc(ID, "one", 100)]);
    let r = real(t.clone());
    let (a, _) = two(Arc::new(move |w, b| { if w == "open" && b["id"] == json!(ID2) { std::thread::sleep(Duration::from_secs(12)) } r(w, b) }));
    assert!(until(30, || a.store.has(ID)), "copied");
    t.lock().unwrap().docs.insert(ID2.into(), doc(ID2, "big", 200));
    assert!(until(40, || t.lock().unwrap().log.len() > 0 && a.keep.one.try_lock().is_err()));
    let s = Instant::now();
    let d = call(&a, "open", json!({"id": ID}));
    println!("opening a transcript that is here took {:?} ({})", s.elapsed(), d["rows"][0]["text"]);
}
#[test]
#[ignore = "takes half a minute"]
fn result_of_a_job_cannot_be_fetched() {
    let t = there(vec![doc(ID, "one", 100)]);
    let bad = Arc::new(AtomicU32::new(0));
    let (r, s) = (real(t.clone()), bad.clone());
    let (a, _) = two(Arc::new(move |w, b| if w == "open" && s.load(SeqCst) == 1 { json!({"error": "could not be opened"}) } else { r(w, b) }));
    assert!(until(30, || a.store.has(ID)), "copied");
    t.lock().unwrap().docs.insert(ID.into(), doc(ID, "new speakers from the job", crate::store::now()));
    bad.store(1, SeqCst);
    let d = call(&a, "open", json!({"id": ID, "take": true}));
    println!("after the job the window shows: {} {}", d["rows"][0]["text"], d["error"]);
}
#[test]
#[ignore = "takes half a minute"]
fn clock_set_back() {
    let t = there(vec![doc(ID, "one", 100)]);
    let (a, _) = two(real(t.clone()));
    assert!(until(30, || a.store.has(ID)), "copied");
    // The clock was 1000 seconds fast when it was copied.
    a.local(|l| l.copies.get_mut(ID).unwrap().here += 1000).unwrap();
    let mut d = a.store.get(ID).unwrap();
    d.rows[0].text = "edited here".into();
    std::thread::sleep(Duration::from_millis(1100));
    call(&a, "save", json!({"doc": d}));
    println!("clock: edit sent {}", until(14, || t.lock().unwrap().docs[ID].rows[0].text == "edited here"));
    t.lock().unwrap().docs.insert(ID.into(), doc(ID, "from there", crate::store::now() + 5));
    ids(&a);
    println!("clock: opening shows {}", call(&a, "open", json!({"id": ID}))["rows"][0]["text"]);
}
#[test]
#[ignore = "takes half a minute"]
fn deleted_while_it_is_being_copied() {
    let t = there(vec![doc(ID, "one", 100)]);
    let r = real(t.clone());
    let (a, _) = two(Arc::new(move |w, b| { let v = r(w, b); if w == "open" { std::thread::sleep(Duration::from_secs(3)) } v }));
    assert!(until(40, || t.lock().unwrap().log.iter().any(|l| l.starts_with("open"))));
    println!("delete: {}", call(&a, "delete", json!({"id": ID})));
    println!("deleted while copying, came back: {}", until(8, || a.store.has(ID)));
    println!("listed: {:?}", ids(&a));
}
#[test]
#[ignore = "takes half a minute"]
fn list_that_cannot_be_read_for_a_moment() {
    let dir = std::env::temp_dir().join(format!("index-{}", std::process::id()));
    let s = crate::store::Store::new(dir.clone());
    s.put(&mut doc(ID, "one", 1)).unwrap();
    s.put(&mut doc(ID2, "two", 1)).unwrap();
    std::fs::write(dir.join("index.vbt"), b"").unwrap();
    s.put(&mut doc(ID, "one", 1)).unwrap();
    println!("listed {} of 2, files {}", s.list().len(), s.has(ID) && s.has(ID2));
}
#[test]
#[ignore = "takes half a minute"]
fn a_second_guest() {
    let t = there(vec![doc(ID, "sent by another laptop", 100)]);
    let (a, _) = two(real(t.clone()));
    println!("sent from here: {}, copied here by itself: {}", a.copies(|l| l.sent.len()), until(30, || a.store.has(ID)));
}
#[test]
#[ignore = "takes half a minute"]
fn deleted_offline_then_paired_again() {
    let t = there(vec![doc(ID, "one", 100)]);
    let (a, peer) = two(real(t.clone()));
    assert!(until(30, || a.store.has(ID)), "copied");
    a.local(|l| l.server.as_mut().unwrap().addr = "127.0.0.1:9".into()).unwrap();
    call(&a, "link-use", json!({"on": true}));
    call(&a, "delete", json!({"id": ID}));
    call(&a, "link-forget", json!({}));
    a.local(|l| { l.server = Some(peer); l.using = true }).unwrap();
    println!("deleted while off, paired again: came back {}", until(25, || a.store.has(ID)));
}
