use std::{env, path::PathBuf, process::Command};
fn main() {
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("ui.o");
    assert!(Command::new("windres")
        .args(["-i", "ui/window.rc", "-O", "coff", "-o"])
        .arg(&out)
        .status()
        .unwrap()
        .success());
    println!("cargo:rustc-link-arg={}", out.display());
    println!("cargo:rerun-if-changed=ui/window.rc");
    println!("cargo:rerun-if-changed=assets/shrinker-v.ico");
}
