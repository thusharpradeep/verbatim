use super::tests::{p, pack};
use super::*;
use crate::assign::Row;
use crate::store::Speaker;
fn doc(f: &File) -> Doc {
    let mut speakers: Vec<Speaker> = vec![];
    let rows = f.paras.iter().enumerate().filter(|x| x.1.spoken).map(|(i, p)| {
        let n = p.speaker.clone().unwrap_or("?".into());
        let spk = speakers.iter().position(|s| s.name == n).unwrap_or_else(|| { speakers.push(Speaker { name: n }); speakers.len() - 1 }) as i32;
        Row { id: i as u32 + 1, spk, text: p.text[p.from..].split_whitespace().collect::<Vec<_>>().join(" "), p: Some(i), ..Default::default() }
    }).collect::<Vec<_>>();
    Doc { parts: rows.iter().filter_map(|r| r.p.map(|p| p as u32)).collect(), rows, speakers, ..Default::default() }
}
fn read(b: &[u8]) -> Vec<String> {
    File::template(b.to_vec()).unwrap().paras.iter().map(|p| p.text.clone()).collect()
}
fn who(b: &[u8]) -> Vec<(String, String)> {
    File::template(b.to_vec()).unwrap().paras.iter().filter(|p| p.spoken).map(|p| (p.speaker.clone().unwrap_or_default(), p.text[p.from..].trim().to_string())).collect()
}
/// Well-formed: every tag closed in order.
fn check(x: &str) -> Result<(), String> {
    let mut st: Vec<String> = vec![];
    let mut i = 0;
    while let Some(k) = x[i..].find('<') {
        let a = i + k;
        let z = a + x[a..].find('>').ok_or("open tag")?;
        let t = &x[a + 1..z];
        i = z + 1;
        if t.starts_with('?') || t.starts_with('!') || t.ends_with('/') { continue }
        if let Some(n) = t.strip_prefix('/') { let o = st.pop().ok_or("extra close")?; if o != n { return Err(format!("{o} closed by {n}")) } } else { st.push(t.split(' ').next().unwrap().into()) }
    }
    if st.is_empty() { Ok(()) } else { Err(format!("left open {st:?}")) }
}
fn xml(b: &[u8]) -> String { File::template(b.to_vec()).unwrap().xml }
fn h() -> House { House::default() }
#[test]
fn removed_first_line() {
    let f = File::read(pack(&[p("*Q:| Were you there?"), p("*A:| \u{201c}\u{d35}\u{d3e}\u{d15}\u{d4d}\u{d15}\u{d4d}\u{201d} caf\u{e9} \u{d35}\u{d3e}\u{d15}\u{d4d} \u{d35}\u{d3e}\u{d15}\u{d4d} the 1st."), p("*Q:| \u{d35}\u{d3e}\u{d15}\u{d4d}\u{d15}\u{d4d} \u{d35}\u{d3e}\u{d15}\u{d4d}\u{d15}\u{d4d} on the 2nd?"), p("*A:| Yes.")].concat())).unwrap();
    for k in 0..8 {
        let mut f2 = pack(&[p(&format!("*Q:| Were you there{}?", "x".repeat(k))), p("*A:| \u{201c}\u{d35}\u{d3e}\u{d15}\u{d4d}\u{d15}\u{d4d}\u{201d} caf\u{e9} \u{d35}\u{d3e}\u{d15}\u{d4d} \u{d35}\u{d3e}\u{d15}\u{d4d} the 1st."), p("*Q:| \u{d35}\u{d3e}\u{d15}\u{d4d}\u{d15}\u{d4d}\u{d35}\u{d3e}\u{d15}\u{d4d}\u{d15}\u{d4d}\u{d35}\u{d3e}\u{d15}\u{d4d}\u{d15}\u{d4d}\u{d35}\u{d3e}\u{d15}\u{d4d}\u{d15}\u{d4d}\u{d35}\u{d3e}\u{d15}\u{d4d}\u{d15}\u{d4d}\u{d35}\u{d3e}\u{d15}\u{d4d}\u{d15}\u{d4d} on the 2nd?"), p("*A:| Yes.")].concat());
        let f = File::read(std::mem::take(&mut f2)).unwrap();
        let mut d = doc(&f);
        d.rows.remove(0);
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f.export(&d, &h())));
        match r { Err(_) => println!("{k} PANIC"), Ok(r) => { let b = r.unwrap(); println!("{k} {:?} raised {}", check(&xml(&b)), xml(&b).matches("superscript").count()) } }
    }
    let _ = f;
}
#[test]
fn speakers_after_changes() {
    let f = File::read(pack(&[p("*LEE:| Where did you go?"), p("*MAX:| I went home."), p("Then I slept."), p("It was late."), p("*LEE:| Why?"), p("*MAX:| I was tired.")].concat())).unwrap();
    let mut d = doc(&f);
    println!("same: {:?}", who(&f.export(&d, &h()).unwrap()));
    d.rows[1].spk = 0;
    println!("2nd line to LEE: {:?}", who(&f.export(&d, &h()).unwrap()));
    let mut d = doc(&f);
    d.rows[2].spk = 0;
    println!("3rd line to LEE: {:?}", who(&f.export(&d, &h()).unwrap()));
    let mut d = doc(&f);
    d.rows.insert(2, Row { spk: 0, text: "Okay.".into(), flags: vec!["new".into()], done: true, ..Default::default() });
    println!("new LEE after 2nd: {:?}", who(&f.export(&d, &h()).unwrap()));
    // names on their own line
    let f = File::read(pack(&[p("Speaker 1  00:05"), p("Hello there."), p("Speaker 2  00:09"), p("Yes."), p("Speaker 1  00:12"), p("Good.")].concat())).unwrap();
    let mut d = doc(&f);
    println!("headers: {:?}", d.rows.iter().map(|r| (r.spk, r.text.as_str())).collect::<Vec<_>>());
    d.rows.insert(1, Row { spk: 1, text: "Missing line one.".into(), flags: vec!["new".into()], done: true, ..Default::default() });
    println!("headers + new: {:?}", read(&f.export(&d, &h()).unwrap()));
    // table
    let c = |t: &str| format!("<w:tc>{}</w:tc>", p(t));
    let r = |a: &str, b: &str| format!("<w:tr>{}{}</w:tr>", c(a), c(b));
    let f = File::read(pack(&format!("<w:tbl>{}{}{}</w:tbl>", r("LEE:", "Hello there."), r("MAX:", "Hi."), r("LEE:", "Good one.")))).unwrap();
    let mut d = doc(&f);
    println!("table: {:?}", d.rows.iter().map(|r| (r.spk, r.text.as_str())).collect::<Vec<_>>());
    d.rows.insert(1, Row { spk: 1, text: "Missing line one.".into(), flags: vec!["new".into()], done: true, ..Default::default() });
    println!("table + new: {:?}", read(&f.export(&d, &h()).unwrap()));
    d.rows[0].text = "One is. Two is. Three is. Four is.".into();
    let b = f.export(&d, &h()).unwrap();
    println!("table long: {:?} {:?}", read(&b), check(&xml(&b)));
}
#[test]
fn superscript_neighbours() {
    let sup = "<w:p><w:r><w:t xml:space=\"preserve\">LEE: On May 1</w:t></w:r><w:r><w:rPr><w:vertAlign w:val=\"superscript\"/></w:rPr><w:t>st</w:t></w:r><w:r><w:t xml:space=\"preserve\"> I went.</w:t></w:r></w:p>";
    let f = File::read(pack(&(sup.to_string() + &p("*MAX:| Okay.")))).unwrap();
    for t in ["On May 1st then I went.", "On May 1st, I went.", "On May 2nd I went.", "On May 1st. I went."] {
        let mut d = doc(&f);
        d.rows[0].text = t.into();
        let b = f.export(&d, &h()).unwrap();
        let x = xml(&b);
        println!("{t} => {:?}\n   {}", read(&b)[0], &x[x.find("<w:body>").unwrap()..x.find("</w:p>").unwrap()]);
    }
}
#[test]
fn breaks_and_odd_runs() {
    let f = File::read(pack(&("<w:p><w:r><w:t>LEE: One is.</w:t><w:br/><w:t>Two is.</w:t><w:br w:type=\"page\"/><w:t>Three is. Four is. Five is. Six is. Seven is.</w:t></w:r></w:p>".to_string() + &p("*MAX:| Okay.")))).unwrap();
    let d = doc(&f);
    let b = f.export(&d, &h()).unwrap();
    println!("breaks: {:?} pages {}", read(&b), xml(&b).matches("w:type=\"page\"").count());
    // tracked formatting
    let f = File::read(pack(&("<w:p><w:r><w:rPr><w:b/><w:rPrChange w:id=\"1\" w:author=\"x\"><w:rPr><w:i/></w:rPr></w:rPrChange></w:rPr><w:t>LEE: On the 1st of May.</w:t></w:r></w:p>".to_string() + &p("*MAX:| Okay.")))).unwrap();
    let b = f.export(&doc(&f), &h()).unwrap();
    println!("tracked: {:?} {}", check(&xml(&b)), xml(&b));
    // ends in 1st, entities
    let f = File::read(pack(&(p("*LEE:| A & 1st & 2nd<3rd> 21ST, 1st") + &p("*MAX:| Okay on the 1st")))).unwrap();
    let b = f.export(&doc(&f), &h()).unwrap();
    println!("entities: {:?} {:?}", check(&xml(&b)), read(&b));
    // section break
    let f = File::read(pack(&("<w:p><w:pPr><w:sectPr><w:pgSz/></w:sectPr></w:pPr><w:r><w:t>LEE: One. Two. Three. Four. Five.</w:t></w:r></w:p>".to_string() + &p("*MAX:| Okay.")))).unwrap();
    let mut d = doc(&f);
    d.rows.insert(1, Row { spk: 0, text: "New line here.".into(), flags: vec!["new".into()], done: true, ..Default::default() });
    let b = f.export(&d, &h()).unwrap();
    println!("section: {:?} sections {} {:?}", read(&b), xml(&b).matches("<w:sectPr>").count(), check(&xml(&b)));
}
#[test]
fn template_in_a_table() {
    let t = File::template(pack(&format!("{}<w:tbl><w:tr><w:tc>{}{}{}</w:tc></w:tr></w:tbl>{}", p("STATEMENT"), p("*QUESTION:|~|Sample?"), p("*DOE:|~|Answer."), p("*QUESTION:|~|More?"), p("Signed")))).unwrap();
    let plan = t.plan().unwrap();
    let d = Doc { rows: vec![Row { spk: 0, text: "One?".into(), ..Default::default() }, Row { spk: 1, text: "Two.".into(), ..Default::default() }], speakers: ["QUESTION", "LEE"].map(|n| Speaker { name: n.into() }).to_vec(), ..Default::default() };
    println!("{}", xml(&t.fill(&plan, &d, &h()).unwrap()));
    let t = File::template(pack(&format!("{}<w:tbl><w:tr><w:tc>{}</w:tc></w:tr></w:tbl>{}", p("STATEMENT"), p("type here"), p("Signed")))).unwrap();
    println!("{}", xml(&t.fill(&t.place(1, 1), &d, &h()).unwrap()));
}
struct Rnd(u64);
impl Rnd {
    fn n(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % n
    }
}
const W: &[&str] = &["the", "car", "1st", "2nd,", "13th.", "went.", "No.", "5", "Mr.", "A&B", "<3rd>", "so?", "I", "caf\u{e9}.", "\u{d35}\u{d3e}\u{d15}\u{d4d}\u{d15}\u{d4d}.", "\u{201c}Yes.\u{201d}", "&amp;1st", "21ST", "\u{1f600}", "\u{306f}\u{3044}", "a.m.", "x<y", "]]>", "went", "and", "1st"];
fn para(g: &mut Rnd, name: Option<&str>) -> String {
    let n = g.n(14) + 1;
    let mut s = String::new();
    for i in 0..n {
        if i > 0 { s += match g.n(12) { 0 => "  ", 1 => "\t", 2 => "\n", 3 => "\u{a0}", 4 => " \n", _ => " " } }
        s += W[g.n(W.len())];
    }
    if g.n(5) == 0 { s += " " }
    let mut x = String::from("<w:p>");
    if let Some(n) = name { x += &format!("<w:r><w:rPr><w:b/></w:rPr><w:t>{n}:</w:t></w:r>{}", if g.n(2) == 0 { "<w:r><w:tab/></w:r>" } else { "<w:r><w:t xml:space=\"preserve\"> </w:t></w:r>" }) }
    let cs: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < cs.len() {
        let k = (i + 1 + g.n(9)).min(cs.len());
        x += ["<w:r>", "<w:r w:rsidR=\"00A\">", "<w:r><w:rPr><w:i/><w:lang w:val=\"en\"/></w:rPr>", "<w:r><w:rPr><w:vertAlign w:val=\"superscript\"/></w:rPr>"][g.n(4)];
        let mut t = String::new();
        let put = |x: &mut String, t: &mut String| if !t.is_empty() { *x += &format!("<w:t xml:space=\"preserve\">{}</w:t>", encode(t)); t.clear() };
        for c in &cs[i..k] { match c { '\t' => { put(&mut x, &mut t); x += "<w:tab/>" } '\n' => { put(&mut x, &mut t); x += "<w:br/>" } c => t.push(*c) } }
        put(&mut x, &mut t);
        x += "</w:r>";
        i = k;
    }
    x + "</w:p>"
}
#[test]
fn fuzz_export() {
    let mut g = Rnd(0x1234567);
    let mut bad: std::collections::BTreeMap<&str, (usize, String)> = Default::default();
    let mut note = |k: &'static str, x: String| { let e = bad.entry(k).or_insert((0, x.clone())); e.0 += 1; if x.len() < e.1.len() { e.1 = x } };
    let toks = |s: &str| s.split_whitespace().map(String::from).collect::<Vec<_>>();
    for _ in 0..400 {
        let m = 2 + g.n(4);
        let body: String = (0..m).map(|i| { let n = if i < 2 { true } else { g.n(3) > 0 }; let s = para(&mut g, n.then_some(["LEE", "MAX"][i % 2])); if g.n(4) == 0 { s + "<w:p/>" } else { s } }).collect();
        let Ok(f) = File::read(pack(&body)) else { continue };
        if f.paras.iter().any(|p| !p.spoken && !p.text.trim().is_empty()) { continue }
        let mut d = doc(&f);
        // unchanged first
        let same = f.export(&d, &h()).unwrap();
        if let Err(e) = check(&xml(&same)) { note("not well-formed", format!("{e} {body}")) }
        for r in d.rows.iter_mut() {
            if g.n(2) == 0 { continue }
            let mut w: Vec<String> = toks(&r.text);
            for _ in 0..1 + g.n(4) {
                let i = g.n(w.len() + 1);
                match g.n(3) { 0 => w.insert(i, W[g.n(W.len())].into()), 1 if i < w.len() => drop(w.remove(i)), 2 if i < w.len() => w[i] = W[g.n(W.len())].into(), _ => {} }
            }
            r.text = w.join(" ");
        }
        let out = f.export(&d, &h()).unwrap();
        if let Err(e) = check(&xml(&out)) { note("not well-formed", format!("{e} {body}")) }
        let want: Vec<String> = d.rows.iter().flat_map(|r| toks(&r.text)).collect();
        let got: Vec<String> = { let t = File::template(out.clone()).unwrap(); t.paras.iter().flat_map(|p| toks(&p.text)).filter(|t| t != "LEE:" && t != "MAX:").collect() };
        if want != got { note("words differ", format!("{body}\n{:?}\n{got:?}", d.rows.iter().map(|r| &r.text).collect::<Vec<_>>())) }
        let Ok(a) = File::read(out.clone()) else { continue };
        let again = a.export(&doc(&a), &h()).unwrap();
        if read(&again) != read(&out) { note("second export changes text", format!("{:?}\n{:?}", read(&out), read(&again))) } else if xml(&again) != xml(&out) { note("second export changes xml", format!("{}\n{}", xml(&out), xml(&again))) }
    }
    for (k, v) in &bad { println!("{k}: {} e.g. {}\n", v.0, v.1) }
}
#[test]
fn fuzz_changes() {
    let mut g = Rnd(0xabcdef);
    let mut n = 0;
    for _ in 0..20_000 {
        let mk = |g: &mut Rnd, sp: bool| { let k = g.n(8); let mut s = String::new(); for i in 0..k { if i > 0 { s += if g.n(3) == 0 && sp { "  " } else { " " } } s += ["a", "b.", "c", "d?", "\u{e9}"][g.n(5)] } s };
        let old = format!("Q: {}", mk(&mut g, true));
        let new = mk(&mut g, true);
        let mut s = old.clone();
        for (a, b, t) in changes(&old, 3, &new).into_iter().rev() { s.replace_range(a..b, &t) }
        let t = |s: &str| s.split_whitespace().map(String::from).collect::<Vec<_>>();
        if t(&s[2..]) != t(&new) || !changes(&s, 3, &new).is_empty() { n += 1; if n < 6 { println!("{old:?} -> {new:?} gives {s:?}, then {:?}", changes(&s, 3, &new)) } }
        // wanted gaps
        if t(&s[2..]) == t(&new) { let g1: Vec<usize> = new.split(' ').map(|x| x.len()).collect(); let _ = g1; let miss = s[3..].trim() != new && new.contains("  ") && { let (x, y) = (s[3..].replace("  ", "\u{1}"), new.replace("  ", "\u{1}")); let p = |s: &str| s.chars().filter(|c| *c == ' ' || *c == '\u{1}').collect::<Vec<_>>(); p(&x).iter().zip(p(&y)).any(|(a, b)| b == '\u{1}' && *a != b) }; if miss { n += 1; if n < 12 { println!("gap: {old:?} -> {new:?} gives {s:?}") } } }
    }
    println!("changes: {n} odd");
}

#[test]
fn write_out() {
    let dir = std::env::temp_dir().join("docs");
    let _ = std::fs::create_dir_all(&dir);
    let mut g = Rnd(42);
    for i in 0..60 {
        let body: String = (0..4).map(|k| para(&mut g, Some(["LEE", "MAX"][k % 2]))).collect();
        let Ok(f) = File::read(pack(&body)) else { continue };
        let mut d = doc(&f);
        for r in d.rows.iter_mut() { r.text = format!("The 1st. {} & <b> 2nd. Yes. No on the 3rd", r.text) }
        std::fs::write(dir.join(format!("{i}.docx")), f.export(&d, &h()).unwrap()).unwrap();
        crate::export::write(&d, &dir.join(format!("x{i}.docx")), i % 2 == 0, &h()).unwrap();
    }
    let t = File::template(pack(&format!("{}<w:tbl><w:tr><w:tc>{}{}{}</w:tc></w:tr></w:tbl>{}", p("STATEMENT"), p("*QUESTION:|~|Sample?"), p("*DOE:|~|Answer."), p("*QUESTION:|~|More?"), p("Signed")))).unwrap();
    let d = Doc { rows: vec![Row { spk: 0, text: "On the 1st?".into(), ..Default::default() }, Row { spk: 1, text: "Two. A. B is. C is. D is on the 4th".into(), ..Default::default() }], speakers: ["QUESTION", "LEE"].map(|n| Speaker { name: n.into() }).to_vec(), ..Default::default() };
    std::fs::write(dir.join("t.docx"), t.fill(&t.plan().unwrap(), &d, &h()).unwrap()).unwrap();
}
#[test]
fn renamed() {
    let f = File::read(pack(&[p("*LEE:| Where did you go?"), p("*MAX:| I went home."), p("Then I slept."), p("It was late."), p("*LEE:| Why?")].concat())).unwrap();
    let mut d = doc(&f);
    d.speakers[1].name = "MAX SMITH".into();
    println!("renamed: {:?}", read(&f.export(&d, &h()).unwrap()));
    // numbers of rows that share a paragraph, and a new line of somebody new
    let mut d = doc(&f);
    d.speakers.push(Speaker { name: "JO".into() });
    d.rows.insert(3, Row { spk: 2, text: "Hello. I am here. I am Jo. Okay.".into(), flags: vec!["new".into()], done: true, ..Default::default() });
    d.rows.insert(4, Row { spk: 2, text: "Me again.".into(), flags: vec!["new".into()], done: true, ..Default::default() });
    println!("somebody new: {:?}", read(&f.export(&d, &h()).unwrap()));
}
