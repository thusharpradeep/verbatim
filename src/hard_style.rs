use super::*;
fn apply(rows: &mut [Row], language: &str, lib: &std::path::Path) -> (usize, usize, usize) {
    let mut m = lib.is_file().then(|| crate::stops::Reader::new(lib).unwrap());
    super::apply(rows, language, &mut |v| {
        let m = m.as_mut().ok_or("no model")?;
        v.iter().map(|w| m.read(&w.iter().map(String::as_str).collect::<Vec<_>>())).collect()
    })
}
fn mk(spk: i32, s: i64, t: &[&str]) -> Row {
    let words: Vec<Word> = t.iter().enumerate().map(|(i, t)| Word { t: t.to_string(), s: s + i as i64 * 300, e: s + i as i64 * 300 + 250, p: 1.0 }).collect();
    Row { spk, s, e: words.last().map_or(s, |w| w.e), text: join(&words), words, ..Default::default() }
}
fn one(t: &str) -> String {
    let mut r = vec![mk(0, 0, &t.split(' ').collect::<Vec<_>>())];
    apply(&mut r, "en", std::path::Path::new("/none"));
    r[0].text.clone()
}
#[test]
fn show() {
    for t in ["She went to the ER last night. He stayed.", "They took him to the ER. The doctor said no.", "He had a 9 mm pistol and a 40 mm round.", "It was 9 mm. He fired.", "see—him, then he left", "He was tired—very tired, and left.", "I got bread, milk, etc. and then left.", "He has a Ph.D. in law.", "iPhone rang. iPhone again.", "The U.S. army came at 5 a.m. and left.", "No. 5 is here. No. I was not.", "e.g. this one, i.e. that.", "Wait... what?! no. yes?! ok", "It was 3.5 at 10:30. mail john@x-y.com. www.x-y.com/a-b.", "\"hello,\" he said uh \"fine.\" she left", "He said — and", "-Word next one", "\u{2014}Word next one", "a \u{2014}, b", "50 %\u{2014} and", "was\u{2014}... then", "\"\u{2014}Hello there\"", "$5\u{2013}$10 or 9\u{2013}5 or -5 or \u{2013}5", "well\u{2026} uh yes", "Uh uh. Uh, no uh-uh.", "I said um? no", "uh", "(uh) uh (he uh said) uh", "J. uh Smith", "the uh, uh, um park", "a uh- b", "a uh\u{2014}b", "I, uh. I. uh", "uh: yes uh; no", "um um um", "He is at St. uh John's", "\u{201c}i said\u{201d} i'm", "'cause uh. 'Cause"] {
        println!("{t:60} => {}", one(t));
    }
    for (l, t) in [("pt", "Eu vi um carro na rua."), ("de", "Er kam um 5 Uhr und er ging um 6."), ("it", "Ho visto i ragazzi e i cani."), ("pl", "Jan i Anna i Piotr."), ("nl", "Ik was er gisteren."), ("ka", "\u{10d2}\u{10d0}\u{10db}\u{10d0}\u{10e0}\u{10ef}\u{10dd}\u{10d1}\u{10d0} \u{10db}\u{10d4}."), ("tr", "ilk i.")] {
        let mut r = vec![mk(0, 0, &t.split(' ').collect::<Vec<_>>())];
        apply(&mut r, l, std::path::Path::new("/none"));
        println!("{l} {t} => {}", r[0].text);
    }
}
#[test]
fn fold_end() {
    for t in ["I was [overtalk]", "I was (overtalk)", "(overtalk)", "[overtalk] - yes", "I . . . was", "(over talk), yes (over talk). No", "a (over talk)", "... ... ...", "(over"] {
        let w: Vec<Word> = t.split(' ').map(|t| Word { t: t.into(), s: 0, e: 0, p: 1.0 }).collect();
        let r = std::panic::catch_unwind(|| fold(w, &[House::default()]));
        println!("{t:30} => {:?}", r.map(|w| join(&w)).map_err(|_| "PANIC"));
    }
}
struct Rnd(u64);
impl Rnd {
    fn n(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % n
    }
    fn of<'a>(&mut self, v: &[&'a str]) -> &'a str {
        v[self.n(v.len())]
    }
}
const ODD: &[&str] = &["um", "uh,", "Uh.", "uh?", "ER", "mm", "9", "the", "The", "car", "Car.", "i", "I'm", "i'll", "No.", "Mr.", "U.S.", "a.m.", "e.g.", "...", "?!", "what?!", "3.5", "10:30", "a@b-c.de", "www.a-b.de/x--y", "-", "--", "\u{2014}", "\u{2013}", "-,", "\u{2014},", "was\u{2014}did", "was-", "-was", "was--did,", "was\u{2014},", "\u{2014}was", "\u{2014}?", "a\u{2014}b\u{2014}c", "-5", "9\u{2013}5", "up-to-date", "\"so", "so.\"", "(he", "said)", "[inaudible]", "[overtalk]", "[inaudible],", "\u{d35}\u{d3e}\u{d15}\u{d4d}\u{d15}\u{d4d}", "\u{d35}\u{d3e}\u{d15}\u{d4d}\u{d15}\u{d4d}.", "\u{d35}\u{d4d}\u{2014}\u{d15}\u{d4d}", "\u{306f}\u{3044}\u{3002}", "\u{306f}\u{3044}", "\u{306f}\u{2014}\u{3044}", "\u{0645}\u{0631}\u{062d}\u{0628}\u{0627}.", "\u{0645}\u{2014}\u{0628}", "\u{1f600}", "e\u{301}t\u{e9}.", "13th", "'cause", "\u{2018}yes\u{2019}", ".", "?", "!", ",", "$5\u{2013}$6", "b.", "B.", "J."];
fn norm(t: &str) -> String {
    t.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}
fn cover(r: &Row, a: &Alt) -> Option<String> {
    let i = r.words.iter().position(|w| w.s == a.at)?;
    Some(if a.n == 0 { norm(&r.words[i].t) } else { r.words[i..(i + a.n).min(r.words.len())].iter().map(|w| norm(&w.t)).collect() })
}
#[test]
fn fuzz() {
    let mut g = Rnd(0x9E3779B97F4A7C15);
    let mut bad: std::collections::BTreeMap<&str, (usize, String)> = Default::default();
    let mut note = |k: &'static str, x: String| { let e = bad.entry(k).or_insert((0, x.clone())); e.0 += 1; if x.len() < e.1.len() { e.1 = x } };
    for round in 0..4_000u32 {
        let nr = 1 + g.n(3);
        let mut t0 = 0i64;
        let mut rows: Vec<Row> = vec![];
        for _ in 0..nr {
            let n = g.n(7);
            let ws: Vec<&str> = (0..n).map(|_| g.of(ODD)).collect();
            let mut r = mk(g.n(2) as i32, t0, &ws);
            if r.words.is_empty() { r.text = if g.n(2) == 0 { String::new() } else { "uh the \u{2014} text".into() } }
            t0 += n as i64 * 300 + [100, 300, 6000][g.n(3)];
            for _ in 0..g.n(3) {
                if n == 0 { break }
                let i = g.n(n);
                let k = g.n(n - i + 1);
                let k = if k == 0 && g.n(2) == 0 { 1 } else { k };
                let at = r.words[i].s;
                if r.alts.iter().any(|a: &Alt| { let x = ((a.at - r.words[0].s) / 300) as usize; x < i + k.max(1) && i < x + a.n.max(1) }) { continue }
                r.alts.push(Alt { at, n: k, before: k == 0 && i == 0, say: if g.n(3) == 0 { "um".into() } else { "van".into() }, kind: "ask".into(), ..Default::default() });
                r.flag("ask");
            }
            rows.push(r);
        }
        let show = |r: &[Row]| r.iter().map(|r| format!("{}:{:?}{:?}", r.spk, r.text, r.alts.iter().map(|a| (a.at - r.words.first().map_or(0, |w| w.s), a.n, a.say.as_str())).collect::<Vec<_>>())).collect::<Vec<_>>().join(" | ");
        let was = rows.clone();
        let want: Vec<Vec<Option<String>>> = rows.iter().map(|r| r.alts.iter().map(|a| cover(r, a)).collect()).collect();
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| apply(&mut rows, "en", std::path::Path::new("/none"))));
        if r.is_err() { note("panic", show(&was)); continue }
        for (i, r) in rows.iter().enumerate() {
            if !r.words.is_empty() && join(&r.words) != r.text { note("text", show(&was)) }
            if r.words.is_empty() && r.text != was[i].text { note("empty row changed", show(&was)) }
            for (a, w) in r.alts.iter().zip(&want[i]) {
                if a.kind == "fixed" { continue }
                match (cover(r, a), w) {
                    (None, Some(_)) => note("alt lost", show(&was)),
                    (Some(x), Some(y)) if x != *y && !(a.n == 0 && y.starts_with(&x)) => note("alt moved", format!("{} => {} [{x}] want [{y}]", show(&was), show(&rows))),
                    _ => {}
                }
            }
            let c = |r: &Row| r.words.iter().map(|w| norm(&w.t)).collect::<String>().replace("um", "");
            if c(r) != c(&was[i]) { note("letters lost", format!("{} => {}", show(&was), show(&rows))) }
            let sym = |r: &Row| r.text.chars().filter(|c| "%$\u{1f600}\"()[]".contains(*c)).count();
            if sym(r) != sym(&was[i]) { note("symbol lost", format!("{} => {}", show(&was), show(&rows))) }
            if r.words.windows(2).any(|w| w[0].s > w[1].s) { note("times go back", format!("{} => {:?}", show(&was), r.words.iter().map(|w| (w.t.as_str(), w.s)).collect::<Vec<_>>())) }
            if r.words.windows(2).any(|w| w[0].s == w[1].s) { note("same start", format!("{} => {:?}", show(&was), r.words.iter().map(|w| (w.t.as_str(), w.s)).collect::<Vec<_>>())) }
        }
        let once: Vec<String> = rows.iter().map(|r| r.text.clone()).collect();
        let al = rows.iter().map(|r| r.alts.clone()).collect::<Vec<_>>();
        let (n, ..) = apply(&mut rows, "en", std::path::Path::new("/none"));
        let twice: Vec<String> = rows.iter().map(|r| r.text.clone()).collect();
        if once != twice { note("not idempotent", format!("{} => {once:?} => {twice:?}", show(&was))) } else if n > 0 { note("counts again", show(&was)) }
        if al != rows.iter().map(|r| r.alts.clone()).collect::<Vec<_>>() { note("alts change again", show(&was)) }
        // paper
        let h = House::default();
        for t in &once { let p = paragraphs(t, &h); let a: Vec<String> = p.join(" ").split_whitespace().map(String::from).collect(); let b: Vec<String> = t.split_whitespace().flat_map(|t| h.show(t).split_whitespace().map(String::from).collect::<Vec<_>>()).collect(); if a != b { note("paper", t.clone()) } raised(t); }
        let d = Doc { rows: rows.clone(), speakers: vec![], ..Default::default() };
        pieces(&d, &h);
        let _ = round;
    }
    for (k, v) in &bad { println!("{k}: {} e.g. {}\n", v.0, v.1) }
}
#[test]
fn model_twice() {
    let Some(lib) = std::env::var_os("VERBATIM_ORT") else { return };
    let lib = std::path::Path::new(&lib);
    let mut g = Rnd(77);
    let s = ["I was working at the restaurant with my cousin", "he told me the car was not his", "did you see him there that night", "we went to the store because my brother was hungry", "I do not know what you mean", "she called the police and they came", "the man had a red jacket and a blue hat", "okay so what happened next", "I walked into the house and saw them", "they were at the park every day"];
    let (mut diff, mut total) = (0, 0);
    for _ in 0..150 {
        let mut rows = vec![];
        let mut t0 = 0;
        for _ in 0..4 {
            let mut w: Vec<String> = vec![];
            for _ in 0..1 + g.n(3) {
                let x = s[g.n(s.len())].split(' ').collect::<Vec<_>>();
                let cut = g.n(x.len());
                for (i, t) in x.iter().enumerate() {
                    w.push(if i + 1 == x.len() || i == cut { format!("{t}.") } else { t.to_string() });
                    if g.n(14) == 0 { w.push("uh".into()) }
                }
            }
            let mut up = true;
            for t in w.iter_mut() { if up { *t = recase(t, true) } up = t.ends_with('.') }
            rows.push(mk(g.n(2) as i32, t0, &w.iter().map(|x| x.as_str()).collect::<Vec<_>>()));
            t0 += w.len() as i64 * 300 + 300;
        }
        let was = rows.iter().map(|r| r.text.clone()).collect::<Vec<_>>();
        let a = apply(&mut rows, "en", lib);
        let once = rows.iter().map(|r| (r.text.clone(), r.alts.len())).collect::<Vec<_>>();
        for r in &rows { assert_eq!(join(&r.words), r.text); for a in &r.alts { let i = r.words.iter().position(|w| w.s == a.at).expect("alt"); if a.kind == "fixed" { let got: String = r.words[i..i + a.n].iter().map(|w| norm(&w.t)).collect(); assert_eq!(got, norm(&a.say), "{r:?}") } } }
        let b = apply(&mut rows, "en", lib);
        let twice = rows.iter().map(|r| (r.text.clone(), r.alts.len())).collect::<Vec<_>>();
        total += 1;
        if once != twice || b != (0, 0, 0) { diff += 1; if diff < 4 { println!("{was:?}\n {a:?} {once:?}\n {b:?} {twice:?}\n") } }
    }
    println!("second pass changed {diff} of {total}");
}
#[test]
#[ignore = "measures, takes long"]
fn speed() {
    let lib = std::env::var_os("VERBATIM_ORT").unwrap_or_default();
    for (rows, words) in [(3000, 14), (6000, 14), (1, 40_000), (1, 80_000)] {
        for with in [false, true] {
            let txt = ["the", "car", "was", "uh", "red\u{2014}blue", "and", "it", "went.", "Um", "I", "said", "no.", "Then", "we"];
            let mut r: Vec<Row> = (0..rows).map(|i| { let w: Vec<&str> = (0..words).map(|k| txt[k % txt.len()]).collect(); let mut r = mk((i % 2) as i32, i as i64 * 9000, &w); for k in (0..words).step_by(7) { r.alts.push(Alt { at: r.words[k].s, n: k % 3, say: if k % 2 == 0 { "um".into() } else { "van".into() }, kind: "ask".into(), ..Default::default() }) } r }).collect();
            let t = std::time::Instant::now();
            let n = apply(&mut r, "en", if with { std::path::Path::new(&lib) } else { std::path::Path::new("/none") });
            let a = t.elapsed();
            let d = Doc { rows: r, ..Default::default() };
            let t = std::time::Instant::now();
            let p = pieces(&d, &House::default()).len();
            println!("{rows} rows of {words}, model {with}: {n:?} apply {a:?}, pieces {p} {:?}", t.elapsed());
        }
    }
}
#[test]
#[ignore = "measures, takes long"]
fn speed_talk() {
    let lib = std::env::var_os("VERBATIM_ORT").unwrap_or_default();
    let mut r: Vec<Row> = (0..3000).map(|i| mk((i % 2) as i32, i as i64 * 9000, &[["Okay."].as_slice(), &["Where", "did", "you", "go", "after", "that", "night?"], &["I", "went", "home.", "Then", "I", "slept", "at", "my", "house."]][i % 3])).collect();
    let t = std::time::Instant::now();
    println!("{:?} {:?}", apply(&mut r, "en", std::path::Path::new(&lib)), t.elapsed());
}
