use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=assets/vanta.ico");
    println!("cargo:rerun-if-changed=assets/vanta.rc");
    let sdk = PathBuf::from(env::var_os("ProgramFiles(x86)").unwrap()).join("Windows Kits/10/bin");
    let rc = std::fs::read_dir(sdk)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path().join("x64/rc.exe"))
        .filter(|p| p.is_file())
        .max()
        .unwrap_or_else(|| "rc.exe".into());
    let dir = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    for file in ["vanta.ico", "vanta.rc"] {
        std::fs::copy(PathBuf::from("assets").join(file), dir.join(file)).unwrap();
    }
    let run = Command::new(rc)
        .current_dir(&dir)
        .args(["/nologo", "/fo", "vanta.res", "vanta.rc"])
        .status()
        .expect("Install Windows 10/11 SDK");
    assert!(run.success(), "rc.exe failed");
    println!("cargo:rustc-link-arg={}", dir.join("vanta.res").display());
}
