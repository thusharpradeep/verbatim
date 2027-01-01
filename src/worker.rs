//! Runs in a separate process so a crash or a cancel never touches the open transcript,
//! and so all model memory is returned when it ends.
use crate::assign::{self, Row, INAUDIBLE};
use crate::engine::{Engine, Fast, Session, Turn, Word, TOGETHER};
use crate::{media, voice};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Task {
    pub wav: PathBuf,
    pub out: PathBuf,
    pub engine: PathBuf,
    pub ort: PathBuf,
    pub main_model: PathBuf,
    pub check_model: Option<PathBuf>,
    /// Read every part twice and mark the words that change.
    #[serde(default)]
    pub reread: bool,
    pub diar_model: Option<PathBuf>,
    pub voice_model: Option<PathBuf>,
    pub language: String,
    pub speakers: usize,
    pub gpu: bool,
    pub threads: i32,
    /// Deep check instead of a transcript: "overlaps" or "all".
    #[serde(default)]
    pub deep: Option<String>,
    #[serde(default)]
    pub deep_tool: PathBuf,
    /// The same program for the graphics card, if it may be used.
    #[serde(default)]
    pub deep_gpu: Option<PathBuf>,
    /// Who speaks when, if an earlier run already worked it out.
    #[serde(default)]
    pub turns: Option<Vec<Turn>>,
    /// Deep check: what is left from an interrupted run.
    #[serde(default)]
    pub todo: Option<Vec<crate::deep::Job>>,
    /// Listen again to these moments with the second model, and nothing else.
    #[serde(default)]
    pub clips: Option<Vec<(i64, i64)>>,
    /// Existing rows: only work out the speakers again.
    pub rows: Option<Vec<Row>>,
    /// Read several clips at once: the lead below which a word counts as a close call, or 0 when this
    /// computer has not shown yet that both ways give the same. Without it, one clip at a time.
    #[serde(default)]
    pub fast: Option<f32>,
    /// Only compare the two ways on this recording.
    #[serde(default)]
    pub speed: bool,
}

#[derive(Serialize, Deserialize, Default)]
pub struct Outcome {
    pub rows: Vec<Row>,
    pub speakers: usize,
    pub method: String,
    pub notes: Vec<String>,
    #[serde(default)]
    pub mixed: Option<i32>,
    pub seconds: f32,
    #[serde(default)]
    pub turns: Vec<Turn>,
}

pub fn say(v: serde_json::Value) {
    let mut o = std::io::stdout().lock();
    let _ = writeln!(o, "@@{v}");
    let _ = o.flush();
}
pub fn stage(name: &str, p: f32) {
    say(json!({"t":"stage","stage":name,"p":p}));
}

pub fn main(task: &Path) -> i32 {
    // The app holds our input open; if it goes away, so do we.
    std::thread::spawn(|| {
        let mut b = [0u8; 16];
        while matches!(std::io::stdin().read(&mut b), Ok(n) if n > 0) {}
        std::process::exit(3);
    });
    let r = std::fs::read(task).map_err(|e| e.to_string()).and_then(|b| serde_json::from_slice::<Task>(&b).map_err(|e| e.to_string())).and_then(run);
    match r {
        Ok(()) => 0,
        Err(e) => {
            say(json!({"t":"error","msg":e}));
            1
        }
    }
}

/// Below this the model was guessing. Cohere and Whisper are not scored on the same scale.
const LOW: f32 = 0.45;

fn run(t: Task) -> Result<(), String> {
    if let Some(mode) = t.deep.clone() {
        return crate::deep::run(t, mode == "all");
    }
    if let Some(clips) = &t.clips {
        let pcm = media::read_wav(&t.wav)?;
        let eng = Engine::load(&t.engine)?;
        let lang = (t.language != "auto").then_some(t.language.as_str());
        let at: Vec<(i64, i64, i32)> = clips.iter().map(|c| (c.0, c.1, 0)).collect();
        let mut out: Vec<Vec<Word>> = vec![vec![]; clips.len()];
        stage("second", 0.0);
        for (i, w) in second_listen(&eng, t.check_model.as_ref().ok_or("The second listen file is missing.")?, &t, &pcm, &at, lang, "second")? {
            out[i].push(w);
        }
        std::fs::write(&t.out, serde_json::to_vec(&out).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        say(json!({"t":"done"}));
        return Ok(());
    }
    if t.speed {
        return speed(&t);
    }
    let began = std::time::Instant::now();
    let pcm = media::read_wav(&t.wav)?;
    if pcm.len() < 4800 {
        return Err("This recording is too short to transcribe.".into());
    }
    let eng = Engine::load(&t.engine)?;
    let mut notes = vec![];
    let lang = (t.language != "auto").then_some(t.language.as_str());

    // 1. Words
    let mut words: Vec<Word> = vec![];
    let mut fast = t.fast;
    if t.rows.is_none() {
        stage("words", 0.0);
        (words, fast) = write(&eng, &t, &pcm, lang)?;
    }

    // 2. Speakers
    stage("speakers", -1.0);
    let mut method = "Nemotron 3".to_string();
    let mut turns: Vec<Turn> = vec![];
    if t.speakers == 1 {
        method = "One speaker".into();
    }
    match &t.diar_model {
        Some(m) => match eng.turns(&pcm, m, t.threads) {
            Ok(v) => turns = v,
            Err(e) => notes.push(e),
        },
        None => notes.push("The Nemotron speaker model is missing.".into()),
    }
    let heard = !turns.is_empty();
    if t.speakers == 1 {
        turns.iter_mut().for_each(|x| x.spk = 0);
    }
    let smooth = assign::bridge(&turns, 500);

    let found = {
        let mut v: Vec<i32> = turns.iter().map(|x| x.spk).collect();
        v.sort();
        v.dedup();
        v.len()
    };
    let need_voices = t.speakers != 1 && (!heard || (t.speakers > 1 && t.speakers != found));

    // 3. Second listen, only where a voice was heard but nothing was written.
    let mut rows = match t.rows.clone() {
        Some(mut rows) => {
            if need_voices {
                rows = assign::sentences(rows);
            }
            rows.into_iter().flat_map(|mut r| {
                r.flags.retain(|f| f != "speaker" && f != "overlap");
                let probe = if r.words.is_empty() { vec![Word { t: r.text.clone(), s: r.s, e: r.e, p: 1.0 }] } else { r.words.clone() };
                let lab = assign::label(&probe, &smooth);
                r.spk = lab[0].0;
                let mut parts = assign::by_speaker(r, &lab);
                for p in &mut parts {
                    assign::mark(p, &turns, 0.0);
                }
                parts
            }).collect()
        }
        None => assign::build(&words, &assign::label(&words, &smooth), &turns, LOW, need_voices),
    };
    // Whether two similar voices were taken for one. That runs on the processor, from the rows as they
    // are now: what the second listen adds does not count there. So it runs while the card is busy.
    let alike = (t.gpu && t.rows.is_none() && t.speakers == 0 && heard).then(|| t.voice_model.clone()).flatten().map(|m| Alike::start(&t, m, &pcm, &rows));
    if t.rows.is_none() && heard {
        let found = assign::gaps(&turns, &words, 350);
        if !found.is_empty() {
            stage("check", 0.0);
            let mut guess: Vec<Vec<Word>> = vec![vec![]; found.len()];
            if t.reread {
                let mut r = Reader::new(&eng, &t, lang, fast)?;
                let n = found.len();
                for (k, part) in found.chunks(TOGETHER).enumerate() {
                    let (clips, at): (Vec<_>, Vec<_>) = part.iter().map(|g| close_up(&pcm, g.0, g.1.min(g.0 + 24_000))).unzip();
                    let got = r.read(&clips, &mut |j| stage("check", 0.5 * (k * TOGETHER + j) as f32 / n as f32))?;
                    for (j, mut w) in got.into_iter().enumerate() {
                        shift(&mut w, at[j]);
                        guess[k * TOGETHER + j] = w;
                    }
                }
            }
            let other = match &t.check_model {
                Some(m) => second_listen(&eng, m, &t, &pcm, &found, lang, "check").unwrap_or_else(|e| {
                    notes.push(e);
                    vec![]
                }),
                None => vec![],
            };
            for (i, &(a, b, spk)) in found.iter().enumerate() {
                let second: Vec<Word> = other.iter().filter(|x| x.0 == i).map(|x| x.1.clone()).collect();
                let first = std::mem::take(&mut guess[i]);
                let mut r = Row { id: 0, s: a, e: b, spk, text: String::new(), words: vec![], flags: vec![], done: false, guess: String::new(), ..Default::default() };
                // Guesses at faint speech are often fluent and wrong. Only words that two
                // different models hear alike go into the transcript.
                if assign::agreement(&first, &second) >= 0.6 || (!t.reread && !second.is_empty()) {
                    r.words = if first.is_empty() { second } else { first };
                    r.words.iter_mut().for_each(|w| {
                        w.s = w.s.clamp(a, b);
                        w.e = w.e.clamp(w.s, b)
                    });
                    r.text = assign::join(&r.words);
                    r.flag("recovered");
                } else if b - a >= if first.is_empty() { 800 } else { 500 } {
                    r.text = INAUDIBLE.into();
                    r.guess = assign::join(&first);
                    r.flag("gap");
                } else {
                    continue;
                }
                rows.push(r);
            }
            rows.sort_by_key(|r| r.s);
        }
    }
    if rows.is_empty() {
        return Err("No speech was found in this recording. Check the file and the spoken language.".into());
    }

    // 4. Voice matching, when Nemotron cannot settle it alone.
    if need_voices {
        match &t.voice_model {
            Some(m) => {
                stage("voices", 0.0);
                let done = voice::Encoder::new(&t.ort, m, t.threads as usize).and_then(|mut enc| enc.rows(&pcm, &rows, |p| stage("voices", p)));
                match done {
                    Ok(prints) => {
                        voice::fit(&mut rows, &prints, t.speakers, heard);
                        method = if heard { "Nemotron 3 with voice matching" } else { "Voice matching" }.into();
                    }
                    Err(e) => notes.push(e),
                }
            }
            None => notes.push("The voice matching model is missing, so the number of speakers was estimated.".into()),
        }
        if !heard && method != "Voice matching" {
            rows.iter_mut().for_each(|r| r.flag("speaker"));
            method = "Not detected".into();
        }
    }
    if need_voices {
        rows = if t.rows.is_none() { assign::merge(rows) } else { assign::rejoin(rows) };
    }
    let was: Vec<i32> = rows.iter().map(|r| r.spk).collect();
    let speakers = assign::renumber(&mut rows);
    // Nemotron can fold two similar voices into one. Say so rather than guess.
    let mut mixed = None;
    if let Some(a) = alike {
        mixed = a.end().and_then(|k| was.iter().position(|w| *w == k)).map(|i| rows[i].spk);
    } else if let (0, true, Some(m)) = (t.speakers, heard, &t.voice_model) {
        stage("voices", 0.0);
        mixed = voice::Encoder::new(&t.ort, m, t.threads as usize).and_then(|mut e| voice::mixed(&mut e, &pcm, &rows, speakers, |p| stage("voices", p))).unwrap_or(None);
    }
    let out = Outcome { rows, speakers, method, notes, mixed, seconds: began.elapsed().as_secs_f32(), turns };
    std::fs::write(&t.out, serde_json::to_vec(&out).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    say(json!({"t":"done"}));
    Ok(())
}

/// `voice::mixed` beside the other work.
struct Alike {
    run: std::thread::JoinHandle<Option<i32>>,
    shown: std::sync::Arc<std::sync::atomic::AtomicBool>,
}
impl Alike {
    fn start(t: &Task, model: PathBuf, pcm: &[f32], rows: &[Row]) -> Self {
        let shown = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (s, ort, threads, pcm, was) = (shown.clone(), t.ort.clone(), t.threads as usize, pcm.to_vec(), rows.to_vec());
        let run = std::thread::spawn(move || {
            let mut rows = was.clone();
            rows.sort_by_key(|r| r.s);
            let old: Vec<i32> = rows.iter().map(|r| r.spk).collect();
            let speakers = assign::renumber(&mut rows);
            let tick = |p| if s.load(std::sync::atomic::Ordering::Relaxed) { stage("voices", p) };
            let k = voice::Encoder::new(&ort, &model, threads).and_then(|mut e| voice::mixed(&mut e, &pcm, &rows, speakers, tick)).unwrap_or(None)?;
            rows.iter().position(|r| r.spk == k).map(|i| old[i])
        });
        Alike { run, shown }
    }
    /// The speaker as the rows had it at the start.
    fn end(self) -> Option<i32> {
        if !self.run.is_finished() {
            stage("voices", 0.0);
            self.shown.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        self.run.join().ok().flatten()
    }
}

fn shift(w: &mut [Word], by: i64) {
    w.iter_mut().for_each(|w| {
        w.s += by;
        w.e += by;
    });
}

/// Reads clips with the speech model: several at once where that is known to give the same, otherwise
/// one after the other.
struct Reader<'a> {
    eng: &'a Engine,
    t: &'a Task,
    lang: Option<&'a str>,
    slow: Option<Session<'a>>,
    fast: Option<Fast>,
}
impl<'a> Reader<'a> {
    fn new(eng: &'a Engine, t: &'a Task, lang: Option<&'a str>, near: Option<f32>) -> Result<Self, String> {
        let mut r = Reader { eng, t, lang, slow: None, fast: None };
        match near.filter(|n| *n > 0.0) {
            Some(n) => match Fast::open(&t.engine, &t.main_model, t.threads, t.gpu) {
                Ok(f) => {
                    f.near_tie(n);
                    r.fast = Some(f);
                }
                Err(e) => r.give_up(&e)?,
            },
            None => r.slow()?,
        }
        Ok(r)
    }
    fn slow(&mut self) -> Result<(), String> {
        self.fast = None; // both together would not fit on a small card
        if self.slow.is_none() {
            self.slow = Some(self.eng.open(&self.t.main_model, self.t.threads, self.t.gpu)?);
        }
        Ok(())
    }
    fn give_up(&mut self, why: &str) -> Result<(), String> {
        say(json!({"t":"fast","near":null,"why":why}));
        self.slow()
    }
    fn one(&self, clip: &[f32]) -> Result<Vec<Word>, String> {
        self.slow.as_ref().ok_or("The speech model is not open")?.words(clip, self.lang, 0)
    }
    /// Times count from the start of each clip.
    fn read(&mut self, clips: &[Vec<f32>], tick: &mut dyn FnMut(usize)) -> Result<Vec<Vec<Word>>, String> {
        let mut out = vec![];
        for part in clips.chunks(TOGETHER) {
            let had = out.len();
            if let Some(f) = &self.fast {
                match f.read(part, self.lang, &mut |n| tick(had + n)) {
                    Ok(v) => {
                        out.extend(v);
                        continue;
                    }
                    Err(e) => self.give_up(&e)?,
                }
            }
            for c in part {
                out.push(self.one(c)?);
                tick(out.len());
            }
        }
        Ok(out)
    }
}

/// Both ways read the same clips on this computer. Only when every word and every time is the same is
/// the faster one used. The times are the sensitive part: the smallest difference in the listening
/// shows there first. `old` is what one at a time gave (None where it was not needed).
fn trial(t: &Task, lang: Option<&str>, clips: &[Vec<f32>], old: &[Option<Vec<Word>>], secs: f64) -> Result<(Fast, f32), String> {
    let f = Fast::open(&t.engine, &t.main_model, t.threads, t.gpu)?;
    let mut off = 0f32;
    for part in clips.chunks_exact(TOGETHER).take(2) {
        off = off.max(f.rounding(part, lang).ok_or("The two ways could not be compared")?);
    }
    // A close call is three times what this card was seen to round differently, and never less than 0.1.
    let near = (off * 3.0).max(0.1);
    if near > 1.0 {
        return Err(format!("This card rounds too differently ({off:.3})"));
    }
    f.near_tie(near);
    let began = std::time::Instant::now();
    let (mut i, mut same, mut of) = (0, 0, 0);
    // Smaller groups come up at the end of every recording, so they are tried too.
    for size in [8, 8, 8, 5, 3].into_iter().cycle() {
        if i >= clips.len() {
            break;
        }
        let part = &clips[i..(i + size).min(clips.len())];
        for (w, o) in f.read(part, lang, &mut |_| ())?.iter().zip(&old[i..]) {
            if let Some(o) = o {
                of += 1;
                same += (w == o) as usize;
            }
        }
        i += part.len();
    }
    let new = began.elapsed().as_secs_f64();
    say(json!({"t":"fast","near":if same == of { Some(near) } else { None },"old":secs,"new":new,"same":same,"of":of,"rounding":off,"alone":f.alone(),"why":if same == of { "" } else { "It did not give the same words" }}));
    if same == of { Ok((f, near)) } else { Err(String::new()) }
}

/// The words of the whole recording, and the way they were read.
fn write(eng: &Engine, t: &Task, pcm: &[f32], lang: Option<&str>) -> Result<(Vec<Word>, Option<f32>), String> {
    let parts = assign::chunks(pcm, 28);
    let loud: Vec<(usize, usize, usize)> = parts.iter().enumerate().filter(|(_, p)| pcm[p.0..p.1].iter().any(|x| x.abs() > 0.0006)).map(|(i, p)| (i, p.0, p.1)).collect();
    let each = if t.reread { 2 } else { 1 };
    let clips = |p: &[(usize, usize, usize)]| -> Vec<Vec<f32>> {
        p.iter().flat_map(|p| {
            let c = &pcm[p.1..p.2];
            if t.reread { vec![c.to_vec(), slower(c)] } else { vec![c.to_vec()] }
        }).collect()
    };
    let mut words = vec![];
    let mut take = |p: &(usize, usize, usize), mut got: Vec<Word>, again: Option<&[Word]>| {
        shift(&mut got, p.1 as i64 / 16);
        if let (Some(a), false) = (again, got.is_empty()) {
            assign::doubt(&mut got, a);
        }
        say(json!({"t":"text","at":p.1 / 16,"text":assign::join(&got)}));
        words.extend(got);
        stage("words", (p.0 + 1) as f32 / parts.len() as f32);
    };
    // A computer that has not been compared yet reads the first 32 clips both ways. What one at a time
    // gave is used. A recording with fewer says too little, and takes no time anyway.
    let first = if t.fast == Some(0.0) && loud.len() * each >= 2 * TOGETHER { (32 / each).min(loud.len()) } else { 0 };
    let known = t.fast.filter(|n| *n > 0.0);
    let mut r = Reader::new(eng, t, lang, known)?;
    let one = |r: &Reader, p: &(usize, usize, usize)| -> Result<(Vec<Word>, Option<Vec<Word>>), String> {
        let c = &pcm[p.1..p.2];
        let got = r.one(c)?;
        let again = if t.reread && !got.is_empty() { Some(r.one(&slower(c))?) } else { None };
        Ok((got, again))
    };
    let mut near = known;
    if first > 0 {
        let began = std::time::Instant::now();
        let mut old = vec![];
        for p in &loud[..first] {
            let (got, again) = one(&r, p)?;
            take(p, got.clone(), again.as_deref());
            old.push(Some(got));
            if t.reread {
                old.push(again);
            }
        }
        let secs = began.elapsed().as_secs_f64();
        say(json!({"t":"trying"}));
        r.slow = None;
        match trial(t, lang, &clips(&loud[..first]), &old, secs) {
            Ok((f, n)) => {
                near = Some(n);
                r.fast = Some(f);
            }
            Err(e) => {
                if !e.is_empty() {
                    say(json!({"t":"fast","near":null,"why":e}));
                }
                r.slow()?;
            }
        }
    }
    if r.fast.is_none() {
        for p in &loud[first..] {
            let (got, again) = one(&r, p)?;
            take(p, got, again.as_deref());
        }
        return Ok((words, None));
    }
    for part in loud[first..].chunks(TOGETHER / each) {
        let got = r.read(&clips(part), &mut |n| stage("words", (part[0].0 as f32 + n as f32 / each as f32 * 0.9) / parts.len() as f32))?;
        let mut got = got.into_iter();
        for p in part {
            let (a, b) = (got.next().unwrap_or_default(), if t.reread { got.next() } else { None });
            take(p, a, b.as_deref());
        }
    }
    if r.fast.is_none() {
        near = None;
    }
    Ok((words, near))
}

/// The speed test: the test recording both ways, and nothing else.
fn speed(t: &Task) -> Result<(), String> {
    let pcm = media::read_wav(&t.wav)?;
    let eng = Engine::load(&t.engine)?;
    let lang = Some(t.language.as_str());
    let clips: Vec<Vec<f32>> = assign::chunks(&pcm, 28).into_iter().flat_map(|(a, b)| [pcm[a..b].to_vec(), slower(&pcm[a..b])]).collect();
    stage("speed", 0.0);
    let s = eng.open(&t.main_model, t.threads, t.gpu)?;
    s.words(&clips[0], lang, 0)?; // the first one includes getting the card ready
    let began = std::time::Instant::now();
    let mut old = vec![];
    for (i, c) in clips.iter().enumerate() {
        old.push(Some(s.words(c, lang, 0)?));
        stage("speed", 0.5 * (i + 1) as f32 / clips.len() as f32);
    }
    let secs = began.elapsed().as_secs_f64();
    drop(s);
    stage("speed", 0.6);
    if let Err(e) = trial(t, lang, &clips, &old, secs) {
        if !e.is_empty() {
            say(json!({"t":"fast","near":null,"why":e}));
        }
    }
    say(json!({"t":"done"}));
    Ok(())
}

/// The same clip stretched by 5%, which is enough to unsettle a shaky guess.
fn slower(x: &[f32]) -> Vec<f32> {
    let n = (x.len() as f32 / 0.95) as usize;
    (0..n).map(|i| {
        let p = i as f32 * 0.95;
        let k = (p as usize).min(x.len() - 1);
        let f = p - k as f32;
        x[k] * (1.0 - f) + x[(k + 1).min(x.len() - 1)] * f
    }).collect()
}

/// One moment on its own, made as loud as normal speech. Returns the clip and where it starts, in ms.
fn close_up(pcm: &[f32], a: i64, b: i64) -> (Vec<f32>, i64) {
    let cut = |ms: i64| ((ms.max(0) * 16) as usize).min(pcm.len());
    let x = &pcm[cut(a - 120)..cut(b + 120)];
    let rms = (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt();
    let gain = (0.08 / rms.max(1e-6)).clamp(1.0, 25.0);
    let mut v = vec![0.0; 4800];
    v.extend(x.iter().map(|s| (s * gain).clamp(-1.0, 1.0)));
    v.resize(v.len() + 4800, 0.0);
    (v, (a - 120).max(0) - 300)
}

/// Packs the gaps, each with a little context, into 28 s clips and reads them with the second model.
fn second_listen(eng: &Engine, model: &Path, t: &Task, pcm: &[f32], gaps: &[(i64, i64, i32)], lang: Option<&str>, step: &str) -> Result<Vec<(usize, Word)>, String> {
    const PAD: i64 = 350;
    let s = eng.open(model, t.threads, t.gpu)?;
    let mut out = vec![];
    let mut buf: Vec<f32> = vec![];
    let mut map: Vec<(usize, i64, i64)> = vec![]; // gap, position in clip, position in recording
    let mut flush = |buf: &mut Vec<f32>, map: &mut Vec<(usize, i64, i64)>, upto: usize| -> Result<(), String> {
        if buf.is_empty() {
            return Ok(());
        }
        for w in s.words(buf, lang, 0)? {
            let mid = (w.s + w.e) / 2;
            if let Some(&(g, at, real)) = map.iter().rev().find(|m| m.1 <= mid) {
                let shift = real - at;
                let m = mid + shift;
                if w.p >= 0.3 && m >= gaps[g].0 - 120 && m <= gaps[g].1 + 120 && w.t.chars().any(char::is_alphanumeric) {
                    out.push((g, Word { s: w.s + shift, e: w.e + shift, ..w }));
                }
            }
        }
        buf.clear();
        map.clear();
        stage(step, upto as f32 / gaps.len() as f32);
        Ok(())
    };
    let cut = |ms: i64| ((ms.max(0) * 16) as usize).min(pcm.len());
    for (i, g) in gaps.iter().enumerate() {
        let (a, b) = (cut(g.0 - PAD), cut((g.1 + PAD).min(g.0 + 25_000)));
        if buf.len() + (b - a) + 12800 > 28 * 16000 {
            flush(&mut buf, &mut map, i)?;
        }
        map.push((i, buf.len() as i64 / 16, a as i64 / 16));
        let (loud, _) = close_up(pcm, a as i64 / 16 + 120, b as i64 / 16 - 120);
        buf.extend_from_slice(&loud[4800..loud.len() - 4800]);
        buf.resize(buf.len() + 12800, 0.0);
    }
    flush(&mut buf, &mut map, gaps.len())?;
    Ok(out)
}
