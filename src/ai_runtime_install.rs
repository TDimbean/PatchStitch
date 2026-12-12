use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

fn cancelled(cancel: &AtomicBool) -> Result<(), String> {
    if cancel.load(Ordering::Relaxed) {
        Err("AI runtime installation cancelled.".into())
    } else {
        Ok(())
    }
}

fn extract_python(archive: &Path, runtime: &Path, cancel: &AtomicBool) -> Result<PathBuf, String> {
    let python = runtime.join("python");
    let executable = if cfg!(windows) {
        python.join("python.exe")
    } else {
        python.join("bin/python3")
    };
    cancelled(cancel)?;
    let stage = runtime.join("python-extract-part");
    if stage.exists() {
        fs::remove_dir_all(&stage).map_err(|error| error.to_string())?;
    }
    fs::create_dir_all(&stage).map_err(|error| error.to_string())?;
    let result = (|| {
        let file = File::open(archive).map_err(|error| error.to_string())?;
        let decoder = flate2::read::GzDecoder::new(file);
        tar::Archive::new(decoder)
            .unpack(&stage)
            .map_err(|error| format!("Cannot extract verified Python archive: {error}"))?;
        cancelled(cancel)?;
        let staged = stage.join("python");
        let staged_executable = if cfg!(windows) {
            staged.join("python.exe")
        } else {
            staged.join("bin/python3")
        };
        if !staged_executable.is_file() {
            return Err("Verified Python archive lacks its expected executable.".into());
        }
        let backup = runtime.join("python-previous");
        if backup.exists() {
            if python.exists() {
                fs::remove_dir_all(&backup).map_err(|error| error.to_string())?;
            } else {
                fs::rename(&backup, &python).map_err(|error| error.to_string())?;
            }
        }
        let had_previous = python.exists();
        if had_previous {
            fs::rename(&python, &backup)
                .map_err(|error| format!("Cannot stage previous Python runtime: {error}"))?;
        }
        if let Err(error) = fs::rename(staged, &python) {
            if had_previous {
                let _ = fs::rename(&backup, &python);
            }
            return Err(format!("Cannot install isolated Python: {error}"));
        }
        if had_previous {
            let _ = fs::remove_dir_all(&backup);
        }
        Ok(executable)
    })();
    let _ = fs::remove_dir_all(&stage);
    result
}

fn extract_uv(archive: &Path, runtime: &Path, cancel: &AtomicBool) -> Result<PathBuf, String> {
    let executable = runtime.join(if cfg!(windows) { "uv.exe" } else { "uv" });
    cancelled(cancel)?;
    let part = runtime.join(if cfg!(windows) {
        "uv.exe.part"
    } else {
        "uv.part"
    });
    let result = (|| {
        let mut output = File::create(&part).map_err(|error| error.to_string())?;
        if cfg!(windows) {
            let file = File::open(archive).map_err(|error| error.to_string())?;
            let mut zip = zip::ZipArchive::new(file).map_err(|error| error.to_string())?;
            let mut found = false;
            for index in 0..zip.len() {
                let mut entry = zip.by_index(index).map_err(|error| error.to_string())?;
                if entry
                    .enclosed_name()
                    .is_some_and(|path| path.file_name().is_some_and(|name| name == "uv.exe"))
                    && entry.is_file()
                {
                    std::io::copy(&mut entry, &mut output).map_err(|error| error.to_string())?;
                    found = true;
                    break;
                }
            }
            if !found {
                return Err("Verified uv archive lacks uv.exe.".into());
            }
        } else {
            let file = File::open(archive).map_err(|error| error.to_string())?;
            let decoder = flate2::read::GzDecoder::new(file);
            let mut tar = tar::Archive::new(decoder);
            let mut found = false;
            for entry in tar.entries().map_err(|error| error.to_string())? {
                let mut entry = entry.map_err(|error| error.to_string())?;
                let path = entry.path().map_err(|error| error.to_string())?;
                if entry.header().entry_type().is_file()
                    && path.file_name().is_some_and(|name| name == "uv")
                {
                    std::io::copy(&mut entry, &mut output).map_err(|error| error.to_string())?;
                    found = true;
                    break;
                }
            }
            if !found {
                return Err("Verified uv archive lacks uv.".into());
            }
        }
        output.sync_all().map_err(|error| error.to_string())?;
        cancelled(cancel)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&part, fs::Permissions::from_mode(0o755))
                .map_err(|error| error.to_string())?;
        }
        let backup = runtime.join(if cfg!(windows) {
            "uv.exe.previous"
        } else {
            "uv.previous"
        });
        if backup.exists() {
            if executable.exists() {
                fs::remove_file(&backup).map_err(|error| error.to_string())?;
            } else {
                fs::rename(&backup, &executable).map_err(|error| error.to_string())?;
            }
        }
        let had_previous = executable.exists();
        if had_previous {
            fs::rename(&executable, &backup)
                .map_err(|error| format!("Cannot stage previous uv: {error}"))?;
        }
        if let Err(error) = fs::rename(&part, &executable) {
            if had_previous {
                let _ = fs::rename(&backup, &executable);
            }
            return Err(format!("Cannot install verified uv: {error}"));
        }
        if had_previous {
            let _ = fs::remove_file(&backup);
        }
        Ok(executable)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&part);
    }
    result
}

fn run_sync(uv: &Path, python: &Path, runtime: &Path, cancel: &AtomicBool) -> Result<(), String> {
    cancelled(cancel)?;
    let project = runtime.join("project");
    fs::create_dir_all(&project).map_err(|error| error.to_string())?;
    fs::write(
        project.join("pyproject.toml"),
        include_bytes!("../ai/runtime/pyproject.toml"),
    )
    .map_err(|error| error.to_string())?;
    fs::write(
        project.join("uv.lock"),
        include_bytes!("../ai/runtime/uv.lock"),
    )
    .map_err(|error| error.to_string())?;
    let vendor = project.join("vendor");
    fs::create_dir_all(&vendor).map_err(|error| error.to_string())?;
    crate::ai_integrity::stage_wheel(&vendor.join("kandinsky_image_sr-1.1.3-py3-none-any.whl"))?;
    let cache = crate::ai_integrity::managed_root()?.join("cache");
    fs::create_dir_all(&cache).map_err(|error| error.to_string())?;
    let log_path = runtime.join("install.log");
    let log = File::create(&log_path).map_err(|error| error.to_string())?;
    let mut command = Command::new(uv);
    command
        .args([
            "sync",
            "--frozen",
            "--no-config",
            "--no-build",
            "--system-certs",
            "--no-python-downloads",
            "--project",
        ])
        .arg(&project)
        .arg("--python")
        .arg(python)
        .current_dir(&project)
        .env("UV_NO_CONFIG", "1")
        .env("UV_PYTHON_DOWNLOADS", "never")
        .env("UV_CACHE_DIR", &cache)
        .env("UV_PROJECT_ENVIRONMENT", runtime.join("venv"))
        .env("PYTHONNOUSERSITE", "1")
        .env_remove("PYTHONPATH")
        .env_remove("VIRTUAL_ENV")
        .stdin(Stdio::null())
        .stdout(Stdio::from(
            log.try_clone().map_err(|error| error.to_string())?,
        ))
        .stderr(Stdio::from(log));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let mut child = command
        .spawn()
        .map_err(|error| format!("Cannot start verified uv: {error}"))?;
    loop {
        if cancel.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            return Err("AI runtime installation cancelled.".into());
        }
        if let Some(status) = child.try_wait().map_err(|error| error.to_string())? {
            if status.success() {
                return Ok(());
            }
            let log = fs::read_to_string(&log_path).unwrap_or_default();
            let tail = log
                .chars()
                .rev()
                .take(4000)
                .collect::<String>()
                .chars()
                .rev()
                .collect::<String>();
            return Err(format!(
                "Isolated AI package installation failed ({status}): {tail}"
            ));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

pub fn install(cancel: &AtomicBool, mut progress: impl FnMut(String)) -> Result<PathBuf, String> {
    let archives =
        crate::ai_integrity::download_runtime_archives(cancel, |file, received, total| {
            progress(format!(
                "{file}: {:.1} / {:.1} MiB",
                received as f64 / 1_048_576.0,
                total as f64 / 1_048_576.0
            ));
        })?;
    let runtime = crate::ai_integrity::managed_root()?.join("runtime");
    fs::create_dir_all(&runtime).map_err(|error| error.to_string())?;
    progress("Extracting pinned Python 3.12.14…".into());
    let python = extract_python(&archives.python, &runtime, cancel)?;
    progress("Extracting pinned uv 0.12.9…".into());
    let uv = extract_uv(&archives.uv, &runtime, cancel)?;
    progress("Installing pinned PyTorch/CUDA and Kandinsky packages…".into());
    run_sync(&uv, &python, &runtime, cancel)?;
    let venv_python = if cfg!(windows) {
        runtime.join("venv/Scripts/python.exe")
    } else {
        runtime.join("venv/bin/python")
    };
    if !venv_python.is_file() {
        return Err("uv completed without creating the isolated Python environment.".into());
    }
    Ok(venv_python)
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn verified_official_archives_extract_expected_executables() {
        let Some(assets) = std::env::var_os("ATLAS_AI_TEST_RUNTIME_ARCHIVES") else {
            return;
        };
        let assets = PathBuf::from(assets);
        let root =
            std::env::temp_dir().join(format!("atlas-runtime-archive-test-{}", std::process::id()));
        if root.exists() {
            fs::remove_dir_all(&root).unwrap();
        }
        fs::create_dir(&root).unwrap();
        let cancel = AtomicBool::new(false);
        let python = extract_python(&assets.join("python.tar.gz"), &root, &cancel).unwrap();
        let uv = extract_uv(&assets.join("uv.zip"), &root, &cancel).unwrap();
        assert_eq!(
            Command::new(&python)
                .arg("-I")
                .arg("--version")
                .output()
                .unwrap()
                .status
                .code(),
            Some(0)
        );
        fs::write(&uv, b"corrupt").unwrap();
        extract_uv(&assets.join("uv.zip"), &root, &cancel).unwrap();
        assert_eq!(
            Command::new(&uv)
                .arg("--version")
                .output()
                .unwrap()
                .status
                .code(),
            Some(0)
        );
        fs::remove_dir_all(root).unwrap();
    }
}
