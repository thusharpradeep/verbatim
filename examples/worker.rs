//! The transcriber on its own, for measuring accuracy: `worker --worker task.json`.
#![allow(dead_code)]
#[path = "../src/assign.rs"] mod assign;
#[path = "../src/back.rs"] mod back;
#[path = "../src/deep.rs"] mod deep;
#[path = "../src/engine.rs"] mod engine;
#[path = "../src/media.rs"] mod media;
#[path = "../src/word.rs"] mod word;
#[path = "../src/proof.rs"] mod proof;
#[path = "../src/spell.rs"] mod spell;
#[path = "../src/stops.rs"] mod stops;
#[path = "../src/store.rs"] mod store;
#[path = "../src/style.rs"] mod style;
#[path = "../src/voice.rs"] mod voice;
#[path = "../src/worker.rs"] mod worker;
/// `--merge transcript.json found.json` shows what the deep check would add.
fn merge(a: &[String]) {
    let mut o: worker::Outcome = serde_json::from_slice(&std::fs::read(&a[2]).unwrap()).unwrap();
    let f: deep::Found = serde_json::from_slice(&std::fs::read(&a[3]).unwrap()).unwrap();
    let mut sp: Vec<store::Speaker> = (0..o.speakers).map(|i| store::Speaker { name: format!("Speaker {}", i + 1) }).collect();
    println!("added {}", deep::merge(&mut o.rows, &mut sp, &f));
    for r in o.rows {
        println!("{:6.2}-{:6.2} S{} {:?} {}", r.s as f32 / 1000.0, r.e as f32 / 1000.0, r.spk + 1, r.flags, r.text);
    }
}

/// `--proof transcript.json file.docx task.json out.docx` checks a Word file. The task gives the
/// recording, the engine and the second model.
fn check(a: &[String]) {
    let o: worker::Outcome = serde_json::from_slice(&std::fs::read(&a[2]).unwrap()).unwrap();
    let f = word::File::open(std::path::Path::new(&a[3])).unwrap().1;
    let ms = o.rows.last().unwrap().e;
    let heard = store::Doc { ms, rows: o.rows, ..Default::default() };
    let how = proof::How { strict: std::env::var_os("STRICT").is_some(), voices: std::env::var_os("VOICES").is_some(), ..Default::default() };
    let d = proof::compare(&f, &heard, &how).unwrap();
    println!("found {:.2}, {} differences", d.found, d.hunks.len());
    let mut t: worker::Task = serde_json::from_slice(&std::fs::read(&a[4]).unwrap()).unwrap();
    t.clips = Some(d.hunks.iter().map(|h| ((h.s - 1900).max(0), h.e + 1900)).collect());
    t.rows = None;
    t.out = "/tmp/second.json".into();
    std::fs::write("/tmp/second-task.json", serde_json::to_vec(&t).unwrap()).unwrap();
    let mut got: Vec<Vec<engine::Word>> = vec![];
    if !d.hunks.is_empty() {
        let mut c = std::process::Command::new(std::env::current_exe().unwrap()).args(["--worker", "/tmp/second-task.json"]).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::null()).spawn().unwrap();
        let _in = c.stdin.take();
        c.wait().unwrap();
        got = serde_json::from_slice(&std::fs::read("/tmp/second.json").unwrap()).unwrap();
    }
    let (rows, speakers) = proof::decide(d, &got, &how);
    for r in &rows {
        for x in &r.alts {
            let now: Vec<&str> = r.words.iter().skip_while(|w| w.s != x.at).take(x.n).map(|w| w.t.as_str()).collect();
            println!("{:5} {:6.2}s  {}  [{}] -> [{}] or [{}]   in: {}", x.kind, x.s as f32 / 1000.0, speakers[r.spk as usize].name, if x.kind == "fixed" { x.was.clone() } else { now.join(" ") }, x.say, x.or, r.text.chars().take(70).collect::<String>());
        }
        if r.flags.iter().any(|f| f == "new") {
            println!("new   {:6.2}s  {}  {}", r.s as f32 / 1000.0, speakers[r.spk as usize].name, r.text);
        }
    }
    let parts = rows.iter().filter_map(|r| r.p.map(|p| p as u32)).collect();
    std::fs::write(&a[5], f.export(&store::Doc { rows, speakers, parts, ..Default::default() }, &style::House::default()).unwrap()).unwrap();
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a.get(1).is_some_and(|x| x == "--merge") {
        return merge(&a);
    }
    if a.get(1).is_some_and(|x| x == "--proof") {
        return check(&a);
    }
    std::process::exit(worker::main(std::path::Path::new(a.last().unwrap())));
}
