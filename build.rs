fn main() {
    let o = std::env::var("OUT_DIR").unwrap();
    let ok = std::process::Command::new("x86_64-w64-mingw32-windres").args(["assets/app.rc", "-O", "coff", "-o", &format!("{o}/app.o")]).status().map(|s| s.success()).unwrap_or(false);
    assert!(ok, "windres failed");
    println!("cargo:rustc-link-arg={o}/app.o");
    println!("cargo:rerun-if-changed=assets");
}
