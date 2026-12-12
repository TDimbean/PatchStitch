use crate::sha256::Sha256;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

pub const MAPS: [MapKind; 5] = [
    MapKind::Albedo,
    MapKind::Height,
    MapKind::Roughness,
    MapKind::Normal,
    MapKind::Metallic,
];

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum MapKind {
    Albedo,
    Height,
    Roughness,
    Normal,
    Metallic,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MissingPbrMap {
    pub material_id: u64,
    pub material_name: String,
    pub map: MapKind,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResizeFilter {
    #[default]
    Lanczos3,
    Bicubic,
    Nearest,
}

impl ResizeFilter {
    pub fn label(self) -> &'static str {
        match self {
            Self::Lanczos3 => "Lanczos3",
            Self::Bicubic => "Bicubic",
            Self::Nearest => "Nearest",
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            Self::Lanczos3 => "built_in_lanczos3",
            Self::Bicubic => "built_in_bicubic",
            Self::Nearest => "built_in_nearest",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Upscaler {
    #[default]
    BuiltIn,
    Kandinsky,
}

impl Upscaler {
    pub fn label(self) -> &'static str {
        match self {
            Self::BuiltIn => "Built-in",
            Self::Kandinsky => "Kandinsky ImageSR 2.0",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct AiSettings {
    pub upscaler: Upscaler,
    pub runtime_python: Option<PathBuf>,
    pub model_dir: Option<PathBuf>,
    pub transformer_weights: Option<PathBuf>,
    pub creativity: u8,
    pub enhance_native: bool,
}

impl Default for AiSettings {
    fn default() -> Self {
        Self {
            upscaler: Upscaler::BuiltIn,
            runtime_python: None,
            model_dir: None,
            transformer_weights: None,
            creativity: 4,
            enhance_native: false,
        }
    }
}

impl MapKind {
    pub fn index(self) -> usize {
        match self {
            Self::Albedo => 0,
            Self::Height => 1,
            Self::Roughness => 2,
            Self::Normal => 3,
            Self::Metallic => 4,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Albedo => "Albedo",
            Self::Height => "Height",
            Self::Roughness => "Roughness",
            Self::Normal => "Normal",
            Self::Metallic => "Metallic",
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            Self::Albedo => "albedo",
            Self::Height => "height",
            Self::Roughness => "roughness",
            Self::Normal => "normal",
            Self::Metallic => "metallic",
        }
    }
    pub fn suffix(self) -> &'static str {
        match self {
            Self::Albedo => "albedo",
            Self::Height => "height",
            Self::Roughness => "rough",
            Self::Normal => "normal",
            Self::Metallic => "metal",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Source {
    pub path: PathBuf,
    pub width: u32,
    pub height: u32,
    pub has_alpha: bool,
    #[serde(default)]
    pub icc_profile_present: Option<bool>,
    #[serde(default)]
    pub format: String,
    #[serde(default)]
    pub sha256: String,
    #[serde(default)]
    pub file_size: u64,
    #[serde(default)]
    pub modified_ns: Option<u128>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SourceFileStatus {
    Available,
    Changed,
    Missing,
}

fn modified_ns(metadata: &std::fs::Metadata) -> Option<u128> {
    metadata
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()
        .map(|duration| duration.as_nanos())
}

fn sha256_file(path: &Path) -> Result<String, String> {
    let mut file = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut hash = Sha256::new();
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let count = file
            .read(&mut buffer)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        if count == 0 {
            break;
        }
        hash.update(&buffer[..count]);
    }
    Ok(hash.finalize_hex())
}

impl Source {
    pub fn open(path: PathBuf) -> Result<Self, String> {
        let (raw_width, raw_height) = crate::decode::probe(&path)?;
        if raw_width == 0
            || raw_height == 0
            || u64::from(raw_width) * u64::from(raw_height) > 200_000_000
        {
            return Err(format!(
                "{}: dimensions are invalid or too large",
                path.display()
            ));
        }
        let image = crate::decode::load_oriented(&path)?;
        let (width, height) = (image.width(), image.height());
        let metadata = std::fs::metadata(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let format = if path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("avif"))
        {
            "AVIF".to_owned()
        } else {
            image::ImageReader::open(&path)
                .map_err(|e| format!("{}: {e}", path.display()))?
                .with_guessed_format()
                .map_err(|e| format!("{}: {e}", path.display()))?
                .format()
                .map(|format| format!("{format:?}").to_uppercase())
                .unwrap_or_else(|| "UNKNOWN".to_owned())
        };
        let sha256 = sha256_file(&path)?;
        let icc_profile_present = crate::decode::has_icc_profile(&path)?;
        Ok(Self {
            path,
            width,
            height,
            has_alpha: image.color().has_alpha(),
            icc_profile_present: Some(icc_profile_present),
            format,
            sha256,
            file_size: metadata.len(),
            modified_ns: modified_ns(&metadata),
        })
    }
    pub fn filename(&self) -> String {
        self.path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string()
    }
    pub fn exists(&self) -> bool {
        self.path.is_file()
    }
    pub fn format_label(&self) -> String {
        if self.format.is_empty() {
            self.path
                .extension()
                .map(|ext| ext.to_string_lossy().to_uppercase())
                .unwrap_or_else(|| "UNKNOWN".to_owned())
        } else {
            self.format.clone()
        }
    }
    pub fn ratio_label(&self) -> String {
        let mut a = self.width;
        let mut b = self.height;
        while b != 0 {
            (a, b) = (b, a % b);
        }
        match (self.width.checked_div(a), self.height.checked_div(a)) {
            (Some(width), Some(height)) => format!("{width}:{height}"),
            _ => "?".to_owned(),
        }
    }
    pub fn file_status(&self) -> SourceFileStatus {
        let Ok(metadata) = std::fs::metadata(&self.path) else {
            return SourceFileStatus::Missing;
        };
        if self.sha256.is_empty()
            || (self.file_size != 0 && metadata.len() != self.file_size)
            || self
                .modified_ns
                .is_some_and(|recorded| modified_ns(&metadata) != Some(recorded))
        {
            SourceFileStatus::Changed
        } else {
            SourceFileStatus::Available
        }
    }
    pub fn verify_unchanged(&self) -> Result<(), String> {
        if self.sha256.is_empty() {
            return Err(format!(
                "{} has no recorded fingerprint. Reattach it before generating.",
                self.filename()
            ));
        }
        if sha256_file(&self.path)? != self.sha256 {
            return Err(format!(
                "{} changed since import. Reattach it to use the current file.",
                self.filename()
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct PbrPreset {
    pub relief_strength: f64,
    pub roughness_noise_depth: f64,
    pub metallic_noise_depth: f64,
}

impl Default for PbrPreset {
    fn default() -> Self {
        Self {
            relief_strength: 1.0,
            roughness_noise_depth: 0.2,
            metallic_noise_depth: 0.2,
        }
    }
}

impl PbrPreset {
    pub fn validate(self) -> bool {
        self.relief_strength.is_finite()
            && (0.1..=5.0).contains(&self.relief_strength)
            && self.roughness_noise_depth.is_finite()
            && (0.0..=1.0).contains(&self.roughness_noise_depth)
            && self.metallic_noise_depth.is_finite()
            && (0.0..=1.0).contains(&self.metallic_noise_depth)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Material {
    pub id: u64,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub importance: u32,
    pub sources: [Option<Source>; 5],
    #[serde(default)]
    pub normal_directx: bool,
    #[serde(default = "default_seamless")]
    pub seamless: bool,
    #[serde(default)]
    pub pbr_preset: PbrPreset,
}

fn default_seamless() -> bool {
    true
}

impl Material {
    pub fn source(&self, map: MapKind) -> Option<&Source> {
        self.sources[map.index()].as_ref()
    }
    pub fn albedo(&self) -> &Source {
        self.sources[0].as_ref().expect("Albedo required")
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Project {
    pub schema_version: u32,
    pub atlas_name: String,
    pub width: u32,
    pub height: u32,
    pub selected_maps: [bool; 5],
    pub output_dir: PathBuf,
    pub next_id: u64,
    pub seed: u64,
    #[serde(default)]
    pub resize_filter: ResizeFilter,
    #[serde(default)]
    pub ai: AiSettings,
    #[serde(default)]
    pub last_layout: Option<LayoutSummary>,
    #[serde(default)]
    pub pbr_helper_path: Option<PathBuf>,
    #[serde(default)]
    pub pbr_engine_version: Option<String>,
    pub materials: Vec<Material>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LayoutSummary {
    pub seed: u64,
    pub width: u32,
    pub height: u32,
    pub material_count: usize,
    pub used_pixels: u64,
    pub unused_pixels: u64,
    pub coverage_fraction: f64,
    pub candidates_tested: u64,
    pub priority_score: f64,
}

impl Default for Project {
    fn default() -> Self {
        let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        let desktop = home.join("Desktop");
        let output_dir = if desktop.is_dir() { desktop } else { home };
        Self {
            schema_version: 1,
            atlas_name: "Untitled atlas".into(),
            width: 2048,
            height: 2048,
            selected_maps: [true, false, false, false, false],
            output_dir,
            next_id: 1,
            seed: 42,
            resize_filter: ResizeFilter::default(),
            ai: AiSettings::default(),
            last_layout: None,
            pbr_helper_path: None,
            pbr_engine_version: None,
            materials: vec![],
        }
    }
}

impl Project {
    pub fn validate_structure(&self) -> Result<(), String> {
        if self.schema_version != 1 {
            return Err(format!(
                "Unsupported project schema version {}.",
                self.schema_version
            ));
        }
        if self.width == 0 || self.height == 0 {
            return Err("Atlas dimensions must be positive.".into());
        }
        if u64::from(self.width) * u64::from(self.height) > 100_000_000 {
            return Err("Atlas exceeds the 100 million pixel safety limit.".into());
        }
        if !self.selected_maps[0] {
            return Err("Albedo must remain selected.".into());
        }
        if self
            .pbr_engine_version
            .as_ref()
            .is_some_and(|version| version.trim().is_empty())
        {
            return Err("Saved AwesomeBump engine version is empty.".into());
        }
        if self.ai.creativity > 8 {
            return Err("Kandinsky creativity must be between 0 and 8.".into());
        }
        if let Some(previous) = &self.last_layout
            && (previous.width == 0
                || previous.height == 0
                || previous.material_count == 0
                || previous.candidates_tested == 0
                || previous.used_pixels == 0
                || previous.used_pixels.checked_add(previous.unused_pixels)
                    != Some(u64::from(previous.width) * u64::from(previous.height))
                || !previous.coverage_fraction.is_finite()
                || !(0.0..=1.0).contains(&previous.coverage_fraction)
                || !previous.priority_score.is_finite()
                || previous.priority_score < 0.0)
        {
            return Err("Saved last-layout metrics are invalid.".into());
        }
        let mut ids = HashSet::with_capacity(self.materials.len());
        let mut max_id = 0;
        for material in &self.materials {
            if material.id == 0 || !ids.insert(material.id) {
                return Err(format!(
                    "Project contains a zero or duplicate material ID #{}.",
                    material.id
                ));
            }
            max_id = max_id.max(material.id);
            if material.importance == 0 {
                return Err(format!("{}: importance must be at least 1.", material.name));
            }
            if !material.pbr_preset.validate() {
                return Err(format!(
                    "{} has invalid AwesomeBump settings.",
                    material.name
                ));
            }
            if material.sources[0].is_none() {
                return Err(format!("{}: Albedo is required.", material.name));
            }
            for map in MAPS {
                if let Some(source) = material.source(map)
                    && (source.width == 0
                        || source.height == 0
                        || u64::from(source.width) * u64::from(source.height) > 200_000_000)
                {
                    return Err(format!(
                        "{} / {} has invalid saved dimensions {}×{}. Relink the source.",
                        material.name,
                        map.label(),
                        source.width,
                        source.height
                    ));
                }
            }
        }
        if self.next_id == 0 || self.next_id <= max_id {
            return Err(format!(
                "Project next_id {} must be greater than every material ID (highest {}).",
                self.next_id, max_id
            ));
        }
        Ok(())
    }
    pub fn missing_pbr_maps(&self) -> Vec<MissingPbrMap> {
        self.materials
            .iter()
            .flat_map(|material| {
                MAPS.into_iter()
                    .skip(1)
                    .filter(|&map| {
                        self.selected_maps[map.index()] && material.source(map).is_none()
                    })
                    .map(move |map| MissingPbrMap {
                        material_id: material.id,
                        material_name: material.name.clone(),
                        map,
                    })
            })
            .collect()
    }
    pub fn upgrade_legacy_sources(&mut self) -> bool {
        let mut upgraded = false;
        for material in &mut self.materials {
            for source in material.sources.iter_mut().flatten() {
                if source.sha256.is_empty()
                    && let Ok(current) = Source::open(source.path.clone())
                    && (current.width, current.height) == (source.width, source.height)
                {
                    *source = current;
                    upgraded = true;
                } else if source.icc_profile_present.is_none()
                    && let Ok(present) = crate::decode::has_icc_profile(&source.path)
                {
                    source.icc_profile_present = Some(present);
                    upgraded = true;
                }
            }
        }
        upgraded
    }
    pub fn add_albedo(&mut self, path: PathBuf) -> Result<u64, String> {
        let next_id = self
            .next_id
            .checked_add(1)
            .ok_or("Material ID space is exhausted; cannot add another material.")?;
        if self.next_id == 0 || self.materials.iter().any(|m| m.id == self.next_id) {
            return Err("Project material ID counter is invalid. Repair the project file.".into());
        }
        let source = Source::open(path)?;
        let stem = Path::new(&source.filename())
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        let base = if stem.trim().is_empty() {
            "Material"
        } else {
            stem.trim()
        };
        let mut name = base.to_owned();
        let mut number = 2;
        while self
            .materials
            .iter()
            .any(|m| m.name.eq_ignore_ascii_case(&name))
        {
            name = format!("{base} {number}");
            number += 1;
        }
        let id = self.next_id;
        self.next_id = next_id;
        self.materials.push(Material {
            id,
            name,
            description: String::new(),
            importance: 1,
            sources: [Some(source), None, None, None, None],
            normal_directx: false,
            seamless: true,
            pbr_preset: PbrPreset::default(),
        });
        Ok(id)
    }
    pub fn validate_sources_and_ratios(&self) -> Result<(), String> {
        self.validate_structure()?;
        if self.atlas_name.trim().is_empty() {
            return Err("Enter an atlas name.".into());
        }
        if self.materials.is_empty() {
            return Err("Add at least one Albedo image.".into());
        }
        for (i, material) in self.materials.iter().enumerate() {
            if material.name.trim().is_empty() {
                return Err(format!("Material #{} needs a name.", material.id));
            }
            if self.materials[..i]
                .iter()
                .any(|m| m.name.eq_ignore_ascii_case(&material.name))
            {
                return Err(format!("Duplicate material name: {}", material.name));
            }
            let albedo = material.sources[0]
                .as_ref()
                .ok_or_else(|| format!("{}: Albedo is required.", material.name))?;
            if !albedo.exists() {
                return Err(format!(
                    "{}: Albedo file is missing. Relink it in the inspector.",
                    material.name
                ));
            }
            for map in MAPS.iter().skip(1) {
                if !self.selected_maps[map.index()] {
                    continue;
                }
                let Some(source) = material.source(*map) else {
                    continue;
                };
                if !source.exists() {
                    return Err(format!(
                        "{} / {} file is missing. Relink it in the inspector.",
                        material.name,
                        map.label()
                    ));
                }
                if !matching_ratio(albedo, source) {
                    return Err(format!(
                        "{} / {}: {}x{} does not match Albedo {}x{} aspect ratio. Replace or clear this slot.",
                        material.name,
                        map.label(),
                        source.width,
                        source.height,
                        albedo.width,
                        albedo.height
                    ));
                }
            }
        }
        Ok(())
    }
    pub fn validate(&self) -> Result<(), String> {
        self.validate_sources_and_ratios()?;
        let missing = self.missing_pbr_maps();
        if missing.is_empty() {
            return Ok(());
        }
        if self
            .pbr_helper_path
            .as_ref()
            .is_some_and(|path| path.is_file())
        {
            return Ok(());
        }
        let names = missing
            .iter()
            .map(|work| format!("{} / {}", work.material_name, work.map.label()))
            .collect::<Vec<_>>()
            .join(", ");
        Err(format!(
            "Missing selected PBR maps: {names}. Select the built AwesomeBump helper, supply these sources, or deselect their maps."
        ))
    }
}

pub fn matching_ratio(a: &Source, b: &Source) -> bool {
    u128::from(a.width) * u128::from(b.height) == u128::from(a.height) * u128::from(b.width)
}

pub fn safe_filename(name: &str) -> String {
    let value: String = name
        .trim()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .take(100)
        .collect();
    let value = value.trim_matches('-');
    let value = if value.is_empty() { "atlas" } else { value };
    let upper = value.to_ascii_uppercase();
    if matches!(
        upper.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    ) {
        format!("atlas-{value}")
    } else {
        value.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    #[test]
    fn source_ratio_uses_exact_cross_products() {
        let albedo = Source {
            path: PathBuf::from("albedo.png"),
            width: 512,
            height: 512,
            has_alpha: false,
            icc_profile_present: Some(false),
            format: "PNG".into(),
            sha256: String::new(),
            file_size: 0,
            modified_ns: None,
        };
        let near = Source {
            path: PathBuf::from("normal.png"),
            width: 1024,
            height: 1023,
            ..albedo.clone()
        };
        assert!(!matching_ratio(&albedo, &near));
        let exact = Source {
            width: 1024,
            height: 1024,
            ..near
        };
        assert!(matching_ratio(&albedo, &exact));
    }
    #[test]
    fn export_stem_avoids_windows_devices() {
        assert_eq!(safe_filename("CON"), "atlas-CON");
        assert_eq!(safe_filename(" Rock / Moss "), "Rock---Moss");
    }

    #[test]
    fn missing_pbr_plan_uses_only_selected_empty_slots() {
        let path = PathBuf::from(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/tiny.avif"
        ));
        let mut project = Project {
            selected_maps: [true, true, true, true, false],
            ..Project::default()
        };
        project.add_albedo(path.clone()).unwrap();
        project.add_albedo(path).unwrap();
        project.materials[0].sources[MapKind::Height.index()] =
            project.materials[0].sources[0].clone();
        project.materials[1].sources[MapKind::Normal.index()] =
            project.materials[1].sources[0].clone();
        assert!(project.validate_sources_and_ratios().is_ok());
        let missing = project.missing_pbr_maps();
        assert_eq!(missing.len(), 4);
        assert_eq!(missing[0].map, MapKind::Roughness);
        assert_eq!(missing[1].map, MapKind::Normal);
        assert_eq!(missing[2].map, MapKind::Height);
        assert_eq!(missing[3].map, MapKind::Roughness);
        let error = project.validate().unwrap_err();
        assert!(error.contains("tiny / Roughness"));
        assert!(error.contains("tiny 2 / Height"));
        assert!(!error.contains("tiny / Height"));
    }

    #[test]
    fn older_projects_receive_valid_pbr_defaults() {
        let path = PathBuf::from(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/tiny.avif"
        ));
        let mut project = Project::default();
        project.add_albedo(path).unwrap();
        let mut saved = serde_json::to_value(&project).unwrap();
        saved["materials"][0]
            .as_object_mut()
            .unwrap()
            .remove("pbr_preset");
        saved.as_object_mut().unwrap().remove("pbr_engine_version");
        let mut reopened: Project = serde_json::from_value(saved).unwrap();
        assert!(reopened.pbr_engine_version.is_none());
        assert!(reopened.materials[0].pbr_preset.validate());
        assert_eq!(reopened.materials[0].pbr_preset.relief_strength, 1.0);
        reopened.materials[0].pbr_preset.relief_strength = 6.0;
        assert!(
            reopened
                .validate_structure()
                .unwrap_err()
                .contains("AwesomeBump")
        );
    }

    #[test]
    fn project_structure_rejects_bad_ids_and_saved_dimensions() {
        let path = PathBuf::from(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/tiny.avif"
        ));
        let mut project = Project::default();
        project.add_albedo(path.clone()).unwrap();
        project.add_albedo(path.clone()).unwrap();
        assert!(project.validate_structure().is_ok());

        project.materials[1].id = project.materials[0].id;
        assert!(
            project
                .validate_structure()
                .unwrap_err()
                .contains("duplicate material ID")
        );
        project.materials[1].id = 2;

        project.next_id = 2;
        assert!(
            project
                .validate_structure()
                .unwrap_err()
                .contains("next_id")
        );
        project.next_id = 3;

        project.materials[0].sources[0].as_mut().unwrap().width = 0;
        assert!(
            project
                .validate_structure()
                .unwrap_err()
                .contains("invalid saved dimensions")
        );
        assert!(crate::layout::optimize(&project).is_err());
        project.materials[0].sources[0].as_mut().unwrap().width = 16;

        project.next_id = u64::MAX;
        assert!(
            project
                .add_albedo(path)
                .unwrap_err()
                .contains("ID space is exhausted")
        );
        assert_eq!(project.materials.len(), 2);
    }
}
