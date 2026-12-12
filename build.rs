use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=AtlasChonker.ico");
    println!("cargo:rerun-if-env-changed=RC");
    println!("cargo:rerun-if-env-changed=PATH");
    let target = env::var("TARGET").unwrap_or_default();
    if !target.contains("windows-msvc") {
        return;
    }
    let sdk_arch = if target.starts_with("aarch64") {
        "arm64"
    } else if target.starts_with("i686") {
        "x86"
    } else {
        "x64"
    };
    let rc = env::var_os("RC")
        .map(PathBuf::from)
        .filter(|path| path.is_file())
        .or_else(|| {
            let program_files = env::var_os("ProgramFiles(x86)")?;
            let path = PathBuf::from(program_files)
                .join("Windows Kits")
                .join("10")
                .join("bin")
                .join(sdk_arch)
                .join("rc.exe");
            path.is_file().then_some(path)
        })
        .or_else(|| {
            let search = env::var_os("PATH")?;
            env::split_paths(&search)
                .map(|folder| folder.join("rc.exe"))
                .find(|path| path.is_file())
        });
    let Some(rc) = rc else {
        println!("cargo:warning=Windows resource compiler unavailable; executable icon skipped");
        return;
    };
    let output = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo OUT_DIR"));
    let icon = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("Cargo manifest directory"))
        .join("AtlasChonker.ico");
    let icon_path = icon.to_string_lossy().replace('\\', "/");
    let script = output.join("atlas-icon.rc");
    let resource = output.join("atlas-icon.res");
    fs::write(&script, format!("1 ICON \"{icon_path}\"\n")).expect("write icon resource script");
    let status = Command::new(rc)
        .arg("/nologo")
        .arg(format!("/fo{}", resource.display()))
        .arg(&script)
        .status()
        .expect("run Windows resource compiler");
    assert!(status.success(), "Windows icon resource compilation failed");
    println!("cargo:rustc-link-arg-bins={}", resource.display());
}
