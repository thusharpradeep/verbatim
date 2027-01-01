//! Voice matching with WeSpeaker ResNet293. Used when the number of speakers is known and
//! Nemotron disagrees, when there are more than eight people, or when Nemotron cannot run.
//! Nothing about a voice is ever saved.
use crate::assign::Row;
use ort::{session::Session, value::Tensor};
use rustfft::{num_complex::Complex, FftPlanner};
use std::path::Path;
use std::sync::Arc;

type V = Vec<f32>;

pub struct Encoder {
    net: Session,
    mel: Vec<[f32; 80]>,
    win: Vec<f32>,
    fft: Arc<dyn rustfft::Fft<f32>>,
}

fn unit(mut v: V) -> V {
    let n = v.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-8);
    v.iter_mut().for_each(|x| *x /= n);
    v
}
fn dot(a: &V, b: &V) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}
fn mean(vs: &[&V]) -> V {
    let mut m = vec![0.0; vs[0].len()];
    for v in vs {
        for (a, b) in m.iter_mut().zip(v.iter()) {
            *a += b
        }
    }
    unit(m)
}

impl Encoder {
    pub fn new(runtime: &Path, model: &Path, threads: usize) -> Result<Self, String> {
        let er = |e: ort::Error| format!("The voice model could not be opened: {e}");
        ort::init_from(runtime.to_string_lossy().into_owned()).with_telemetry(false).commit().map_err(er)?;
        let net = Session::builder().map_err(er)?.with_intra_threads(threads).map_err(er)?.commit_from_file(model).map_err(er)?;
        let m = |hz: f32| 1127.0 * (1.0 + hz / 700.0).ln();
        let (lo, hi) = (m(20.0), m(8000.0));
        let step = (hi - lo) / 81.0;
        let mel = (0..257).map(|b| {
            let f = m(b as f32 * 16000.0 / 512.0);
            std::array::from_fn(|i| (1.0 - (f - (lo + step * (i + 1) as f32)).abs() / step).max(0.0))
        }).collect();
        let win = (0..400).map(|i| 0.54 - 0.46 * (2.0 * std::f32::consts::PI * i as f32 / 399.0).cos()).collect();
        Ok(Encoder { net, mel, win, fft: FftPlanner::new().plan_fft_forward(512) })
    }

    pub fn embed(&mut self, pcm: &[f32]) -> Result<V, String> {
        let mut x: V = pcm.iter().map(|s| s * 32768.0).collect();
        if x.is_empty() {
            x.push(0.0)
        }
        let base = x.clone();
        while x.len() < 16000 {
            x.extend_from_slice(&base)
        }
        let n = (x.len() - 400) / 160 + 1;
        let mut feat = vec![0f32; n * 80];
        for t in 0..n {
            let mut f: V = x[t * 160..t * 160 + 400].to_vec();
            let m = f.iter().sum::<f32>() / 400.0;
            f.iter_mut().for_each(|v| *v -= m);
            for i in (1..400).rev() {
                f[i] -= 0.97 * f[i - 1]
            }
            f[0] *= 0.03;
            let mut buf: Vec<Complex<f32>> = (0..512).map(|i| Complex::new(if i < 400 { f[i] * self.win[i] } else { 0.0 }, 0.0)).collect();
            self.fft.process(&mut buf);
            for b in 0..257 {
                let p = buf[b].norm_sqr();
                for (i, w) in self.mel[b].iter().enumerate() {
                    if *w > 0.0 {
                        feat[t * 80 + i] += p * w
                    }
                }
            }
            feat[t * 80..t * 80 + 80].iter_mut().for_each(|v| *v = v.max(1.1921e-7).ln());
        }
        for i in 0..80 {
            let m = (0..n).map(|t| feat[t * 80 + i]).sum::<f32>() / n as f32;
            (0..n).for_each(|t| feat[t * 80 + i] -= m);
        }
        let er = |e: ort::Error| format!("Voice matching failed: {e}");
        let input = Tensor::from_array(([1usize, n, 80], feat)).map_err(er)?;
        let out = self.net.run(ort::inputs!["feats" => input]).map_err(er)?;
        let (_, data) = out[0].try_extract_tensor::<f32>().map_err(er)?;
        Ok(unit(data.to_vec()))
    }

    /// One voice print per row, plus whether the row was long enough to trust.
    pub fn rows(&mut self, pcm: &[f32], rows: &[Row], mut tick: impl FnMut(f32)) -> Result<Vec<(V, bool)>, String> {
        let mut out = vec![];
        for (i, r) in rows.iter().enumerate() {
            tick(i as f32 / rows.len() as f32);
            let mid = (r.s + r.e) / 2;
            let (a, b) = (r.s.max(mid - 3000), r.e.min(mid + 3000));
            let cut = |ms: i64| ((ms.max(0) * 16) as usize).min(pcm.len());
            out.push((self.embed(&pcm[cut(a)..cut(b)])?, b - a >= 1200));
        }
        Ok(out)
    }
}

/// Average-linkage clustering. Stops at `count` groups, or at `far` cosine distance if count is 0.
fn cluster(vs: &[&V], count: usize, far: f32) -> Vec<usize> {
    let n = vs.len();
    let mut groups: Vec<Vec<usize>> = (0..n).map(|i| vec![i]).collect();
    let mut d: Vec<Vec<f32>> = (0..n).map(|i| (0..n).map(|j| 1.0 - dot(vs[i], vs[j])).collect()).collect();
    let mut live: Vec<usize> = (0..n).collect();
    while live.len() > count.max(1) {
        let mut best = (f32::MAX, 0, 0);
        for (x, &i) in live.iter().enumerate() {
            for &j in &live[x + 1..] {
                if d[i][j] < best.0 {
                    best = (d[i][j], i, j)
                }
            }
        }
        if count == 0 && best.0 > far {
            break;
        }
        let (_, i, j) = best;
        let (a, b) = (groups[i].len() as f32, groups[j].len() as f32);
        for &k in &live {
            let v = (d[i][k] * a + d[j][k] * b) / (a + b);
            d[i][k] = v;
            d[k][i] = v;
        }
        let g = std::mem::take(&mut groups[j]);
        groups[i].extend(g);
        live.retain(|&k| k != j);
    }
    let mut lab = vec![0; n];
    for (c, &i) in live.iter().enumerate() {
        groups[i].iter().for_each(|&m| lab[m] = c)
    }
    lab
}

/// Change row speakers so there are `count` of them (0 = decide from the voices alone).
pub fn fit(rows: &mut [Row], prints: &[(V, bool)], count: usize, trust_labels: bool) {
    if rows.is_empty() {
        return;
    }
    let mut ids: Vec<i32> = rows.iter().map(|r| r.spk).collect();
    ids.sort();
    ids.dedup();
    if trust_labels && count > 0 && ids.len() > count {
        // Too many voices found: join the most alike ones, keep every other decision.
        let cents: Vec<(V, usize)> = ids.iter().map(|id| {
            let mut m: Vec<&V> = rows.iter().zip(prints).filter(|(r, p)| r.spk == *id && p.1).map(|(_, p)| &p.0).collect();
            if m.is_empty() {
                m = rows.iter().zip(prints).filter(|(r, _)| r.spk == *id).map(|(_, p)| &p.0).collect()
            }
            (mean(&m), m.len())
        }).collect();
        let lab = cluster(&cents.iter().map(|c| &c.0).collect::<Vec<_>>(), count, 0.0);
        for r in rows {
            r.spk = lab[ids.binary_search(&r.spk).unwrap()] as i32
        }
        return;
    }
    let mut train: Vec<usize> = (0..rows.len()).filter(|&i| prints[i].1).collect();
    if train.len() < count.max(2) {
        train = (0..rows.len()).collect()
    }
    if train.len() > 700 {
        train = (0..700).map(|i| train[i * train.len() / 700]).collect()
    }
    let vs: Vec<&V> = train.iter().map(|&i| &prints[i].0).collect();
    let lab = cluster(&vs, count.min(vs.len()), 0.62);
    let k = lab.iter().max().unwrap() + 1;
    let mut keep: Vec<usize> = (0..k).filter(|c| count > 0 || lab.iter().filter(|x| *x == c).count() >= if train.len() >= 15 { 2 } else { 1 }).collect();
    if keep.is_empty() {
        keep = (0..k).collect()
    }
    let cents: Vec<V> = keep.iter().map(|c| mean(&vs.iter().zip(&lab).filter(|(_, l)| *l == c).map(|(v, _)| *v).collect::<Vec<_>>())).collect();
    for (i, r) in rows.iter_mut().enumerate() {
        let mut sc: Vec<(f32, usize)> = cents.iter().enumerate().map(|(c, v)| (dot(&prints[i].0, v), c)).collect();
        sc.sort_by(|a, b| b.0.total_cmp(&a.0));
        r.spk = sc[0].1 as i32;
        r.flags.retain(|f| f != "speaker");
        if sc.len() > 1 && sc[0].0 - sc[1].0 < 0.08 {
            r.flag("speaker")
        }
    }
}

/// Looks for a speaker whose lines fall into two clearly different voices.
pub fn mixed(enc: &mut Encoder, pcm: &[f32], rows: &[Row], speakers: usize, mut tick: impl FnMut(f32)) -> Result<Option<i32>, String> {
    let mut worst: Option<(f32, i32)> = None;
    for k in 0..speakers as i32 {
        // Judge sentence by sentence: a row may already hold both people.
        let mut parts: Vec<(i64, i64)> = vec![];
        for r in rows.iter().filter(|r| r.spk == k && !r.flags.iter().any(|f| f == "overlap" || f == "gap" || f == "recovered")) {
            let mut a = r.s;
            for (i, w) in r.words.iter().enumerate() {
                if crate::assign::ends_sentence(&w.t) || i + 1 == r.words.len() {
                    if w.e - a >= 1600 {
                        parts.push((a, w.e))
                    }
                    a = w.e
                }
            }
        }
        if parts.len() < 4 {
            continue;
        }
        let m = parts.len().min(16);
        let parts: Vec<_> = (0..m).map(|i| parts[i * parts.len() / m]).collect();
        let mut vs = vec![];
        for (i, &(a, b)) in parts.iter().enumerate() {
            tick((k as f32 + i as f32 / m as f32) / speakers as f32);
            let cut = |ms: i64| ((ms.max(0) * 16) as usize).min(pcm.len());
            vs.push(enc.embed(&pcm[cut(a)..cut(b.min(a + 6000))])?);
        }
        let refs: Vec<&V> = vs.iter().collect();
        let lab = cluster(&refs, 2, 0.0);
        let side = |c: usize| refs.iter().zip(&lab).filter(|(_, l)| **l == c).map(|(v, _)| *v).collect::<Vec<&V>>();
        let (x, y) = (side(0), side(1));
        if x.len().min(y.len()) < 2 {
            continue;
        }
        let near = dot(&mean(&x), &mean(&y));
        eprintln!("speaker {k}: {} and {} sentences, likeness {near:.2}", x.len(), y.len());
        if near < 0.45 && worst.map_or(true, |w| near < w.0) {
            worst = Some((near, k))
        }
    }
    Ok(worst.map(|w| w.1))
}
