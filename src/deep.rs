//! The deep check. Where people talk over each other, DiCoW listens again once per person,
//! told by Nemotron who speaks when. Its words are only ever offered as extra lines.
use crate::assign::{self, ends_sentence, join, Row};
use crate::engine::{Engine, Turn, Word};
use crate::media;
use crate::store::Speaker;
use crate::worker::{say, stage, Task};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Heard {
    pub voice: i32,
    /// The moments this listen was asked about, in ms.
    pub about: Vec<(i64, i64)>,
    pub words: Vec<Word>,
}
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Found {
    pub turns: Vec<Turn>,
    pub heard: Vec<Heard>,
    /// What is still to be listened to. Not empty means the check was interrupted.
    #[serde(default)]
    pub todo: VecDeque<Job>,
    #[serde(default)]
    pub total: usize,
    #[serde(default)]
    pub mode: String,
}

const WINDOW: i64 = 28_000;
/// Right lines scored 0.8 or more in our tests, wrong ones 0.46 or less.
const SURE: f32 = 0.6;

/// Stretches where two or more people talk at once for at least `min` ms.
pub fn overlaps(turns: &[Turn], min: i64) -> Vec<(i64, i64)> {
    let mut ev: Vec<(i64, i32, i32)> = turns.iter().flat_map(|t| [(t.s, 1, t.spk), (t.e, -1, t.spk)]).collect();
    ev.sort();
    let mut on: std::collections::BTreeMap<i32, i32> = Default::default();
    let mut out: Vec<(i64, i64)> = vec![];
    let mut from = None;
    for (at, d, spk) in ev {
        *on.entry(spk).or_default() += d;
        let n = on.values().filter(|x| **x > 0).count();
        match (from, n >= 2) {
            (None, true) => from = Some(at),
            (Some(a), false) => {
                match out.last_mut() {
                    Some(p) if a - p.1 <= 300 => p.1 = at,
                    _ => out.push((a, at)),
                }
                from = None;
            }
            _ => {}
        }
    }
    out.retain(|x| x.1 - x.0 >= min);
    out
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Job {
    pub voice: i32,
    pub s: i64,
    pub e: i64,
    pub about: Vec<(i64, i64)>,
}

/// One job per window and per person involved. A window holds up to 28 s, so nearby overlaps share one.
pub fn plan(turns: &[Turn], windows: Option<Vec<(i64, i64)>>, end: i64) -> Vec<Job> {
    let talks = |v: i32, a: i64, b: i64| turns.iter().filter(|t| t.spk == v).map(|t| (t.e.min(b) - t.s.max(a)).max(0)).sum::<i64>();
    let mut voices: Vec<i32> = turns.iter().map(|t| t.spk).collect();
    voices.sort();
    voices.dedup();
    let mut sets: Vec<(i64, i64, Vec<(i64, i64)>)> = vec![];
    match windows {
        Some(w) => sets.extend(w.into_iter().map(|(a, b)| (a, b, vec![(a, b)]))),
        None => {
            for (a, b) in overlaps(turns, 400) {
                let mut a = a;
                while a < b {
                    let z = b.min(a + 18_000);
                    let fresh = match sets.last_mut() {
                        Some(w) if z + 3000 - w.0 <= WINDOW => {
                            w.1 = (z + 5000).min(w.0 + WINDOW).min(end);
                            w.2.push((a, z));
                            false
                        }
                        _ => true,
                    };
                    if fresh {
                        let s = (a - 5000).max(0);
                        sets.push((s, (z + 5000).min(s + WINDOW).min(end), vec![(a, z)]));
                    }
                    a = z;
                }
            }
        }
    }
    let mut jobs = vec![];
    for (s, e, about) in sets {
        for &v in &voices {
            let mine: Vec<_> = about.iter().copied().filter(|r| talks(v, r.0, r.1) >= 200).collect();
            if !mine.is_empty() {
                jobs.push(Job { voice: v, s, e, about: mine });
            }
        }
    }
    jobs
}

/// Everything heard is passed on at once, so an interrupted check loses nothing.
pub fn run(t: Task, whole: bool) -> Result<(), String> {
    media::tie_children();
    let (smooth, jobs) = match (&t.turns, &t.todo) {
        (Some(turns), Some(todo)) => (turns.clone(), todo.clone()),
        _ => {
            let pcm = media::read_wav(&t.wav)?;
            let turns = match &t.turns {
                Some(v) => v.clone(),
                None => {
                    stage("speakers", -1.0);
                    let eng = Engine::load(&t.engine)?;
                    let v = eng.turns(&pcm, t.diar_model.as_ref().ok_or("The Nemotron speaker model is missing.")?, t.threads)?;
                    say(serde_json::json!({"t":"turns","turns":v}));
                    v
                }
            };
            let smooth = assign::bridge(&turns, 200);
            let windows = whole.then(|| assign::chunks(&pcm, 28).into_iter().map(|(a, b)| (a as i64 / 16, b as i64 / 16)).collect());
            let mut jobs = plan(&smooth, windows, pcm.len() as i64 / 16);
            if let (false, Some(rows)) = (whole, &t.rows) {
                jobs = needed(jobs, rows, &smooth);
            }
            say(serde_json::json!({"t":"plan","turns":smooth,"todo":jobs}));
            (smooth, jobs)
        }
    };
    let mut left = &jobs[..];
    if let (false, Some(gpu)) = (left.is_empty(), &t.deep_gpu) {
        let mut done = 0;
        let mut poor = 0;
        let r = listen(&t, gpu, true, left, &smooth, &mut |h| {
            // A card that calculates wrongly gives nonsense or silence. Notice that early.
            let p = h.words.iter().map(|w| w.p).sum::<f32>() / h.words.len().max(1) as f32;
            poor = if p < 0.35 { poor + 1 } else { 0 };
            if poor >= 4 && done < 8 {
                return false;
            }
            heard(h);
            done += 1;
            true
        });
        if let Err(e) = r {
            say(serde_json::json!({"t":"note","text":format!("graphics card: {e}")}));
        }
        left = &jobs[done..];
    }
    if !left.is_empty() {
        listen(&t, &t.deep_tool, false, left, &smooth, &mut |h| {
            heard(h);
            true
        })?;
    }
    say(serde_json::json!({"t":"done"}));
    Ok(())
}

fn heard(h: Heard) {
    say(serde_json::json!({"t":"heard","heard":h}));
}

fn listen(t: &Task, tool: &std::path::Path, gpu: bool, jobs: &[Job], turns: &[Turn], on: &mut dyn FnMut(Heard) -> bool) -> Result<(), String> {
    stage("load", -1.0);
    let mut c = Command::new(tool);
    c.arg(&t.main_model).arg(&t.wav).arg(t.threads.to_string()).arg(&t.language).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    if gpu {
        c.arg("gpu");
    }
    media::background(&mut c);
    let mut child = c.spawn().map_err(|e| format!("The deep check could not start: {e}"))?;
    let mut to = child.stdin.take().unwrap();
    let mut from = BufReader::new(child.stdout.take().unwrap()).split(b'\n').map_while(Result::ok).filter_map(|l| {
        let l = String::from_utf8_lossy(&l).into_owned();
        l.trim().strip_prefix("@@").and_then(|x| serde_json::from_str::<serde_json::Value>(x).ok())
    });
    let mut next = || match from.next() {
        Some(v) if v["error"].is_string() => Err(v["error"].as_str().unwrap().to_string()),
        Some(v) => Ok(v),
        None => Err("The deep check stopped unexpectedly. There may not be enough free memory.".to_string()),
    };
    let r = (|| {
        let on_what = next()?;
        say(serde_json::json!({"t":"note","text":format!("running on {}", on_what["on"].as_str().unwrap_or("processor"))}));
        stage(if gpu { "deep-gpu" } else { "deep" }, 0.0);
        for (i, j) in jobs.iter().enumerate() {
            let near: Vec<&Turn> = turns.iter().filter(|x| x.e > j.s && x.s < j.e).collect();
            let mut m = format!("J {i} {} {} {}\n", j.s, j.e, near.len());
            for x in near {
                m += &format!("T {} {} {}\n", (x.spk == j.voice) as i32, x.s, x.e);
            }
            to.write_all(m.as_bytes()).and_then(|_| to.flush()).map_err(|e| e.to_string())?;
            let v = next()?;
            let words: Vec<Word> = serde_json::from_value(v["words"].clone()).unwrap_or_default();
            if !on(Heard { voice: j.voice, about: j.about.clone(), words }) {
                return Err("the results made no sense".into());
            }
        }
        Ok(())
    })();
    if r.is_err() {
        let _ = child.kill();
    }
    drop(to);
    let _ = child.wait();
    r
}

/// Two spellings of the same word give the same key.
fn key(t: &str) -> String {
    let k: String = t.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect();
    const N: [&str; 13] = ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve"];
    if k == "ok" {
        return "okay".into();
    }
    N.iter().position(|n| *n == k).map_or(k, |n| n.to_string())
}

/// "I've" also counts as "I" and "have".
fn keys(t: &str) -> Vec<String> {
    let mut v = vec![key(t)];
    let low = t.to_lowercase().replace('\u{2019}', "'");
    let low = low.trim_end_matches(|c: char| !c.is_alphanumeric());
    for (end, full) in [("n't", "not"), ("'ve", "have"), ("'re", "are"), ("'ll", "will"), ("'m", "am"), ("'d", "would"), ("'s", "is")] {
        if let Some(a) = low.strip_suffix(end) {
            v.extend([key(a), full.into()]);
        }
    }
    v
}

/// A single stray word ("you", "but") says nothing, unless it is an answer.
fn worth(run: &[Word]) -> bool {
    const REPLY: &[&str] = &["yes", "yeah", "yep", "no", "nope", "okay", "right", "what", "why", "who", "where", "when", "how", "sure", "stop", "sorry", "please", "never", "exactly", "correct", "mmhmm", "uhhuh", "hello", "wait", "true", "maybe"];
    let mut k: Vec<String> = run.iter().map(|w| key(&w.t)).collect();
    k.sort();
    k.dedup();
    k.len() > 1 || k.iter().any(|w| REPLY.contains(&w.as_str()) || w.chars().any(|c| !c.is_ascii()))
}

/// The first word after a pause is often timed somewhere inside the pause. Move it to where its
/// speaker starts again.
fn place(words: &[Word], turns: &[Turn], voice: i32) -> Vec<Word> {
    let mut w = words.to_vec();
    let mine: Vec<&Turn> = turns.iter().filter(|t| t.spk == voice).collect();
    for i in (0..w.len()).rev() {
        w[i].s = w[i].s.max(w[i].e - 900);
        let m = (w[i].s + w[i].e) / 2;
        if mine.iter().any(|t| m >= t.s && m <= t.e) {
            continue;
        }
        let Some(start) = mine.iter().map(|t| t.s).filter(|s| *s > m).min() else { continue };
        let next = w.get(i + 1).map_or(i64::MAX, |n| n.s);
        if next >= start - 100 && next <= start + 900 {
            w[i].s = start - 50;
            w[i].e = next.min(start + 500).max(start + 50);
        }
    }
    w
}

/// Which person in the transcript is each voice? The user may have merged or renamed them.
fn people(rows: &[Row], speakers: usize, turns: &[Turn]) -> Vec<(i32, i32)> {
    let mut voices: Vec<i32> = turns.iter().map(|t| t.spk).collect();
    voices.sort();
    voices.dedup();
    voices.iter().map(|&v| {
        let mut tally: Vec<(f64, i32)> = vec![];
        let mut total = 0.0;
        for t in turns.iter().filter(|t| t.spk == v) {
            total += (t.e - t.s) as f64;
            for r in rows.iter() {
                let o = (r.e.min(t.e) - r.s.max(t.s)) as f64;
                if o > 0.0 {
                    // Lines that fit the turn count; a short remark inside someone's long line does not.
                    let o = o * o / (r.e - r.s).max(1) as f64;
                    match tally.iter_mut().find(|x| x.1 == r.spk) {
                        Some(x) => x.0 += o,
                        None => tally.push((o, r.spk)),
                    }
                }
            }
        }
        let best = tally.into_iter().max_by(|a, b| a.0.total_cmp(&b.0)).unwrap_or((0.0, -1));
        // Only ever heard underneath someone: it is not that someone.
        let spk = if best.0 >= total * 0.15 { best.1 } else if speakers == 2 && best.1 >= 0 { 1 - best.1 } else { -1 };
        (v, spk)
    }).collect()
}

/// Drop the listens for people whose words are already written there.
fn needed(jobs: Vec<Job>, rows: &[Row], turns: &[Turn]) -> Vec<Job> {
    let speakers = rows.iter().map(|r| r.spk + 1).max().unwrap_or(0) as usize;
    let who = people(rows, speakers, turns);
    jobs.into_iter().filter_map(|mut j| {
        let spk = who.iter().find(|x| x.0 == j.voice).map_or(-1, |x| x.1);
        j.about.retain(|r| {
            let (mut talk, mut have) = (0, 0);
            for t in turns.iter().filter(|t| t.spk == j.voice) {
                let (a, b) = (t.s.max(r.0), t.e.min(r.1));
                if b > a {
                    talk += b - a;
                    have += rows.iter().filter(|r| r.spk == spk).flat_map(|r| r.words.iter()).map(|w| (w.e.min(b) - w.s.max(a)).max(0)).sum::<i64>();
                }
            }
            have * 100 < talk * 55
        });
        (!j.about.is_empty()).then_some(j)
    }).collect()
}

/// The model writes no capitals or full stops.
fn tidy(run: &[Word]) -> Vec<Word> {
    let mut w = run.to_vec();
    for x in &mut w {
        if x.t == "i" || x.t.starts_with("i'") {
            x.t.replace_range(..1, "I");
        }
    }
    let ask = matches!(w[0].t.to_lowercase().as_str(), "what" | "which" | "who" | "whose" | "where" | "when" | "why" | "how" | "did" | "do" | "does" | "is" | "are" | "was" | "were" | "can" | "could" | "will" | "would" | "have" | "has");
    if let Some(c) = w[0].t.chars().next() {
        w[0].t = c.to_uppercase().chain(w[0].t.chars().skip(1)).collect();
    }
    let last = w.last_mut().unwrap();
    if matches!(last.t.as_str(), "um" | "uh" | "uhm" | "er" | "erm") && run.len() > 1 {
        last.t.push(',');
    } else if last.t.ends_with(|c: char| c.is_ascii_alphanumeric()) {
        last.t.push(if ask { '?' } else { '.' });
    }
    w
}

/// Adds what the transcript does not have yet. Existing words are never changed.
/// Returns how many lines were added.
pub fn merge(rows: &mut Vec<Row>, speakers: &mut Vec<Speaker>, found: &Found) -> usize {
    let mut who = people(rows, speakers.len(), &found.turns);
    let mut known: Vec<(String, i64, i32, bool)> = rows.iter().flat_map(|r| r.words.iter().flat_map(move |w| keys(&w.t).into_iter().map(move |k| (k, (w.s + w.e) / 2, r.spk, false)))).filter(|k| !k.0.is_empty()).collect();
    known.sort_by_key(|k| k.1);
    let mut added = 0;
    for h in &found.heard {
        let mut spk = who.iter().find(|x| x.0 == h.voice).map_or(-1, |x| x.1);
        known.iter_mut().for_each(|k| k.3 = false);
        let words = place(&h.words, &found.turns, h.voice);
        // A word that another person also says right then may still belong to this remark.
        let mut shared = vec![false; words.len()];
        let fresh: Vec<bool> = words.iter().enumerate().map(|(n, w)| {
            let (k, m) = (key(&w.t), (w.s + w.e) / 2);
            if k.is_empty() {
                return false;
            }
            let a = known.partition_point(|x| x.1 < m - 1500);
            let best = (a..known.len()).take_while(|&i| known[i].1 <= m + 1500).filter(|&i| !known[i].3 && known[i].0 == k).min_by_key(|&i| (known[i].1 - m).abs());
            if let Some(i) = best {
                known[i].3 = true;
            }
            let inside = h.about.iter().any(|r| m >= r.0 - 400 && m <= r.1 + 400) && found.turns.iter().any(|t| t.spk == h.voice && m >= t.s - 400 && m <= t.e + 400);
            shared[n] = inside && best.is_some_and(|i| known[i].2 != spk);
            best.is_none() && inside
        }).collect();
        let mut i = 0;
        while i < fresh.len() {
            if !fresh[i] {
                i += 1;
                continue;
            }
            // A run of new words; one shared word in the middle ("the") does not break it.
            let near = |j: usize| j + 1 < fresh.len() && words[j + 1].s - words[j].e < if ends_sentence(&words[j].t) { 500 } else { 900 };
            let (mut a, mut j) = (i, i);
            while near(j) {
                if fresh[j + 1] {
                    j += 1;
                } else if near(j + 1) && fresh[j + 2] && shared[j + 1] {
                    j += 2;
                } else {
                    break;
                }
            }
            i = j + 1;
            if a > 0 && shared[a - 1] && near(a - 1) && !ends_sentence(&words[a - 1].t) {
                a -= 1;
            }
            if near(j) && shared[j + 1] && !ends_sentence(&words[j].t) {
                j += 1;
            }
            let run = &tidy(&words[a..=j])[..];
            let (s, e) = (run[0].s, run[run.len() - 1].e.max(run[0].s + 150));
            let sure = run.iter().map(|w| w.p).sum::<f32>() / run.len() as f32;
            // The same person already has words here: this is another reading of them, not news.
            let said: i64 = rows.iter().filter(|r| r.spk == spk).flat_map(|r| r.words.iter()).map(|w| (w.e.min(e) - w.s.max(s)).max(0)).sum();
            if said * 2 > e - s || !worth(run) {
                continue;
            }
            if sure < SURE {
                // Someone speaks here, but the words are a guess. Say so instead of writing them down.
                let known = rows.iter().any(|r| r.spk == spk && r.s < e && r.e > s);
                if spk >= 0 && !known && run.len() > 1 {
                    rows.push(Row { id: rows.iter().map(|r| r.id).max().unwrap_or(0) + 1, s, e, spk, text: assign::INAUDIBLE.into(), words: vec![], flags: vec!["gap".into()], done: false, guess: join(run), ..Default::default() });
                    added += 1;
                }
                continue;
            }
            if spk < 0 {
                speakers.push(Speaker { name: format!("Speaker {}", speakers.len() + 1) });
                spk = speakers.len() as i32 - 1;
                who.iter_mut().filter(|x| x.0 == h.voice).for_each(|x| x.1 = spk);
            }
            let empty = rows.iter_mut().find(|r| r.spk == spk && r.words.is_empty() && !r.done && r.flags.iter().any(|f| f == "gap") && r.s < e && r.e > s);
            match empty {
                Some(r) => {
                    r.words = run.to_vec();
                    r.text = join(run);
                    r.guess.clear();
                    r.flags = vec!["deep".into()];
                }
                None => rows.push(Row { id: rows.iter().map(|r| r.id).max().unwrap_or(0) + 1, s, e, spk, text: join(run), words: run.to_vec(), flags: vec!["deep".into()], done: false, guess: String::new(), ..Default::default() }),
            }
            known.extend(run.iter().map(|w| (key(&w.t), (w.s + w.e) / 2, spk, false)));
            known.sort_by_key(|k| k.1);
            added += 1;
        }
    }
    rows.sort_by_key(|r| r.s);
    added
}

#[cfg(test)]
mod tests {
    use super::*;
    fn t(s: i64, e: i64, spk: i32) -> Turn {
        Turn { s, e, spk }
    }
    fn say(text: &str, s: i64, each: i64) -> Vec<Word> {
        text.split(' ').enumerate().map(|(i, x)| Word { t: x.into(), s: s + i as i64 * each, e: s + (i as i64 + 1) * each - 20, p: 0.9 }).collect()
    }
    fn row(id: u32, spk: i32, w: Vec<Word>) -> Row {
        Row { id, s: w[0].s, e: w[w.len() - 1].e, spk, text: join(&w), words: w, flags: vec![], done: false, guess: String::new(), ..Default::default() }
    }
    #[test]
    fn finds_and_groups_overlaps() {
        let turns = [t(0, 10_000, 0), t(8000, 12_000, 1), t(14_000, 20_000, 0), t(15_000, 15_200, 1), t(18_000, 19_000, 2), t(60_000, 70_000, 0), t(65_000, 66_000, 1)];
        assert_eq!(overlaps(&turns, 400), [(8000, 10_000), (18_000, 19_000), (65_000, 66_000)]);
        let j = plan(&turns, None, 71_000);
        assert_eq!(j.iter().map(|x| (x.voice, x.s)).collect::<Vec<_>>(), [(0, 3000), (1, 3000), (2, 3000), (0, 60_000), (1, 60_000)]);
        assert!(j.iter().all(|x| x.e - x.s <= WINDOW && x.about.iter().all(|r| r.0 >= x.s && r.1 <= x.e)));
        assert!(plan(&turns[..1], None, 10_000).is_empty());
    }
    #[test]
    fn long_overlaps_are_cut_into_windows() {
        let j = plan(&[t(0, 90_000, 0), t(5000, 85_000, 1)], None, 90_000);
        assert!(j.iter().all(|x| x.e - x.s <= WINDOW));
        for ms in (5000..85_000).step_by(500) {
            assert!(j.iter().any(|x| x.about.iter().any(|r| r.0 <= ms && ms <= r.1)), "{ms}");
        }
    }
    #[test]
    fn adds_only_what_is_new_under_the_right_person() {
        let main = say("My brother was waiting in the car across the road.", 12_400, 260);
        let mut rows = vec![row(1, 1, main.clone()), row(2, 0, say("Sergeant, we found the keys.", 3000, 300))];
        let mut sp = vec![Speaker { name: "Backup".into() }, Speaker { name: "Witness".into() }];
        let turns = vec![t(3000, 4500, 7), t(12_400, 15_100, 3), t(13_300, 14_300, 7)];
        let heard = vec![Heard { voice: 3, about: vec![(13_300, 14_300)], words: main }, Heard { voice: 7, about: vec![(13_300, 14_300)], words: say("Check the garage.", 13_350, 300) }];
        let f = Found { turns, heard, ..Default::default() };
        assert_eq!(merge(&mut rows, &mut sp, &f), 1);
        let new = rows.iter().find(|r| r.flags == ["deep"]).unwrap();
        assert_eq!((new.text.as_str(), new.spk, sp.len()), ("Check the garage.", 0, 2));
        assert_eq!(merge(&mut rows, &mut sp, &f), 0, "a second run adds nothing");
    }
    #[test]
    fn another_reading_of_the_same_words_is_not_news() {
        let mut rows = vec![row(1, 0, say("I was looking for my phone.", 1000, 300)), row(2, 1, say("Where did you go?", 1500, 300))];
        let mut sp = vec![Speaker { name: "A".into() }, Speaker { name: "B".into() }];
        let f = Found { turns: vec![t(1000, 2800, 0), t(1500, 2700, 1)], heard: vec![Heard { voice: 0, about: vec![(1500, 2700)], words: say("I was lookin' for a fone.", 1000, 300) }], ..Default::default() };
        assert_eq!(merge(&mut rows, &mut sp, &f), 0);
    }
    #[test]
    fn someone_only_heard_underneath_is_not_the_main_voice() {
        let long = say("I went to the shop and then I came straight back home again.", 1000, 600);
        let f = Found { turns: vec![t(1000, 8800, 0), t(3000, 3900, 1), t(6000, 6800, 1)], heard: vec![Heard { voice: 1, about: vec![(3000, 3900), (6000, 6800)], words: [say("Which shop?", 3000, 400), say("Really now?", 6000, 400)].concat() }], ..Default::default() };
        for n in [1, 2, 3] {
            let mut rows = vec![row(1, 0, long.clone())];
            let mut sp: Vec<Speaker> = (0..n).map(|i| Speaker { name: i.to_string() }).collect();
            assert_eq!(merge(&mut rows, &mut sp, &f), 2);
            assert_eq!((rows[1].text.as_str(), rows[2].text.as_str()), ("Which shop?", "Really now?"));
            assert_eq!((rows[1].spk, rows[2].spk, sp.len()), if n == 2 { (1, 1, 2) } else { (n, n, n as usize + 1) });
        }
    }
    #[test]
    fn unsure_words_become_inaudible() {
        let mut rows = vec![row(1, 0, say("Maybe ten minutes. I was looking for my phone.", 19_500, 300)), row(2, 1, say("He is lying.", 11_000, 300))];
        let mut sp = vec![Speaker { name: "A".into() }, Speaker { name: "B".into() }];
        let mut w = say("after a long trial", 20_700, 300);
        w.iter_mut().for_each(|x| x.p = 0.46);
        let f = Found { turns: vec![t(19_500, 22_200, 0), t(11_000, 11_900, 1), t(20_600, 22_000, 1)], heard: vec![Heard { voice: 1, about: vec![(20_600, 22_000)], words: w }], ..Default::default() };
        assert_eq!(merge(&mut rows, &mut sp, &f), 1);
        let r = rows.iter().find(|r| r.flags == ["gap"]).unwrap();
        assert_eq!((r.text.as_str(), r.guess.as_str(), r.spk), (assign::INAUDIBLE, "After a long trial.", 1));
        assert_eq!(merge(&mut rows, &mut sp, &f), 0);
    }
    #[test]
    fn tidies_and_skips_people_already_written() {
        let turns = [t(0, 8000, 0), t(3000, 4500, 1), t(10_000, 12_000, 1)];
        let mut w = say("which door do i mean", 3000, 280);
        w[0].s = 1000;
        w[0].e = 1800;
        w[1].s = 3300;
        let x = tidy(&place(&w, &turns, 1));
        assert_eq!((join(&x).as_str(), x[0].s, x[0].e), ("Which door do I mean?", 2950, 3300));
        let rows = vec![row(1, 0, say("one two three four five six seven eight nine ten", 0, 800)), row(2, 1, say("I am here now.", 10_000, 500))];
        let j = needed(plan(&turns, None, 12_000), &rows, &turns);
        assert_eq!(j.iter().map(|x| x.voice).collect::<Vec<_>>(), [1]);
    }
    #[test]
    fn stray_words_and_contractions_are_not_news() {
        let w = |x: &str| say(x, 1000, 300);
        assert!(!worth(&w("You.")) && !worth(&w("i i")) && worth(&w("No.")) && worth(&w("Not me.")));
        assert_eq!(keys("I've"), ["ive", "i", "have"]);
        assert_eq!(keys("Don\u{2019}t,"), ["dont", "do", "not"]);
    }
    #[test]
    fn fills_an_inaudible_line() {
        let mut gap = row(3, 1, say("x", 5000, 900));
        gap.words.clear();
        gap.text = assign::INAUDIBLE.into();
        gap.flags = vec!["gap".into()];
        let mut rows = vec![row(1, 0, say("Tell me what happened there.", 4000, 400)), gap];
        let mut sp = vec![Speaker { name: "A".into() }, Speaker { name: "B".into() }];
        let f = Found { turns: vec![t(4000, 6000, 0), t(5000, 5900, 1)], heard: vec![Heard { voice: 1, about: vec![(5000, 5900)], words: say("Call him.", 5050, 400) }], ..Default::default() };
        assert_eq!(merge(&mut rows, &mut sp, &f), 1);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1].text, "Call him.");
    }
}
