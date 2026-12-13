//! Agent-driven testing session isolation (Constitution/GUI_Testing.md §4).
//!
//! Entirely feature-gated: the `agent-testing` Cargo feature. Production
//! builds contain none of this code.
//!
//! A session is a directory owned by one harness run:
//! - ownership marker `PATCHSTITCH_AGENT_SESSION.json` written at start
//! - app data redirected there via APPDATA/XDG_CONFIG_HOME/TEMP/TMP envs
//! - teardown refuses any directory whose marker is missing or foreign
//! - validation refuses roots, system dirs, home roots, and reparse points

use std::fs;
use std::path::{Component, Path, PathBuf};

pub const MARKER_FILE: &str = "PATCHSTITCH_AGENT_SESSION.json";
pub const SESSION_DIR_ENV: &str = "PATCHSTITCH_TEST_SESSION_DIR";

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub struct Marker {
    pub session_id: String,
    pub pid: u32,
    pub started_unix: u64,
}

/// Refuse cleanup/creation against targets that must never be touched.
pub fn is_unsafe_target(path: &Path) -> bool {
    let Ok(abs) = absolute_lexical(path) else {
        return true;
    };
    let abs = normalize(abs);
    let text = abs.to_string_lossy().to_lowercase().replace('/', "\\");
    let segs: Vec<&str> = text.split('\\').filter(|s| !s.is_empty()).collect();
    // Drive root ("c:"), unix root, or single-segment roots ("usr", "etc").
    if segs.len() < 2 {
        return true;
    }
    const HARD_ROOTS: &[&str] = &[
        "windows",
        "system32",
        "program files",
        "program files (x86)",
        "programdata",
        "etc",
        "usr",
        "bin",
        "var",
        "root",
        "boot",
        "syswow64",
    ];
    if segs.iter().any(|s| HARD_ROOTS.contains(s)) {
        return true;
    }
    // Skip a drive prefix ("c:") when looking at the first real segment.
    let base = usize::from(segs[0].ends_with(':'));
    match segs.get(base) {
        // C:\Users and C:\Users\<name> (home roots) refused; deeper user
        // scratch (e.g. %TEMP% trees) stays usable.
        Some(&"users") => return segs.len() <= 3,
        // /home and /home/<user> refused.
        Some(&"home") => return segs.len() <= 2,
        _ => {
            let _ = base;
        }
    }
    false
}

fn absolute_lexical(path: &Path) -> std::io::Result<PathBuf> {
    if path.is_absolute() {
        Ok(path.to_path_buf())
    } else {
        Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "relative path rejected",
        ))
    }
}

fn normalize(p: PathBuf) -> PathBuf {
    // Purely lexical cleanup; no symlink traversal here.
    PathBuf::from(p.to_string_lossy().replace('/', "\\"))
}

/// Reject the target itself when it is a symlink/reparse point (including
/// Windows junctions, which `is_symlink()` may not flag). Ancestor junctions
/// are tolerated (deletion never follows them); canonical-path comparison
/// produced false positives under sandboxed temp trees.
pub fn reject_reparse(path: &Path) -> std::io::Result<()> {
    let meta = fs::symlink_metadata(path)?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
        if meta.file_type().is_symlink()
            || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
        {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!(
                    "path is a reparse point/symlink/junction: {}",
                    path.display()
                ),
            ));
        }
    }
    #[cfg(not(windows))]
    if meta.file_type().is_symlink() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("path is a symlink: {}", path.display()),
        ));
    }
    Ok(())
}

/// Validate a candidate session directory. `create` also requires it be
/// absent-or-empty-or-owned, and creates it (never into an unsafe target).
pub fn validate_session_dir(path: &Path, create: bool) -> Result<(), String> {
    if is_unsafe_target(path) {
        return Err(format!("unsafe session target refused: {}", path.display()));
    }
    for c in path.components() {
        if matches!(c, Component::ParentDir) {
            return Err("session target must not contain parent-dir components".into());
        }
    }
    if !path.is_absolute() {
        return Err("session target must be absolute".into());
    }
    if create {
        if path.exists() {
            let meta = fs::metadata(path).map_err(|e| e.to_string())?;
            if !meta.is_dir() {
                return Err("session target exists but is not a directory".into());
            }
            reject_reparse(path).map_err(|e| e.to_string())?;
            let mut entries = fs::read_dir(path).map_err(|e| e.to_string())?;
            if entries.next().is_some() && read_marker(path).is_err() {
                return Err("directory not empty and carries no agent marker; refusing".into());
            }
        } else {
            fs::create_dir_all(path).map_err(|e| format!("create failed: {e}"))?;
            reject_reparse(path).map_err(|e| e.to_string())?;
        }
    } else if path.exists() {
        reject_reparse(path).map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn write_marker(dir: &Path, marker: &Marker) -> std::io::Result<()> {
    let json = serde_json::to_string(marker).map_err(|e| std::io::Error::other(e.to_string()))?;
    fs::write(dir.join(MARKER_FILE), json)
}

pub fn read_marker(dir: &Path) -> Result<Marker, String> {
    let raw = fs::read_to_string(dir.join(MARKER_FILE))
        .map_err(|e| format!("no agent marker ({}): {e}", dir.display()))?;
    serde_json::from_str(&raw).map_err(|e| format!("marker corrupt: {e}"))
}

/// Teardown guard: removes the session directory ONLY if it carries a valid
/// marker and passes validation (incl. reparse rejection). Refuses foreign
/// or unmarked content.
pub fn teardown(dir: &Path) -> Result<(), String> {
    validate_session_dir(dir, false)?;
    let marker = read_marker(dir)?;
    if marker.session_id.is_empty() || marker.started_unix == 0 {
        return Err("marker lacks identity; refusing teardown".into());
    }
    reject_reparse(dir).map_err(|e| e.to_string())?;
    fs::remove_dir_all(dir).map_err(|e| format!("teardown failed: {e}"))?;
    Ok(())
}

/// Exit-code contract (Constitution/GUI_Testing.md §7). Ordinary builds
/// additionally use 3 to reject `--agent-session` when the feature is absent.
pub const EXIT_OK: i32 = 0;
pub const EXIT_FAILED: i32 = 1;
pub const EXIT_USAGE: i32 = 2;

/// CLI entry for isolated harness runs (used by test tooling, never by
/// end users). Returns `Some(exit_code)` when the command line mentions
/// `--agent-session` anywhere; the caller must exit with that code and
/// must never fall through to the GUI. `None` means normal startup
/// continues. Under the windows_subsystem attribute stdout/stderr may be
/// detached, so `status` also persists to `last_status.json`.
pub fn cli_maybe() -> Option<i32> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let idx = args.iter().position(|a| a == "--agent-session")?;
    let cmd = args.get(idx + 1).cloned().unwrap_or_default();
    let dir = args
        .windows(2)
        .find(|w| w[0] == "--dir")
        .map(|w| w[1].clone());
    let result: Result<(), (i32, String)> = match (cmd.as_str(), dir) {
        ("probe", _) => cmd_probe().map_err(op_fail),
        ("start", Some(d)) => cmd_start(&d).map_err(op_fail),
        ("status", Some(d)) => cmd_status(&d).map_err(op_fail),
        ("stop", Some(d)) => cmd_stop(&d).map_err(op_fail),
        ("clean", Some(d)) => cmd_clean(&d).map_err(op_fail),
        _ => Err((
            EXIT_USAGE,
            "usage: --agent-session <probe|start|status|stop|clean> \
             [--dir <abs-dir>] (start/status/stop/clean require --dir)"
                .into(),
        )),
    };
    match result {
        Ok(()) => {
            eprintln!("ok");
            Some(EXIT_OK)
        }
        Err((code, msg)) => {
            eprintln!("error: {msg}");
            Some(code)
        }
    }
}

fn op_fail(e: String) -> (i32, String) {
    (EXIT_FAILED, e)
}

/// Cheap capability probe: proves this executable carries the agent
/// interface and reports its command/exit-code contract. Never starts a
/// GUI session; safe to run before any test.
fn cmd_probe() -> Result<(), String> {
    use std::io::Write;
    let mut out = std::io::stdout().lock();
    // writeln! errors are ignored: a detached stdout must not panic the CLI.
    let _ = writeln!(
        out,
        "{{\"interface\":\"patchstitch-agent-session\",\"feature\":\"agent-testing\",\
         \"commands\":[\"probe\",\"start\",\"status\",\"stop\",\"clean\"],\
         \"exit_codes\":{{\"ok\":0,\"operation_failed\":1,\"usage\":2,\"feature_not_built\":3}},\
         \"note\":\"start/status/stop/clean require --dir <absolute session directory>\"}}"
    );
    let _ = out.flush();
    Ok(())
}

fn now_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn cmd_start(dir_str: &str) -> Result<(), String> {
    let dir = PathBuf::from(dir_str);
    validate_session_dir(&dir, true)?;
    fs::create_dir_all(dir.join("tmp")).map_err(|e| e.to_string())?;
    fs::create_dir_all(dir.join("config")).map_err(|e| e.to_string())?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let session_id = format!("ps-{}-{}", now_unix(), std::process::id());
    let child = std::process::Command::new(exe)
        .env("APPDATA", &dir)
        .env("XDG_CONFIG_HOME", dir.join("config"))
        .env("HOME", &dir)
        .env("TEMP", dir.join("tmp"))
        .env("TMP", dir.join("tmp"))
        .env("EGUI_INSPECTION", "1")
        .env(SESSION_DIR_ENV, &dir)
        .spawn()
        .map_err(|e| format!("spawn failed: {e}"))?;
    write_marker(
        &dir,
        &Marker {
            session_id,
            pid: child.id(),
            started_unix: now_unix(),
        },
    )
    .map_err(|e| e.to_string())?;
    eprintln!("session started, pid={}", child.id());
    Ok(())
}

fn cmd_status(dir_str: &str) -> Result<(), String> {
    let dir = PathBuf::from(dir_str);
    let marker = read_marker(&dir)?;
    let line = format!(
        "{{\"session_id\":\"{}\",\"pid\":{},\"started_unix\":{},\"alive\":{}}}",
        marker.session_id,
        marker.pid,
        marker.started_unix,
        process_alive(marker.pid)
    );
    eprintln!("{line}");
    let _ = fs::write(dir.join("last_status.json"), line);
    Ok(())
}

#[cfg(windows)]
fn process_alive(pid: u32) -> bool {
    std::process::Command::new("tasklist")
        .args(["/FI", &format!("PID eq {pid}"), "/NH"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).contains(&pid.to_string()))
        .unwrap_or(false)
}

#[cfg(not(windows))]
fn process_alive(pid: u32) -> bool {
    std::process::Command::new("kill")
        .args(["-0", &pid.to_string()])
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Kills only the pid recorded in this session's marker. Never touches
/// untracked processes. Tries a graceful close first, then escalates to a
/// forced kill of the same pid only.
fn cmd_stop(dir_str: &str) -> Result<(), String> {
    let dir = PathBuf::from(dir_str);
    let marker = read_marker(&dir)?;
    #[cfg(windows)]
    {
        use std::time::{Duration, Instant};
        let pid = marker.pid.to_string();
        let graceful = std::process::Command::new("taskkill")
            .args(["/PID", &pid])
            .status();
        graceful.map_err(|e| format!("kill failed: {e}"))?;
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline && process_alive(marker.pid) {
            std::thread::sleep(Duration::from_millis(200));
        }
        if process_alive(marker.pid) {
            let forced = std::process::Command::new("taskkill")
                .args(["/PID", &pid, "/F"])
                .status();
            forced.map_err(|e| format!("force kill failed: {e}"))?;
        }
    }
    #[cfg(not(windows))]
    {
        let status = std::process::Command::new("kill")
            .arg(marker.pid.to_string())
            .status();
        status.map_err(|e| format!("kill failed: {e}"))?;
    }
    Ok(())
}

fn cmd_clean(dir_str: &str) -> Result<(), String> {
    teardown(&PathBuf::from(dir_str))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp_session(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("patchstitch-agent-test-{name}"));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn negative_refuses_system_and_root_targets() {
        for bad in [
            Path::new("C:\\"),
            Path::new("C:/Windows/System32"),
            Path::new("C:/Users"),
            Path::new("/usr"),
        ] {
            assert!(is_unsafe_target(bad), "should refuse {}", bad.display());
            assert!(validate_session_dir(bad, true).is_err());
        }
    }

    #[test]
    fn negative_refuses_relative_and_parent_paths() {
        assert!(validate_session_dir(Path::new("relative/session"), true).is_err());
        assert!(validate_session_dir(Path::new("C:\\tmp\\..\\..\\Windows"), true).is_err());
    }

    #[test]
    fn negative_refuses_unmarked_nonempty_dir() {
        let dir = tmp_session("unmarked");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("foreign.txt"), b"x").unwrap();
        assert!(teardown(&dir).is_err(), "must not delete foreign content");
        assert!(dir.exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn roundtrip_marker_and_teardown_only_own_dirs() {
        let dir = tmp_session("owned");
        validate_session_dir(&dir, true).unwrap();
        let marker = Marker {
            session_id: "s1".into(),
            pid: 42,
            started_unix: 1,
        };
        write_marker(&dir, &marker).unwrap();
        assert_eq!(read_marker(&dir).unwrap().pid, 42);
        fs::write(dir.join("data.bin"), b"y").unwrap();
        teardown(&dir).unwrap();
        assert!(!dir.exists());
    }

    #[test]
    fn negative_teardown_refuses_markerless_dir() {
        let dir = tmp_session("noinherit");
        validate_session_dir(&dir, true).unwrap();
        fs::write(dir.join("x"), b"z").unwrap();
        assert!(teardown(&dir).is_err());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn normalization_treats_separators_and_case_equivalently() {
        for bad in [
            "C:/Windows/System32",
            "C:\\Windows\\System32",
            "c:\\windows\\system32",
            "C://Users//alice",
            "C:\\\\Users\\\\bob",
        ] {
            assert!(is_unsafe_target(Path::new(bad)), "should refuse {bad}");
        }
        // Deep scratch under TEMP stays usable (host home-root allowance).
        let scratch = std::env::temp_dir().join("patchstitch-normalization-check");
        assert!(!is_unsafe_target(&scratch));
    }

    /// Protected-directory guard exercised against a disposable fixture that
    /// mimics a protected layout. Never against real system paths: if the
    /// guard ever regressed, only temp scratch is at risk.
    #[test]
    fn negative_refuses_protected_named_fixture() {
        let root = tmp_session("protected-fixture");
        let target = root.join("Windows").join("System32");
        fs::create_dir_all(&target).unwrap();
        assert!(is_unsafe_target(&target));
        assert!(validate_session_dir(&target, true).is_err());
        assert!(teardown(&target).is_err());
        assert!(target.exists(), "fixture must survive refused operations");
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn teardown_refuses_junction_and_symlink() {
        let root = tmp_session("reparse");
        fs::create_dir_all(&root).unwrap();
        let src = root.join("target");
        fs::create_dir_all(&src).unwrap();
        fs::write(src.join("keep.txt"), b"keep").unwrap();

        // Windows junction: no admin rights required; skip if host refuses.
        #[cfg(windows)]
        {
            let link = root.join("junction-link");
            let made = std::process::Command::new("cmd")
                .args(["/C", "mklink", "/J"])
                .arg(&link)
                .arg(&src)
                .output()
                .map(|o| o.status.success())
                .unwrap_or(false);
            if made {
                assert!(
                    teardown(&link).is_err(),
                    "junction must be refused by teardown"
                );
                assert!(
                    src.join("keep.txt").exists(),
                    "junction target must survive"
                );
                assert!(link.exists(), "refused teardown must leave junction intact");
                let _ = std::process::Command::new("cmd")
                    .args(["/C", "rmdir"])
                    .arg(&link)
                    .output();
            } else {
                eprintln!("note: mklink /J refused on this host; junction case not exercised");
            }
        }

        // Real symlink where the host permits (often needs admin/dev mode).
        #[cfg(windows)]
        let mk_link = std::os::windows::fs::symlink_dir;
        #[cfg(not(windows))]
        let mk_link = std::os::unix::fs::symlink;
        let slink = root.join("slink");
        match mk_link(&src, &slink) {
            Ok(()) => {
                assert!(teardown(&slink).is_err(), "symlink must be refused");
                assert!(src.join("keep.txt").exists());
                let _ = fs::remove_dir(&slink);
            }
            Err(e) => {
                eprintln!("note: symlink creation unavailable on this host ({e}); not exercised");
            }
        }

        let _ = fs::remove_dir_all(&root);
    }
}
