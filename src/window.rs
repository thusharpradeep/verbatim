//! The Windows window: Edge WebView2 showing the built-in interface. No network pages, ever.
use crate::app::{App, Shell};
use crate::media::EXT;
use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tao::dpi::{LogicalSize, PhysicalSize};
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::platform::windows::{IconExtWindows, WindowExtWindows};
use tao::window::{Icon, ProgressBarState, ProgressState, WindowBuilder};
use wry::http::{header, Request, Response};
use wry::{DragDropEvent, WebContext, WebViewBuilder};

#[link(name = "user32")]
extern "system" {
    fn MessageBoxW(h: *mut c_void, t: *const u16, c: *const u16, f: u32) -> i32;
    fn FindWindowW(c: *const u16, t: *const u16) -> *mut c_void;
    fn SetForegroundWindow(h: *mut c_void) -> i32;
    fn ShowWindow(h: *mut c_void, n: i32) -> i32;
}
#[link(name = "kernel32")]
extern "system" {
    fn CreateMutexW(a: *const c_void, o: i32, n: *const u16) -> *mut c_void;
    fn GetLastError() -> u32;
    fn SetThreadExecutionState(f: u32) -> u32;
}
#[link(name = "shell32")]
extern "system" {
    fn ShellExecuteW(h: *mut c_void, op: *const u16, f: *const u16, p: *const u16, d: *const u16, s: i32) -> isize;
}
fn wide(s: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain([0]).collect()
}
pub fn alert(msg: &str) {
    unsafe { MessageBoxW(std::ptr::null_mut(), wide(msg).as_ptr(), wide("Verbatim").as_ptr(), 0x30) };
}

struct Owner(isize);
impl raw_window_handle::HasWindowHandle for Owner {
    fn window_handle(&self) -> Result<raw_window_handle::WindowHandle<'_>, raw_window_handle::HandleError> {
        let h = raw_window_handle::Win32WindowHandle::new(std::num::NonZeroIsize::new(self.0).ok_or(raw_window_handle::HandleError::Unavailable)?);
        Ok(unsafe { raw_window_handle::WindowHandle::borrow_raw(h.into()) })
    }
}
impl raw_window_handle::HasDisplayHandle for Owner {
    fn display_handle(&self) -> Result<raw_window_handle::DisplayHandle<'_>, raw_window_handle::HandleError> {
        Ok(raw_window_handle::DisplayHandle::windows())
    }
}

struct Win(isize);
impl Shell for Win {
    fn pick(&self, word: bool) -> Option<PathBuf> {
        if word {
            return rfd::FileDialog::new().set_parent(&Owner(self.0)).set_title("Choose the transcript or template").add_filter("Word or text file", &["docx", "doc", "txt"]).pick_file();
        }
        rfd::FileDialog::new().set_parent(&Owner(self.0)).set_title("Choose a recording").add_filter("Audio and video", EXT).add_filter("All files", &["*"]).pick_file()
    }
    fn pick_list(&self) -> Option<PathBuf> {
        let mut f = rfd::FileDialog::new().set_parent(&Owner(self.0)).set_title("Choose Word's list of shortcuts").add_filter("Word shortcuts (Normal.dotm, MSO1033.acl)", &["dotm", "dotx", "acl"]);
        // Windows hides this folder, so the window begins there.
        if let Some(d) = std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join("Microsoft")) {
            f = f.set_directory(["Office", "Templates"].iter().map(|n| d.join(n)).find(|d| std::fs::read_dir(d).is_ok_and(|l| l.flatten().any(|f| f.path().extension().is_some_and(|e| e.eq_ignore_ascii_case("acl") || e.eq_ignore_ascii_case("dotm"))))).unwrap_or(d));
        }
        f.pick_file()
    }
    fn save_as(&self, name: &str, ext: &str) -> Option<PathBuf> {
        let kind = match ext { "docx" => "Word document", "srt" => "Subtitles", _ => "Plain text" };
        rfd::FileDialog::new().set_parent(&Owner(self.0)).set_title("Save transcript").set_file_name(name).add_filter(kind, &[ext]).save_file()
    }
    fn open_url(&self, url: &str) {
        let n = std::ptr::null();
        unsafe { ShellExecuteW(std::ptr::null_mut(), wide("open").as_ptr(), wide(url).as_ptr(), n, n, 1) };
    }
    fn reveal(&self, p: &Path) {
        let args = wide(format!("/select,\"{}\"", p.display()));
        unsafe { ShellExecuteW(std::ptr::null_mut(), wide("open").as_ptr(), wide("explorer.exe").as_ptr(), args.as_ptr(), std::ptr::null(), 1) };
    }
    fn awake(&self, on: bool) {
        unsafe { SetThreadExecutionState(if on { 0x8000_0001 } else { 0x8000_0000 }) };
    }
    /// One firewall rule for this program only, and only for the local network. Windows asks the user.
    fn admit(&self) -> Result<(), String> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let rule = format!("Verbatim {}", &crate::store::mix("rule", exe.to_string_lossy().as_bytes())[..8]);
        let there = || crate::media::quiet(std::process::Command::new("netsh").args(["advfirewall", "firewall", "show", "rule"]).arg(format!("name={rule}"))).output().is_ok_and(|o| o.status.success());
        if there() {
            return Ok(());
        }
        let args = wide(format!("advfirewall firewall add rule name=\"{rule}\" dir=in action=allow program=\"{}\" remoteip=localsubnet profile=any", exe.display()));
        let r = unsafe { ShellExecuteW(self.0 as *mut c_void, wide("runas").as_ptr(), wide("netsh.exe").as_ptr(), args.as_ptr(), std::ptr::null(), 0) };
        if r > 32 {
            for _ in 0..30 {
                std::thread::sleep(std::time::Duration::from_millis(200));
                if there() {
                    return Ok(());
                }
            }
        }
        Err("Windows did not allow it, so the other laptop could not connect. Try again and choose Yes when Windows asks.".into())
    }
}

enum Ui {
    Js(String),
    Bar(Option<i64>),
}

pub fn run(home: PathBuf, data: PathBuf) {
    unsafe {
        CreateMutexW(std::ptr::null(), 1, wide("VerbatimStudio-single").as_ptr());
        if GetLastError() == 183 {
            let h = FindWindowW(std::ptr::null(), wide("Verbatim").as_ptr());
            if !h.is_null() {
                ShowWindow(h, 9);
                SetForegroundWindow(h);
            }
            return;
        }
    }
    if crate::update::at_start(&home, &data) {
        return;
    }
    let el = EventLoopBuilder::<Ui>::with_user_event().build();
    let mut wb = WindowBuilder::new().with_title("Verbatim").with_inner_size(LogicalSize::new(1240.0, 820.0)).with_min_inner_size(LogicalSize::new(860.0, 600.0)).with_visible(false);
    if let Ok(i) = Icon::from_resource(1, Some(PhysicalSize::new(32, 32))) {
        wb = wb.with_window_icon(Some(i));
    }
    let win = wb.build(&el).expect("window");
    let app: Arc<App> = App::new(home, data.clone(), Box::new(Win(win.hwnd() as isize)));
    let tx = Mutex::new(el.create_proxy());
    crate::pedal::listen(move |p| {
        let _ = tx.lock().unwrap().send_event(Ui::Js(format!("window.pedal({},{})", serde_json::json!(p.id), p.down)));
    });
    let mut ctx = WebContext::new(Some(data.join("view")));
    let (a, tx) = (app.clone(), el.create_proxy());
    let view = WebViewBuilder::new_with_web_context(&mut ctx)
        .with_asynchronous_custom_protocol("verbatim".into(), move |_, q: Request<Vec<u8>>, done| {
            let a = a.clone();
            std::thread::spawn(move || {
                let range = q.headers().get(header::RANGE).and_then(|v| v.to_str().ok()).map(String::from);
                let r = a.handle(q.method().as_str(), q.uri().path(), range.as_deref(), q.body());
                let mut b = Response::builder().status(r.status).header(header::CONTENT_TYPE, r.kind).header(header::CACHE_CONTROL, "no-store");
                for (k, v) in r.headers {
                    b = b.header(k, v)
                }
                done.respond(b.body(r.body).unwrap());
            });
        })
        .with_drag_drop_handler(move |e| {
            let js = match e {
                DragDropEvent::Enter { .. } => "window.dragging(true)".to_string(),
                DragDropEvent::Drop { paths, .. } => format!("window.dropped({})", serde_json::json!(paths.iter().map(|p| p.to_string_lossy()).collect::<Vec<_>>())),
                DragDropEvent::Leave => "window.dragging(false)".to_string(),
                _ => return true,
            };
            let _ = tx.send_event(Ui::Js(js));
            true
        })
        .with_navigation_handler(|u| u.starts_with("http://verbatim.localhost") || u.starts_with("verbatim://"))
        .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
        .with_devtools(false)
        .with_url("verbatim://localhost/")
        .build(&win);
    let view = match view {
        Ok(v) => v,
        Err(e) => {
            alert(&format!("Verbatim needs Microsoft Edge WebView2, which comes with Windows 11. Install it from Microsoft, then open Verbatim again.\n\n{e}"));
            return;
        }
    };
    win.set_visible(true);
    // Show the work on the taskbar icon too, for when the window is not in front.
    let (a, tx) = (app.clone(), el.create_proxy());
    std::thread::spawn(move || {
        let mut last = None;
        loop {
            std::thread::sleep(std::time::Duration::from_millis(900));
            let now = a.bar();
            if now != last && tx.send_event(Ui::Bar(now)).is_err() {
                return;
            }
            last = now;
        }
    });
    el.run(move |ev, _, flow| {
        *flow = ControlFlow::Wait;
        match ev {
            Event::UserEvent(Ui::Js(s)) => {
                let _ = view.evaluate_script(&s);
            }
            Event::UserEvent(Ui::Bar(p)) => {
                let (state, progress) = match p {
                    None => (ProgressState::None, 0),
                    Some(p) if p < 0 => (ProgressState::Indeterminate, 0),
                    Some(p) => (ProgressState::Normal, p.clamp(1, 100) as u64),
                };
                win.set_progress_bar(ProgressBarState { state: Some(state), progress: Some(progress), desktop_filename: None });
            }
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => {
                app.close();
                *flow = ControlFlow::Exit;
            }
            _ => {}
        }
    });
}
