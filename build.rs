fn main() {
    let o = std::env::var("OUT_DIR").unwrap();
    let ok = std::process::Command::new("x86_64-w64-mingw32-windres").args(["assets/app.rc", "-O", "coff", "-o", &format!("{o}/app.o")]).status().map(|s| s.success()).unwrap_or(false);
    assert!(ok, "windres failed");
    println!("cargo:rustc-link-arg={o}/app.o");
    println!("cargo:rerun-if-changed=assets");
    // whisper.cpp for voice typing (tools/build_whisper.sh); without it the build still works and says so at run time
    for n in ["wcli-avx2.z", "wcli-base.z"] {
        let src = format!("target/whisper/{n}");
        let b = std::fs::read(&src).unwrap_or_default();
        std::fs::write(format!("{o}/{n}"), b).unwrap();
        println!("cargo:rerun-if-changed={src}");
    }
}
