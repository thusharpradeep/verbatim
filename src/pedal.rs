//! USB foot pedals. Nothing about a model is built in: the user presses a pedal once and the app
//! remembers its signal. Pedals are read through Windows Raw Input, as buttons of any HID device.
//! Keyboards are never read here. A pedal that sends keys works through the page, like any key.
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq)]
pub struct Press {
    /// What names the button: maker, product and button number.
    pub id: String,
    pub down: bool,
}

/// Turns reports into presses. Keeps what every device last had pressed.
#[derive(Default)]
pub struct Reader {
    held: HashMap<u64, Vec<u32>>,
    /// Devices that never stop talking (lights, sensors) are not pedals.
    busy: HashMap<u64, (std::time::Duration, u32)>,
}
impl Reader {
    pub fn buttons(&mut self, device: u64, name: &str, mut now: Vec<u32>) -> Vec<Press> {
        now.sort();
        now.dedup();
        let old = self.held.insert(device, now.clone()).unwrap_or_default();
        let id = |b: &u32| format!("{name}:{b}");
        let up = old.iter().filter(|b| !now.contains(b)).map(|b| Press { id: id(b), down: false });
        let down = now.iter().filter(|b| !old.contains(b)).map(|b| Press { id: id(b), down: true });
        up.chain(down).collect()
    }
    /// True when a device sends more than 40 reports in a second.
    pub fn noisy(&mut self, device: u64, at: std::time::Duration) -> bool {
        let e = self.busy.entry(device).or_insert((at, 0));
        if at.saturating_sub(e.0).as_millis() > 1000 {
            *e = (at, 0);
        }
        e.1 += 1;
        e.1 > 40
    }
    pub fn gone(&mut self, device: u64, name: &str) -> Vec<Press> {
        self.buttons(device, name, vec![])
    }
}
/// Devices without declared buttons: every set bit is a button.
pub fn bits(report: &[u8]) -> Vec<u32> {
    report.iter().enumerate().flat_map(|(i, b)| (0..8).filter(move |k| b >> k & 1 == 1).map(move |k| (i * 8 + k) as u32)).collect()
}

#[cfg(windows)]
pub use win::listen;
#[cfg(windows)]
mod win {
    use super::*;
    use std::ffi::c_void;
    use std::sync::{Mutex, OnceLock};
    type P = *mut c_void;
    #[repr(C)]
    struct Want {
        page: u16,
        usage: u16,
        flags: u32,
        to: P,
    }
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Item {
        device: P,
        kind: u32,
    }
    #[repr(C)]
    struct Class {
        size: u32,
        style: u32,
        proc: unsafe extern "system" fn(P, u32, usize, isize) -> isize,
        a: i32,
        b: i32,
        inst: P,
        icon: P,
        cursor: P,
        back: P,
        menu: *const u16,
        name: *const u16,
        small: P,
    }
    #[repr(C)]
    struct Msg {
        h: P,
        m: u32,
        w: usize,
        l: isize,
        t: u32,
        x: i32,
        y: i32,
        r: u32,
    }
    #[link(name = "user32")]
    extern "system" {
        fn RegisterRawInputDevices(d: *const Want, n: u32, size: u32) -> i32;
        fn GetRawInputDeviceList(d: *mut Item, n: *mut u32, size: u32) -> u32;
        fn GetRawInputDeviceInfoW(d: P, what: u32, data: *mut c_void, n: *mut u32) -> u32;
        fn GetRawInputData(h: isize, what: u32, data: *mut c_void, n: *mut u32, head: u32) -> u32;
        fn RegisterClassExW(c: *const Class) -> u16;
        fn CreateWindowExW(ex: u32, class: *const u16, title: *const u16, style: u32, x: i32, y: i32, w: i32, h: i32, parent: P, menu: P, inst: P, param: P) -> P;
        fn DefWindowProcW(h: P, m: u32, w: usize, l: isize) -> isize;
        fn GetMessageW(m: *mut Msg, h: P, a: u32, b: u32) -> i32;
        fn SetTimer(h: P, id: usize, ms: u32, f: *const c_void) -> usize;
        fn DispatchMessageW(m: *const Msg) -> isize;
    }
    #[link(name = "hid")]
    extern "system" {
        fn HidP_MaxUsageListLength(kind: i32, page: u16, pre: *const c_void) -> u32;
        fn HidP_GetUsagesEx(kind: i32, link: u16, list: *mut [u16; 2], n: *mut u32, pre: *const c_void, report: *mut u8, len: u32) -> i32;
    }
    struct Dev {
        name: String,
        pre: Vec<u8>,
    }
    struct State {
        out: Box<dyn Fn(Press) + Send>,
        reader: Reader,
        devs: HashMap<u64, Dev>,
        known: Vec<usize>,
        began: std::time::Instant,
    }
    static STATE: OnceLock<Mutex<State>> = OnceLock::new();

    unsafe fn look(d: P, kind: u32) -> Option<(Dev, u16, u16)> {
        // RID_DEVICE_INFO: size, type, then maker, product, version and usage for HID devices.
        let mut info = [0u32; 8];
        info[0] = 32;
        let mut n = 32u32;
        if GetRawInputDeviceInfoW(d, 0x2000_000b, info.as_mut_ptr().cast(), &mut n) as i32 <= 0 {
            return None;
        }
        let (page, usage) = ((info[5] & 0xffff) as u16, (info[5] >> 16) as u16);
        // Touchpads, touch screens and sensors are never pedals.
        if kind != 2 || page == 0x0d || page == 0x20 || (page == 1 && (usage == 2 || usage == 6)) {
            return None;
        }
        let mut n = 0u32;
        GetRawInputDeviceInfoW(d, 0x2000_0005, std::ptr::null_mut(), &mut n);
        let mut pre = vec![0u8; n as usize];
        GetRawInputDeviceInfoW(d, 0x2000_0005, pre.as_mut_ptr().cast(), &mut n);
        Some((Dev { name: format!("{:04x}-{:04x}", info[2], info[3]), pre }, page, usage))
    }

    unsafe fn find(h: P) {
        let size = std::mem::size_of::<Item>() as u32;
        let mut n = 0u32;
        GetRawInputDeviceList(std::ptr::null_mut(), &mut n, size);
        let mut v = vec![Item { device: std::ptr::null_mut(), kind: 0 }; n as usize + 8];
        n = v.len() as u32;
        let got = GetRawInputDeviceList(v.as_mut_ptr(), &mut n, size);
        if got == u32::MAX {
            return;
        }
        let mut want = vec![];
        let mut devs = HashMap::new();
        for i in &v[..got as usize] {
            if let Some((d, page, usage)) = look(i.device, i.kind) {
                want.push((page, usage));
                devs.insert(i.device as u64, d);
            }
        }
        want.sort();
        want.dedup();
        // 0x100: also while another window is in front.
        let w: Vec<Want> = want.iter().map(|&(page, usage)| Want { page, usage, flags: 0x100, to: h }).collect();
        for x in &w {
            RegisterRawInputDevices(x, 1, std::mem::size_of::<Want>() as u32);
        }
        if let Some(s) = STATE.get() {
            let s = &mut *s.lock().unwrap();
            // A pedal pulled out while pressed must not stay pressed.
            for (k, d) in std::mem::replace(&mut s.devs, devs) {
                if !s.devs.contains_key(&k) {
                    for p in s.reader.gone(k, &d.name) {
                        (s.out)(p);
                    }
                }
            }
        }
    }
    /// Every device that is plugged in now, to notice a change.
    unsafe fn plugged() -> Vec<usize> {
        let size = std::mem::size_of::<Item>() as u32;
        let mut n = 0u32;
        GetRawInputDeviceList(std::ptr::null_mut(), &mut n, size);
        let mut v = vec![Item { device: std::ptr::null_mut(), kind: 0 }; n as usize + 8];
        n = v.len() as u32;
        let got = GetRawInputDeviceList(v.as_mut_ptr(), &mut n, size);
        let mut v: Vec<usize> = v.iter().take(if got == u32::MAX { 0 } else { got as usize }).map(|i| i.device as usize).collect();
        v.sort();
        v
    }

    unsafe fn input(l: isize) {
        let mut n = 0u32;
        GetRawInputData(l, 0x1000_0003, std::ptr::null_mut(), &mut n, 24);
        // Aligned for the header, which holds pointers.
        let mut b = vec![0u64; n as usize / 8 + 2];
        if GetRawInputData(l, 0x1000_0003, b.as_mut_ptr().cast(), &mut n, 24) == u32::MAX {
            return;
        }
        let raw = std::slice::from_raw_parts(b.as_ptr().cast::<u8>(), (n as usize).min(b.len() * 8));
        if raw.len() < 32 {
            return;
        }
        let device = b[1];
        let Some(s) = STATE.get() else { return };
        let mut s = s.lock().unwrap();
        let s = &mut *s;
        let Some(d) = s.devs.get(&device) else { return };
        let u32_at = |i: usize| u32::from_le_bytes([raw[i], raw[i + 1], raw[i + 2], raw[i + 3]]) as usize;
        let (size, count) = (u32_at(24), u32_at(28));
        for i in 0..count {
            let Some(r) = raw.get(32 + i * size..32 + (i + 1) * size) else { break };
            let pre = d.pre.as_ptr().cast();
            let max = if d.pre.is_empty() { 0 } else { HidP_MaxUsageListLength(0, 0, pre) };
            let now = if max > 0 {
                let mut list = vec![[0u16; 2]; max as usize];
                let mut n = max;
                let mut r = r.to_vec();
                if HidP_GetUsagesEx(0, 0, list.as_mut_ptr(), &mut n, pre, r.as_mut_ptr(), r.len() as u32) != 0x0011_0000 {
                    continue;
                }
                list[..n as usize].iter().map(|u| (u[1] as u32) << 16 | u[0] as u32).collect()
            } else if r.len() <= 9 {
                if s.reader.noisy(device, s.began.elapsed()) {
                    return;
                }
                // The first byte is the report number.
                bits(&r[1..])
            } else {
                continue;
            };
            for p in s.reader.buttons(device, &d.name, now) {
                (s.out)(p);
            }
        }
    }

    unsafe extern "system" fn window(h: P, m: u32, w: usize, l: isize) -> isize {
        match m {
            0x00ff => input(l),
            0x0113 => {
                let now = plugged();
                let s = STATE.get().map(|s| s.lock().unwrap().known != now);
                if s == Some(true) {
                    STATE.get().unwrap().lock().unwrap().known = now;
                    find(h);
                }
            }
            _ => {}
        }
        DefWindowProcW(h, m, w, l)
    }

    /// `out` gets every press, also while another window is in front.
    pub fn listen(out: impl Fn(Press) + Send + 'static) {
        if STATE.set(Mutex::new(State { out: Box::new(out), reader: Default::default(), devs: Default::default(), known: vec![], began: std::time::Instant::now() })).is_err() {
            return;
        }
        std::thread::spawn(|| unsafe {
            let name: Vec<u16> = "VerbatimPedal\0".encode_utf16().collect();
            let n = std::ptr::null_mut;
            let c = Class { size: std::mem::size_of::<Class>() as u32, style: 0, proc: window, a: 0, b: 0, inst: n(), icon: n(), cursor: n(), back: n(), menu: std::ptr::null(), name: name.as_ptr(), small: n() };
            RegisterClassExW(&c);
            // -3: a window for messages only, never shown.
            let h = CreateWindowExW(0, name.as_ptr(), name.as_ptr(), 0, 0, 0, 0, 0, -3isize as P, n(), n(), n());
            if h.is_null() {
                return;
            }
            SetTimer(h, 1, 1500, std::ptr::null());
            find(h);
            let mut m: Msg = std::mem::zeroed();
            while GetMessageW(&mut m, n(), 0, 0) > 0 {
                DispatchMessageW(&m);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn presses_and_releases() {
        let mut r = Reader::default();
        let p = |id: &str, down| Press { id: id.into(), down };
        // The usual three pedal bytes: 1, 2 and 4
        assert_eq!(r.buttons(1, "05f3-00ff", bits(&[2, 0])), [p("05f3-00ff:1", true)]);
        assert_eq!(r.buttons(1, "05f3-00ff", bits(&[2, 0])), []);
        assert_eq!(r.buttons(1, "05f3-00ff", bits(&[5, 0])), [p("05f3-00ff:1", false), p("05f3-00ff:0", true), p("05f3-00ff:2", true)]);
        assert_eq!(r.buttons(2, "x", vec![7]), [p("x:7", true)]);
        assert_eq!(r.gone(1, "05f3-00ff").len(), 2);
        let ms = std::time::Duration::from_millis;
        assert!((0..40).all(|i| !r.noisy(1, ms(i * 10))) && r.noisy(1, ms(405)) && !r.noisy(1, ms(2000)));
    }
}
