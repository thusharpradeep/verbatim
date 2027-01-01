//! Where sentences end, from the words alone. A small model (Edge-Punct-Casing, Apache 2.0, built
//! into the program) reads the text without its punctuation and says what belongs after each word.
//! English only. It never hears the recording, so older transcripts can be looked at too.
use ort::{session::Session, value::Tensor};
use std::collections::HashMap;
use std::path::Path;

/// Chances for what follows a word, and for how it is written.
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Guess {
    pub none: f32,
    pub comma: f32,
    pub stop: f32,
    pub ask: f32,
    /// The word is written small.
    pub small: f32,
    /// False where nothing was read, such as at a number or a mark.
    pub known: bool,
}
pub struct Reader {
    net: Session,
    vocab: HashMap<&'static str, (i32, f32)>,
    longest: usize,
}
const LEN: usize = 200;

impl Reader {
    pub fn new(runtime: &Path) -> Result<Self, String> {
        let er = |e: ort::Error| format!("The full stops could not be checked: {e}");
        ort::init_from(runtime.to_string_lossy().into_owned()).with_telemetry(false).commit().map_err(er)?;
        let net = Session::builder().map_err(er)?.with_intra_threads(2).map_err(er)?.commit_from_memory(include_bytes!("../assets/punct/model.onnx")).map_err(er)?;
        let vocab: HashMap<&str, (i32, f32)> = include_str!("../assets/punct/vocab.txt").lines().enumerate().filter_map(|(i, l)| l.split_once('\t').map(|(t, s)| (t, (i as i32, s.trim().parse().unwrap_or(0.0))))).collect();
        let longest = vocab.keys().map(|k| k.chars().count()).max().unwrap_or(1);
        Ok(Reader { net, vocab, longest })
    }

    /// The pieces of a word: the likeliest way to put it together from the vocabulary.
    fn pieces(&self, word: &str) -> Vec<i32> {
        let w = format!("\u{2581}{word}");
        let at: Vec<usize> = w.char_indices().map(|c| c.0).chain([w.len()]).collect();
        let n = at.len() - 1;
        let mut best = vec![(f32::MIN, 0usize, 0i32); n + 1];
        best[0].0 = 0.0;
        for j in 1..=n {
            for i in j.saturating_sub(self.longest)..j {
                let (id, s) = match self.vocab.get(&w[at[i]..at[j]]) {
                    Some(x) => *x,
                    None if j - i == 1 => (0, -25.0),
                    None => continue,
                };
                if best[i].0 + s > best[j].0 {
                    best[j] = (best[i].0 + s, i, id);
                }
            }
        }
        let mut v = vec![];
        let mut j = n;
        while j > 0 {
            v.push(best[j].2);
            j = best[j].1;
        }
        v.reverse();
        v
    }

    /// One person's words in a row. Words that are not words are passed over.
    pub fn read(&mut self, words: &[&str]) -> Result<Vec<Guess>, String> {
        let mut out = vec![Guess::default(); words.len()];
        let list: Vec<(usize, Vec<i32>)> = words.iter().enumerate().filter_map(|(i, w)| {
            let k: String = w.chars().map(|c| if c == '\u{2019}' { '\'' } else { c }).filter(|c| c.is_alphanumeric() || *c == '\'' || *c == '-').flat_map(char::to_lowercase).collect();
            let k = k.trim_matches(['\'', '-']).to_string();
            (!k.is_empty() && !w.starts_with(['[', '('])).then(|| (i, self.pieces(&k)))
        }).collect();
        let mut from = 0;
        while from < list.len() {
            let (mut to, mut n) = (from, 2);
            while to < list.len() && n + list[to].1.len() <= LEN {
                n += list[to].1.len();
                to += 1;
            }
            if to == from {
                // One endless word.
                from += 1;
                continue;
            }
            let (mut ids, mut first) = (vec![1i32], vec![1i32]);
            for (_, p) in &list[from..to] {
                ids.extend(p);
                first.push(1);
                first.extend(std::iter::repeat_n(0, p.len() - 1));
            }
            ids.push(2);
            first.push(1);
            ids.resize(LEN, 0);
            first.resize(LEN, 0);
            let er = |e: ort::Error| format!("The full stops could not be checked: {e}");
            let t = |v| Tensor::from_array(([1usize, LEN], v)).map_err(er);
            let got = self.net.run(ort::inputs!["token_ids" => t(ids)?, "valid_ids" => t(first)?, "label_lens" => Tensor::from_array(([1usize], vec![(to - from + 2) as i32])).map_err(er)?]).map_err(er)?;
            let case = got["active_case_logits"].try_extract_tensor::<f32>().map_err(er)?.1;
            let mark = got["active_punct_logits"].try_extract_tensor::<f32>().map_err(er)?.1;
            if mark.len() < (to - from) * 4 || case.len() < (to - from) * 4 {
                return Err("The full stops could not be checked.".into());
            }
            let soft = |v: &[f32]| {
                let m = v.iter().copied().fold(f32::MIN, f32::max);
                let e: Vec<f32> = v.iter().map(|x| (x - m).exp()).collect();
                let s: f32 = e.iter().sum();
                [e[0] / s, e[1] / s, e[2] / s, e[3] / s]
            };
            // Near the edge of what it saw the model only guesses: those words are read again.
            let all = to == list.len();
            let good = if all { to } else { to - ((to - from) / 4).max(1) };
            let skip = if from == 0 { 0 } else { ((to - from) / 8).min(good - from) };
            for k in from + skip..good {
                let (m, c) = (soft(&mark[(k - from) * 4..(k - from) * 4 + 4]), soft(&case[(k - from) * 4..(k - from) * 4 + 4]));
                out[list[k].0] = Guess { none: m[0], comma: m[1], stop: m[2], ask: m[3], small: c[0], known: true };
            }
            if all {
                break;
            }
            from = (good - (good - from) / 8).max(from + 1);
        }
        Ok(out)
    }
}

/// What people said in a row goes in, a guess for every word comes out.
pub type Ask<'a> = dyn FnMut(&[Vec<String>]) -> Result<Vec<Vec<Guess>>, String> + 'a;

/// The reading is done by a copy of the program, so that trouble in the library cannot take the
/// window down. The text goes through a pipe and never touches the disk.
pub fn ask(runtime: &Path, runs: &[Vec<String>]) -> Result<Vec<Vec<Guess>>, String> {
    use std::io::{Read, Write};
    let no = |_| "The full stops could not be checked.".to_string();
    if !runtime.is_file() {
        return Err("The full stops could not be checked.".into());
    }
    let mut c = std::process::Command::new(std::env::current_exe().map_err(no)?);
    c.arg("--stops").arg(runtime).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null());
    let mut c = crate::media::quiet(&mut c).spawn().map_err(no)?;
    let (mut to, q) = (c.stdin.take().unwrap(), serde_json::to_vec(runs).map_err(|e| e.to_string())?);
    let send = std::thread::spawn(move || to.write_all(&q));
    let mut out = vec![];
    let r = c.stdout.take().unwrap().read_to_end(&mut out);
    let _ = send.join();
    let _ = c.wait();
    r.map_err(no)?;
    let v: Vec<Vec<Guess>> = serde_json::from_slice(&out).map_err(|_| "The full stops could not be checked.".to_string())?;
    if v.len() == runs.len() && v.iter().zip(runs).all(|(a, b)| a.len() == b.len()) { Ok(v) } else { Err("The full stops could not be checked.".into()) }
}
/// The other end: `Verbatim.exe --stops onnxruntime.dll`.
pub fn answer(runtime: &Path) -> i32 {
    std::thread::spawn(|| {
        std::thread::sleep(std::time::Duration::from_secs(240));
        std::process::exit(2);
    });
    let go = || -> Result<(), String> {
        let runs: Vec<Vec<String>> = serde_json::from_reader(std::io::stdin().lock()).map_err(|e| e.to_string())?;
        let mut r = Reader::new(runtime)?;
        let v = runs.iter().map(|w| r.read(&w.iter().map(String::as_str).collect::<Vec<_>>())).collect::<Result<Vec<_>, _>>()?;
        serde_json::to_writer(std::io::stdout().lock(), &v).map_err(|e| e.to_string())
    };
    go().is_err() as i32
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tells_where_a_sentence_ends() {
        let Some(lib) = std::env::var_os("VERBATIM_ORT") else { return };
        let mut r = Reader::new(Path::new(&lib)).unwrap();
        let mut go = |t: &str| {
            let w: Vec<&str> = t.split(' ').collect();
            r.read(&w).unwrap().into_iter().zip(w).filter(|(_, w)| w.ends_with(['.', '?'])).map(|(g, w)| (w.to_string(), g.stop + g.ask)).collect::<Vec<_>>()
        };
        for t in ["I was at the. Store when he came in there.", "I work at a restaurant. In Edmonton with my cousin and her mother."] {
            assert!(go(t)[0].1 < 0.01, "{t} {:?}", go(t));
        }
        for t in ["Did you see him? Yes I did. He was standing near the car when we came out.", "He told me the car was not his. I did not believe him at all."] {
            assert!(go(t)[0].1 > 0.5, "{t} {:?}", go(t));
        }
        // A long turn is read in pieces, and every word gets an answer.
        let long = "He told me the car was not his. I did not believe him at all. ".repeat(60);
        let g = go(long.trim());
        assert_eq!(g.len(), 120);
        assert!(g[..119].iter().filter(|x| x.1 > 0.3).count() > 110, "{g:?}");
    }
}
