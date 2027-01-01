//! Adds the icon, version and manifest to Verbatim.exe.
use std::process::Command;
fn main() {
    println!("cargo:rerun-if-changed=res");
    println!("cargo:rerun-if-changed=ui");
    if std::env::var("CARGO_CFG_WINDOWS").is_err() {
        return;
    }
    let out = std::env::var("OUT_DIR").unwrap();
    let gnu = std::env::var("CARGO_CFG_TARGET_ENV").unwrap() == "gnu";
    let (tool, obj) = if gnu { ("windres", format!("{out}/app.o")) } else { ("rc.exe", format!("{out}/app.res")) };
    let cross = "x86_64-w64-mingw32-windres";
    let run = |t: &str| {
        let mut c = Command::new(t);
        c.current_dir("res");
        if gnu { c.args(["app.rc", "-O", "coff", "-o", &obj]) } else { c.args(["/nologo", "/fo", &obj, "app.rc"]) };
        c.status().map(|s| s.success()).unwrap_or(false)
    };
    if (gnu && run(cross)) || run(tool) {
        println!("cargo:rustc-link-arg-bins={obj}");
    } else {
        println!("cargo:warning=No resource compiler found: building without the icon.");
    }
}
