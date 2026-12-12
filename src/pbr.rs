use crate::model::{MapKind, PbrPreset};
use image::RgbaImage;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

const PROTOCOL_VERSION: u64 = 2;
const SOURCE_REVISION: &str = "f9fad16e066e366636dad05cb4c53c9e0aa2d729";

pub struct PbrRequest<'a> {
    pub material_id: u64,
    pub albedo_path: &'a Path,
    pub staging_dir: &'a Path,
    pub maps: &'a [MapKind],
    pub preset: PbrPreset,
    pub size: (u32, u32),
    pub cancel: &'a AtomicBool,
}

pub trait PbrGenerator {
    fn generate(&mut self, request: PbrRequest<'_>) -> Result<HashMap<MapKind, RgbaImage>, String>;

    fn engine_version(&self) -> &str;
}

pub struct AwesomeBumpBridge {
    child: Child,
    stdin: Option<ChildStdin>,
    responses: mpsc::Receiver<Result<Value, String>>,
    stderr_tail: Arc<Mutex<Vec<u8>>>,
    engine_version: String,
}

impl AwesomeBumpBridge {
    pub fn start(path: &Path, cancel: &AtomicBool) -> Result<Self, String> {
        let path = path.canonicalize().map_err(|error| {
            format!(
                "AwesomeBump helper {} is unavailable: {error}",
                path.display()
            )
        })?;
        if !path.is_file() {
            return Err(format!(
                "AwesomeBump helper {} is not a file.",
                path.display()
            ));
        }
        let folder = path
            .parent()
            .ok_or("AwesomeBump helper has no containing folder")?;
        if !folder.join("Configs").is_dir() || !folder.join("Core").is_dir() {
            return Err(format!(
                "AwesomeBump helper folder {} lacks the required Configs and Core resources.",
                folder.display()
            ));
        }
        let mut command = Command::new(&path);
        command
            .arg("--atlas-worker")
            .current_dir(folder)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            for file in [
                "Qt5Core.dll",
                "Qt5Gui.dll",
                "Qt5Widgets.dll",
                "platforms/qwindows.dll",
            ] {
                if !folder.join(file).is_file() {
                    return Err(format!(
                        "AwesomeBump helper folder is missing {file}. Rebuild and deploy the complete helper."
                    ));
                }
            }
            let windows = std::env::var_os("SystemRoot")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|| std::path::PathBuf::from(r"C:\Windows"));
            let system32 = windows.join("System32");
            let search = std::env::join_paths([folder, system32.as_path(), windows.as_path()])
                .map_err(|error| format!("Cannot isolate AwesomeBump DLL search path: {error}"))?;
            command
                .env("PATH", search)
                .env_remove("QT_PLUGIN_PATH")
                .env_remove("QT_QPA_PLATFORM_PLUGIN_PATH");
            command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        let mut child = command.spawn().map_err(|error| {
            format!(
                "Could not start AwesomeBump helper {}: {error}",
                path.display()
            )
        })?;
        let stdin = child
            .stdin
            .take()
            .ok_or("AwesomeBump helper stdin is unavailable")?;
        let stdout = child
            .stdout
            .take()
            .ok_or("AwesomeBump helper stdout is unavailable")?;
        let stderr = child
            .stderr
            .take()
            .ok_or("AwesomeBump helper stderr is unavailable")?;
        let (tx, responses) = mpsc::channel();
        std::thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            let mut line = String::new();
            loop {
                line.clear();
                match reader.read_line(&mut line) {
                    Ok(0) => {
                        let _ = tx.send(Err("AwesomeBump helper closed its output pipe.".into()));
                        break;
                    }
                    Ok(_) => {
                        let parsed = serde_json::from_str::<Value>(&line)
                            .map_err(|error| format!("Invalid AwesomeBump response: {error}"));
                        if tx.send(parsed).is_err() {
                            break;
                        }
                    }
                    Err(error) => {
                        let _ = tx.send(Err(format!("Could not read AwesomeBump output: {error}")));
                        break;
                    }
                }
            }
        });
        let stderr_tail = Arc::new(Mutex::new(Vec::new()));
        let tail = stderr_tail.clone();
        std::thread::spawn(move || {
            let mut stderr = stderr;
            let mut block = [0_u8; 4096];
            while let Ok(count) = stderr.read(&mut block) {
                if count == 0 {
                    break;
                }
                if let Ok(mut bytes) = tail.lock() {
                    bytes.extend_from_slice(&block[..count]);
                    if bytes.len() > 16_384 {
                        let excess = bytes.len() - 16_384;
                        bytes.drain(..excess);
                    }
                }
            }
        });
        let mut bridge = Self {
            child,
            stdin: Some(stdin),
            responses,
            stderr_tail,
            engine_version: String::new(),
        };
        let ready = bridge.response(Duration::from_secs(30), cancel)?;
        if ready["type"] != "ready"
            || ready["protocol_version"].as_u64() != Some(PROTOCOL_VERSION)
            || ready["helper_version"] != "2"
            || ready["engine"] != "AwesomeBump"
            || ready["source_revision"] != SOURCE_REVISION
        {
            return Err("The selected AwesomeBump helper has an incompatible identity or protocol. Rebuild the pinned helper.".into());
        }
        bridge.engine_version = ready["engine_version"]
            .as_str()
            .filter(|value| !value.is_empty())
            .ok_or("AwesomeBump helper did not report an engine version")?
            .to_owned();
        Ok(bridge)
    }

    fn response(&mut self, timeout: Duration, cancel: &AtomicBool) -> Result<Value, String> {
        let deadline = Instant::now() + timeout;
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err("Generation cancelled.".into());
            }
            if Instant::now() >= deadline {
                return Err(self.diagnostic("AwesomeBump helper timed out."));
            }
            match self.responses.recv_timeout(Duration::from_millis(100)) {
                Ok(Ok(response)) => return Ok(response),
                Ok(Err(message)) => return Err(self.diagnostic(&message)),
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return Err(self.diagnostic("AwesomeBump helper stopped responding."));
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
        }
    }

    fn diagnostic(&mut self, message: &str) -> String {
        let status = self.child.try_wait().ok().flatten();
        let stderr = self
            .stderr_tail
            .lock()
            .ok()
            .map(|bytes| String::from_utf8_lossy(&bytes).trim().to_owned())
            .unwrap_or_default();
        let mut detail = message.to_owned();
        if let Some(status) = status {
            detail.push_str(&format!(" Exit status: {status}."));
        }
        if !stderr.is_empty() {
            detail.push_str(&format!(" {stderr}"));
        }
        detail
    }

    pub fn finish(mut self) -> Result<(), String> {
        self.stdin.take();
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(status) = self.child.try_wait().map_err(|error| error.to_string())? {
                return if status.success() {
                    Ok(())
                } else {
                    Err(self.diagnostic("AwesomeBump helper exited with an error."))
                };
            }
            if Instant::now() >= deadline {
                return Err(self.diagnostic("AwesomeBump helper did not shut down."));
            }
            std::thread::sleep(Duration::from_millis(25));
        }
    }
}

impl PbrGenerator for AwesomeBumpBridge {
    fn generate(&mut self, request: PbrRequest<'_>) -> Result<HashMap<MapKind, RgbaImage>, String> {
        let PbrRequest {
            material_id,
            albedo_path,
            staging_dir,
            maps,
            preset,
            size,
            cancel,
        } = request;
        if maps.is_empty() || maps.contains(&MapKind::Albedo) || !preset.validate() {
            return Err("AwesomeBump received an invalid missing-map list.".into());
        }
        let albedo_path = albedo_path
            .canonicalize()
            .map_err(|error| error.to_string())?;
        let staging_dir = staging_dir
            .canonicalize()
            .map_err(|error| error.to_string())?;
        let request_id = format!("material-{material_id}");
        let request = json!({
            "type":"generate", "protocol_version":PROTOCOL_VERSION,
            "request_id":request_id, "albedo_path":albedo_path,
            "staging_dir":staging_dir, "channels":maps.iter().map(|map| map.key()).collect::<Vec<_>>(),
            "preset":{"name":"atlas_v1", "relief_strength":preset.relief_strength,
                "roughness_noise_depth":preset.roughness_noise_depth,
                "metallic_noise_depth":preset.metallic_noise_depth}
        });
        let stdin = self
            .stdin
            .as_mut()
            .ok_or("AwesomeBump helper input is closed")?;
        serde_json::to_writer(&mut *stdin, &request).map_err(|error| error.to_string())?;
        stdin.write_all(b"\n").map_err(|error| error.to_string())?;
        stdin.flush().map_err(|error| error.to_string())?;
        let response = self.response(Duration::from_secs(180), cancel)?;
        if response["request_id"] != request_id
            || response["protocol_version"].as_u64() != Some(PROTOCOL_VERSION)
        {
            return Err("AwesomeBump returned a response for another request.".into());
        }
        if response["type"] == "error" {
            return Err(format!(
                "AwesomeBump failed for material #{material_id}: {}",
                response["message"]
                    .as_str()
                    .unwrap_or("unknown helper error")
            ));
        }
        if response["type"] != "result" {
            return Err("AwesomeBump returned an unexpected response type.".into());
        }
        let files = response["files"]
            .as_object()
            .ok_or("AwesomeBump result has no file list")?;
        if files.len() != maps.len() {
            return Err("AwesomeBump returned the wrong set of channels.".into());
        }
        let mut result = HashMap::with_capacity(maps.len());
        for &map in maps {
            let expected = staging_dir.join(format!("{}.png", map.key()));
            let declared = files[map.key()]
                .as_str()
                .ok_or_else(|| format!("AwesomeBump omitted {}", map.label()))?;
            if expected.canonicalize().map_err(|error| error.to_string())?
                != Path::new(declared)
                    .canonicalize()
                    .map_err(|error| error.to_string())?
            {
                return Err(format!(
                    "AwesomeBump returned an unexpected {} path.",
                    map.label()
                ));
            }
            let image = image::open(&expected)
                .map_err(|error| format!("AwesomeBump {} PNG is invalid: {error}", map.label()))?
                .to_rgba8();
            if (image.width(), image.height()) != size {
                return Err(format!(
                    "AwesomeBump {} map is {}×{}, expected {}×{}.",
                    map.label(),
                    image.width(),
                    image.height(),
                    size.0,
                    size.1
                ));
            }
            if map != MapKind::Normal
                && image
                    .pixels()
                    .any(|pixel| pixel[0] != pixel[1] || pixel[0] != pixel[2])
            {
                return Err(format!(
                    "AwesomeBump {} map is not scalar grayscale data.",
                    map.label()
                ));
            }
            result.insert(map, image);
        }
        Ok(result)
    }

    fn engine_version(&self) -> &str {
        &self.engine_version
    }
}

impl Drop for AwesomeBumpBridge {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
