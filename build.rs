use std::process::Command;
fn main() {
    for lib in ["png16.so.16", "jpeg.so.62"] {
        println!("cargo:rustc-link-arg=-l:lib{lib}");
    }
    for f in ["codecs.h", "desktop.h"] {
        println!("cargo:rerun-if-changed={f}");
    }
    let obj = format!("{}/bridge.o", std::env::var("OUT_DIR").unwrap());
    println!("cargo:rustc-link-arg={obj}");
    let mut gcc = Command::new("gcc");
    let flags = Command::new("pkg-config")
        .args(["--cflags", "--libs", "x11", "xext", "freetype2"])
        .output()
        .ok()
        .filter(|o| o.status.success());
    if let Some(out) = flags {
        for flag in String::from_utf8_lossy(&out.stdout).split_whitespace() {
            if flag.starts_with("-l") || flag.starts_with("-L") {
                println!("cargo:rustc-link-arg={flag}")
            } else {
                gcc.arg(flag);
            }
        }
    } else {
        println!("cargo:warning=Usando bibliotecas de execução Linux e cabeçalhos locais");
        gcc.arg("-I/usr/include/freetype2");
        for lib in ["X11.so.6", "Xext.so.6", "freetype.so.6"] {
            println!("cargo:rustc-link-arg=-l:lib{lib}");
        }
    }

    assert!(gcc
        .args(["-Os", "-fPIC", "-c", "bridge.c", "-o", &obj])
        .status()
        .unwrap()
        .success());
    println!("cargo:rerun-if-changed=bridge.c");
    println!("cargo:rerun-if-env-changed=PKG_CONFIG_PATH");
}
