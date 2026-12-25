fn main() {
    assert!(std::process::Command::new("gcc")
        .args([
            "-O2",
            "-fPIC",
            "-I/usr/include/freetype2",
            "-c",
            "bridge.c",
            "-o"
        ])
        .arg(format!("{}/bridge.o", std::env::var("OUT_DIR").unwrap()))
        .status()
        .unwrap()
        .success());
    println!("cargo:rerun-if-changed=bridge.c");
    println!(
        "cargo:rustc-link-arg={}/bridge.o",
        std::env::var("OUT_DIR").unwrap()
    );
    for lib in ["X11.so.6", "Xext.so.6", "freetype.so.6"] {
        println!("cargo:rustc-link-arg=-l:lib{}", lib);
    }
}
