//! Test server: the same app over http://127.0.0.1:7878, driven by a normal browser.
use crate::app::{App, Shell};
use std::path::{Path, PathBuf};
struct Dev;
impl Shell for Dev {
    fn pick(&self, word: bool) -> Option<PathBuf> {
        std::env::var_os(if word { "VERBATIM_WORD" } else { "VERBATIM_PICK" }).map(PathBuf::from)
    }
    fn pick_list(&self) -> Option<PathBuf> {
        std::env::var_os("VERBATIM_LIST").map(PathBuf::from)
    }
    fn save_as(&self, name: &str, _: &str) -> Option<PathBuf> {
        Some(PathBuf::from(std::env::var_os("VERBATIM_OUT")?).join(name))
    }
    fn open_url(&self, u: &str) {
        println!("open {u}")
    }
    fn reveal(&self, p: &Path) {
        println!("reveal {}", p.display())
    }
    fn awake(&self, _: bool) {}
    fn admit(&self) -> Result<(), String> {
        Ok(())
    }
}
pub fn run(home: PathBuf, data: PathBuf) {
    let app = App::new(home, data, Box::new(Dev));
    let srv = tiny_http::Server::http(format!("127.0.0.1:{}", std::env::var("VERBATIM_PORT").unwrap_or("7878".into()))).unwrap();
    println!("ready");
    for mut q in srv.incoming_requests() {
        let app = app.clone();
        std::thread::spawn(move || {
            let mut b = vec![];
            let _ = q.as_reader().read_to_end(&mut b);
            let range = q.headers().iter().find(|h| h.field.equiv("Range")).map(|h| h.value.to_string());
            let r = app.handle(q.method().as_str(), q.url(), range.as_deref(), &b);
            let mut o = tiny_http::Response::from_data(r.body).with_status_code(r.status);
            let mut add = |k: &str, v: &str| o.add_header(tiny_http::Header::from_bytes(k, v).unwrap());
            add("Content-Type", r.kind);
            r.headers.iter().for_each(|(k, v)| add(k, v));
            let _ = q.respond(o);
        });
    }
}
