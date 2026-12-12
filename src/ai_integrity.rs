use crate::sha256::Sha256;
use serde::Deserialize;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

const LOCKFILE: &str = include_str!("../ai/dependencies.lock.json");
const SOURCE_ARCHIVE: &[u8] = include_bytes!(
    "../ai/runtime/vendor/kandinsky-image-sr-908daa1a26cf942b1ecb06a0b02cab5776e39bb6.tar.gz"
);
const BUNDLED_WHEEL: &[u8] =
    include_bytes!("../ai/runtime/vendor/kandinsky_image_sr-1.1.3-py3-none-any.whl");
const SHARED_CONFIGS: [(&str, &[u8]); 3] = [
    (
        "model_index.json",
        include_bytes!("../ai/model-config/model_index.json"),
    ),
    (
        "transformer/config.json",
        include_bytes!("../ai/model-config/transformer/config.json"),
    ),
    (
        "vae/config.json",
        include_bytes!("../ai/model-config/vae/config.json"),
    ),
];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    schema_version: u32,
    source_archive: SourceArchive,
    bundled_wheel: BundledWheel,
    models: Vec<Model>,
    python_distributions: Vec<PythonDistribution>,
    runtime_managers: Vec<Manager>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SourceArchive {
    repository: String,
    revision: String,
    dependency_version: String,
    destination: String,
    url: String,
    sha256: String,
    bytes: u64,
    license: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BundledWheel {
    source_revision: String,
    dependency_version: String,
    destination: String,
    sha256: String,
    bytes: u64,
    license: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Model {
    id: String,
    repository: String,
    revision: String,
    dependency_version: String,
    artifacts: Vec<Artifact>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Artifact {
    destination: String,
    url: String,
    sha256: String,
    bytes: u64,
    license: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manager {
    platform: String,
    repository: String,
    revision: String,
    dependency_version: String,
    destination: String,
    url: String,
    sha256: String,
    bytes: u64,
    license: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PythonDistribution {
    platform: String,
    repository: String,
    revision: String,
    dependency_version: String,
    destination: String,
    url: String,
    sha256: String,
    bytes: u64,
    license: String,
}

fn is_sha256(value: &str) -> bool {
    value.len() == 64
        && value.bytes().any(|byte| byte != b'0')
        && value
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
}

fn safe_destination(value: &str) -> bool {
    !value.is_empty()
        && !value.contains('\\')
        && !value.contains(':')
        && value.split('/').all(|part| {
            !part.is_empty()
                && part != "."
                && part != ".."
                && part
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte))
        })
}

fn required_files(id: &str) -> Option<[&'static str; 5]> {
    let weights = match id {
        "gguf-q8-0" => "Kandinsky-ImageSR-2.0-x1-Q8_0.gguf",
        "bf16" => "transformer/diffusion_pytorch_model.safetensors",
        _ => return None,
    };
    Some([
        "model_index.json",
        "transformer/config.json",
        "vae/config.json",
        "vae/diffusion_pytorch_model.safetensors",
        weights,
    ])
}

fn expected_repository(id: &str) -> Option<&'static str> {
    match id {
        "gguf-q8-0" => Some("https://huggingface.co/kandinskylab/Kandinsky-ImageSR-2.0-GGUF"),
        "bf16" => Some("https://huggingface.co/kandinskylab/Kandinsky-ImageSR-2.0"),
        _ => None,
    }
}

pub fn parse_manifest(bytes: &[u8]) -> Result<Manifest, String> {
    let manifest: Manifest = serde_json::from_slice(bytes)
        .map_err(|error| format!("AI dependency lock manifest is invalid: {error}"))?;
    validate_manifest(&manifest)?;
    Ok(manifest)
}

fn validate_manifest(manifest: &Manifest) -> Result<(), String> {
    if manifest.schema_version != 1
        || manifest.models.len() != 2
        || manifest.python_distributions.len() != 2
        || manifest.runtime_managers.len() != 2
    {
        return Err(
            "AI dependency lock manifest is incomplete or has an unsupported version.".into(),
        );
    }
    let source = &manifest.source_archive;
    let mut source_hash = Sha256::new();
    source_hash.update(SOURCE_ARCHIVE);
    if source.repository != "https://github.com/kandinskylab/kandinsky-image-sr"
        || source.revision != "908daa1a26cf942b1ecb06a0b02cab5776e39bb6"
        || source.dependency_version != "Kandinsky ImageSR 1.1.3"
        || source.destination
            != "kandinsky-image-sr-908daa1a26cf942b1ecb06a0b02cab5776e39bb6.tar.gz"
        || source.url != format!("{}/archive/{}.tar.gz", source.repository, source.revision)
        || source.sha256 != source_hash.finalize_hex()
        || source.bytes != SOURCE_ARCHIVE.len() as u64
        || source.license != "MIT"
    {
        return Err("Bundled Kandinsky source differs from the pinned dependency manifest.".into());
    }
    let wheel = &manifest.bundled_wheel;
    let mut wheel_hash = Sha256::new();
    wheel_hash.update(BUNDLED_WHEEL);
    if wheel.source_revision != source.revision
        || wheel.dependency_version != "Kandinsky ImageSR 1.1.3"
        || wheel.destination != "kandinsky_image_sr-1.1.3-py3-none-any.whl"
        || wheel.sha256 != wheel_hash.finalize_hex()
        || wheel.bytes != BUNDLED_WHEEL.len() as u64
        || wheel.license != "MIT"
    {
        return Err("Bundled Kandinsky wheel differs from the pinned dependency manifest.".into());
    }
    for id in ["gguf-q8-0", "bf16"] {
        let matches = manifest
            .models
            .iter()
            .filter(|model| model.id == id)
            .collect::<Vec<_>>();
        if matches.len() != 1 {
            return Err(format!(
                "AI dependency lock manifest needs exactly one {id} model."
            ));
        }
        let model = matches[0];
        if model.repository != expected_repository(id).expect("known model")
            || model.revision.len() != 40
            || !model
                .revision
                .bytes()
                .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
            || model.dependency_version != "Kandinsky ImageSR 2.0"
            || model.artifacts.len() != 5
        {
            return Err(format!(
                "AI dependency lock manifest has invalid {id} metadata."
            ));
        }
        for destination in required_files(id).expect("known model") {
            let matches = model
                .artifacts
                .iter()
                .filter(|item| item.destination == destination)
                .collect::<Vec<_>>();
            if matches.len() != 1 {
                return Err(format!(
                    "AI dependency lock manifest is missing {id}/{destination}."
                ));
            }
            let item = matches[0];
            if !safe_destination(&item.destination)
                || !is_sha256(&item.sha256)
                || item.bytes == 0
                || item.license.is_empty()
                || item.url
                    != format!(
                        "{}/resolve/{}/{}",
                        model.repository, model.revision, item.destination
                    )
            {
                return Err(format!(
                    "AI dependency lock manifest has invalid {id}/{destination}."
                ));
            }
        }
        for (destination, bytes) in SHARED_CONFIGS {
            let item = model
                .artifacts
                .iter()
                .find(|item| item.destination == destination)
                .expect("required file checked above");
            let mut hash = Sha256::new();
            hash.update(bytes);
            if item.bytes != bytes.len() as u64 || item.sha256 != hash.finalize_hex() {
                return Err(format!(
                    "Bundled AI configuration differs from the {id} lock manifest: {destination}."
                ));
            }
        }
    }
    for (platform, destination) in [
        ("windows-x86_64", "uv-x86_64-pc-windows-msvc.zip"),
        ("linux-x86_64", "uv-x86_64-unknown-linux-gnu.tar.gz"),
    ] {
        let matches = manifest
            .runtime_managers
            .iter()
            .filter(|item| item.platform == platform)
            .collect::<Vec<_>>();
        if matches.len() != 1 {
            return Err(format!(
                "AI dependency lock manifest needs exactly one {platform} runtime manager."
            ));
        }
        let item = matches[0];
        if item.repository != "https://github.com/astral-sh/uv"
            || item.revision != "0.12.9"
            || item.dependency_version != "uv 0.12.9"
            || item.destination != destination
            || item.url
                != format!(
                    "{}/releases/download/{}/{}",
                    item.repository, item.revision, item.destination
                )
            || !is_sha256(&item.sha256)
            || item.bytes == 0
            || item.license != "MIT OR Apache-2.0"
        {
            return Err(format!(
                "AI dependency lock manifest has invalid {platform} manager metadata."
            ));
        }
    }
    for (platform, destination) in [
        (
            "windows-x86_64",
            "cpython-3.12.14+20260924-x86_64-pc-windows-msvc-install_only_stripped.tar.gz",
        ),
        (
            "linux-x86_64",
            "cpython-3.12.14+20260924-x86_64-unknown-linux-gnu-install_only_stripped.tar.gz",
        ),
    ] {
        let matches = manifest
            .python_distributions
            .iter()
            .filter(|item| item.platform == platform)
            .collect::<Vec<_>>();
        if matches.len() != 1 {
            return Err(format!(
                "AI dependency lock manifest needs exactly one {platform} Python distribution."
            ));
        }
        let item = matches[0];
        if item.repository != "https://github.com/astral-sh/python-build-standalone"
            || item.revision != "20260924"
            || item.dependency_version != "CPython 3.12.14"
            || item.destination != destination
            || item.url
                != format!(
                    "{}/releases/download/{}/{}",
                    item.repository,
                    item.revision,
                    item.destination.replace('+', "%2B")
                )
            || !is_sha256(&item.sha256)
            || item.bytes == 0
            || item.license != "Python-2.0"
        {
            return Err(format!(
                "AI dependency lock manifest has invalid {platform} Python metadata."
            ));
        }
    }
    Ok(())
}

pub fn stage_wheel(path: &Path) -> Result<(), String> {
    let manifest = parse_manifest(LOCKFILE.as_bytes())?;
    let wheel = &manifest.bundled_wheel;
    let artifact = Artifact {
        destination: wheel.destination.clone(),
        url: String::new(),
        sha256: wheel.sha256.clone(),
        bytes: wheel.bytes,
        license: wheel.license.clone(),
    };
    std::fs::write(path, BUNDLED_WHEEL)
        .map_err(|error| format!("Cannot stage pinned Kandinsky wheel: {error}"))?;
    verify_file(path, &artifact, &AtomicBool::new(false))
}

fn verify_file(path: &Path, artifact: &Artifact, cancel: &AtomicBool) -> Result<(), String> {
    let mut file = std::fs::File::open(path)
        .map_err(|error| format!("AI model file is missing ({}): {error}", path.display()))?;
    let length = file.metadata().map_err(|error| error.to_string())?.len();
    if length != artifact.bytes {
        return Err(format!(
            "AI model file has the wrong size: {} (expected {} bytes, found {length}).",
            path.display(),
            artifact.bytes
        ));
    }
    let mut hash = Sha256::new();
    let mut buffer = [0_u8; 1024 * 1024];
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err("Generation cancelled.".into());
        }
        let count = file.read(&mut buffer).map_err(|error| {
            format!("Cannot verify AI model file ({}): {error}", path.display())
        })?;
        if count == 0 {
            break;
        }
        hash.update(&buffer[..count]);
    }
    if hash.finalize_hex() != artifact.sha256 {
        return Err(format!(
            "AI model file failed SHA-256 verification: {}. Repair or select the pinned model bundle.",
            path.display()
        ));
    }
    Ok(())
}

pub fn verify_model_bundle(
    model_dir: &Path,
    weights: Option<&Path>,
    cancel: &AtomicBool,
) -> Result<(), String> {
    let manifest = parse_manifest(LOCKFILE.as_bytes())?;
    let id = if weights.is_some() {
        "gguf-q8-0"
    } else {
        "bf16"
    };
    let model = manifest
        .models
        .iter()
        .find(|model| model.id == id)
        .expect("validated manifest");
    for artifact in &model.artifacts {
        let path: PathBuf = if id == "gguf-q8-0" && artifact.destination.ends_with(".gguf") {
            weights.expect("GGUF weights provided").to_path_buf()
        } else {
            model_dir.join(&artifact.destination)
        };
        verify_file(&path, artifact, cancel)?;
    }
    Ok(())
}

pub fn managed_root() -> Result<PathBuf, String> {
    let base = if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .or_else(|| {
                std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share"))
            })
    }
    .ok_or("No per-user data directory is available for AI models.")?;
    Ok(base.join("MaterialAtlasStudio").join("ai"))
}

fn allowed_download_url(value: &str, host: &str) -> Result<url::Url, String> {
    let url =
        url::Url::parse(value).map_err(|error| format!("Invalid AI download URL: {error}"))?;
    let allowed = match host {
        "huggingface.co" => [
            "huggingface.co",
            "cas-bridge.xethub.hf.co",
            "cdn-lfs.hf.co",
            "cdn-lfs-us-1.hf.co",
            "cdn-lfs-eu-1.hf.co",
            "us.aws.cdn.hf.co",
            "us.gcp.cdn.hf.co",
        ]
        .as_slice(),
        "github.com" => [
            "github.com",
            "release-assets.githubusercontent.com",
            "objects.githubusercontent.com",
        ]
        .as_slice(),
        _ => return Err("Unrecognized AI download source.".into()),
    };
    if url.scheme() != "https"
        || !allowed.contains(&url.host_str().unwrap_or(""))
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
    {
        return Err("AI download redirected to an unapproved destination.".into());
    }
    Ok(url)
}

fn write_verified_stream(
    mut reader: impl Read,
    artifact: &Artifact,
    part: &Path,
    cancel: &AtomicBool,
    mut progress: impl FnMut(u64),
) -> Result<(), String> {
    let mut file = std::fs::File::create(part)
        .map_err(|error| format!("Cannot create AI partial file: {error}"))?;
    let mut hash = Sha256::new();
    let mut received = 0_u64;
    let mut buffer = [0_u8; 1024 * 1024];
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err("AI model download cancelled.".into());
        }
        let count = reader
            .read(&mut buffer)
            .map_err(|error| format!("Cannot read AI download: {error}"))?;
        if count == 0 {
            break;
        }
        received = received
            .checked_add(count as u64)
            .ok_or("AI download size overflow.")?;
        if received > artifact.bytes {
            return Err("AI download exceeds its pinned byte size.".into());
        }
        hash.update(&buffer[..count]);
        file.write_all(&buffer[..count])
            .map_err(|error| format!("Cannot write AI download: {error}"))?;
        progress(received);
    }
    file.sync_all()
        .map_err(|error| format!("Cannot sync AI download: {error}"))?;
    if received != artifact.bytes || hash.finalize_hex() != artifact.sha256 {
        return Err(format!(
            "AI download failed pinned size or SHA-256 verification: {}",
            artifact.destination
        ));
    }
    Ok(())
}

fn download_file(
    artifact: &Artifact,
    destination: &Path,
    cancel: &AtomicBool,
    mut progress: impl FnMut(u64),
) -> Result<(), String> {
    let parent = destination.parent().ok_or("AI model path has no parent.")?;
    std::fs::create_dir_all(parent)
        .map_err(|error| format!("Cannot create AI model folder: {error}"))?;
    let part = destination.with_extension(format!(
        "{}part",
        destination
            .extension()
            .and_then(|x| x.to_str())
            .map(|x| format!("{x}."))
            .unwrap_or_default()
    ));
    let result = (|| {
        let agent = ureq::Agent::new_with_config(
            ureq::Agent::config_builder()
                .https_only(true)
                .max_redirects(0)
                .timeout_connect(Some(Duration::from_secs(30)))
                .timeout_recv_response(Some(Duration::from_secs(30)))
                .timeout_per_read(Some(Duration::from_secs(30)))
                .build(),
        );
        let initial_host = url::Url::parse(&artifact.url)
            .map_err(|error| error.to_string())?
            .host_str()
            .ok_or("AI download URL has no host.")?
            .to_owned();
        let mut current = allowed_download_url(&artifact.url, &initial_host)?;
        let mut response = None;
        for _ in 0..6 {
            if cancel.load(Ordering::Relaxed) {
                return Err("AI model download cancelled.".into());
            }
            let reply = agent
                .get(current.as_str())
                .call()
                .map_err(|error| format!("AI model download failed: {error}"))?;
            if reply.status().is_redirection() {
                let location = reply
                    .headers()
                    .get("location")
                    .and_then(|value| value.to_str().ok())
                    .ok_or("AI download redirect has no Location header.")?;
                let next = current.join(location).map_err(|error| error.to_string())?;
                current = allowed_download_url(next.as_str(), &initial_host)?;
            } else if reply.status().is_success() {
                response = Some(reply);
                break;
            } else {
                return Err(format!("AI download returned HTTP {}.", reply.status()));
            }
        }
        let mut response = response.ok_or("AI download exceeded redirect limit.")?;
        write_verified_stream(
            response.body_mut().as_reader(),
            artifact,
            &part,
            cancel,
            &mut progress,
        )?;
        if destination.exists() {
            std::fs::remove_file(destination)
                .map_err(|error| format!("Cannot replace invalid AI model file: {error}"))?;
        }
        std::fs::rename(&part, destination)
            .map_err(|error| format!("Cannot install AI model file: {error}"))?;
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    result
}

pub struct ManagedModel {
    pub directory: PathBuf,
    pub weights: Option<PathBuf>,
}

pub struct RuntimeArchives {
    pub uv: PathBuf,
    pub python: PathBuf,
}

pub fn download_runtime_archives(
    cancel: &AtomicBool,
    mut progress: impl FnMut(String, u64, u64),
) -> Result<RuntimeArchives, String> {
    let platform = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => "windows-x86_64",
        ("linux", "x86_64") => "linux-x86_64",
        _ => {
            return Err(
                "The managed AI runtime currently supports Windows and Linux x64 only.".into(),
            );
        }
    };
    let manifest = parse_manifest(LOCKFILE.as_bytes())?;
    let manager = manifest
        .runtime_managers
        .iter()
        .find(|item| item.platform == platform)
        .expect("validated manager platform");
    let python = manifest
        .python_distributions
        .iter()
        .find(|item| item.platform == platform)
        .expect("validated Python platform");
    let root = managed_root()?.join("downloads");
    std::fs::create_dir_all(&root).map_err(|error| error.to_string())?;
    let mut download = |destination: &str, url: &str, sha256: &str, bytes: u64, license: &str| {
        let artifact = Artifact {
            destination: destination.to_owned(),
            url: url.to_owned(),
            sha256: sha256.to_owned(),
            bytes,
            license: license.to_owned(),
        };
        let path = root.join(destination);
        if verify_file(&path, &artifact, cancel).is_err() {
            if cancel.load(Ordering::Relaxed) {
                return Err("AI runtime download cancelled.".into());
            }
            progress(destination.to_owned(), 0, bytes);
            download_file(&artifact, &path, cancel, |received| {
                progress(destination.to_owned(), received, bytes)
            })?;
        }
        progress(destination.to_owned(), bytes, bytes);
        Ok::<PathBuf, String>(path)
    };
    let uv = download(
        &manager.destination,
        &manager.url,
        &manager.sha256,
        manager.bytes,
        &manager.license,
    )?;
    let python = download(
        &python.destination,
        &python.url,
        &python.sha256,
        python.bytes,
        &python.license,
    )?;
    Ok(RuntimeArchives { uv, python })
}

pub fn download_managed_model(
    id: &str,
    cancel: &AtomicBool,
    mut progress: impl FnMut(String, u64, u64),
) -> Result<ManagedModel, String> {
    let manifest = parse_manifest(LOCKFILE.as_bytes())?;
    let model = manifest
        .models
        .iter()
        .find(|model| model.id == id)
        .ok_or("Unsupported AI model choice.")?;
    let directory = managed_root()?.join("models").join(id);
    std::fs::create_dir_all(&directory)
        .map_err(|error| format!("Cannot create managed AI model folder: {error}"))?;
    for artifact in &model.artifacts {
        if cancel.load(Ordering::Relaxed) {
            return Err("AI model download cancelled.".into());
        }
        let target = directory.join(&artifact.destination);
        if SHARED_CONFIGS
            .iter()
            .any(|(name, _)| *name == artifact.destination)
        {
            let bytes = SHARED_CONFIGS
                .iter()
                .find(|(name, _)| *name == artifact.destination)
                .expect("known bundled configuration")
                .1;
            std::fs::create_dir_all(target.parent().expect("model file has parent"))
                .map_err(|error| error.to_string())?;
            std::fs::write(&target, bytes).map_err(|error| error.to_string())?;
        } else {
            let existing = verify_file(&target, artifact, cancel);
            if cancel.load(Ordering::Relaxed) {
                return Err("AI model download cancelled.".into());
            }
            if existing.is_err() {
                progress(artifact.destination.clone(), 0, artifact.bytes);
                download_file(artifact, &target, cancel, |received| {
                    progress(artifact.destination.clone(), received, artifact.bytes)
                })?;
            }
        }
        if SHARED_CONFIGS
            .iter()
            .any(|(name, _)| *name == artifact.destination)
        {
            verify_file(&target, artifact, cancel)?;
        }
        progress(artifact.destination.clone(), artifact.bytes, artifact.bytes);
    }
    let weights = (id == "gguf-q8-0").then(|| directory.join("Kandinsky-ImageSR-2.0-x1-Q8_0.gguf"));
    crate::ai::check_model_bundle(&directory, weights.as_deref())?;
    Ok(ManagedModel { directory, weights })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn checked_in_manifest_is_complete_and_rejects_missing_hashes() {
        parse_manifest(LOCKFILE.as_bytes()).unwrap();
        let mut value: Value = serde_json::from_str(LOCKFILE).unwrap();
        value["models"][0]["artifacts"][0]["sha256"] = Value::String(String::new());
        assert!(parse_manifest(value.to_string().as_bytes()).is_err());
        value["models"][0]["artifacts"][0]["sha256"] = Value::String("0".repeat(64));
        assert!(parse_manifest(value.to_string().as_bytes()).is_err());
        let mut value: Value = serde_json::from_str(LOCKFILE).unwrap();
        value["models"][0]["artifacts"]
            .as_array_mut()
            .unwrap()
            .pop();
        assert!(parse_manifest(value.to_string().as_bytes()).is_err());
        let mut value: Value = serde_json::from_str(LOCKFILE).unwrap();
        value["models"][0]["artifacts"][0]["url"] =
            Value::String("https://example.com/model_index.json".into());
        assert!(parse_manifest(value.to_string().as_bytes()).is_err());
        let mut value: Value = serde_json::from_str(LOCKFILE).unwrap();
        value["runtime_managers"][0]["bytes"] = Value::from(0);
        assert!(parse_manifest(value.to_string().as_bytes()).is_err());
        let mut value: Value = serde_json::from_str(LOCKFILE).unwrap();
        value["python_distributions"][0]["sha256"] = Value::String(String::new());
        assert!(parse_manifest(value.to_string().as_bytes()).is_err());
        let mut value: Value = serde_json::from_str(LOCKFILE).unwrap();
        value["source_archive"]["sha256"] = Value::String("0".repeat(64));
        assert!(parse_manifest(value.to_string().as_bytes()).is_err());
        let mut value: Value = serde_json::from_str(LOCKFILE).unwrap();
        value["bundled_wheel"]["sha256"] = Value::String("0".repeat(64));
        assert!(parse_manifest(value.to_string().as_bytes()).is_err());
    }

    #[test]
    fn verifier_rejects_changed_bytes_even_with_correct_size() {
        let root = std::env::temp_dir().join(format!(
            "atlas-ai-integrity-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&root).unwrap();
        let path = root.join("sample.bin");
        std::fs::write(&path, b"known").unwrap();
        let mut hash = Sha256::new();
        hash.update(b"known");
        let artifact = Artifact {
            destination: "sample.bin".into(),
            url: String::new(),
            sha256: hash.finalize_hex(),
            bytes: 5,
            license: "MIT".into(),
        };
        let cancel = AtomicBool::new(false);
        verify_file(&path, &artifact, &cancel).unwrap();
        std::fs::write(&path, b"other").unwrap();
        assert!(
            verify_file(&path, &artifact, &cancel)
                .unwrap_err()
                .contains("SHA-256")
        );
        cancel.store(true, Ordering::Relaxed);
        assert!(
            verify_file(&path, &artifact, &cancel)
                .unwrap_err()
                .contains("cancelled")
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn download_stream_rejects_tampering_and_excess_bytes() {
        let root = std::env::temp_dir().join(format!(
            "atlas-ai-download-check-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&root).unwrap();
        let part = root.join("model.part");
        let mut hash = Sha256::new();
        hash.update(b"known");
        let artifact = Artifact {
            destination: "model.bin".into(),
            url: String::new(),
            sha256: hash.finalize_hex(),
            bytes: 5,
            license: "MIT".into(),
        };
        let cancel = AtomicBool::new(false);
        write_verified_stream(&b"known"[..], &artifact, &part, &cancel, |_| {}).unwrap();
        assert!(
            write_verified_stream(&b"other"[..], &artifact, &part, &cancel, |_| {})
                .unwrap_err()
                .contains("SHA-256")
        );
        assert!(
            write_verified_stream(&b"known!"[..], &artifact, &part, &cancel, |_| {})
                .unwrap_err()
                .contains("exceeds")
        );
        cancel.store(true, Ordering::Relaxed);
        assert!(
            write_verified_stream(&b"known"[..], &artifact, &part, &cancel, |_| {})
                .unwrap_err()
                .contains("cancelled")
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn download_redirects_stay_on_approved_https_hosts() {
        assert!(
            allowed_download_url("https://cas-bridge.xethub.hf.co/file", "huggingface.co").is_ok()
        );
        for value in [
            "http://huggingface.co/file",
            "https://huggingface.co.evil.example/file",
            "https://user@huggingface.co/file",
            "https://huggingface.co:8443/file",
            "https://github.com/file",
        ] {
            assert!(
                allowed_download_url(value, "huggingface.co").is_err(),
                "{value}"
            );
        }
    }
}
