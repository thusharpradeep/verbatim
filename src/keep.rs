//! Transcripts that another laptop made are kept on the laptop that is used, with their sound and
//! their Word file. They are opened, changed and saved here, whether the other one is on or not.
//! When it is on, changes go back to it as a second copy.
use crate::app::{App, Reply};
use crate::lan::{said, Local, LOST};
use crate::link::Peer;
use crate::store::{Doc, Meta, Settings};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
type R<T> = Result<T, String>;

/// When each side last changed a transcript, as of the last time the two were the same.
#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
pub struct Copy {
    pub there: u64,
    pub here: u64,
}
#[derive(Default)]
pub struct Keep {
    /// The other laptop's list, when it last answered.
    list: Mutex<Vec<Meta>>,
    /// Since when it does not answer.
    off: Mutex<Option<Instant>>,
    one: Mutex<()>,
    sound: Mutex<HashSet<String>>,
}
/// What is done on this laptop for a transcript that is kept here.
const HERE: &[&str] = &["save", "film", "film-progress", "sound-progress", "save-word", "export", "tidy"];

fn sent(src: &str) -> bool {
    src.split(['/', '\\']).any(|p| p == "received")
}

impl App {
    fn copies<T>(&self, f: impl FnOnce(&Local) -> T) -> T {
        f(&self.lan.local.lock().unwrap())
    }
    /// Answer without the other laptop, if that can be done. None: ask it.
    pub fn kept(self: &Arc<Self>, peer: &Peer, method: &str, path: &str, range: Option<&str>, body: &[u8]) -> Option<Reply> {
        if method == "GET" {
            let (kind, id) = path.trim_start_matches('/').split_once('/')?;
            if !self.store.has(id) {
                return None;
            }
            let here = match kind {
                "sound" => self.sound(id, "m4a").is_file(),
                "film" => self.sound(id, "mp4").is_file() || self.store.get(id).is_ok_and(|d| Path::new(&d.src).is_file()),
                _ => false,
            };
            return here.then(|| self.here(method, path, range, body));
        }
        let what = path.strip_prefix("/api/")?;
        let b: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
        let id = b["id"].as_str().or(b["doc"]["id"].as_str()).unwrap_or("").to_string();
        let have = !id.is_empty() && self.store.has(&id);
        let here = || Some(self.here(method, path, range, body));
        match what {
            "state" => Some(said(self.state_with(peer))),
            "open" => {
                let fresh = b["take"] == json!(true);
                match self.take(peer, &id, fresh) {
                    // The result of a job is there. Showing the older text here as if it were the
                    // result would let the next edit overwrite it.
                    Err(e) if fresh && self.store.has(&id) => Some(said(Err(e))),
                    Err(e) if !self.store.has(&id) => (e == LOST).then(|| said(Err(e))),
                    _ => here(),
                }
            }
            "sound" if have => Some(said(self.sound_of(peer, &id))),
            "film" | "film-progress" if !have || !self.store.get(&id).is_ok_and(|d| Path::new(&d.src).is_file()) => None,
            _ if HERE.contains(&what) && have => here(),
            "film-stop" => {
                let _ = self.here(method, path, range, body);
                None
            }
            "delete" if !id.is_empty() => {
                // Also one that is being copied right now, or that was kept before a new pairing.
                // `carry` forgets it once the other laptop does not have it.
                let _ = self.local(|l| {
                    l.copies.remove(&id);
                    if !l.gone.contains(&id) {
                        l.gone.push(id.clone());
                    }
                });
                if have { here() } else { Some(said(Ok(json!({})))) }
            }
            "settings" => {
                let Ok(s) = serde_json::from_slice::<Settings>(body) else { return None };
                let _ = self.store.set_settings(&mixed(self.store.settings(), &s));
                let sent = self.ask_json(peer, "settings", &b).is_ok();
                let _ = self.local(|l| l.prefs_due = !sent);
                Some(said(Ok(json!({}))))
            }
            "template-info" if self.is_off() => here(),
            _ => None,
        }
    }
    pub fn is_off(&self) -> bool {
        self.keep.off.lock().unwrap().is_some()
    }

    /// The first page: what the other laptop has and what is kept here, in one list.
    fn state_with(self: &Arc<Self>, peer: &Peer) -> R<Value> {
        // It did not answer a moment ago: do not make the user wait for that again.
        let quick = self.keep.off.lock().unwrap().is_some_and(|t| t.elapsed().as_secs() < 6);
        let got = if quick { Err(LOST.to_string()) } else { self.look(peer) };
        let gone = self.copies(|l| l.gone.clone());
        let mut all = self.store.list();
        let mut s = match got {
            Ok((s, list)) => {
                all.extend(list.into_iter().filter(|m| !gone.contains(&m.id) && !self.store.has(&m.id)));
                s
            }
            Err(e) if e == LOST => {
                let mut s = self.state();
                s["offline"] = json!(peer.name);
                s["deep_blocked"] = json!(format!("{} does this, and it does not answer now.", peer.name));
                s
            }
            Err(e) => return Err(e),
        };
        all.sort_by_key(|m| std::cmp::Reverse(m.updated));
        s["recent"] = json!(all);
        s["local"] = self.lan_state(false);
        s["first"] = json!(false);
        s["mine"] = json!(crate::update::version());
        Ok(s)
    }
    fn look(&self, peer: &Peer) -> R<(Value, Vec<Meta>)> {
        let r = self.ask_json(peer, "state", &json!({}));
        {
            let mut off = self.keep.off.lock().unwrap();
            *off = match &r {
                Ok(_) => None,
                Err(_) => Some(Instant::now()),
            };
        }
        let s = r?;
        let list: Vec<Meta> = serde_json::from_value(s["recent"].clone()).map_err(|e| e.to_string())?;
        *self.keep.list.lock().unwrap() = list.clone();
        Ok((s, list))
    }

    /// Get a transcript from the other laptop, if it is not here yet or is newer there.
    fn take(self: &Arc<Self>, peer: &Peer, id: &str, fresh: bool) -> R<()> {
        let here = || self.store.list().iter().find(|m| m.id == id).map_or(0, |m| m.updated);
        let enough = || {
            if !self.store.has(id) || fresh {
                return false;
            }
            let Some(c) = self.copies(|l| l.copies.get(id).cloned()) else { return true };
            let there = self.keep.list.lock().unwrap().iter().find(|m| m.id == id).map_or(0, |m| m.updated);
            // Changes made here always win. A clock that was set back must not hide them.
            there <= c.there || here() != c.here || self.is_off()
        };
        // Before waiting: another one may be on its way from a laptop that just went off.
        if enough() {
            return Ok(());
        }
        let _one = self.keep.one.lock().unwrap_or_else(|e| e.into_inner());
        if enough() {
            return Ok(());
        }
        let before = here();
        let v = self.ask_json(peer, "open", &json!({"id": id}))?;
        if let Some(e) = v["error"].as_str() {
            return Err(e.into());
        }
        let mut d: Doc = serde_json::from_value(v).map_err(|e| e.to_string())?;
        if d.id != id {
            return Err("Unknown transcript".into());
        }
        let word = if d.word.is_some() { Some(self.ask_bytes(peer, "word-original", &json!({"id": id}))?) } else { None };
        // The recording itself never left this laptop.
        if let Some(p) = self.copies(|l| l.sent.get(&d.src).cloned()).filter(|p| Path::new(p).is_file()) {
            d.src = p;
        }
        // Deleted or changed here while it was on its way.
        if self.copies(|l| l.gone.iter().any(|g| g == id)) {
            return Err("Unknown transcript".into());
        }
        if !fresh && here() != before {
            return Ok(());
        }
        if let Some(w) = word {
            self.store.set_word(id, &w)?;
        }
        let there = d.updated;
        self.store.put(&mut d)?;
        self.local(|l| {
            l.copies.insert(id.into(), Copy { there, here: d.updated });
        })?;
        self.mirror(peer);
        Ok(())
    }
    /// The template and the marks are needed to write Word files here.
    pub fn mirror(&self, peer: &Peer) {
        if self.copies(|l| l.prefs_due) {
            return;
        }
        let Ok((s, _)) = self.look(peer) else { return };
        let Ok(s) = serde_json::from_value::<Settings>(s["settings"].clone()) else { return };
        if !s.template.is_empty() {
            match self.ask_bytes(peer, "template-bytes", &json!({})) {
                Ok(b) => {
                    let _ = self.store.set_template(&b);
                }
                Err(_) => return,
            }
        }
        let _ = self.store.set_settings(&mixed(self.store.settings(), &s));
    }

    /// The sound: kept here, or played from there while it is being copied.
    fn sound_of(self: &Arc<Self>, peer: &Peer, id: &str) -> R<Value> {
        let info = |a: &App| std::fs::read(a.sound(id, "json")).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok());
        if self.sound(id, "m4a").is_file() {
            if let Some(v) = info(self) {
                return Ok(v);
            }
        }
        if !self.is_off() {
            let v = self.ask_json(peer, "sound", &json!({"id": id}));
            match v {
                Ok(v) if v["error"].is_null() => {
                    let (a, peer, id, w) = (self.clone(), peer.clone(), id.to_string(), v.clone());
                    std::thread::spawn(move || a.copy_sound(&peer, &id, w));
                    return Ok(v);
                }
                Ok(v) if !Path::new(&self.store.get(id)?.src).is_file() => return Err(v["error"].as_str().unwrap_or("").into()),
                Err(e) if e != LOST => return Err(e),
                _ => {}
            }
        }
        let d = self.store.get(id)?;
        if !Path::new(&d.src).is_file() {
            return Err(format!("The sound of this transcript is still on {}. Connect it once, then it is kept here too. You can read and edit meanwhile.", peer.name));
        }
        self.sound_here(id, &d.src)
    }
    fn copy_sound(&self, peer: &Peer, id: &str, mut info: Value) {
        if !self.keep.sound.lock().unwrap().insert(id.into()) {
            return;
        }
        let part = self.sound(id, "m4a.copy");
        let r = (|| -> R<()> {
            let mut f = std::fs::File::create(&part).map_err(|e| e.to_string())?;
            let (mut at, mut all) = (0u64, 1u64);
            while at < all {
                let (a, b) = self.ask(peer, "GET", &format!("/sound/{id}"), Some(&format!("bytes={at}-")), &[])?;
                let n = a.head.iter().find(|h| h.0 == "Content-Range").and_then(|h| h.1.rsplit('/').next()?.parse().ok());
                all = n.filter(|_| a.status == 206 && !b.is_empty()).ok_or("The sound could not be copied.")?;
                std::io::Write::write_all(&mut f, &b).map_err(|e| e.to_string())?;
                at += b.len() as u64;
            }
            drop(f);
            info["src"] = json!(self.store.get(id)?.src);
            std::fs::write(self.sound(id, "json"), info.to_string()).map_err(|e| e.to_string())?;
            std::fs::rename(&part, self.sound(id, "m4a")).map_err(|e| e.to_string())
        })();
        if r.is_err() {
            let _ = std::fs::remove_file(&part);
        }
        self.keep.sound.lock().unwrap().remove(id);
    }

    /// Behind everything: fetch what was finished there, send back what was changed here.
    pub fn carry(self: &Arc<Self>) {
        let a = self.clone();
        std::thread::spawn(move || {
            let mut round = 0u32;
            loop {
                std::thread::sleep(Duration::from_secs(4));
                round = round.wrapping_add(1);
                let Some(peer) = a.server() else { continue };
                let due = a.changed();
                let (gone, prefs) = a.copies(|l| (l.gone.clone(), l.prefs_due));
                if due.is_empty() && gone.is_empty() && !prefs && round % 4 != 1 {
                    continue;
                }
                let Ok((s, list)) = a.look(&peer) else { continue };
                if prefs {
                    if let Ok(s) = serde_json::from_value::<Settings>(s["settings"].clone()) {
                        if a.ask_json(&peer, "settings", &json!(mixed(s, &a.store.settings()))).is_ok() {
                            let _ = a.local(|l| l.prefs_due = false);
                        }
                    }
                }
                for id in gone {
                    if !list.iter().any(|m| m.id == id) || a.ask_json(&peer, "delete", &json!({"id": id})).is_ok_and(|v| v["error"].is_null()) {
                        let _ = a.local(|l| l.gone.retain(|g| *g != id));
                    }
                }
                for id in due {
                    a.give_back(&peer, &id, list.iter().any(|m| m.id == id));
                }
                // Made from a recording that was sent from here.
                let gone = a.copies(|l| l.gone.clone());
                for m in list.iter().filter(|m| sent(&m.src) && !a.store.has(&m.id) && !gone.contains(&m.id)) {
                    if a.take(&peer, &m.id, false).is_err() {
                        break;
                    }
                }
                for m in a.store.list().iter().filter(|m| !a.sound(&m.id, "m4a").is_file() && a.copies(|l| l.copies.contains_key(&m.id))).take(8) {
                    let Ok(v) = a.ask_json(&peer, "sound", &json!({"id": m.id})) else { break };
                    if v["error"].is_null() {
                        a.copy_sound(&peer, &m.id, v);
                    }
                }
            }
        });
    }
    /// Changed here since the other laptop last got it, and not in the last moments.
    fn changed(&self) -> Vec<String> {
        let c = self.copies(|l| l.copies.clone());
        let now = crate::store::now();
        self.store.list().into_iter().filter(|m| c.get(&m.id).is_some_and(|c| m.updated != c.here) && now.abs_diff(m.updated) >= 3).map(|m| m.id).collect()
    }
    fn give_back(&self, peer: &Peer, id: &str, known: bool) {
        let Ok(d) = self.store.get(id) else { return };
        let Ok(r) = self.ask_json(peer, "save", &json!({"doc": d})) else { return };
        let _ = self.local(|l| match r["updated"].as_u64() {
            Some(there) => {
                l.copies.insert(id.into(), Copy { there, here: d.updated });
            }
            // It could not save it now. Try again later.
            None if known => {}
            // It was deleted there. This one is now the only copy.
            None => {
                l.copies.remove(id);
            }
        });
    }
}
/// What both laptops must know: how a transcript is written. What runs where stays as it is.
fn mixed(mut mine: Settings, s: &Settings) -> Settings {
    mine.template = s.template.clone();
    mine.plan = s.plan.clone();
    mine.houses = s.houses.clone();
    mine.house = s.house.clone();
    mine.uk = s.uk;
    mine.strict = s.strict;
    mine.theme = s.theme.clone();
    mine.language = s.language.clone();
    mine
}

#[cfg(test)]
#[path = "hard_keep.rs"]
mod hard;
