fn main() {
    let root = std::path::PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap());
    println!(
        "cargo:rustc-link-arg={}",
        root.join("exports.def").display()
    );
    println!("cargo:rerun-if-changed=exports.def");
    if let Some(icon) = std::env::var_os("SHRINKER_ICON_OBJECT") {
        println!(
            "cargo:rustc-link-arg={}",
            std::path::Path::new(&icon).display()
        );
    }
    println!("cargo:rerun-if-env-changed=SHRINKER_ICON_OBJECT");
}
