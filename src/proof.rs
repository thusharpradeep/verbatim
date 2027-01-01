//! Checks a Word transcript against what was heard. The file is believed unless two models
//! independently heard the same other words; anything that changes the meaning is always asked.
use crate::assign::{Alt, Row};
use crate::engine::Word;
use crate::store::{Doc, Speaker};
use crate::word::{self, File};
use std::collections::HashMap;

/// A difference that may matter.
#[derive(Clone, Debug)]
pub struct Hunk {
    pub row: usize,
    /// First word and number of words in the row.
    pub from: usize,
    pub n: usize,
    pub heard: Vec<Word>,
    /// A whole line the file lacks, said by this speaker. It goes after `row`.
    pub new: Option<i32>,
    pub s: i64,
    pub e: i64,
    left: Vec<String>,
    right: Vec<String>,
}
/// What the user wants.
#[derive(Clone, Debug, Default)]
pub struct How {
    /// How the file may write what cannot be heard.
    pub marks: Vec<crate::style::House>,
    /// Every "um" and every repeated word belongs in the transcript.
    pub strict: bool,
    /// Take the speakers from the recording. Texts made by other programs often know only two.
    pub voices: bool,
}
pub struct Draft {
    pub rows: Vec<Row>,
    pub speakers: Vec<Speaker>,
    pub hunks: Vec<Hunk>,
    /// Share of the file's words that were found in the recording.
    pub found: f32,
}

const FILLERS: &[&str] = &["um", "uh", "er", "erm", "ah", "eh", "hmm", "hm", "mm", "uhm", "umm", "uhh", "mmm"];
const NODS: &[&str] = &["okay", "yeah", "yes", "right", "mhm", "sure", "uhhuh", "mmhmm", "so", "oh", "well", "and", "but", "alright", "i"];

fn plain(t: &str) -> String {
    t.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// Different ways to write the same words give the same list.
pub fn norm<'a>(words: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut v: Vec<String> = vec![];
    for t in words {
        let low = t.to_lowercase().replace('\u{2019}', "'");
        for t in low.split(['-', '/', '\u{2011}', '\u{2013}', '\u{2014}']) {
            let t = t.trim_matches(|c: char| !c.is_alphanumeric() && !"$%£€₹'".contains(c));
            let k = plain(t);
            if k.is_empty() {
                continue;
            }
            let same = match t {
                "gonna" => "going to",
                "wanna" => "want to",
                "gotta" => "got to",
                "kinda" => "kind of",
                "sorta" => "sort of",
                "lemme" => "let me",
                "gimme" => "give me",
                "dunno" => "do not know",
                "alright" => "all right",
                "'cause" | "cuz" | "cause" | "cos" | "'cos" => "because",
                "ok" => "okay",
                "'em" => "them",
                "ya" | "yah" | "yea" | "yep" | "yup" => "yeah",
                "y'all" | "yall" => "you all",
                "mr" => "mister",
                "dr" => "doctor",
                "det" => "detective",
                "sgt" => "sergeant",
                "lt" => "lieutenant",
                "grey" => "gray",
                "can't" | "cannot" => "can not",
                "won't" => "will not",
                "ain't" => "aint",
                _ => "",
            };
            if !same.is_empty() {
                v.extend(same.split(' ').map(String::from));
                continue;
            }
            let pair = [("n't", "not"), ("'ve", "have"), ("'re", "are"), ("'ll", "will"), ("'m", "am"), ("'d", "would"), ("'s", "s")].iter().find_map(|(e, f)| t.strip_suffix(e).filter(|a| !a.is_empty()).map(|a| (plain(a), *f)));
            if let Some((a, f)) = pair {
                v.extend([a, f.to_string()]);
                continue;
            }
            if let Some(n) = t.strip_prefix(['$', '£', '€', '₹']) {
                v.extend([plain(n), match t.chars().next() { Some('$') => "dollars", Some('£') => "pounds", Some('€') => "euros", _ => "rupees" }.into()]);
            } else if let Some(n) = t.strip_suffix('%') {
                v.extend([plain(n), "percent".into()]);
            } else {
                // Color and colour are the same word.
                v.push(crate::spell::uk(&k).unwrap_or(k));
            }
        }
    }
    numbers(v)
}

/// "twenty", "five" becomes "25"; "two", "thousand", "nineteen" becomes "2019".
fn numbers(v: Vec<String>) -> Vec<String> {
    const ONES: [&str; 20] = ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve", "thirteen", "fourteen", "fifteen", "sixteen", "seventeen", "eighteen", "nineteen"];
    const TENS: [&str; 8] = ["twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety"];
    let mut out: Vec<String> = vec![];
    let mut i = 0;
    while i < v.len() {
        let (mut total, mut part, mut any, mut room) = (0u64, 0u64, false, 100u64);
        let mut j = i;
        while j < v.len() {
            let w = v[j].as_str();
            if let Some(n) = ONES.iter().position(|x| *x == w) {
                if room <= 1 || (n >= 10 && room < 100) {
                    break;
                }
                part += n as u64;
                room = 1;
            } else if let Some(n) = TENS.iter().position(|x| *x == w) {
                if room < 100 {
                    break;
                }
                part += (n as u64 + 2) * 10;
                room = 10;
            } else if w == "hundred" && any && part > 0 && part < 100 {
                part *= 100;
                room = 100;
            } else if w == "thousand" && any && part > 0 {
                total = part * 1000;
                part = 0;
                room = 100;
            } else if w == "and" && any && j + 1 < v.len() && room == 100 && (ONES.contains(&v[j + 1].as_str()) || TENS.contains(&v[j + 1].as_str())) {
            } else {
                break;
            }
            any = true;
            j += 1;
        }
        if any {
            out.push((total + part).to_string());
            i = j;
        } else {
            out.push(v[i].clone());
            i += 1;
        }
    }
    out
}

fn same(a: &[String], b: &[String]) -> bool {
    a == b || a.concat() == b.concat()
}
/// Without ums and repeated words.
fn lean(v: &[String]) -> Vec<String> {
    let mut o: Vec<String> = vec![];
    for w in v.iter().filter(|w| !FILLERS.contains(&w.as_str())) {
        if o.last() != Some(w) {
            o.push(w.clone());
        }
    }
    // "I was, I was" as well
    let mut i = 0;
    while i + 3 < o.len() {
        if o[i..i + 2] == o[i + 2..i + 4] { drop(o.drain(i..i + 2)) } else { i += 1 }
    }
    o
}

fn alike(a: &str, b: &str) -> f32 {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut d: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut p = d[0];
        d[0] = i;
        for j in 1..=b.len() {
            let c = (p + (a[i - 1] != b[j - 1]) as usize).min(d[j] + 1).min(d[j - 1] + 1);
            p = std::mem::replace(&mut d[j], c);
        }
    }
    1.0 - d[b.len()] as f32 / a.len().max(b.len()).max(1) as f32
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Op {
    Same(usize, usize),
    Swap(usize, usize),
    Lost(usize),
    More(usize),
}

/// Line up two long word lists. Rare phrases they share pin the two together; the stretches
/// between the pins are compared word by word.
pub fn line_up(a: &[String], b: &[String]) -> Vec<Op> {
    let mut out = vec![];
    pin(a, b, 0, 0, 4, &mut out);
    out
}
fn pin(a: &[String], b: &[String], x: usize, y: usize, n: usize, out: &mut Vec<Op>) {
    if a.is_empty() || b.is_empty() || a.len() * b.len() <= 250_000 || n == 0 {
        return if a.len() * b.len() <= 16_000_000 { table(a, b, x, y, out) } else {
            out.extend((0..a.len()).map(|i| Op::Lost(x + i)));
            out.extend((0..b.len()).map(|j| Op::More(y + j)));
        };
    }
    let count = |v: &'_ [String]| {
        let mut m: HashMap<Vec<String>, (usize, usize)> = HashMap::new();
        for i in 0..(v.len() + 1).saturating_sub(n) {
            let e = m.entry(v[i..i + n].to_vec()).or_insert((0, i));
            e.0 += 1;
        }
        m
    };
    let (ca, cb) = (count(a), count(b));
    let mut pins: Vec<(usize, usize)> = ca.iter().filter(|(_, v)| v.0 == 1).filter_map(|(k, v)| cb.get(k).filter(|w| w.0 == 1).map(|w| (v.1, w.1))).collect();
    pins.sort();
    // The longest run of pins that is in order on both sides.
    let mut tail: Vec<usize> = vec![];
    let mut prev = vec![usize::MAX; pins.len()];
    for i in 0..pins.len() {
        let k = tail.partition_point(|&t| pins[t].1 < pins[i].1);
        if k > 0 {
            prev[i] = tail[k - 1];
        }
        if k == tail.len() { tail.push(i) } else { tail[k] = i }
    }
    let mut chain = vec![];
    let mut c = tail.last().copied().unwrap_or(usize::MAX);
    while c != usize::MAX {
        chain.push(pins[c]);
        c = prev[c];
    }
    chain.reverse();
    if chain.is_empty() {
        return pin(a, b, x, y, n - 1, out);
    }
    let (mut i, mut j) = (0, 0);
    for (p, q) in chain {
        if p < i || q < j {
            continue;
        }
        pin(&a[i..p], &b[j..q], x + i, y + j, n - 1, out);
        out.push(Op::Same(x + p, y + q));
        i = p + 1;
        j = q + 1;
    }
    pin(&a[i..], &b[j..], x + i, y + j, n - 1, out);
}
fn table(a: &[String], b: &[String], x: usize, y: usize, out: &mut Vec<Op>) {
    let w = b.len() + 1;
    let mut d = vec![0f32; (a.len() + 1) * w];
    for i in 0..=a.len() {
        for j in 0..=b.len() {
            if i == 0 || j == 0 {
                d[i * w + j] = (i + j) as f32;
                continue;
            }
            let (p, q) = (&a[i - 1], &b[j - 1]);
            let c = if p == q { 0.0 } else if p.chars().next() == q.chars().next() { 1.3 } else { 1.7 };
            // Equal paths: prefer keeping neighbours together.
            d[i * w + j] = (d[(i - 1) * w + j - 1] + c).min(d[(i - 1) * w + j] + 1.0).min(d[i * w + j - 1] + 1.0);
        }
    }
    let (mut i, mut j) = (a.len(), b.len());
    let mut back = vec![];
    while i > 0 || j > 0 {
        let v = d[i * w + j];
        if i > 0 && j > 0 {
            let eq = a[i - 1] == b[j - 1];
            let c = if eq { 0.0 } else if a[i - 1].chars().next() == b[j - 1].chars().next() { 1.3 } else { 1.7 };
            if (d[(i - 1) * w + j - 1] + c - v).abs() < 1e-3 {
                back.push(if eq { Op::Same(x + i - 1, y + j - 1) } else { Op::Swap(x + i - 1, y + j - 1) });
                i -= 1;
                j -= 1;
                continue;
            }
        }
        if i > 0 && (d[(i - 1) * w + j] + 1.0 - v).abs() < 1e-3 {
            back.push(Op::Lost(x + i - 1));
            i -= 1;
        } else {
            back.push(Op::More(y + j - 1));
            j -= 1;
        }
    }
    out.extend(back.into_iter().rev());
}

struct FileWord {
    row: usize,
    word: usize,
}

pub fn unclear(t: &str) -> bool {
    let k = plain(t);
    ["inaudible", "unintelligible", "indiscernible", "crosstalk", "unclear"].iter().any(|u| k.starts_with(u))
}

/// Compare the file with the transcript made from the recording.
pub fn compare(f: &File, heard: &Doc, how: &How) -> Result<Draft, String> {
    let mut speakers: Vec<Speaker> = vec![];
    let mut rows: Vec<Row> = vec![];
    let mut mine: Vec<FileWord> = vec![];
    let mut a: Vec<String> = vec![];
    for (i, p) in f.paras.iter().enumerate().filter(|p| p.1.spoken) {
        let name = p.speaker.clone().unwrap_or_default();
        let spk = speakers.iter().position(|s| s.name == name).unwrap_or_else(|| {
            speakers.push(Speaker { name });
            speakers.len() - 1
        }) as i32;
        let words: Vec<Word> = word::tokens(&p.text, p.from).into_iter().map(|(x, y)| Word { t: p.text[x..y].into(), s: -1, e: -1, p: 1.0 }).collect();
        let words = crate::style::fold(words, &how.marks);
        // Remarks in brackets and times are not speech.
        let mut inside = 0i32;
        for (k, w) in words.iter().enumerate() {
            inside += w.t.matches(['[', '(']).count() as i32;
            let note = inside > 0 || word::is_time(&w.t);
            inside = (inside - w.t.matches([']', ')']).count() as i32).max(0);
            let key = norm([w.t.as_str()]).concat();
            if !note && !key.is_empty() {
                mine.push(FileWord { row: rows.len(), word: k });
                a.push(key);
            }
        }
        rows.push(Row { id: rows.len() as u32 + 1, spk, words, p: Some(i), ..Default::default() });
    }
    let hw: Vec<(&Word, i32)> = heard.rows.iter().filter(|r| !r.words.is_empty()).flat_map(|r| r.words.iter().map(|w| (w, r.spk))).filter(|w| !norm([w.0.t.as_str()]).is_empty()).collect();
    let b: Vec<String> = hw.iter().map(|w| norm([w.0.t.as_str()]).concat()).collect();
    let ops = line_up(&a, &b);
    let good = ops.iter().filter(|o| matches!(o, Op::Same(..))).count();
    let found = good as f32 / a.len().max(1) as f32;
    if found < 0.25 || good < 5 {
        return Err("The Word file and the recording do not seem to belong together. Too few of the same words were found in both.".into());
    }

    // Titles and notes before the first and after the last line that is spoken are left alone.
    let mut hit = vec![(0, 0); rows.len()];
    for m in &mine {
        hit[m.row].1 += 1;
    }
    for o in &ops {
        if let Op::Same(i, _) = o {
            hit[mine[*i].row].0 += 1;
        }
    }
    if how.voices {
        by_voice(&mut rows, &mut mine, &ops, &hw);
        speakers = heard.speakers.clone();
        let n = hw.iter().map(|w| w.1 + 1).max().unwrap_or(0).max(1) as usize;
        while speakers.len() < n {
            speakers.push(Speaker { name: format!("Speaker {}", speakers.len() + 1) });
        }
        hit = vec![(0, 0); rows.len()];
        for m in &mine {
            hit[m.row].1 += 1;
        }
        for o in &ops {
            if let Op::Same(i, _) = o {
                hit[mine[*i].row].0 += 1;
            }
        }
    }
    let real = |r: usize| hit[r].0 * 2 >= hit[r].1 && hit[r].0 > 0;
    let named = |r: usize| rows[r].p.is_some_and(|p| f.paras[p].speaker.is_some());
    let has_names = (0..rows.len()).any(named);
    let first = (0..rows.len()).find(|&r| if has_names { named(r) } else { real(r) && hit[r].0 >= 3 }).unwrap_or(0);
    let last = (0..rows.len()).rposition(|r| real(r) || hit[r].0 >= 3).unwrap_or(rows.len() - 1);
    // A labelled line at the very end that nobody hears is still worth asking about, a footer is not.
    let last = (last + 1..rows.len()).take_while(|&r| f.paras[rows[r].p.unwrap()].label.is_some()).last().unwrap_or(last);

    // Who in the recording is who in the file?
    let mut tally: HashMap<(i32, i32), usize> = HashMap::new();
    for o in &ops {
        if let Op::Same(i, j) = o {
            *tally.entry((hw[*j].1, rows[mine[*i].row].spk)).or_default() += 1;
        }
    }
    let voice = |v: i32| if how.voices { Some(v) } else { tally.iter().filter(|(k, _)| k.0 == v).max_by_key(|(k, n)| (**n, -k.1)).map(|(k, _)| k.1) };

    // Times: from the recording where the words match, in between elsewhere.
    for o in &ops {
        if let Op::Same(i, j) | Op::Swap(i, j) = o {
            let w = &mut rows[mine[*i].row].words[mine[*i].word];
            (w.s, w.e, w.p) = (hw[*j].0.s, hw[*j].0.e, 1.0);
        }
    }
    spread(&mut rows, heard.ms);

    // Differences, each given to the line it belongs to.
    struct Diff {
        row: usize,
        file: Vec<usize>,
        heard: Vec<usize>,
        at: usize, // the file word (in `mine`) that follows
        new: Option<i32>,
    }
    let mut diffs: Vec<Diff> = vec![];
    let mut next = 0; // next file word
    let mut k = 0;
    while k < ops.len() {
        if let Op::Same(i, _) = ops[k] {
            next = i + 1;
            k += 1;
            continue;
        }
        let z = (k..ops.len()).find(|&z| matches!(ops[z], Op::Same(..))).unwrap_or(ops.len());
        let before = next.checked_sub(1).map(|i| mine[i].row);
        let mut part: Vec<Diff> = vec![];
        for o in &ops[k..z] {
            let (fi, hj) = match *o {
                Op::Swap(i, j) => (Some(i), Some(j)),
                Op::Lost(i) => (Some(i), None),
                Op::More(j) => (None, Some(j)),
                Op::Same(..) => unreachable!(),
            };
            if let Some(i) = fi {
                let r = mine[i].row;
                if part.last().map_or(true, |d| d.row != r || d.new.is_some()) {
                    part.push(Diff { row: r, file: vec![], heard: vec![], at: i, new: None });
                }
                let d = part.last_mut().unwrap();
                d.file.push(i);
                d.heard.extend(hj);
                next = i + 1;
                continue;
            }
            let j = hj.unwrap();
            let who = voice(hw[j].1);
            let prev = part.last().map(|d| d.row).or(next.checked_sub(1).map(|i| mine[i].row));
            let follow = mine.get(next).map(|m| m.row);
            // Words nobody wrote down: the line of the same speaker next to them, or a new line.
            let fits = |r: Option<usize>| r.filter(|&r| who.map_or(true, |w| w == rows[r].spk));
            if let Some(d) = part.last_mut().filter(|d| d.new.is_some() && d.new == who || d.new.is_none() && Some(d.row) == fits(Some(d.row))) {
                d.heard.push(j);
                continue;
            }
            let row = if prev == follow { prev } else { fits(prev).or(fits(follow)) };
            let one = prev == follow && fits(prev).is_none();
            match (row, one) {
                (Some(r), false) => part.push(Diff { row: r, file: vec![], heard: vec![j], at: next, new: None }),
                _ => part.push(Diff { row: prev.or(follow).unwrap_or(0), file: vec![], heard: vec![j], at: next, new: who }),
            }
        }
        let _ = before;
        diffs.extend(part);
        k = z;
    }

    // Two people talking at once may be written in the other order. That is not a difference.
    let text = |v: &[usize], x: &[String]| v.iter().map(|&i| x[i].clone()).collect::<Vec<_>>();
    let mut gone = vec![false; diffs.len()];
    for x in 0..diffs.len() {
        if gone[x] || diffs[x].file.is_empty() {
            continue;
        }
        // An "um" here has nothing to do with an "um" there.
        if text(&diffs[x].file, &a).iter().all(|w| FILLERS.contains(&w.as_str())) {
            continue;
        }
        let far = if diffs[x].file.len() < 3 { 2 } else { 8 };
        for y in x.saturating_sub(far)..(x + far + 1).min(diffs.len()) {
            if x != y && !gone[y] && !diffs[y].heard.is_empty() && diffs[x].heard.is_empty() && diffs[y].file.is_empty() && same(&text(&diffs[x].file, &a), &text(&diffs[y].heard, &b)) {
                gone[x] = true;
                gone[y] = true;
                break;
            }
        }
    }

    let nods_written = rows.iter().enumerate().filter(|(r, _)| hit[*r].1 > 0 && hit[*r].1 <= 2).count() * 12 > rows.len();
    let mut hunks = vec![];
    for (x, d) in diffs.iter().enumerate() {
        if gone[x] || d.row < first || d.row > last {
            continue;
        }
        let fw: Vec<&str> = d.file.iter().map(|&i| rows[d.row].words[mine[i].word].t.as_str()).collect();
        let heard_words: Vec<Word> = d.heard.iter().map(|&j| hw[j].0.clone()).collect();
        let hw_text: Vec<&str> = heard_words.iter().map(|w| w.t.as_str()).collect();
        if trivial(&fw, &hw_text, how.strict) {
            continue;
        }
        if d.file.is_empty() && d.new.is_some() && !how.strict && !nods_written && d.heard.iter().all(|&j| NODS.contains(&b[j].as_str()) || FILLERS.contains(&b[j].as_str())) {
            continue;
        }
        // A repeated word ("we, we watched") shows only next to its neighbours.
        let (p, q) = (d.file.first().copied().unwrap_or(d.at), d.file.last().map_or(d.at, |l| l + 1));
        let (left, right) = (a[p.saturating_sub(5)..p].to_vec(), a[q.min(a.len())..(q + 5).min(a.len())].to_vec());
        let around = |mid: Vec<String>| lean(&[left.clone(), mid, right.clone()].concat());
        if d.new.is_none() && !fw.iter().any(|t| unclear(t)) && same(&around(text(&d.file, &a)), &around(text(&d.heard, &b))) && !(how.strict && d.heard.len() > d.file.len()) {
            continue;
        }
        let (from, n) = match (d.file.first(), d.file.last()) {
            (Some(&p), Some(&q)) => (mine[p].word, mine[q].word + 1 - mine[p].word),
            _ => match mine.get(d.at).filter(|m| m.row == d.row) {
                Some(m) => (m.word, 0),
                None => (rows[d.row].words.len(), 0),
            },
        };
        // Words heard where the file says [inaudible] (perhaps with a time in it).
        let (mut from, mut n) = (from, n);
        if n == 0 && d.new.is_none() {
            let w = &rows[d.row].words;
            let mut x = from;
            while x > 0 && w[x - 1].t.contains([']', ')']) && !w[x - 1].t.contains(['[', '(']) || x > 0 && x < from && !w[x].t.contains(['[', '(']) {
                x -= 1;
            }
            if x == from && x > 0 {
                x -= 1;
            }
            if x < from && w[x..from].iter().any(|w| unclear(&w.t)) {
                (from, n) = (x, from - x);
            }
        }
        let at = |i: Option<usize>| i.and_then(|i| mine.get(i)).map(|m| &rows[m.row].words[m.word]);
        let s = heard_words.first().map(|w| w.s).or(at(Some(p)).map(|w| w.s)).unwrap_or(0);
        let e = heard_words.last().map(|w| w.e).unwrap_or(s).max(d.file.last().and_then(|&l| at(Some(l))).map_or(s, |w| w.e)).max(s + 200);
        // Words that hold a remark in brackets are never replaced as a whole.
        let note = n > d.file.len();
        if note && !rows[d.row].words[from..from + n].iter().any(|w| unclear(&w.t)) {
            continue;
        }
        hunks.push(Hunk { row: d.row, from, n, heard: heard_words, new: d.new.filter(|_| d.file.is_empty()), s, e, left, right });
    }
    // A line with another person's name on it.
    let mut votes: Vec<HashMap<i32, usize>> = vec![HashMap::new(); rows.len()];
    for o in &ops {
        if let Op::Same(i, j) = o {
            if let Some(v) = voice(hw[*j].1) {
                *votes[mine[*i].row].entry(v).or_default() += 1;
            }
        }
    }
    for r in first..=last {
        if how.voices {
            rows[r].text = crate::assign::join(&rows[r].words);
            continue;
        }
        rows[r].text = crate::assign::join(&rows[r].words);
        let n: usize = votes[r].values().sum();
        let Some((&v, &c)) = votes[r].iter().max_by_key(|x| (*x.1, -x.0)) else { continue };
        if n >= 4 && v != rows[r].spk && c * 10 >= n * 9 && rows[r].e - rows[r].s >= 1200 && f.paras[rows[r].p.unwrap()].label.is_some() {
            let (s, e) = (rows[r].s, rows[r].e.min(rows[r].s + 8000));
            let say = speakers[v as usize].name.clone();
            rows[r].alts.push(Alt { at: -1, say, kind: "who".into(), s, e, ..Default::default() });
            rows[r].flag("ask");
        }
    }
    // Only the lines that are speech are shown.
    hunks.iter_mut().for_each(|h| h.row -= first);
    let mut rows: Vec<Row> = rows.drain(first..=last).collect();
    // Leave out names that only stood for titles.
    let mut map = vec![-1; speakers.len()];
    let mut named: Vec<Speaker> = vec![];
    for spk in rows.iter_mut().map(|r| &mut r.spk).chain(hunks.iter_mut().filter_map(|h| h.new.as_mut())) {
        let i = *spk as usize;
        if map[i] < 0 {
            map[i] = named.len() as i32;
            named.push(speakers[i].clone());
        }
        *spk = map[i];
    }
    let mut speakers = named;
    for s in speakers.iter_mut().filter(|s| s.name.is_empty()) {
        s.name = "No name".into();
    }
    Ok(Draft { rows, speakers, hunks, found })
}

/// Give every sentence to the voice that says most of it, and cut lines where the voice changes.
fn by_voice(rows: &mut Vec<Row>, mine: &mut [FileWord], ops: &[Op], hw: &[(&Word, i32)]) {
    let mut who: HashMap<(usize, usize), i32> = HashMap::new();
    for o in ops {
        if let Op::Same(i, j) = o {
            who.insert((mine[*i].row, mine[*i].word), hw[*j].1);
        }
    }
    let mut out: Vec<Row> = vec![];
    let mut moved: HashMap<(usize, usize), (usize, usize)> = HashMap::new();
    let mut before = -1;
    for (r, row) in rows.drain(..).enumerate() {
        // Sentences, each with its voice and how sure that is.
        let mut parts: Vec<(usize, usize, i32, bool)> = vec![];
        let mut lo = 0;
        for k in 0..row.words.len() {
            if k + 1 < row.words.len() && !crate::assign::ends_sentence(&row.words[k].t) {
                continue;
            }
            let mut n: HashMap<i32, usize> = HashMap::new();
            (lo..=k).filter_map(|w| who.get(&(r, w))).for_each(|v| *n.entry(*v).or_default() += 1);
            let all: usize = n.values().sum();
            let top = n.into_iter().max_by_key(|x| (x.1, -x.0));
            let (v, sure) = top.map_or((-1, false), |t| (t.0, t.1 * 10 >= all * 7));
            parts.push((lo, k + 1, v, sure));
            lo = k + 1;
        }
        // Sentences nobody was heard saying go with the one before, or else the one after.
        for i in 0..parts.len() {
            if parts[i].2 < 0 {
                parts[i].2 = if i > 0 { parts[i - 1].2 } else { parts.iter().map(|p| p.2).find(|v| *v >= 0).unwrap_or(before.max(0)) };
            }
        }
        let mut i = 0;
        while i < parts.len() {
            let mut z = i + 1;
            while z < parts.len() && parts[z].2 == parts[i].2 {
                z += 1;
            }
            let (a, b) = (parts[i].0, parts[z - 1].1);
            for w in a..b {
                moved.insert((r, w), (out.len(), w - a));
            }
            let mut n = Row { spk: parts[i].2, words: row.words[a..b].to_vec(), p: row.p, ..Default::default() };
            if parts[i..z].iter().any(|p| !p.3 && p.1 - p.0 > 2) {
                n.flag("speaker");
            }
            before = n.spk;
            out.push(n);
            i = z;
        }
    }
    for m in mine.iter_mut() {
        (m.row, m.word) = moved[&(m.row, m.word)];
    }
    *rows = out;
}

fn spread(rows: &mut [Row], ms: i64) {
    let mut at = 0;
    let all: Vec<(usize, usize)> = rows.iter().enumerate().flat_map(|(r, x)| (0..x.words.len()).map(move |w| (r, w))).collect();
    let mut i = 0;
    while i < all.len() {
        let (r, w) = all[i];
        if rows[r].words[w].s >= 0 {
            at = rows[r].words[w].e.max(at);
            i += 1;
            continue;
        }
        let z = (i..all.len()).find(|&z| rows[all[z].0].words[all[z].1].s >= 0).unwrap_or(all.len());
        let end = all.get(z).map_or(ms.max(at), |&(r, w)| rows[r].words[w].s).max(at);
        // Words without a time sit close to the words before them, at speaking speed.
        let step = ((end - at) / (z - i) as i64).min(350);
        for (k, &(r, w)) in all[i..z].iter().enumerate() {
            let x = &mut rows[r].words[w];
            x.s = at + step * k as i64;
            x.e = x.s + step;
        }
        i = z;
    }
    let mut last = -1;
    for r in rows.iter_mut() {
        // Every word needs its own start time: corrections find their place by it.
        let mut p = -1;
        for w in &mut r.words {
            w.s = w.s.max(p + 1);
            w.e = w.e.max(w.s + 1);
            p = w.s;
        }
        r.s = r.words[0].s.max(last);
        r.e = r.words.iter().map(|w| w.e).max().unwrap().max(r.s + 100);
        last = r.s;
    }
}

fn trivial(f: &[&str], h: &[&str], strict: bool) -> bool {
    if f.iter().any(|t| unclear(t)) {
        return h.is_empty();
    }
    let (x, y) = (norm(f.iter().copied()), norm(h.iter().copied()));
    if same(&x, &y) {
        return true;
    }
    // The models drop most ums themselves, so an um only the file has is never a mistake. One that
    // only the recording has counts when every um matters.
    if same(&lean(&x), &lean(&y)) && (!strict || y.len() <= x.len()) {
        return true;
    }
    // A name spelled another way: the person who typed it knew better.
    let name = |t: &str| t.chars().next().is_some_and(char::is_uppercase);
    f.len() == h.len() && f.iter().zip(h).all(|(a, b)| plain(a) == plain(b) || name(a) && name(b) && alike(&plain(a), &plain(b)) >= 0.7)
}

/// Changes that could matter in court are never made without asking.
fn critical(f: &[&str], h: &[&str]) -> bool {
    let (x, y) = (norm(f.iter().copied()), norm(h.iter().copied()));
    let has = |v: &[String], w: &[&str]| v.iter().filter(|t| w.contains(&t.as_str())).count();
    const NOT: &[&str] = &["not", "no", "never", "none", "nothing", "nobody", "aint", "without"];
    const YES: &[&str] = &["yes", "yeah"];
    const WHO: &[&str] = &["i", "me", "my", "mine", "you", "your", "yours", "he", "him", "his", "she", "her", "hers", "we", "us", "our", "ours", "they", "them", "their", "theirs", "who", "someone", "somebody", "anyone", "anybody"];
    let people = |v: &[String]| v.iter().filter(|t| WHO.contains(&t.as_str())).cloned().collect::<Vec<_>>();
    let digits = |v: &[String]| v.iter().filter(|t| t.bytes().any(|c| c.is_ascii_digit())).cloned().collect::<Vec<_>>();
    let names = |v: &[&str]| v.iter().any(|t| t.chars().next().is_some_and(char::is_uppercase) && !matches!(norm([*t]).first().map(String::as_str), Some("i") | None));
    people(&x) != people(&y) || has(&x, NOT) != has(&y, NOT) || has(&x, YES) != has(&y, YES) || digits(&x) != digits(&y) || names(f) || names(h)
}

/// Small words, or another form of the same word. Anything else is asked, even if both models agree.
fn slight(f: &[&str], h: &[&str]) -> bool {
    const SMALL: &[&str] = &["a", "an", "the", "and", "or", "but", "so", "of", "to", "in", "into", "on", "onto", "at", "by", "for", "from", "with", "as", "than", "that", "this", "these", "those", "there", "here", "is", "are", "was", "were", "be", "been", "am", "do", "does", "did", "has", "have", "had", "just", "like", "then", "well", "oh", "okay", "because", "if", "it", "up", "down", "out", "off", "about", "over"];
    let (x, y) = (norm(f.iter().copied()), norm(h.iter().copied()));
    let small = |v: &[String]| v.iter().all(|w| SMALL.contains(&w.as_str()) || FILLERS.contains(&w.as_str()));
    // A repeated word is the word next to it again.
    small(&x) && small(&y) || !x.is_empty() && x.len() == y.len() && x.iter().zip(&y).all(|(a, b)| a == b || small(&[a.clone(), b.clone()]) || a.len().min(b.len()) >= 3 && a.as_bytes()[0] == b.as_bytes()[0] && alike(a, b) >= 0.6)
}

/// What the second listen wrote where the difference is.
fn slot(h: &Hunk, got: &[Word]) -> Option<Vec<Word>> {
    let b: Vec<String> = got.iter().map(|w| norm([w.t.as_str()]).concat()).collect();
    let mut a = h.left.clone();
    a.extend(h.right.iter().cloned());
    let mid = h.left.len();
    let mut ops = vec![];
    table(&a, &b, 0, 0, &mut ops);
    let l = ops.iter().filter_map(|o| match o { Op::Same(i, j) if *i < mid => Some((*i, *j)), _ => None }).last();
    let r = ops.iter().find_map(|o| match o { Op::Same(i, j) if *i >= mid => Some((*i, *j)), _ => None });
    // The nearest known words must really be next to the difference.
    let lo = match l { Some((i, j)) if i + 2 >= mid => j + 1, None if mid == 0 => 0, _ => return None };
    let hi = match r { Some((i, j)) if i <= mid + 1 => j, None if h.right.is_empty() => got.len(), _ => return None };
    // If one context word was missed, it must not count as part of the difference.
    let (skip, drop) = (l.map_or(0, |(i, _)| mid - 1 - i), r.map_or(0, |(i, _)| i - mid));
    let (lo, hi) = (lo + skip, hi.saturating_sub(drop));
    (lo <= hi && hi <= got.len()).then(|| got[lo..hi].to_vec())
}

/// Use the second listen to settle each difference. `got` is empty where there was none.
pub fn decide(mut d: Draft, got: &[Vec<Word>], how: &How) -> (Vec<Row>, Vec<Speaker>) {
    let mut extra: Vec<(usize, Row)> = vec![];
    let none = vec![];
    // From the back, so word positions in a row stay right while it changes.
    for (i, h) in d.hunks.iter().enumerate().rev() {
        let got = got.get(i).unwrap_or(&none);
        let say: Vec<&str> = h.heard.iter().map(|w| w.t.as_str()).collect();
        let other = slot(h, got).filter(|_| !got.is_empty());
        let third: Option<Vec<&str>> = other.as_ref().map(|o| o.iter().map(|w| w.t.as_str()).collect());
        let file: Vec<String> = d.rows[h.row].words[h.from..h.from + h.n].iter().map(|w| w.t.clone()).collect();
        let file: Vec<&str> = file.iter().map(String::as_str).collect();
        let blank = file.iter().any(|t| unclear(t));
        // The file and the second model agree: the first model misheard.
        if third.as_ref().is_some_and(|t| trivial(&file, t, how.strict) && !blank) {
            continue;
        }
        let agree = third.as_ref().is_some_and(|t| trivial(t, &say, false) || trivial(&say, t, false));
        let steady = h.heard.iter().all(|w| w.p >= 0.45);
        if let Some(spk) = h.new {
            // Nobody but one model heard it, and it is hardly anything.
            if !agree && !got.is_empty() && (say.len() <= 2 || !steady) {
                continue;
            }
            let mut words = h.heard.clone();
            words.iter_mut().for_each(|w| w.p = 1.0);
            extra.push((h.row, Row { s: h.s, e: h.e, spk, text: crate::assign::join(&words), words, flags: vec!["new".into()], ..Default::default() }));
            continue;
        }
        // Neither model is sure and they do not agree with each other: the file stands.
        if !agree && !got.is_empty() && !steady && !blank && !file.is_empty() {
            continue;
        }
        let r = &mut d.rows[h.row];
        let fix = agree && steady && !blank && file.len() <= 4 && say.len() <= 4 && !(say.is_empty() && file.len() > 1) && !(file.is_empty() && say.len() > 2) && !critical(&file, &say) && slight(&file, &say);
        let before = h.n == 0 && h.from == 0;
        let anchor = if h.n > 0 || before { h.from } else { h.from - 1 };
        let mut alt = Alt { at: r.words[anchor.min(r.words.len() - 1)].s, n: h.n, before, say: dress(&file, &h.heard, before).join(" "), s: h.s, e: h.e, kind: if fix { "fixed" } else { "ask" }.into(), ..Default::default() };
        if fix {
            let keep = dress(&file, &h.heard, h.from == 0);
            alt.was = file.join(" ");
            alt.n = keep.len();
            let (s, e) = if h.n > 0 { (r.words[h.from].s, r.words[h.from + h.n - 1].e) } else { (alt.at + 1, h.e.max(alt.at + 2)) };
            let k = keep.len() as i64;
            let new: Vec<Word> = keep.into_iter().enumerate().map(|(i, t)| Word { t, s: s + (e - s) * i as i64 / k.max(1), e: s + (e - s) * (i as i64 + 1) / k.max(1), p: 1.0 }).collect();
            if let Some(w) = new.first() {
                alt.at = w.s;
                alt.before = false;
            } else {
                // Removed: remember the word before it.
                alt.before = h.from == 0;
                alt.at = if h.from > 0 { r.words[h.from - 1].s } else { r.words.get(h.n).map_or(alt.at, |w| w.s) };
            }
            r.words.splice(h.from..h.from + h.n, new);
            r.text = crate::assign::join(&r.words);
        } else {
            alt.or = other.as_ref().filter(|_| third.as_ref().is_some_and(|t| !agree && !t.is_empty() && !trivial(&file, t, how.strict))).map(|o| dress(&file, o, before).join(" ")).unwrap_or_default();
            r.flag("ask");
        }
        r.alts.push(alt);
    }
    for r in &mut d.rows {
        r.alts.sort_by_key(|a| a.at);
    }
    let mut out: Vec<Row> = vec![];
    for (i, r) in d.rows.into_iter().enumerate() {
        out.push(r);
        let mut mine: Vec<Row> = extra.iter().filter(|x| x.0 == i).map(|x| x.1.clone()).collect();
        mine.sort_by_key(|r| r.s);
        out.extend(mine);
    }
    for (i, r) in out.iter_mut().enumerate() {
        r.id = i as u32 + 1;
    }
    (out, d.speakers)
}

/// The new words with the capital and the punctuation of the old ones.
pub fn dress(file: &[&str], heard: &[Word], start: bool) -> Vec<String> {
    let mut v: Vec<String> = heard.iter().map(|w| w.t.trim_matches(|c: char| !c.is_alphanumeric() && !"$%£€₹'’".contains(c)).to_string()).filter(|t| !t.is_empty()).collect();
    let up = |t: &str| t.chars().next().is_some_and(char::is_uppercase);
    // The brackets of [inaudible] go with it.
    let file = if file.iter().any(|t| unclear(t)) { &[][..] } else { file };
    if let Some(f) = v.first_mut() {
        let own = f == "I" || f.starts_with("I'");
        let cap = file.first().map_or(start, |t| up(t.trim_start_matches(|c: char| !c.is_alphanumeric())));
        if cap != up(f) && !own {
            let c = f.chars().next().unwrap();
            let c: String = if cap { c.to_uppercase().collect() } else { c.to_lowercase().collect() };
            *f = c + &f.chars().skip(1).collect::<String>();
        }
        if let Some(t) = file.first() {
            let lead: String = t.chars().take_while(|c| !c.is_alphanumeric() && !"$£€₹".contains(*c)).collect();
            f.insert_str(0, &lead);
        }
    }
    if let (Some(l), Some(t)) = (v.last_mut(), file.last()) {
        let tail: String = t.chars().rev().take_while(|c| !c.is_alphanumeric() && *c != '%').collect::<Vec<_>>().into_iter().rev().collect();
        l.push_str(&tail);
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::word::tests::{p, pack};
    fn heard(lines: &[(i32, &str)]) -> Doc {
        let mut t = 0;
        let rows = lines.iter().enumerate().map(|(i, (spk, x))| {
            let words: Vec<Word> = x.split(' ').map(|w| {
                t += 300;
                Word { t: w.trim_start_matches('~').into(), s: t - 300, e: t, p: if w.starts_with('~') { 0.2 } else { 1.0 } }
            }).collect();
            Row { id: i as u32, s: words[0].s, e: t, spk: *spk, text: x.to_string(), words, ..Default::default() }
        }).collect();
        Doc { ms: t, rows, ..Default::default() }
    }
    const TRUE: &[(i32, &str)] = &[(0, "Good morning, sir. Please tell me where you were on Friday night."), (1, "I was at home with my brother and we watched the game."), (0, "Did you see the red car outside?"), (1, "Yeah."), (1, "I did not see any car, it was too dark by then."), (0, "Okay, what time did you go to bed?"), (1, "About twenty five minutes past ten, I think.")];
    fn check(file: &[&str], second: bool) -> (Vec<Row>, File) {
        let f = File::read(pack(&file.iter().map(|l| p(l)).collect::<String>())).unwrap();
        let d = compare(&f, &heard(TRUE), &How::default()).unwrap();
        let all: Vec<Word> = heard(TRUE).rows.into_iter().flat_map(|r| r.words).collect();
        let got: Vec<Vec<Word>> = d.hunks.iter().map(|h| if second { all.iter().filter(|w| w.e > h.s - 1500 && w.s < h.e + 1500).cloned().collect() } else { vec![] }).collect();
        (decide(d, &got, &How::default()).0, f)
    }
    fn list(rows: &[Row]) -> Vec<String> {
        rows.iter().flat_map(|r| r.alts.iter().map(move |a| format!("{} {}|{}|{}", a.kind, if a.kind == "fixed" { a.was.clone() } else { r.words.iter().skip_while(|w| w.s != a.at).take(a.n).map(|w| w.t.clone()).collect::<Vec<_>>().join(" ") }, a.say, r.spk)).chain(r.flags.iter().filter(|f| *f == "new").map(move |_| format!("new {}", r.text)))).collect()
    }
    const FILE: [&str; 9] = ["State v. Example, Interview 4", "Transcribed by Jo", "*Q:| Good morning sir, please tell me where you were on Friday night?", "*A:| Um, I was at home with my brother, and we, we watched the game.", "*Q:| Did you see the red car outside?", "*A:| Yeah.", "*A:| I didn't see any car. It was too dark by then.", "*Q:| OK. What time did you go to bed?", "*A:| About 25 minutes past 10, I think. (END)"];
    fn with(i: usize, t: &'static str) -> Vec<&'static str> {
        let mut v = FILE.to_vec();
        v[i] = t;
        v
    }
    #[test]
    fn style_is_not_a_mistake() {
        let (rows, f) = check(&FILE, true);
        assert_eq!(list(&rows), Vec::<String>::new());
        assert_eq!((rows.len(), rows[0].p), (7, Some(2)));
        assert!(f.paras[8].spoken);
    }
    #[test]
    fn corrects_small_words_and_asks_about_big_ones() {
        let (rows, _) = check(&with(3, "*A:| I was at home with my brother and he watched a game."), true);
        assert_eq!(list(&rows), ["ask he|we|1", "fixed a|the|1"]);
        assert_eq!(rows[1].text, "I was at home with my brother and he watched the game.");
        assert_eq!(list(&check(&with(3, "*A:| I was at home with my brother and he watched the game."), false).0), ["ask he|we|1"]);
        assert_eq!(list(&check(&with(6, "*A:| I did see any car, it was too dark by then."), true).0), ["ask |not|1"]);
        assert_eq!(list(&check(&with(8, "*A:| About 35 minutes past ten, I think."), true).0), ["ask 35|twenty five|1"]);
        assert_eq!(list(&check(&with(4, "*Q:| Did you see the [inaudible] outside?"), true).0), ["ask [inaudible]|red car|0"]);
        assert_eq!(list(&check(&with(7, "*Q:| Okay, what time did you finally get home and go to bed?"), true).0), ["ask finally get home and||0"]);
    }
    #[test]
    fn finds_missing_lines_and_wrong_names() {
        let mut v = FILE.to_vec();
        v.remove(4);
        assert_eq!(list(&check(&v, true).0), ["new Did you see the red car outside?"]);
        let (rows, _) = check(&with(4, "*A:| Did you see the red car outside?"), true);
        assert_eq!(list(&rows), ["who |Q|1"]);
        assert!(compare(&File::read(pack(&p("Something else entirely was written in this document today."))).unwrap(), &heard(TRUE), &How::default()).is_err());
    }
    #[test]
    fn a_shaky_hearing_does_not_question_the_file() {
        let mut h = TRUE.to_vec();
        h[2].1 = "Did you see the ~read ~core outside?";
        let f = File::read(pack(&FILE.iter().map(|l| p(l)).collect::<String>())).unwrap();
        let d = compare(&f, &heard(&h), &How::default()).unwrap();
        assert_eq!(d.hunks.len(), 1);
        let got: Vec<Word> = "you see the rented car outside Yeah".split(' ').enumerate().map(|(i, t)| Word { t: t.into(), s: i as i64, e: i as i64 + 1, p: 1.0 }).collect();
        assert!(list(&decide(d, &[got], &How::default()).0).is_empty());
    }
    #[test]
    fn strict_keeps_ums_and_finds_missing_ones() {
        let how = How { strict: true, ..Default::default() };
        let run = |file: &[&str], h: &[(i32, &str)]| {
            let f = File::read(pack(&file.iter().map(|l| p(l)).collect::<String>())).unwrap();
            let all = heard(h);
            let d = compare(&f, &all, &how).unwrap();
            let w: Vec<Word> = all.rows.iter().flat_map(|r| r.words.clone()).collect();
            let got: Vec<Vec<Word>> = d.hunks.iter().map(|x| w.iter().filter(|w| w.e > x.s - 1500 && w.s < x.e + 1500).cloned().collect()).collect();
            decide(d, &got, &how).0
        };
        assert_eq!(list(&run(&FILE, TRUE)), Vec::<String>::new());
        let mut h = TRUE.to_vec();
        h[2].1 = "Did you um see the the red car outside?";
        let r = run(&FILE, &h);
        assert_eq!(list(&r), ["fixed |um|0", "fixed |the|0"]);
        assert!(r.iter().any(|r| r.text == "Did you um see the the red car outside?"));
    }
    #[test]
    fn takes_the_speakers_from_the_recording() {
        let how = How { strict: true, voices: true, ..Default::default() };
        let text = "Speaker A: Good morning, sir. Please tell me where you were on Friday night. I was at home with my brother and we watched the game.\n\nSpeaker B: Did you see the red car outside? Yeah. I did not see any car, it was too dark by then.\n\nSpeaker A: Okay, what time did you go to bed? About 25 minutes past ten, I think.";
        let f = File::read(crate::word::from_text(text)).unwrap();
        let mut h = heard(TRUE);
        h.speakers = ["Speaker 1", "Speaker 2"].map(|n| Speaker { name: n.into() }).to_vec();
        let (rows, sp) = decide(compare(&f, &h, &how).unwrap(), &[], &how);
        assert_eq!(list(&rows), Vec::<String>::new());
        assert_eq!(rows.iter().map(|r| (r.spk, r.words.len())).collect::<Vec<_>>(), [(0, 12), (1, 12), (0, 7), (1, 13), (0, 8), (1, 7)]);
        assert_eq!(sp.len(), 2);
        assert!(rows.iter().all(|r| r.flags.is_empty()) && rows.windows(2).all(|w| w[0].s <= w[1].s));
    }
    #[test]
    fn long_texts_line_up() {
        let mut r = 7u32;
        let mut rnd = |n: u32| {
            r = r.wrapping_mul(1103515245).wrapping_add(12345);
            (r >> 16) % n
        };
        let a: Vec<String> = (0..20_000).map(|_| format!("w{}", rnd(900) * rnd(10) / 9)).collect();
        let mut b = a.clone();
        for _ in 0..1500 {
            let i = rnd(18_000) as usize;
            match rnd(3) {
                0 => b[i] = "zz".into(),
                1 => drop(b.remove(i)),
                _ => b.insert(i, "yy".into()),
            }
        }
        let ops = line_up(&a, &b);
        let n = ops.iter().filter(|o| matches!(o, Op::Same(..))).count();
        assert!(n > 18_400, "{n}");
        assert_eq!(ops.iter().filter(|o| !matches!(o, Op::More(_))).count(), a.len());
        assert_eq!(ops.iter().filter(|o| !matches!(o, Op::Lost(_))).count(), b.len());
    }
    #[test]
    fn same_words_in_other_spellings() {
        let n = |x: &str| norm(x.split(' ')).concat();
        for (a, b) in [("twenty-five", "25"), ("two thousand and nineteen", "2019"), ("$50", "fifty dollars"), ("I'm gonna", "I am going to"), ("alright", "all right"), ("colour", "color"), ("three hundred", "300"), ("Mr. Lee", "mister lee"), ("can’t", "cannot"), ("one two", "1 2"), ("50%", "fifty percent")] {
            assert_eq!(n(a), n(b), "{a}");
        }
        assert_ne!(n("fifteen"), n("fifty"));
        assert_eq!(dress(&["He", "was,"], &[Word { t: "they".into(), s: 0, e: 1, p: 1.0 }, Word { t: "were.".into(), s: 1, e: 2, p: 1.0 }], true), ["They", "were,"]);
    }
}
