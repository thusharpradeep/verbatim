//! Turns timed words plus speaker turns into transcript rows, and marks what deserves a listen.
use crate::engine::{Turn, Word};
use serde::{Deserialize, Serialize};

pub const INAUDIBLE: &str = "[inaudible]";

/// A place where a Word transcript and the recording differ.
#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq)]
pub struct Alt {
    /// The start time of the word it begins at. Edits keep word times, so this keeps its place.
    pub at: i64,
    /// How many words of the line it covers. None means words are missing after `at` (or before
    /// it, at the start of a line).
    pub n: usize,
    #[serde(default)]
    pub before: bool,
    /// What the recording says, and what the second model says if that is different again.
    pub say: String,
    #[serde(default)]
    pub or: String,
    /// What the file said, once a correction was made.
    #[serde(default)]
    pub was: String,
    /// "ask", "fixed", "who" (the wrong person is named; `say` is the name) or "stop" (a full stop
    /// that may not belong there).
    pub kind: String,
    /// How the word after it is written once `say` or `or` is chosen.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub next: String,
    /// When to listen.
    pub s: i64,
    pub e: i64,
    /// The user has decided on it.
    #[serde(default)]
    pub done: bool,
    /// It was about words that were missing. The window sets this, so that it is still known later.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub gone: bool,
    /// Changed differently here and in Word: `say` is what stands in Word.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub word: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct Row {
    pub id: u32,
    pub s: i64,
    pub e: i64,
    pub spk: i32,
    pub text: String,
    #[serde(default)]
    pub words: Vec<Word>,
    #[serde(default)]
    pub flags: Vec<String>,
    #[serde(default)]
    pub done: bool,
    /// What an unclear moment might be. Shown as a suggestion, never as the transcript.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub guess: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub alts: Vec<Alt>,
    /// The paragraph of the Word file this line came from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub p: Option<usize>,
    /// The user began a new paragraph here with Enter.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub br: bool,
}
impl Row {
    pub fn flag(&mut self, f: &str) {
        if !self.flags.iter().any(|x| x == f) {
            self.flags.push(f.into())
        }
    }
    /// Part of the transcript: not a missing line that nobody confirmed.
    pub fn counts(&self) -> bool {
        self.done || !self.flags.iter().any(|f| f == "new")
    }
    /// All questions of this line, answered or not.
    pub fn all(&self) -> usize {
        let n = self.alts.iter().filter(|a| matches!(a.kind.as_str(), "ask" | "who" | "stop")).count();
        n + (self.flags.iter().any(|f| f != "ask") || n == 0 && !self.flags.is_empty()) as usize
    }
    /// Questions left in this line, as the interface counts them.
    pub fn open(&self) -> usize {
        if self.done || self.flags.is_empty() { 0 } else { (self.alts.iter().filter(|a| matches!(a.kind.as_str(), "ask" | "who" | "stop") && !a.done).count() + self.flags.iter().any(|f| f != "ask") as usize).max(1) }
    }
}

fn overlap(a: i64, b: i64, c: i64, d: i64) -> i64 {
    (b.min(d) - a.max(c)).max(0)
}

/// Fill short breaths inside one person's turn so a pause is not read as a change of speaker,
/// unless somebody else speaks in that pause ("Right.", "Yes, sir.").
pub fn bridge(turns: &[Turn], gap: i64) -> Vec<Turn> {
    let mut out: Vec<Turn> = vec![];
    for t in turns {
        if let Some(p) = out.iter_mut().rev().find(|p| p.spk == t.spk) {
            let taken = t.s > p.e && turns.iter().any(|o| o.spk != t.spk && overlap(p.e, t.s, o.s, o.e) >= 80);
            if t.s - p.e <= gap && !taken {
                p.e = p.e.max(t.e);
                continue;
            }
        }
        out.push(*t);
    }
    out.sort_by_key(|t| (t.s, t.e));
    out
}

/// Cut a saved row wherever its words now belong to different people.
pub fn by_speaker(r: Row, labels: &[(i32, f32)]) -> Vec<Row> {
    if r.words.len() != labels.len() || r.words.is_empty() || labels.iter().all(|l| l.0 == labels[0].0) || join(&r.words) != r.text {
        return vec![r];
    }
    let mut out = vec![];
    let mut lo = 0;
    for j in 0..labels.len() {
        let last = j + 1 == labels.len();
        if last || labels[j + 1].0 != labels[j].0 {
            let words = r.words[lo..=j].to_vec();
            out.push(Row { s: if lo == 0 { r.s } else { words[0].s }, e: if last { r.e } else { words[words.len() - 1].e }, spk: labels[j].0, text: join(&words), words, done: false, ..r.clone() });
            lo = j + 1;
        }
    }
    out
}

pub fn ends_sentence(t: &str) -> bool {
    t.trim_end_matches(['"', '”', '\'', ')']).ends_with(['.', '?', '!', '。', '？', '！', '।'])
}

/// Most likely speaker for each word, discouraging flicker. Changing speaker is cheap at a
/// pause or after a sentence and expensive in the middle of one.
pub fn label(words: &[Word], turns: &[Turn]) -> Vec<(i32, f32)> {
    let mut ids: Vec<i32> = turns.iter().map(|t| t.spk).collect();
    ids.sort();
    ids.dedup();
    if ids.is_empty() || words.is_empty() {
        return words.iter().map(|_| (0, 1.0)).collect();
    }
    let k = ids.len();
    let mut first = 0usize;
    let longest = turns.iter().map(|t| t.e - t.s).max().unwrap_or(0) + 700;
    let mut score: Vec<Vec<f32>> = words.iter().map(|w| {
        let (mut a, mut b) = (w.s, w.e);
        if b - a < 120 {
            let m = (a + b) / 2;
            a = m - 60;
            b = m + 60;
        }
        let mut v = vec![0f32; k];
        while first < turns.len() && turns[first].s < a - longest {
            first += 1;
        }
        for t in turns[first..].iter().take_while(|t| t.s <= b + 600) {
            let i = ids.binary_search(&t.spk).unwrap();
            let o = overlap(a, b, t.s, t.e) as f32 / (b - a) as f32;
            let near = if o > 0.0 { o } else {
                let d = (t.s - b).max(a - t.e).max(0) as f32;
                0.3 * (1.0 - d / 600.0).max(0.0)
            };
            v[i] = (v[i] + if o > 0.0 { o } else { 0.0 }).max(near).min(1.0);
        }
        v
    }).collect();
    // Nemotron often hears the main speaker straight through a quick "Right." or "Yes, sir."
    // and the other person at the same time. If a short turn fits a complete reply exactly,
    // the reply belongs to the short turn. Words that run past its edges are left alone.
    for t in turns.iter().filter(|t| t.e - t.s <= 1800) {
        if !turns.iter().any(|o| o.spk != t.spk && o.e - o.s > t.e - t.s && overlap(o.s, o.e, t.s, t.e) * 10 >= (t.e - t.s) * 5) {
            continue;
        }
        let mid = |w: &Word| (w.s + w.e) / 2;
        let a = words.partition_point(|w| mid(w) < t.s - 60);
        let b = words.partition_point(|w| mid(w) <= t.e + 60);
        if a >= b {
            continue;
        }
        let (first, last) = (&words[a], &words[b - 1]);
        let opens = a == 0 || ends_sentence(&words[a - 1].t) || first.s - words[a - 1].e > 250;
        let fits = first.s >= t.s - 180 && last.e <= t.e + 180 && (last.e - first.s) * 10 >= (t.e - t.s) * 4;
        if opens && ends_sentence(&last.t) && fits {
            let me = ids.binary_search(&t.spk).unwrap();
            for v in &mut score[a..b] {
                v.iter_mut().enumerate().for_each(|(i, x)| *x = if i == me { 1.0 } else { 0.0 });
            }
        }
    }
    let mut st = score[0].clone();
    let mut back: Vec<Vec<usize>> = vec![];
    for j in 1..words.len() {
        let pen = if words[j].s - words[j - 1].e > 150 || ends_sentence(&words[j - 1].t) { 0.15 } else { 0.7 };
        let best = (0..k).fold(0, |m, i| if st[i] > st[m] { i } else { m });
        let sw = st[best] - pen;
        back.push((0..k).map(|i| if st[i] >= sw { i } else { best }).collect());
        st = (0..k).map(|i| score[j][i] + st[i].max(sw)).collect();
    }
    let mut cur = (0..k).fold(0, |m, i| if st[i] > st[m] { i } else { m });
    let mut picks = vec![cur];
    for b in back.iter().rev() {
        cur = b[cur];
        picks.push(cur);
    }
    picks.reverse();
    picks.iter().enumerate().map(|(j, &i)| (ids[i], score[j][i])).collect()
}

/// "I was, uh. The car" becomes "I was, uh, the car". The model hears the pause after an um as the
/// end of the sentence. An um that is the whole reply keeps its full stop. Gives the number changed.
pub fn soften(rows: &mut [Row]) -> usize {
    const UMS: &[&str] = &["um", "umm", "uhm", "uh", "uhh", "er", "erm"];
    const SMALL: &[&str] = &["the", "a", "an", "and", "but", "so", "or", "it", "it's", "that", "that's", "he", "he's", "she", "she's", "we", "we're", "they", "they're", "you", "you're", "there", "there's", "this", "these", "those", "what", "when", "where", "who", "why", "how", "because", "yeah", "yes", "no", "well", "just", "like", "my", "your", "his", "her", "our", "their", "in", "on", "at", "to", "for", "from", "with", "of", "if", "is", "was", "were", "are", "do", "did", "does", "then", "not", "maybe", "some", "one", "okay", "right", "actually", "basically", "probably", "can", "could", "would", "should", "will", "have", "had", "has", "about", "as", "let's", "don't", "didn't"];
    let low = |t: &str| t.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase().replace('\u{2019}', "'");
    // A word this transcript also writes small is not a name.
    let seen: std::collections::HashSet<String> = rows.iter().flat_map(|r| r.words.iter()).filter(|w| w.t.chars().find(|c| c.is_alphabetic()).is_some_and(char::is_lowercase)).map(|w| low(&w.t)).collect();
    let mut n = 0;
    for i in 0..rows.len() {
        for k in 0..rows[i].words.len() {
            let w = &rows[i].words[k];
            if !w.t.ends_with('.') || w.t.ends_with("..") || crate::style::short_form(&w.t) || !UMS.contains(&low(&w.t).as_str()) {
                continue;
            }
            // The next word of the same person, in this line or the one right after it.
            let (r, j) = if k + 1 < rows[i].words.len() { (i, k + 1) } else { (i + 1, 0) };
            let goes_on = rows.get(r).is_some_and(|x| x.spk == rows[i].spk && !x.done && x.words.get(j).is_some_and(|y| y.s - w.e < 4000 && y.t != INAUDIBLE));
            if !goes_on || rows[i].done {
                continue;
            }
            let dash = rows[r].words[j].t == "-";
            let t = &mut rows[i].words[k].t;
            t.pop();
            if !dash {
                t.push(',');
            }
            let next = low(&rows[r].words[j].t);
            if SMALL.contains(&next.as_str()) || seen.contains(&next) && next != "i" && !next.starts_with("i'") {
                let y = &mut rows[r].words[j].t;
                if let Some((at, c)) = y.char_indices().find(|c| c.1.is_alphabetic()) {
                    let small: String = c.to_lowercase().collect();
                    y.replace_range(at..at + c.len_utf8(), &small);
                }
                rows[r].text = join(&rows[r].words);
            }
            rows[i].text = join(&rows[i].words);
            n += 1;
        }
    }
    n
}

pub fn join(words: &[Word]) -> String {
    let mut s = String::new();
    for w in words {
        let cjk = |c: char| matches!(c as u32, 0x3040..=0x30ff | 0x3400..=0x9fff | 0xff00..=0xffef);
        let tight = s.chars().last().map_or(true, cjk) && w.t.chars().next().map_or(false, cjk);
        if !s.is_empty() && !tight {
            s.push(' ')
        }
        s.push_str(&w.t);
    }
    s
}

/// `fine` keeps every sentence on its own row, so voice matching can judge them separately.
pub fn build(words: &[Word], labels: &[(i32, f32)], turns: &[Turn], low: f32, fine: bool) -> Vec<Row> {
    let mut rows: Vec<Row> = vec![];
    let mut lo = 0;
    let mut chars = 0usize;
    for j in 0..words.len() {
        chars += words[j].t.chars().count() + 1;
        let split = j + 1 == words.len() || {
            let end = ends_sentence(&words[j].t);
            labels[j + 1].0 != labels[j].0
                || words[j + 1].s - words[j].e > 1800
                || (end && (chars > 180 || (fine && words[j].e - words[lo].s > 900)))
                || (fine && words[j + 1].s - words[j].e > 600)
                || chars > 420
        };
        if !split {
            continue;
        }
        let ws = &words[lo..=j];
        let lb = &labels[lo..=j];
        let mut r = Row { id: 0, s: ws[0].s, e: ws[ws.len() - 1].e.max(ws[0].s + 100), spk: lb[0].0, text: join(ws), words: ws.to_vec(), flags: vec![], done: false, guess: String::new(), ..Default::default() };
        if !turns.is_empty() && lb.iter().map(|x| x.1).sum::<f32>() / (lb.len() as f32) < 0.45 {
            r.flag("speaker");
        }
        mark(&mut r, turns, low);
        rows.push(r);
        lo = j + 1;
        chars = 0;
    }
    rows
}

/// Cut saved rows into sentences so voice matching can move part of a row to someone else.
pub fn sentences(rows: Vec<Row>) -> Vec<Row> {
    let mut out = vec![];
    for r in rows {
        if r.words.len() < 2 || join(&r.words) != r.text {
            out.push(r);
            continue;
        }
        let mut lo = 0;
        for j in 0..r.words.len() {
            let last = j + 1 == r.words.len();
            let room = |a: usize, b: usize| r.words[b].e - r.words[a].s > 900;
            if last || (ends_sentence(&r.words[j].t) && room(lo, j) && room(j + 1, r.words.len() - 1)) {
                let words = r.words[lo..=j].to_vec();
                out.push(Row { s: if lo == 0 { r.s } else { words[0].s }, e: if last { r.e } else { words[words.len() - 1].e }, text: join(&words), words, ..r.clone() });
                lo = j + 1;
            }
        }
    }
    out
}

/// Undo `sentences` wherever the pieces ended up with the same person.
pub fn rejoin(rows: Vec<Row>) -> Vec<Row> {
    let mut out: Vec<Row> = vec![];
    for r in rows {
        match out.last_mut() {
            Some(p) if p.id == r.id && p.spk == r.spk && !p.words.is_empty() => {
                p.e = r.e;
                p.words.extend(r.words);
                p.text = join(&p.words);
                for f in &r.flags {
                    p.flag(f)
                }
            }
            _ => out.push(r),
        }
    }
    out
}

/// Put neighbouring rows by the same person back together.
pub fn merge(rows: Vec<Row>) -> Vec<Row> {
    let mut out: Vec<Row> = vec![];
    for r in rows {
        if let Some(p) = out.last_mut() {
            let plain = |x: &Row| !x.flags.iter().any(|f| f == "gap" || f == "recovered") && !x.words.is_empty();
            if p.spk == r.spk && plain(p) && plain(&r) && r.s - p.e <= 1800 && p.text.chars().count() < 180 {
                p.e = r.e.max(p.e);
                p.words.extend(r.words);
                p.text = join(&p.words);
                for f in &r.flags {
                    p.flag(f)
                }
                continue;
            }
        }
        out.push(r);
    }
    out
}

pub fn mark(r: &mut Row, turns: &[Turn], low: f32) {
    // Somebody else talking over this line for a noticeable part of it.
    let other: i64 = turns.iter().filter(|t| t.spk != r.spk).map(|t| {
        turns.iter().filter(|m| m.spk == r.spk).map(|m| overlap(r.s.max(m.s), r.e.min(m.e), t.s, t.e)).sum::<i64>()
    }).sum();
    if other >= 500 {
        r.flag("overlap");
    }
    if r.words.iter().any(|w| w.p < low && w.t.chars().any(char::is_alphanumeric)) {
        r.flag("words");
    }
}

/// Stretches where Nemotron hears a voice but no words were written down.
pub fn gaps(turns: &[Turn], words: &[Word], min: i64) -> Vec<(i64, i64, i32)> {
    let mut covered: Vec<(i64, i64)> = words.iter().map(|w| (w.s - 200, w.e + 200)).collect();
    covered.sort();
    let mut out: Vec<(i64, i64, i32)> = vec![];
    for t in turns {
        let mut a = t.s;
        let i = covered.partition_point(|c| c.1 < t.s - 3000);
        for c in &covered[i..] {
            if c.0 >= t.e {
                break;
            }
            if c.0 - a >= min {
                out.push((a, c.0, t.spk));
            }
            a = a.max(c.1);
        }
        if t.e - a >= min {
            out.push((a, t.e, t.spk));
        }
    }
    out.sort();
    let mut merged: Vec<(i64, i64, i32)> = vec![];
    for g in out {
        match merged.last_mut() {
            Some(p) if g.0 <= p.1 + 150 => p.1 = p.1.max(g.1),
            _ => merged.push(g),
        }
    }
    merged
}

/// Number speakers in the order they are first heard, 0-based.
pub fn renumber(rows: &mut [Row]) -> usize {
    let mut seen: Vec<i32> = vec![];
    for (i, r) in rows.iter_mut().enumerate() {
        r.id = i as u32 + 1;
        let k = seen.iter().position(|x| *x == r.spk).unwrap_or_else(|| {
            seen.push(r.spk);
            seen.len() - 1
        });
        r.spk = k as i32;
    }
    seen.len()
}

/// Cut long audio at its quietest moments so no clip is over `max` seconds.
pub fn chunks(pcm: &[f32], max: usize) -> Vec<(usize, usize)> {
    let (sr, win) = (16000, 6400);
    let mut v = vec![];
    let mut a = 0;
    while pcm.len() - a > max * sr {
        let (from, to) = (a + max * sr * 6 / 10, a + max * sr);
        let mut best = (f32::MAX, to);
        let mut i = from;
        while i + win <= to {
            let e: f32 = pcm[i..i + win].iter().map(|x| x * x).sum();
            if e < best.0 {
                best = (e, i + win / 2);
            }
            i += win / 8;
        }
        v.push((a, best.1));
        a = best.1;
    }
    if pcm.len() > a {
        v.push((a, pcm.len()));
    }
    v
}

/// How far two readings agree, from 0 to 1.
pub fn agreement(a: &[Word], b: &[Word]) -> f32 {
    let key = |v: &[Word]| v.iter().map(|w| w.t.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>()).filter(|k| !k.is_empty()).collect::<Vec<_>>();
    let (a, b) = (key(a), key(b));
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let mut l = vec![0usize; b.len() + 1];
    for x in &a {
        let mut diag = 0;
        for j in 0..b.len() {
            let up = l[j + 1];
            l[j + 1] = if *x == b[j] { diag + 1 } else { up.max(l[j]) };
            diag = up;
        }
    }
    l[b.len()] as f32 / a.len().max(b.len()) as f32
}

/// Compare a first and a second reading of the same clip. Words the second reading does not
/// confirm get a low score. Models that report no confidence of their own need this.
pub fn doubt(first: &mut [Word], second: &[Word]) {
    let key = |w: &Word| w.t.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>();
    let (a, b): (Vec<_>, Vec<_>) = (first.iter().map(key).collect(), second.iter().map(key).filter(|k| !k.is_empty()).collect());
    let (n, m) = (a.len(), b.len());
    let mut l = vec![vec![0u16; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            l[i][j] = if a[i] == b[j] { l[i + 1][j + 1] + 1 } else { l[i + 1][j].max(l[i][j + 1]) };
        }
    }
    let (mut i, mut j) = (0, 0);
    while i < n {
        if a[i].is_empty() {
            i += 1;
        } else if j < m && a[i] == b[j] {
            i += 1;
            j += 1;
        } else if j < m && l[i][j + 1] >= l[i + 1][j] {
            // The second reading has something extra here: the first may have skipped it.
            first[i].p = first[i].p.min(0.4);
            j += 1;
        } else {
            first[i].p = first[i].p.min(0.3);
            i += 1;
        }
    }
    if j < m && n > 0 {
        first[n - 1].p = first[n - 1].p.min(0.4);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn w(t: &str, s: i64, e: i64) -> Word {
        Word { t: t.into(), s, e, p: 0.9 }
    }
    fn t(s: i64, e: i64, spk: i32) -> Turn {
        Turn { s, e, spk }
    }
    #[test]
    fn splits_at_the_speaker_change() {
        let words = [w("Is", 0, 200), w("it", 200, 400), w("yours?", 400, 900), w("Yes.", 1000, 1300), w("Mine.", 1400, 1800)];
        let turns = [t(0, 950, 4), t(980, 1900, 2)];
        let rows = build(&words, &label(&words, &turns), &turns, 0.3, false);
        assert_eq!(rows.iter().map(|r| (r.spk, r.text.as_str())).collect::<Vec<_>>(), [(4, "Is it yours?"), (2, "Yes. Mine.")]);
    }
    #[test]
    fn a_blip_mid_sentence_does_not_split() {
        let words = [w("I", 0, 200), w("was", 220, 400), w("at", 420, 600), w("home", 620, 900)];
        let turns = [t(0, 400, 0), t(410, 610, 1), t(600, 950, 0)];
        assert!(label(&words, &turns).iter().all(|x| x.0 == 0));
    }
    #[test]
    fn short_reply_between_questions_keeps_its_speaker() {
        let words = [w("Ready?", 0, 500), w("Yeah.", 700, 950), w("Okay,", 1200, 1500), w("start.", 1500, 1900)];
        let turns = [t(0, 550, 0), t(680, 980, 1), t(1150, 1950, 0)];
        assert_eq!(label(&words, &turns).iter().map(|x| x.0).collect::<Vec<_>>(), [0, 1, 0, 0]);
    }
    #[test]
    fn a_reply_inside_a_short_pause_is_its_own_line() {
        let words = [w("under", 0, 400), w("arrest.", 400, 900), w("Right.", 1000, 1250), w("You're", 1350, 1600), w("not", 1600, 1800)];
        let turns = [t(0, 920, 0), t(980, 1270, 1), t(1330, 1900, 0)];
        let smooth = bridge(&turns, 500);
        let lab = label(&words, &smooth);
        assert_eq!(lab.iter().map(|x| x.0).collect::<Vec<_>>(), [0, 0, 1, 0, 0]);
        let r = Row { id: 1, s: 0, e: 1800, spk: 0, text: join(&words), words: words.to_vec(), flags: vec![], done: true, guess: String::new(), ..Default::default() };
        assert_eq!(by_speaker(r, &lab).iter().map(|x| (x.spk, x.text.as_str())).collect::<Vec<_>>(), [(0, "under arrest."), (1, "Right."), (0, "You're not")]);
        assert_eq!(bridge(&[t(0, 900, 0), t(1200, 1900, 0)], 500).len(), 1);
    }
    #[test]
    fn a_reply_heard_under_the_main_speaker_goes_to_the_other_person() {
        // Times from a real run: speaker 0 is marked as talking right through.
        let words = [w("under", 450, 730), w("arrest.", 730, 1160), w("Right?", 1240, 1620), w("You're", 1740, 1940), w("not", 1940, 2200)];
        let turns = [t(0, 3230, 0), t(1230, 1680, 1)];
        assert_eq!(label(&words, &turns).iter().map(|x| x.0).collect::<Vec<_>>(), [0, 0, 1, 0, 0]);
        // Someone murmuring under a running sentence must not steal its words.
        let words = [w("I", 900, 1000), w("went", 1000, 1240), w("home", 1240, 1500), w("early", 1500, 1800), w("today.", 1800, 2300)];
        assert!(label(&words, &turns).iter().all(|x| x.0 == 0));
    }
    #[test]
    fn finds_speech_without_words() {
        let words = [w("Hello.", 0, 500), w("Right.", 3000, 3400)];
        let g = gaps(&[t(0, 600, 0), t(1500, 2300, 1), t(2950, 3500, 0)], &words, 400);
        assert_eq!(g, [(1500, 2300, 1)]);
    }
    #[test]
    fn untimed_words_are_spread_out() {
        let mut v = [w("a", 0, 300), w("b", -10, -10), w("c", -10, -10), w("d", 900, 1200)];
        fill(&mut v);
        assert!(v.windows(2).all(|x| x[0].s <= x[1].s && x[0].e <= x[1].e) && v[1].s >= 300 && v[2].e <= 900);
    }
    fn fill(v: &mut [Word]) {
        crate::engine::fill_times(v, 0, 1200)
    }
    #[test]
    fn chunks_cover_everything_and_cut_in_silence() {
        let mut pcm = vec![0.5f32; 16000 * 70];
        for x in &mut pcm[16000 * 22..16000 * 23] {
            *x = 0.0
        }
        let c = chunks(&pcm, 28);
        assert_eq!(c[0].0, 0);
        assert_eq!(c.last().unwrap().1, pcm.len());
        assert!(c.windows(2).all(|x| x[0].1 == x[1].0) && c.iter().all(|x| x.1 - x.0 <= 28 * 16000));
        assert!((22 * 16000..23 * 16000).contains(&c[0].1));
    }
    #[test]
    fn second_reading_marks_only_disputed_words() {
        let mk = |t: &str| t.split(' ').enumerate().map(|(i, x)| w(x, i as i64 * 100, i as i64 * 100 + 90)).collect::<Vec<_>>();
        let mut a = mk("I was there about seven a.m. just after");
        doubt(&mut a, &mk("I was there at about seven thirty, just after"));
        let low: Vec<&str> = a.iter().filter(|x| x.p < 0.45).map(|x| x.t.as_str()).collect();
        assert_eq!(low, ["about", "a.m."]);
        let mut b = mk("Same words, here.");
        doubt(&mut b, &mk("same words here"));
        assert!(b.iter().all(|x| x.p > 0.8));
    }
    #[test]
    fn sentences_can_change_hands_and_come_back() {
        let r = Row { id: 9, s: 0, e: 3000, spk: 0, text: "Are you sure? I am sure.".into(), words: vec![w("Are", 0, 300), w("you", 300, 600), w("sure?", 600, 1200), w("I", 1300, 1500), w("am", 1500, 1900), w("sure.", 1900, 3000)], flags: vec![], done: true, guess: String::new(), ..Default::default() };
        let mut p = sentences(vec![r.clone()]);
        assert_eq!(p.len(), 2);
        assert_eq!(rejoin(p.clone())[0].text, r.text);
        p[1].spk = 1;
        assert_eq!(rejoin(p).iter().map(|x| x.text.as_str()).collect::<Vec<_>>(), ["Are you sure?", "I am sure."]);
    }
    #[test]
    fn agreement_needs_the_same_words() {
        let mk = |t: &str| t.split(' ').map(|x| w(x, 0, 1)).collect::<Vec<_>>();
        assert_eq!(agreement(&mk("Yeah."), &mk("yeah")), 1.0);
        assert!(agreement(&mk("Calm down, Jordan."), &mk("Oh, yeah.")) < 0.1);
        assert!((agreement(&mk("He is lying though."), &mk("He is lying to you")) - 0.6).abs() < 0.01);
    }
    #[test]
    fn an_um_does_not_end_a_sentence() {
        let row = |spk, t: &str, at: i64| {
            let words: Vec<Word> = t.split(' ').enumerate().map(|(i, x)| Word { t: x.into(), s: at + i as i64 * 300, e: at + i as i64 * 300 + 250, p: 1.0 }).collect();
            Row { spk, s: at, e: at + 3000, text: t.into(), words, ..Default::default() }
        };
        let go = |rows: &[(i32, &str)]| {
            let mut v: Vec<Row> = rows.iter().enumerate().map(|(i, r)| row(r.0, r.1, i as i64 * 3000)).collect();
            soften(&mut v);
            v.iter().map(|r| r.text.clone()).collect::<Vec<_>>()
        };
        assert_eq!(go(&[(0, "I was, uh. The car stopped. Um. I saw John.")]), ["I was, uh, the car stopped. Um, I saw John."]);
        assert_eq!(go(&[(0, "And uh. John went. Uh. Went where?"), (1, "Um."), (0, "Well, er."), (0, "He drove.")]), ["And uh, John went. Uh, went where?", "Um.", "Well, er,", "he drove."]);
        assert_eq!(go(&[(0, "So um... yes. Mm-hmm. He did. Uh?")]), ["So um... yes. Mm-hmm. He did. Uh?"]);
    }
    #[test]
    fn renumbers_in_order_heard() {
        let mk = |spk| Row { id: 0, s: 0, e: 1, spk, text: String::new(), words: vec![], flags: vec![], done: false, guess: String::new(), ..Default::default() };
        let mut r = [mk(5), mk(2), mk(5), mk(0)];
        assert_eq!(renumber(&mut r), 3);
        assert_eq!(r.iter().map(|x| x.spk).collect::<Vec<_>>(), [0, 1, 0, 2]);
    }
}
