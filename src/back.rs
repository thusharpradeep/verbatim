//! Changes made in Word come back. The Word file a transcript was saved as is looked at while the
//! transcript is open. What was changed there since it was last written or read, and only that, goes
//! into the lines here, so changes made here in the meantime stay.
use crate::assign::{join, Row};
use crate::engine::Word;
use crate::proof::{line_up, Op};
use crate::store::Speaker;
use crate::style::House;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

/// A word of the file: its paragraph, and the name of who says it as the file writes it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Tok {
    pub t: String,
    pub p: usize,
    pub who: String,
}
/// The file as it was when it was last written or read.
#[derive(Serialize, Deserialize, Default, Clone)]
pub struct Paper {
    pub stamp: String,
    pub toks: Vec<Tok>,
    /// Changes in Word that could not be taken over since the file was last written here.
    #[serde(default)]
    pub left: usize,
}

pub fn stamp(p: &Path) -> Option<String> {
    let m = std::fs::metadata(p).ok()?;
    let t = m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_millis();
    Some(format!("{} {t}", m.len()))
}

/// The words of a file without names, times and line numbers. Marks for what cannot be heard are one
/// word, as in the transcript.
pub fn read(b: Vec<u8>, houses: &[House]) -> Result<Vec<Tok>, String> {
    let f = crate::word::File::template(b)?;
    Ok(f.paras.iter().enumerate().flat_map(|(p, x)| {
        let w = x.text[x.from..].split_whitespace().map(|t| Word { t: t.into(), s: 0, e: 0, p: 1.0 }).collect();
        let who = x.speaker.clone().unwrap_or_default();
        crate::style::fold(w, houses).into_iter().map(move |w| Tok { t: w.t, p, who: who.clone() })
    }).collect())
}

fn key(n: &str) -> String {
    n.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

/// The people of the transcript, found by the names the file uses.
struct People<'a> {
    of: HashMap<String, i32>,
    list: &'a mut Vec<Speaker>,
}
impl People<'_> {
    fn known(&self, n: &str) -> Option<i32> {
        self.list.iter().position(|s| key(&s.name) == key(n)).map(|i| i as i32).or_else(|| self.of.get(&key(n)).copied())
    }
    fn get(&mut self, n: &str) -> i32 {
        self.known(n).unwrap_or_else(|| {
            self.list.push(Speaker { name: n.into() });
            self.list.len() as i32 - 1
        })
    }
}

/// Puts what changed between `old` and `new` into the transcript: words, new and removed paragraphs, and
/// who speaks. Gives how many places were changed, and how many were not because they were changed
/// here as well or are not part of what is spoken.
pub fn merge(old: &[Tok], new: &[Tok], rows: &mut Vec<Row>, speakers: &mut Vec<Speaker>) -> (usize, usize) {
    let (mut n, mut left) = (0, 0);
    let here: Vec<(usize, usize)> = rows.iter().enumerate().filter(|(_, r)| r.counts()).flat_map(|(i, r)| (0..r.words.len()).map(move |k| (i, k))).collect();
    let words: Vec<String> = here.iter().map(|&(i, k)| rows[i].words[k].t.clone()).collect();
    let text = |v: &[Tok]| v.iter().map(|t| t.t.clone()).collect::<Vec<_>>();
    let (before, after) = (text(old), text(new));
    let mut at: Vec<Option<(usize, usize)>> = vec![None; old.len()];
    for o in line_up(&before, &words) {
        if let Op::Same(i, j) = o {
            at[i] = Some(here[j]);
        }
    }
    let ops = line_up(&before, &after);

    // Who each name of the file is here.
    let mut votes: HashMap<String, HashMap<i32, usize>> = HashMap::new();
    for (o, s) in old.iter().zip(&at) {
        if let Some((r, _)) = s {
            *votes.entry(key(&o.who)).or_default().entry(rows[*r].spk).or_default() += 1;
        }
    }
    let of = votes.into_iter().filter(|(k, _)| !k.is_empty()).filter_map(|(k, v)| v.into_iter().max_by_key(|x| (x.1, -x.0)).map(|x| (k, x.0))).collect();
    let mut people = People { of, list: speakers };
    // Names changed in Word. A name changed everywhere is the same person with another name.
    let same: Vec<(usize, usize)> = ops.iter().filter_map(|o| if let Op::Same(i, j) = o { Some((*i, *j)) } else { None }).collect();
    let mut renamed: HashMap<String, String> = HashMap::new();
    for &(i, j) in &same {
        let (a, b) = (key(&old[i].who), key(&new[j].who));
        if a != b && !a.is_empty() && !b.is_empty() && people.known(&new[j].who).is_none() && !renamed.contains_key(&a) && !new.iter().any(|t| key(&t.who) == a) && same.iter().all(|&(x, y)| key(&old[x].who) != a || key(&new[y].who) == b) {
            if let Some(s) = people.known(&old[i].who) {
                if let Some(p) = people.list.get_mut(s as usize) {
                    p.name = new[j].who.clone();
                    people.of.insert(b.clone(), s);
                    renamed.insert(a, b);
                    n += 1;
                }
            }
        }
    }
    // Enter pressed in Word: one paragraph became two. The place is found again by its line and time.
    let mut cuts: Vec<(u32, Word, bool, Option<String>)> = vec![];
    for w in same.windows(2) {
        let ((a, b), (c, d)) = (w[0], w[1]);
        if c == a + 1 && d == b + 1 && old[a].p == old[c].p && new[b].p != new[d].p {
            if let (Some((x, _)), Some((r, k))) = (at[a], at[c]) {
                if rows[x].spk == rows[r].spk {
                    let other = key(&new[b].who) != key(&new[d].who) && !new[d].who.is_empty();
                    cuts.push((rows[r].id, rows[r].words[k].clone(), k > 0, other.then(|| new[d].who.clone())));
                }
            }
        }
    }

    let mut says: Vec<(usize, usize, usize, bool)> = vec![];
    for &(i, j) in &same {
        if let Some((r, _)) = at[i] {
            let (a, b) = (key(&old[i].who), key(&new[j].who));
            let moved = a != b && renamed.get(&a) != Some(&b);
            match says.last_mut() {
                // Only a part of the line got another name.
                Some(l) if l.0 == r && (l.3 != moved || key(&new[l.2].who) != b) => l.1 = usize::MAX,
                Some(l) if l.0 == r => {}
                _ => says.push((r, i, j, moved)),
            }
        }
    }
    let mut seen = None;
    for (r, i, j, moved) in says {
        if i == usize::MAX {
            // A part that was cut off gets its name below.
            left += (moved || !cuts.iter().any(|c| c.0 == rows[r].id && c.3.is_some())) as usize;
        } else if moved {
            let spk = if new[j].who.is_empty() || people.known(&old[i].who) != Some(rows[r].spk) { None } else { Some(people.get(&new[j].who)) };
            let fresh = seen != Some(new[j].p);
            seen = Some(new[j].p);
            match spk {
                Some(s) => {
                    speaks(&mut rows[r], s);
                    n += fresh as usize;
                }
                None => left += fresh as usize,
            }
        }
    }

    // Stretches that differ: from..to in the old file, from..to in the new one.
    let mut hunks: Vec<(usize, usize, usize, usize)> = vec![];
    let (mut i, mut j, mut open) = (0, 0, false);
    for o in ops {
        let (di, dj) = match o {
            Op::Same(..) => {
                (i, j, open) = (i + 1, j + 1, false);
                continue;
            }
            Op::Swap(..) => (1, 1),
            Op::Lost(_) => (1, 0),
            Op::More(_) => (0, 1),
        };
        if !open {
            hunks.push((i, i, j, j));
            open = true;
        }
        (i, j) = (i + di, j + dj);
        let h = hunks.last_mut().unwrap();
        (h.1, h.3) = (i, j);
    }
    // From the back, so that places before a change keep their number.
    for (a, b, c, d) in hunks.into_iter().rev() {
        let spots: Vec<Option<(usize, usize)>> = at[a..b].to_vec();
        let got: Vec<(usize, usize)> = spots.iter().flatten().copied().collect();
        if a < b && got.len() < b - a {
            if b - a == d - c && new[c].p == new[d - 1].p {
                // Word for word: what still is as it was is taken.
                for (s, t) in spots.into_iter().zip(&new[c..d]).rev() {
                    match s {
                        Some((r, k)) => {
                            edit(&mut rows[r], k, 1, vec![t.t.clone()]);
                            n += 1;
                        }
                        None => left += 1,
                    }
                }
            } else {
                left += 1;
            }
            continue;
        }
        // The new words by paragraph. The first may go on a paragraph, the last may begin one.
        let mut parts: Vec<&[Tok]> = new[c..d].chunk_by(|x, y| x.p == y.p).collect();
        let on = !parts.is_empty() && c > 0 && new[c - 1].p == new[c].p;
        let into = !parts.is_empty() && d < new.len() && new[d].p == new[d - 1].p && !(on && parts.len() == 1);
        // Next to each other here as well, and one person's words.
        let steady = got.windows(2).all(|w| w[1].0 == w[0].0 && w[1].1 == w[0].1 + 1 || w[1].0 > w[0].0 && w[1].1 == 0 && w[0].1 + 1 == rows[w[0].0].words.len());
        let one = got.iter().all(|s| rows[s.0].spk == rows[got[0].0].spk);
        let first = got.first().copied().or_else(|| if a > 0 { at[a - 1] } else { None });
        let next = got.last().copied().or_else(|| if b < old.len() { at[b] } else { None });
        if !steady || !one && !parts.is_empty() || a < b && on && into {
            left += 1;
            continue;
        }
        let head = if on || a < b && !into && !parts.is_empty() { Some(parts.remove(0)) } else { None };
        let tail = if into { parts.pop() } else { None };
        let say = |t: &[Tok]| t.iter().map(|t| t.t.clone()).collect::<Vec<_>>();
        // Where whole new paragraphs go: after the line with the words before them, or before the next.
        let spot = if a < b && into { first.filter(|s| s.1 == 0).map(|s| s.0) } else {
            let prev = if a < b { next } else { first };
            prev.filter(|s| s.1 + 1 == rows[s.0].words.len()).map(|s| s.0 + 1).or_else(|| if a < b { None } else { next.filter(|s| s.1 == 0).map(|s| s.0) })
        };
        if !parts.is_empty() && spot.is_none() || a == b && (head.is_some() && first.is_none() || tail.is_some() && next.is_none()) {
            left += 1;
            continue;
        }
        if let (true, Some(t), Some((r, k))) = (a == b, tail, next) {
            edit(&mut rows[r], k, 0, say(t));
        }
        if let Some(x) = spot {
            for p in parts.iter().rev() {
                let spk = if p[0].who.is_empty() { rows[x.saturating_sub(1)].spk } else { people.get(&p[0].who) };
                let id = rows.iter().map(|r| r.id).max().unwrap_or(0) + 1;
                let s = if x > 0 { rows[x - 1].words.last().map_or(rows[x - 1].e, |w| w.e) + 1 } else { (rows[0].s - p.len() as i64 * 2 - 1).max(0) };
                let words: Vec<Word> = p.iter().enumerate().map(|(i, t)| Word { t: t.t.clone(), s: s + i as i64 * 2, e: s + i as i64 * 2 + 2, p: 1.0 }).collect();
                rows.insert(x, Row { id, spk, s, e: s + p.len() as i64 * 2, br: x > 0 && rows[x - 1].spk == spk, text: join(&words), words, ..Default::default() });
            }
        }
        if a == b {
            if let (Some(t), Some((r, k))) = (head, first) {
                edit(&mut rows[r], k + 1, 0, say(t));
            }
        } else {
            let put = head.or(tail).map(say).unwrap_or_default();
            let other = head.filter(|_| !on && key(&old[a].who) != key(&new[c].who) && renamed.get(&key(&old[a].who)) != Some(&key(&new[c].who)) && !new[c].who.is_empty()).map(|t| t[0].who.clone());
            let mut lines: Vec<(usize, usize, usize)> = vec![];
            for (r, k) in got {
                match lines.last_mut() {
                    Some(l) if l.0 == r => l.2 += 1,
                    _ => lines.push((r, k, 1)),
                }
            }
            for (x, (r, k, m)) in lines.into_iter().enumerate().rev() {
                edit(&mut rows[r], k, m, if x == 0 { put.clone() } else { vec![] });
                if let (0, Some(w)) = (x, &other) {
                    let s = people.get(w);
                    speaks(&mut rows[r], s);
                }
            }
        }
        n += 1;
    }
    for (id, word, inside, other) in cuts.into_iter().rev() {
        let Some(r) = rows.iter().position(|r| r.id == id) else { continue };
        let s = word.s;
        let find = |same: bool| rows[r].words.iter().position(|w| w.s == s && (!same || w.t == word.t));
        let Some(k) = (if inside { find(true).or_else(|| find(false)).filter(|k| *k > 0) } else { Some(0) }) else { continue };
        if k == 0 {
            if other.is_some() {
                continue;
            }
            n += !rows[r].br as usize;
            rows[r].br = true;
            continue;
        }
        let mut b = Row { id: rows.iter().map(|r| r.id).max().unwrap_or(0) + 1, br: true, ..rows[r].clone() };
        let a = &mut rows[r];
        b.words = a.words.split_off(k);
        b.s = s;
        b.alts = a.alts.iter().filter(|x| x.at >= s).cloned().collect();
        a.alts.retain(|x| x.at < s);
        a.e = a.words[k - 1].e.max(a.s);
        for x in [&mut *a, &mut b] {
            x.text = join(&x.words);
            settle(x);
        }
        if let Some(w) = other {
            let spk = people.get(&w);
            speaks(&mut b, spk);
        }
        rows.insert(r + 1, b);
        n += 1;
    }
    rows.retain(|r| !r.text.is_empty());
    (n, left)
}

fn speaks(r: &mut Row, spk: i32) {
    r.spk = spk;
    r.alts.iter_mut().filter(|a| a.kind == "who").for_each(|a| a.done = true);
    r.flags.retain(|f| f != "speaker");
    settle(r);
}
fn settle(r: &mut Row) {
    if !r.alts.iter().any(|a| matches!(a.kind.as_str(), "ask" | "who" | "stop") && !a.done) {
        r.flags.retain(|f| f != "ask");
        r.done |= r.flags.is_empty();
    }
}

/// Other words in place of `m` words from `k` on. They share the time of the ones they replace.
fn edit(r: &mut Row, k: usize, m: usize, put: Vec<String>) {
    for a in r.alts.iter_mut().filter(|a| !a.done) {
        if let Some(i) = r.words.iter().position(|w| w.s == a.at) {
            // Changed in Word: that is the answer.
            if m > 0 && i < k + m && k < i + a.n.max(1) {
                a.done = true;
            }
        }
    }
    let count = put.len() as i64;
    let (s, e) = match (m, k) {
        (1.., _) => (r.words[k].s, r.words[k + m - 1].e),
        (0, 0) => r.words.first().map_or((r.s, r.e), |w| (w.s - count * 2 - 1, w.s - 1)),
        _ => (r.words[k - 1].s + 1, r.words[k - 1].s + 1 + count * 2),
    };
    let e = e.max(s + count);
    r.words.splice(k..k + m, put.into_iter().enumerate().map(|(i, t)| Word { t, s: s + (e - s) * i as i64 / count, e: s + (e - s) * (i as i64 + 1) / count, p: 1.0 }));
    r.text = join(&r.words);
    settle(r);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assign::Alt;
    use crate::store::{Doc, Speaker};
    use crate::word::{tests::*, File};
    fn rows(l: &[(i32, &str)]) -> Vec<Row> {
        l.iter().enumerate().map(|(i, (spk, t))| {
            let words: Vec<Word> = t.split(' ').enumerate().map(|(k, t)| Word { t: t.into(), s: i as i64 * 10_000 + k as i64 * 300, e: i as i64 * 10_000 + k as i64 * 300 + 250, p: 1.0 }).collect();
            Row { id: i as u32 + 1, spk: *spk, s: i as i64 * 10_000, e: i as i64 * 10_000 + 9000, text: t.to_string(), words, ..Default::default() }
        }).collect()
    }
    fn paper(l: &[&str]) -> Vec<Tok> {
        read(pack(&l.iter().map(|t| p(t)).collect::<String>()), &[House::default()]).unwrap()
    }
    fn texts(r: &[Row]) -> Vec<&str> {
        r.iter().map(|r| r.text.as_str()).collect()
    }
    fn who(r: &[Row]) -> Vec<i32> {
        r.iter().map(|r| r.spk).collect()
    }
    fn two() -> Vec<Speaker> {
        ["QUESTION", "ANSWER"].map(|n| Speaker { name: n.into() }).to_vec()
    }
    const WAS: [&str; 5] = ["Interview of a witness", "QUESTION: Where were you on that day?", "ANSWER: I was at the .. .. .. . .. . with my brother.  We left at ten.", "QUESTION: And then?", "ANSWER: We went home by bus and had some tea."];
    fn said() -> Vec<Row> {
        rows(&[(0, "Where were you on that day?"), (1, "I was at the [inaudible] with my brother."), (1, "We left at ten."), (0, "And then?"), (1, "We went home by bus and had some tea.")])
    }
    fn go(now: &[&str], r: &mut Vec<Row>) -> ((usize, usize), Vec<String>) {
        let mut s = two();
        let n = merge(&paper(&WAS), &paper(now), r, &mut s);
        assert!(r.iter().all(|r| join(&r.words) == r.text && r.words.windows(2).all(|w| w[0].s < w[1].s)), "{r:?}");
        assert!(r.windows(2).all(|r| r[0].s <= r[1].s));
        (n, s.into_iter().map(|s| s.name).collect())
    }
    fn with(changes: &[(usize, &'static str)]) -> Vec<&'static str> {
        let mut v = WAS.to_vec();
        for (i, t) in changes {
            v[*i] = t;
        }
        v
    }
    #[test]
    fn words_changed_in_word() {
        let mut r = said();
        assert_eq!(go(&WAS, &mut r).0, (0, 0));
        assert_eq!(texts(&r), texts(&said()));
        // Changed here in the meantime: stays.
        r[3].text = "And then, please?".into();
        r[3].words = rows(&[(0, "And then, please?")])[0].words.iter().map(|w| Word { s: w.s + 30_000, e: w.e + 30_000, ..w.clone() }).collect();
        r[1].alts = vec![Alt { kind: "ask".into(), at: r[1].words[4].s, n: 1, say: "x".into(), ..Default::default() }];
        r[1].flags = vec!["ask".into()];
        let now = with(&[(1, "QUESTION: So where were you on that day?"), (2, "ANSWER: I was at the station with my older brother.  We left at ten."), (4, "ANSWER: We went home by train and had tea.")]);
        assert_eq!(go(&now, &mut r).0, (5, 0));
        assert_eq!(texts(&r), ["So where were you on that day?", "I was at the station with my older brother.", "We left at ten.", "And then, please?", "We went home by train and had tea."]);
        assert!(r[1].alts[0].done && r[1].done && r[1].flags.is_empty());
    }
    #[test]
    fn paragraphs_and_names() {
        // One line belongs to the other person.
        let mut r = said();
        assert_eq!(go(&with(&[(3, "ANSWER: And then?")]), &mut r), ((1, 0), vec!["QUESTION".into(), "ANSWER".into()]));
        assert_eq!(who(&r), [0, 1, 1, 1, 1]);
        // A paragraph said by two lines here, with a name that is new.
        let mut r = said();
        let (n, s) = go(&with(&[(2, "OFFICER: I was at the .. .. .. . .. . with my brother.  We left at ten.")]), &mut r);
        assert_eq!((n, s.len(), who(&r)), ((1, 0), 3, vec![0, 2, 2, 0, 1]));
        // The name changed everywhere: the same person.
        let mut r = said();
        let (n, s) = go(&with(&[(1, "OFFICER: Where were you on that day?"), (3, "OFFICER: And then, sir?")]), &mut r);
        assert_eq!((n, s, who(&r)), ((2, 0), vec!["OFFICER".to_string(), "ANSWER".into()], vec![0, 1, 1, 0, 1]));
        assert_eq!(r[3].text, "And then, sir?");
        // New paragraphs, and one taken out.
        let mut r = said();
        let mut now = WAS.to_vec();
        now.insert(4, "QUESTION: Take your time.");
        now.insert(4, "ANSWER: Let me think.");
        now.push("QUESTION: Thank you very much.");
        assert_eq!(go(&now, &mut r).0, (2, 0));
        assert_eq!(texts(&r)[3..], ["And then?", "Let me think.", "Take your time.", "We went home by bus and had some tea.", "Thank you very much."]);
        assert_eq!(who(&r), [0, 1, 1, 0, 1, 0, 1, 0]);
        let mut r = said();
        let mut now = WAS.to_vec();
        now.remove(3);
        assert_eq!(go(&now, &mut r).0, (1, 0));
        assert_eq!(texts(&r).len(), 4);
        // The end of one paragraph changed and a new one after it.
        let mut r = said();
        let mut now = with(&[(3, "QUESTION: And later?")]);
        now.insert(4, "ANSWER: Hold on.");
        assert_eq!(go(&now, &mut r).0, (1, 0));
        assert_eq!(texts(&r)[3..5], ["And later?", "Hold on."]);
        // One paragraph made into two, for two people.
        let mut r = said();
        let mut now = with(&[(4, "ANSWER: We went home by bus")]);
        now.push("QUESTION: and had some tea.");
        assert_eq!(go(&now, &mut r).0, (1, 0));
        assert_eq!((texts(&r)[5], who(&r)), ("and had some tea.", vec![0, 1, 1, 0, 1, 0]));
    }
    #[test]
    fn enter_pressed_in_word() {
        let mut r = said();
        let mut now = with(&[(2, "ANSWER: I was at the .. .. .. . .. . with"), (4, "ANSWER: We went home by")]);
        now.insert(3, "my brother.  We left at ten.");
        now.push("bus and had some tea.");
        assert_eq!(go(&now, &mut r).0, (2, 0));
        assert_eq!(texts(&r), ["Where were you on that day?", "I was at the [inaudible] with", "my brother.", "We left at ten.", "And then?", "We went home by", "bus and had some tea."]);
        assert_eq!(r.iter().map(|r| r.br).collect::<Vec<_>>(), [false, false, true, false, false, false, true]);
        // It is written that way again, and then there is nothing new.
        let d = Doc { rows: r.clone(), speakers: two(), ms: 60_000, ..Default::default() };
        let p: Vec<String> = crate::style::pieces(&d, &House::default()).into_iter().map(|p| format!("{}{}", if p.first { "* " } else { "" }, p.text)).collect();
        assert_eq!(p[1..3], ["* I was at the .. .. .. . .. . with", "my brother.  We left at ten."]);
        assert_eq!(p[4..], ["* We went home by", "bus and had some tea."]);
    }
    #[test]
    fn what_cannot_be_taken_is_counted() {
        // The heading is not part of what is spoken.
        let mut r = said();
        assert_eq!(go(&with(&[(0, "Interview of the witness")]), &mut r).0, (0, 1));
        assert_eq!(texts(&r), texts(&said()));
        // The same word changed in both places: the one here stays.
        r[4].words[4].t = "car".into();
        r[4].text = join(&r[4].words);
        assert_eq!(go(&with(&[(4, "ANSWER: We went home by train and had some tea.")]), &mut r).0, (0, 1));
        assert_eq!(r[4].text, "We went home by car and had some tea.");
        // The same for who speaks.
        r[3].spk = 1;
        let mut s = two();
        s.push(Speaker { name: "OFFICER".into() });
        r[0].spk = 2;
        assert_eq!(merge(&paper(&WAS), &paper(&with(&[(1, "ANSWER: Where were you on that day?")])), &mut r, &mut s), (0, 1));
    }
    #[test]
    fn a_file_written_here_comes_back() {
        let d = Doc { rows: said(), speakers: two(), ms: 60_000, ..Default::default() };
        let f = std::env::temp_dir().join(format!("verbatim-back-{}.docx", std::process::id()));
        for times in [true, false] {
            crate::export::write(&d, &f, times, &House::default()).unwrap();
            let b = std::fs::read(&f).unwrap();
            let old = read(b.clone(), &[House::default()]).unwrap();
            let now: Vec<Tok> = old.iter().map(|t| Tok { t: if t.t == "bus" { "train".into() } else { t.t.clone() }, who: if t.t == "then?" || t.t == "And" { "ANSWER".into() } else { t.who.clone() }, p: t.p }).collect();
            let (mut r, mut s) = (said(), two());
            assert_eq!(merge(&old, &now, &mut r, &mut s), (2, 0), "{old:?}");
            assert_eq!(r[4].text, "We went home by train and had some tea.");
            assert_eq!(who(&r), [0, 1, 1, 1, 1]);
            assert!(File::template(b).is_ok());
        }
        let _ = std::fs::remove_file(f);
    }
}
