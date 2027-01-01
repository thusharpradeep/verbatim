//! How long a job still takes: every step and all of it. The app remembers how many seconds of
//! work a second of sound took in each step on this computer, and corrects that with how fast
//! the running step really goes. Times are seconds since the job began.
use std::collections::HashMap;

/// Seconds of work for one second of sound, by step and by how it ran.
pub type Rates = HashMap<String, f64>;

/// Only how the steps compare with each other matters here; it is scaled to this computer.
fn guess(step: &str) -> f64 {
    match step {
        "sound" => 0.008,
        "words" => 0.06,
        "speakers" => 0.02,
        "check" => 0.006,
        "voices" => 0.01,
        "second" => 0.08,
        _ => 0.0,
    }
}
pub struct Step {
    pub name: String,
    key: String,
    /// Seconds of sound it has to hear, if that is not the whole recording.
    units: Option<f64>,
    took: Option<f64>,
    skipped: bool,
}
pub struct View {
    pub name: String,
    /// done, on or next
    pub state: &'static str,
    /// What it took, or what is left of it.
    pub secs: Option<f64>,
}
pub struct Plan {
    steps: Vec<Step>,
    cur: usize,
    since: f64,
    p: f64,
    sound: f64,
    rates: Rates,
    /// This computer against `guess`, from older transcripts.
    scale: Option<f64>,
    shown: Option<(f64, f64)>,
}
impl Plan {
    /// `steps` with the key each one is remembered by.
    pub fn new(steps: &[(&str, String)], rates: Rates, scale: Option<f64>) -> Self {
        let steps = steps.iter().map(|(n, k)| Step { name: n.to_string(), key: k.clone(), units: None, took: None, skipped: false }).collect();
        Plan { steps, cur: 0, since: 0.0, p: 0.0, sound: 0.0, rates, scale, shown: None }
    }
    /// What `guess` says for the steps of a whole transcript, to compare older ones with.
    pub fn whole() -> f64 {
        ["words", "speakers", "check", "voices"].iter().map(|s| guess(s)).sum()
    }
    pub fn sound(&mut self, secs: f64) {
        self.sound = secs;
    }
    pub fn units(&mut self, step: &str, secs: f64) {
        self.steps.iter_mut().filter(|s| s.name == step).for_each(|s| s.units = Some(secs));
    }
    /// The step runs in another way than planned, such as without the graphics card.
    pub fn key(&mut self, step: &str, key: String) {
        self.steps.iter_mut().filter(|s| s.name == step).for_each(|s| s.key = key.clone());
    }
    pub fn at(&mut self, now: f64, step: &str, p: f64) {
        if self.steps.get(self.cur).is_some_and(|s| s.name == step) {
            // Begun again from the start, as after a failure of the graphics card.
            if p == 0.0 && self.p > 0.0 && step == "words" {
                self.since = now;
            }
            self.p = p;
            return;
        }
        let to = match self.steps.iter().position(|s| s.name == step) {
            Some(i) => i,
            None => {
                let i = (self.cur + 1).min(self.steps.len());
                self.steps.insert(i, Step { name: step.into(), key: step.into(), units: None, took: None, skipped: false });
                i
            }
        };
        self.close(now);
        for s in self.steps.iter_mut().take(to).skip(self.cur + 1) {
            s.skipped = s.took.is_none();
        }
        if to < self.cur {
            self.steps[to..].iter_mut().for_each(|s| (s.took, s.skipped) = (None, false));
        }
        (self.cur, self.since, self.p) = (to, now, p);
    }
    fn close(&mut self, now: f64) {
        let since = self.since;
        if let Some(s) = self.steps.get_mut(self.cur) {
            s.took = Some((now - since).max(0.0));
        }
    }
    fn size(&self, s: &Step) -> f64 {
        s.units.unwrap_or(if s.name == "second" { self.sound * 0.15 } else { self.sound })
    }
    /// How this computer compares with `guess` in this very job.
    fn pace(&self, now: f64) -> Option<f64> {
        let (mut real, mut said) = (0.0, 0.0);
        for (i, s) in self.steps.iter().enumerate() {
            let g = guess(&s.name) * self.size(s);
            if s.name == "sound" || g <= 0.0 {
                continue;
            }
            if let Some(t) = s.took {
                real += t;
                said += g;
            } else if i == self.cur && self.p >= 0.03 && now - self.since > 4.0 {
                real += (now - self.since) / self.p;
                said += g;
            }
        }
        (said > 0.0).then(|| (real / said).clamp(0.01, 200.0)).or(self.scale)
    }
    fn expect(&self, s: &Step, pace: Option<f64>) -> Option<f64> {
        if s.name == "match" {
            return Some(2.0);
        }
        if self.sound <= 0.0 {
            return None;
        }
        self.rates.get(&s.key).copied().or_else(|| pace.map(|k| k * guess(&s.name))).map(|r| r * self.size(s))
    }
    /// What is left of the running step.
    fn rest(&self, now: f64, pace: Option<f64>) -> Option<f64> {
        let (e, p) = (now - self.since, self.p);
        let x = self.expect(self.steps.get(self.cur)?, pace);
        let seen = (p >= 0.02 && e > 3.0).then(|| e * (1.0 - p) / p);
        match (x, seen) {
            (Some(x), Some(m)) => {
                let w = (p * 4.0).min(1.0);
                Some(w * m + (1.0 - w) * x * (1.0 - p))
            }
            (Some(x), None) if p > 0.0 => Some(x * (1.0 - p)),
            // No sign of progress: count down, and never promise an end that has passed.
            (Some(x), None) => Some((x - e).max(x * 0.08).max(3.0)),
            (None, m) => m,
        }
    }
    pub fn view(&mut self, now: f64) -> (Vec<View>, Option<f64>) {
        let pace = self.pace(now);
        let rest = self.rest(now, pace);
        let mut total = rest;
        let mut v = vec![];
        for (i, s) in self.steps.iter().enumerate() {
            if s.skipped {
                continue;
            }
            let (state, secs) = if i == self.cur { ("on", rest) } else if i < self.cur { ("done", s.took) } else { ("next", self.expect(s, pace)) };
            if state == "next" {
                total = total.zip(secs).map(|(a, b)| a + b);
            }
            v.push(View { name: s.name.clone(), state, secs });
        }
        // Let the shown time run down like a clock and lean slowly to what is now believed.
        let total = total.map(|t| match self.shown {
            Some((at, was)) => {
                let dt = (now - at).max(0.0);
                let clock = (was - dt).max(0.0);
                clock + (t - clock) * (1.0 - (-dt / 12.0).exp())
            }
            None => t,
        });
        self.shown = total.map(|t| (now, t)).or(self.shown);
        (v, total)
    }
    /// What each step took, for the log.
    pub fn told(&mut self, now: f64) -> String {
        let (cur, since) = (self.cur, self.since);
        self.steps.iter().enumerate().filter_map(|(i, s)| s.took.or((i == cur).then_some(now - since)).map(|t| format!("{} {:.0} s", s.name, t.max(0.0)))).collect::<Vec<_>>().join(", ")
    }
    /// The job is done: what was learned. Short recordings say little about long ones.
    pub fn learn(mut self, now: f64) -> Rates {
        self.close(now);
        for s in self.steps.iter_mut().skip(self.cur + 1) {
            s.skipped = true;
        }
        for s in &self.steps {
            let n = self.size(s);
            let least = if s.name == "second" { 30.0 } else { 120.0 };
            let took = if s.skipped { Some(0.0) } else { s.took };
            // Sound that was ready from before says nothing.
            let Some(t) = took.filter(|t| n >= least && guess(&s.name) > 0.0 && !(s.name == "sound" && *t < 1.0)) else { continue };
            let new = t / n;
            let was = self.rates.get(&s.key).copied();
            self.rates.insert(s.key.clone(), was.map_or(new, |w| (w + new) / 2.0));
        }
        self.rates
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn steps() -> Vec<(&'static str, String)> {
        ["sound", "words", "speakers", "check", "voices"].iter().map(|s| (*s, format!("{s}/gpu"))).collect()
    }
    /// A computer where an hour of sound takes: 30 s, 400 s, 90 s (silent), 50 s, 30 s.
    const REAL: [(&str, f64); 5] = [("sound", 30.0), ("words", 400.0), ("speakers", 90.0), ("check", 50.0), ("voices", 30.0)];
    fn run(rates: Rates, k: f64) -> (Vec<(f64, Option<f64>, Option<f64>)>, Rates) {
        let mut p = Plan::new(&steps(), rates, None);
        p.sound(3600.0 * k);
        let (mut now, mut log) = (0.0, vec![]);
        for (s, len) in REAL {
            let len = len * k;
            for i in 0..=40 {
                let part = i as f64 / 40.0;
                p.at(now + len * part, s, if s == "speakers" { -1.0 } else { part });
                let (v, total) = p.view(now + len * part);
                log.push((now + len * part, v.iter().find(|x| x.state == "on").unwrap().secs, total));
            }
            now += len;
        }
        (log, p.learn(now))
    }
    #[test]
    fn learns_this_computer() {
        let all = 600.0;
        let (first, rates) = run(Rates::new(), 1.0);
        // Nothing is promised before anything is known, and the steps themselves are right.
        assert!(first[0].2.is_none());
        let words = first[41 + 20];
        assert!((words.1.unwrap() - 200.0).abs() < 20.0, "{words:?}");
        assert!((words.2.unwrap() - (all - words.0)).abs() < 110.0, "{words:?}");
        // The next time it knows from the start, also for a recording of another length.
        for k in [1.0, 2.5] {
            let (again, _) = run(rates.clone(), k);
            for (t, _, total) in again {
                let left = all * k - t;
                assert!((total.unwrap() - left).abs() < 0.08 * all * k, "{t} {total:?} {left}");
            }
        }
    }
    #[test]
    fn skipped_and_repeated_steps() {
        let mut p = Plan::new(&steps(), Rates::new(), Some(2.0));
        p.sound(1000.0);
        assert!(p.view(0.0).1.is_some(), "older transcripts give a first guess");
        p.at(5.0, "words", 0.0);
        p.at(60.0, "words", 0.5);
        p.at(61.0, "words", 0.0);
        assert!(p.view(62.0).1.unwrap() > 60.0, "begun again");
        p.at(160.0, "speakers", -1.0);
        p.at(180.0, "voices", 0.0);
        let (v, _) = p.view(181.0);
        assert_eq!(v.iter().map(|x| (x.name.as_str(), x.state)).collect::<Vec<_>>(), [("sound", "done"), ("words", "done"), ("speakers", "done"), ("voices", "on")]);
        let r = p.learn(190.0);
        assert_eq!(r["check/gpu"], 0.0);
        assert!((r["words/gpu"] - 0.099).abs() < 0.001);
    }
}
