//! Checks the pedal reader and the network part as a Windows program, without the window.
#![allow(dead_code)]
#[path = "../src/link.rs"] mod link;
#[path = "../src/pedal.rs"] mod pedal;
fn main() {
    #[cfg(windows)]
    pedal::listen(|p| println!("{} {}", p.id, p.down));
    println!("raw {:?}", if_addrs::get_if_addrs());
    println!("addresses {:?}", link::mine());
    let (t, u) = link::host().unwrap();
    let h = std::thread::spawn(move || (0..40).for_each(|_| link::answer(&u, "PROBE")));
    let mut found = link::find(std::time::Duration::from_millis(700));
    println!("found {found:?}");
    if found.is_empty() { found.push(("self".into(), "127.0.0.1".parse().unwrap())) }
    let g = std::thread::spawn(move || loop {
        if let Ok((s, _)) = t.accept() {
            let _ = s.set_nonblocking(false);
            return link::greet(s, "PROBE", |_| None, || Some("123456".into())).is_ok();
        }
    });
    println!("paired {:?}", link::pair((found[0].1, link::PORT).into(), "123456", "ME").map(|p| p.name));
    println!("greeted {}", g.join().unwrap());
    std::thread::sleep(std::time::Duration::from_secs(3));
    drop(h);
}
