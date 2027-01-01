//! Runs in a separate process so a crash or a cancel never touches the open transcript,
//! and so all model memory is returned when it ends.
use crate::assign::{self, Row, INAUDIBLE};
use crate::engine::{Engine, Turn, Word};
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
    if t.rows.is_none() {
        stage("words", 0.0);
        let s = eng.open(&t.main_model, t.threads, t.gpu)?;
        let parts = assign::chunks(&pcm, 28);
        for (i, &(a, b)) in parts.iter().enumerate() {
            let clip = &pcm[a..b];
            if clip.iter().any(|x| x.abs() > 0.0006) {
                let mut got = s.words(clip, lang, a as i64 / 16)?;
                if t.reread && !got.is_empty() {
                    assign::doubt(&mut got, &s.words(&slower(clip), lang, 0)?);
                }
                say(json!({"t":"text","at":a / 16,"text":assign::join(&got)}));
                words.extend(got);
            }
            stage("words", (i + 1) as f32 / parts.len() as f32);
        }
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
    if t.rows.is_none() && heard {
        let found = assign::gaps(&turns, &words, 350);
        if !found.is_empty() {
            stage("check", 0.0);
            let mut guess: Vec<Vec<Word>> = vec![vec![]; found.len()];
            if t.reread {
                let s = eng.open(&t.main_model, t.threads, t.gpu)?;
                for (i, g) in found.iter().enumerate() {
                    let (clip, at) = close_up(&pcm, g.0, g.1.min(g.0 + 24_000));
                    guess[i] = s.words(&clip, lang, at)?;
                    stage("check", 0.5 * (i + 1) as f32 / found.len() as f32);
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
    let speakers = assign::renumber(&mut rows);
    // Nemotron can fold two similar voices into one. Say so rather than guess.
    let mut mixed = None;
    if let (0, true, Some(m)) = (t.speakers, heard, &t.voice_model) {
        stage("voices", 0.0);
        mixed = voice::Encoder::new(&t.ort, m, t.threads as usize).and_then(|mut e| voice::mixed(&mut e, &pcm, &rows, speakers, |p| stage("voices", p))).unwrap_or(None);
    }
    let out = Outcome { rows, speakers, method, notes, mixed, seconds: began.elapsed().as_secs_f32(), turns };
    std::fs::write(&t.out, serde_json::to_vec(&out).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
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
