use image::GenericImageView;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

const PROTOCOL_VERSION: u64 = 1;

fn is_fake_test_python(python: &Path) -> bool {
    #[cfg(test)]
    {
        std::env::var_os("ATLAS_AI_FAKE_PYTHON")
            .and_then(|value| PathBuf::from(value).canonicalize().ok())
            .as_deref()
            == Some(python)
    }
    #[cfg(not(test))]
    {
        let _ = python;
        false
    }
}

pub fn factor_for(source: (u32, u32), target: (u32, u32), enhance_native: bool) -> Option<u8> {
    if target.0 <= source.0 && target.1 <= source.1 {
        return enhance_native.then_some(1);
    }
    if u64::from(target.0) <= u64::from(source.0) * 2
        && u64::from(target.1) <= u64::from(source.1) * 2
    {
        Some(2)
    } else {
        Some(4)
    }
}

fn model_json(path: &Path) -> Result<Value, String> {
    let size = path
        .metadata()
        .map_err(|error| format!("AI model is missing {}: {error}", path.display()))?
        .len();
    if size > 64 * 1024 {
        return Err(format!(
            "AI model configuration is too large: {}",
            path.display()
        ));
    }
    let bytes = std::fs::read(path)
        .map_err(|error| format!("AI model is missing {}: {error}", path.display()))?;
    serde_json::from_slice(&bytes).map_err(|error| {
        format!(
            "AI model configuration is invalid ({}): {error}",
            path.display()
        )
    })
}

fn check_weight_format(path: &Path, gguf: bool) -> Result<(), String> {
    let mut file = std::fs::File::open(path).map_err(|error| {
        format!(
            "AI model weight file is missing ({}): {error}",
            path.display()
        )
    })?;
    if gguf {
        let mut magic = [0_u8; 4];
        file.read_exact(&mut magic)
            .map_err(|error| format!("AI GGUF weights are incomplete: {error}"))?;
        if &magic != b"GGUF" {
            return Err("AI GGUF weights have an invalid header.".into());
        }
    } else {
        let mut length_bytes = [0_u8; 8];
        file.read_exact(&mut length_bytes)
            .map_err(|error| format!("AI Safetensors weights are incomplete: {error}"))?;
        let length = u64::from_le_bytes(length_bytes);
        let file_size = file.metadata().map_err(|error| error.to_string())?.len();
        if length == 0 || length > 16 * 1024 * 1024 || length > file_size.saturating_sub(8) {
            return Err("AI Safetensors weights have an invalid header length.".into());
        }
        let mut header = vec![0_u8; length as usize];
        file.read_exact(&mut header)
            .map_err(|error| format!("AI Safetensors header is incomplete: {error}"))?;
        let value: Value = serde_json::from_slice(&header)
            .map_err(|error| format!("AI Safetensors header is invalid: {error}"))?;
        if !value.is_object() {
            return Err("AI Safetensors header is invalid.".into());
        }
    }
    Ok(())
}

pub fn check_model_bundle(model_dir: &Path, weights: Option<&Path>) -> Result<(), String> {
    let index = model_json(&model_dir.join("model_index.json"))?;
    if index["_class_name"] != "KandinskyImageSRPipeline"
        || index["transformer"]
            != json!([
                "kandinsky_image_sr",
                "KandinskyImageSRBakedTransformer3DModel"
            ])
        || index["vae"] != json!(["diffusers", "AutoencoderKL"])
        || index["upscale_factors"] != json!([1, 2, 4])
    {
        return Err("AI model index is not the supported Kandinsky ImageSR 2.0 bundle.".into());
    }
    let transformer = model_json(&model_dir.join("transformer/config.json"))?;
    if transformer["_class_name"] != "KandinskyImageSRBakedTransformer3DModel" {
        return Err("AI transformer configuration is incompatible.".into());
    }
    let vae = model_json(&model_dir.join("vae/config.json"))?;
    if vae["_class_name"] != "AutoencoderKL" || vae["latent_channels"] != 16 {
        return Err("AI VAE configuration is incompatible.".into());
    }
    let vae_weights = model_dir.join("vae/diffusion_pytorch_model.safetensors");
    if !vae_weights.is_file() || vae_weights.metadata().map_err(|e| e.to_string())?.len() == 0 {
        return Err("AI model is missing the matching VAE Safetensors weights.".into());
    }
    check_weight_format(&vae_weights, false)?;
    let transformer_weights = if let Some(weights) = weights {
        if !weights
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("gguf"))
        {
            return Err("AI external transformer weights must be a GGUF file.".into());
        }
        weights.to_path_buf()
    } else {
        model_dir.join("transformer/diffusion_pytorch_model.safetensors")
    };
    if !transformer_weights.is_file()
        || transformer_weights
            .metadata()
            .map_err(|e| e.to_string())?
            .len()
            == 0
    {
        return Err(format!(
            "AI transformer weights are missing: {}",
            transformer_weights.display()
        ));
    }
    check_weight_format(&transformer_weights, weights.is_some())?;
    Ok(())
}

pub struct AiRequest<'a> {
    pub input: &'a Path,
    pub output: &'a Path,
    pub factor: u8,
    pub creativity: u8,
    pub seed: u64,
    pub size: (u32, u32),
    pub cancel: &'a AtomicBool,
}

pub struct AiBridge {
    child: Child,
    stdin: Option<ChildStdin>,
    responses: mpsc::Receiver<Result<Value, String>>,
    stderr_tail: Arc<Mutex<Vec<u8>>>,
    staging_root: PathBuf,
}

impl AiBridge {
    pub fn start(
        python: &Path,
        model_dir: &Path,
        weights: Option<&Path>,
        staging_root: &Path,
        cancel: &AtomicBool,
    ) -> Result<Self, String> {
        let python = python
            .canonicalize()
            .map_err(|error| format!("AI runtime Python is unavailable: {error}"))?;
        if !python.is_file() {
            return Err("AI runtime Python path is not a file.".into());
        }
        let model_dir = model_dir
            .canonicalize()
            .map_err(|error| format!("AI model directory is unavailable: {error}"))?;
        let weights = weights
            .map(|path| {
                path.canonicalize()
                    .map_err(|error| format!("AI transformer weights are unavailable: {error}"))
            })
            .transpose()?;
        check_model_bundle(&model_dir, weights.as_deref())?;
        if !is_fake_test_python(&python) {
            crate::ai_integrity::verify_model_bundle(&model_dir, weights.as_deref(), cancel)?;
        }
        let staging_root = staging_root
            .canonicalize()
            .map_err(|error| format!("AI staging folder is unavailable: {error}"))?;
        let script = staging_root.join("worker.py");
        std::fs::write(&script, include_bytes!("../ai/worker.py"))
            .map_err(|error| format!("Cannot stage AI worker: {error}"))?;
        let mut command = Command::new(python);
        command
            .arg("-I")
            .arg("-u")
            .arg(script)
            .current_dir(&staging_root)
            .env("HF_HUB_OFFLINE", "1")
            .env("TRANSFORMERS_OFFLINE", "1")
            .env("DIFFUSERS_OFFLINE", "1")
            .env("PYTHONNOUSERSITE", "1")
            .env_remove("PYTHONPATH")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        let mut child = command
            .spawn()
            .map_err(|error| format!("Could not start isolated AI runtime: {error}"))?;
        let stdin = child.stdin.take().ok_or("AI worker stdin is unavailable")?;
        let stdout = child
            .stdout
            .take()
            .ok_or("AI worker stdout is unavailable")?;
        let stderr = child
            .stderr
            .take()
            .ok_or("AI worker stderr is unavailable")?;
        let (sender, responses) = mpsc::channel();
        std::thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            let mut line = String::new();
            loop {
                line.clear();
                match reader.read_line(&mut line) {
                    Ok(0) => {
                        let _ = sender.send(Err("AI worker closed its output pipe.".into()));
                        break;
                    }
                    Ok(_) => {
                        let parsed = serde_json::from_str::<Value>(&line)
                            .map_err(|error| format!("Invalid AI worker response: {error}"));
                        if sender.send(parsed).is_err() {
                            break;
                        }
                    }
                    Err(error) => {
                        let _ = sender.send(Err(format!("Cannot read AI worker output: {error}")));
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
            staging_root,
        };
        bridge.send(&json!({"type":"init", "protocol_version":PROTOCOL_VERSION,
            "staging_root":bridge.staging_root,"model_dir":model_dir,
            "transformer_weights":weights}))?;
        let ready = bridge.response(Duration::from_secs(600), cancel)?;
        if ready["type"] != "ready"
            || ready["protocol_version"].as_u64() != Some(PROTOCOL_VERSION)
            || ready["engine"] != "Kandinsky ImageSR 2.0"
            || ready["cuda_device"].as_str().is_none_or(str::is_empty)
        {
            return Err("AI worker failed its CUDA inference self-test or protocol check.".into());
        }
        Ok(bridge)
    }

    fn send(&mut self, message: &Value) -> Result<(), String> {
        let stdin = self.stdin.as_mut().ok_or("AI worker input is closed")?;
        serde_json::to_writer(&mut *stdin, message).map_err(|error| error.to_string())?;
        stdin.write_all(b"\n").map_err(|error| error.to_string())?;
        stdin.flush().map_err(|error| error.to_string())
    }

    fn response(&mut self, timeout: Duration, cancel: &AtomicBool) -> Result<Value, String> {
        let deadline = Instant::now() + timeout;
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err("Generation cancelled.".into());
            }
            if Instant::now() >= deadline {
                return Err(self.diagnostic("AI worker timed out."));
            }
            match self.responses.recv_timeout(Duration::from_millis(100)) {
                Ok(Ok(response)) if response["type"] == "error" => {
                    return Err(self
                        .diagnostic(response["message"].as_str().unwrap_or("AI worker failed.")));
                }
                Ok(Ok(response)) => return Ok(response),
                Ok(Err(message)) => return Err(self.diagnostic(&message)),
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return Err(self.diagnostic("AI worker stopped responding."));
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

    pub fn upscale(&mut self, request: AiRequest<'_>) -> Result<PathBuf, String> {
        if ![1, 2, 4].contains(&request.factor) || request.creativity > 8 {
            return Err("Invalid AI factor or creativity.".into());
        }
        let input = request
            .input
            .canonicalize()
            .map_err(|error| format!("AI input is unavailable: {error}"))?;
        if !input.starts_with(&self.staging_root) {
            return Err("AI input is outside the staging folder.".into());
        }
        let parent = request
            .output
            .parent()
            .ok_or("AI output has no folder")?
            .canonicalize()
            .map_err(|error| format!("AI output folder is unavailable: {error}"))?;
        if !parent.starts_with(&self.staging_root) {
            return Err("AI output is outside the staging folder.".into());
        }
        let output = parent.join(
            request
                .output
                .file_name()
                .ok_or("AI output has no filename")?,
        );
        self.send(&json!({"type":"upscale", "input":input, "output":output,
            "factor":request.factor,"creativity":request.creativity,"seed":request.seed}))?;
        let response = self.response(Duration::from_secs(900), request.cancel)?;
        if response["type"] != "result"
            || response["width"].as_u64() != Some(u64::from(request.size.0))
            || response["height"].as_u64() != Some(u64::from(request.size.1))
        {
            return Err("AI worker returned the wrong dimensions or response type.".into());
        }
        let actual = output
            .canonicalize()
            .map_err(|error| format!("AI output is missing: {error}"))?;
        let declared = Path::new(
            response["output"]
                .as_str()
                .ok_or("AI output path is absent")?,
        )
        .canonicalize()
        .map_err(|error| format!("AI output path is invalid: {error}"))?;
        if actual != declared || !actual.starts_with(&self.staging_root) {
            return Err("AI worker returned an unexpected output path.".into());
        }
        let image =
            image::open(&actual).map_err(|error| format!("AI output PNG is invalid: {error}"))?;
        if image.dimensions() != request.size {
            return Err("AI output PNG dimensions do not match the worker response.".into());
        }
        Ok(actual)
    }

    pub fn finish(mut self) -> Result<(), String> {
        self.send(&json!({"type":"finish"}))?;
        let never_cancel = AtomicBool::new(false);
        let response = self.response(Duration::from_secs(30), &never_cancel)?;
        if response["type"] != "finished" {
            return Err("AI worker did not acknowledge shutdown.".into());
        }
        self.stdin.take();
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            if let Some(status) = self.child.try_wait().map_err(|error| error.to_string())? {
                return if status.success() {
                    Ok(())
                } else {
                    Err(self.diagnostic("AI worker exited with an error."))
                };
            }
            if Instant::now() >= deadline {
                return Err(self.diagnostic("AI worker did not release its GPU context."));
            }
            std::thread::sleep(Duration::from_millis(25));
        }
    }
}

impl Drop for AiBridge {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(test)]
pub(crate) fn write_test_model(path: &Path) {
    std::fs::create_dir_all(path.join("transformer")).unwrap();
    std::fs::create_dir_all(path.join("vae")).unwrap();
    std::fs::write(
        path.join("model_index.json"),
        br#"{"_class_name":"KandinskyImageSRPipeline","transformer":["kandinsky_image_sr","KandinskyImageSRBakedTransformer3DModel"],"vae":["diffusers","AutoencoderKL"],"upscale_factors":[1,2,4]}"#,
    ).unwrap();
    std::fs::write(
        path.join("transformer/config.json"),
        br#"{"_class_name":"KandinskyImageSRBakedTransformer3DModel"}"#,
    )
    .unwrap();
    std::fs::write(
        path.join("vae/config.json"),
        br#"{"_class_name":"AutoencoderKL","latent_channels":16}"#,
    )
    .unwrap();
    let mut safetensors = Vec::from(2_u64.to_le_bytes());
    safetensors.extend_from_slice(b"{}");
    std::fs::write(
        path.join("transformer/diffusion_pytorch_model.safetensors"),
        &safetensors,
    )
    .unwrap();
    std::fs::write(
        path.join("vae/diffusion_pytorch_model.safetensors"),
        &safetensors,
    )
    .unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn model_preflight_rejects_missing_or_incompatible_assets() {
        let root = std::env::temp_dir().join(format!(
            "atlas-studio-ai-model-check-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        write_test_model(&root);
        check_model_bundle(&root, None).unwrap();
        std::fs::remove_file(root.join("vae/diffusion_pytorch_model.safetensors")).unwrap();
        assert!(
            check_model_bundle(&root, None)
                .unwrap_err()
                .contains("VAE Safetensors")
        );
        let mut safetensors = Vec::from(2_u64.to_le_bytes());
        safetensors.extend_from_slice(b"{}");
        std::fs::write(
            root.join("vae/diffusion_pytorch_model.safetensors"),
            safetensors,
        )
        .unwrap();
        std::fs::write(root.join("transformer/config.json"), b"{}").unwrap();
        assert!(
            check_model_bundle(&root, None)
                .unwrap_err()
                .contains("transformer configuration")
        );
        std::fs::write(
            root.join("transformer/config.json"),
            br#"{"_class_name":"KandinskyImageSRBakedTransformer3DModel"}"#,
        )
        .unwrap();
        let gguf = root.join("weights.gguf");
        std::fs::write(&gguf, b"not a GGUF file").unwrap();
        assert!(
            check_model_bundle(&root, Some(&gguf))
                .unwrap_err()
                .contains("GGUF weights")
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn fake_runtime_processes_multiple_requests_and_unloads() {
        let Some(python) = std::env::var_os("ATLAS_AI_FAKE_PYTHON") else {
            return;
        };
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "atlas-studio-ai-protocol-{}-{nonce}",
            std::process::id()
        ));
        let model = root.join("model");
        let stage = root.join("stage");
        write_test_model(&model);
        std::fs::create_dir(&stage).unwrap();
        let input = stage.join("input.png");
        RgbaImage::from_pixel(2, 2, Rgba([40, 90, 130, 77]))
            .save(&input)
            .unwrap();
        let cancel = AtomicBool::new(false);
        let mut bridge =
            AiBridge::start(Path::new(&python), &model, None, &stage, &cancel).unwrap();
        for (factor, size) in [(2, (4, 4)), (4, (8, 8))] {
            let output = stage.join(format!("result-{factor}.png"));
            let actual = bridge
                .upscale(AiRequest {
                    input: &input,
                    output: &output,
                    factor,
                    creativity: 4,
                    seed: 42,
                    size,
                    cancel: &cancel,
                })
                .unwrap();
            let image = image::open(actual).unwrap().to_rgba8();
            assert_eq!(image.dimensions(), size);
            assert_eq!(image.get_pixel(0, 0).0, [40, 90, 130, 255]);
        }
        bridge.finish().unwrap();
        let weights = model.join("weights.gguf");
        std::fs::write(&weights, b"GGUFfake").unwrap();
        let bridge =
            AiBridge::start(Path::new(&python), &model, Some(&weights), &stage, &cancel).unwrap();
        bridge.finish().unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }
}
