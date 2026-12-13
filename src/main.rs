#![cfg_attr(all(target_os = "windows", not(test)), windows_subsystem = "windows")]

#[cfg(feature = "agent-testing")]
mod agent;
mod ai;
mod ai_integrity;
mod ai_runtime_install;
mod decode;
mod export;
mod layout;
mod model;
mod pbr;
mod persist;
mod resample;
mod resource;
mod schema;
mod settings;
mod sha256;

use crate::layout::Layout;
use crate::model::{
    LayoutSummary, MAPS, MapKind, Project, ResizeFilter, Source, SourceFileStatus, Upscaler,
    matching_ratio,
};
use eframe::egui::{self, Color32, RichText, Stroke, TextureHandle, Vec2};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

enum JobMessage {
    Progress(String),
    Optimized(Result<Layout, String>),
    Generated(Result<(export::ExportOutcome, String), String>),
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum PreviewMode {
    Layout,
    Map(MapKind),
}

fn zoom_pan_at(pan: Vec2, center: egui::Pos2, pointer: egui::Pos2, old: f32, new: f32) -> Vec2 {
    pan + (pointer - center - pan) * (1.0 - new / old)
}

struct PreviewPixels {
    width: usize,
    height: usize,
    rgba: Vec<u8>,
}

struct PreviewJob {
    path: PathBuf,
    receiver: Receiver<Result<PreviewPixels, String>>,
}

#[derive(Clone, Copy)]
enum PendingAction {
    New,
    Open,
}

struct Studio {
    project: Project,
    history: Vec<Project>,
    history_index: usize,
    saved_history_index: Option<usize>,
    project_path: Option<PathBuf>,
    selected_id: Option<u64>,
    layout: Option<Layout>,
    layout_stale: bool,
    unsaved: bool,
    status: String,
    error: Option<String>,
    job: Option<Receiver<JobMessage>>,
    cancel_token: Option<Arc<AtomicBool>>,
    revision: u64,
    job_revision: u64,
    last_export: Option<PathBuf>,
    export_warnings: Vec<String>,
    last_export_stem: Option<String>,
    last_export_revision: u64,
    preview_mode: PreviewMode,
    preview_scale: Option<f32>,
    preview_pan: Vec2,
    preview_textures: HashMap<PathBuf, TextureHandle>,
    preview_job: Option<PreviewJob>,
    preview_error: Option<String>,
    failed_preview_path: Option<PathBuf>,
    thumbnails: HashMap<PathBuf, TextureHandle>,
    show_help: bool,
    show_ai_settings: bool,
    ai_model_choice: &'static str,
    ai_download_job: Option<Receiver<Result<ai_integrity::ManagedModel, String>>>,
    ai_download_progress: Option<Receiver<(String, u64, u64)>>,
    ai_download_cancel: Option<Arc<AtomicBool>>,
    ai_download_status: String,
    ai_runtime_job: Option<Receiver<Result<PathBuf, String>>>,
    ai_runtime_progress: Option<Receiver<String>>,
    ai_runtime_cancel: Option<Arc<AtomicBool>>,
    ai_runtime_status: String,
    pending_action: Option<PendingAction>,
    pending_export_conflict: bool,
    pending_drop: Vec<PathBuf>,
}

impl Studio {
    fn start_ai_model_download(&mut self) {
        if self.ai_download_job.is_some() {
            return;
        }
        let id = self.ai_model_choice.to_owned();
        let (result_sender, result_receiver) = mpsc::channel();
        let (progress_sender, progress_receiver) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let worker_cancel = cancel.clone();
        self.ai_download_job = Some(result_receiver);
        self.ai_download_progress = Some(progress_receiver);
        self.ai_download_cancel = Some(cancel);
        self.ai_download_status = "Preparing verified model download…".into();
        std::thread::spawn(move || {
            let result = ai_integrity::download_managed_model(
                &id,
                &worker_cancel,
                |file, received, total| {
                    let _ = progress_sender.send((file, received, total));
                },
            );
            let _ = result_sender.send(result);
        });
    }

    fn start_ai_model_verify(&mut self) {
        if self.ai_download_job.is_some() {
            return;
        }
        let Some(directory) = self.project.ai.model_dir.clone() else {
            self.ai_download_status = "Choose a model bundle first.".into();
            return;
        };
        let weights = self.project.ai.transformer_weights.clone();
        let (sender, receiver) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let worker_cancel = cancel.clone();
        self.ai_download_job = Some(receiver);
        self.ai_download_cancel = Some(cancel);
        self.ai_download_status = "Checking model headers, sizes, and SHA-256…".into();
        std::thread::spawn(move || {
            let result = ai::check_model_bundle(&directory, weights.as_deref())
                .and_then(|_| {
                    ai_integrity::verify_model_bundle(
                        &directory,
                        weights.as_deref(),
                        &worker_cancel,
                    )
                })
                .map(|_| ai_integrity::ManagedModel { directory, weights });
            let _ = sender.send(result);
        });
    }

    fn start_ai_runtime_install(&mut self) {
        if self.ai_runtime_job.is_some() {
            return;
        }
        let (sender, receiver) = mpsc::channel();
        let (progress_sender, progress_receiver) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let worker_cancel = cancel.clone();
        self.ai_runtime_job = Some(receiver);
        self.ai_runtime_progress = Some(progress_receiver);
        self.ai_runtime_cancel = Some(cancel);
        self.ai_runtime_status = "Preparing isolated Python installation…".into();
        std::thread::spawn(move || {
            let result = ai_runtime_install::install(&worker_cancel, |message| {
                let _ = progress_sender.send(message);
            });
            let _ = sender.send(result);
        });
    }

    fn poll_ai_runtime_install(&mut self, ctx: &egui::Context) {
        if let Some(receiver) = &self.ai_runtime_progress {
            while let Ok(message) = receiver.try_recv() {
                self.ai_runtime_status = message;
            }
        }
        if let Some(receiver) = &self.ai_runtime_job {
            if let Ok(result) = receiver.try_recv() {
                self.ai_runtime_job = None;
                self.ai_runtime_progress = None;
                self.ai_runtime_cancel = None;
                match result {
                    Ok(python) => {
                        if self.project.ai.runtime_python.as_ref() != Some(&python) {
                            self.project.ai.runtime_python = Some(python);
                            self.changed(false);
                        }
                        self.ai_runtime_status = "Isolated Python packages installed. CUDA readiness still requires a successful model inference self-test.".into();
                    }
                    Err(error) => {
                        self.ai_runtime_status = error;
                    }
                }
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
            }
        }
    }

    fn poll_ai_model_download(&mut self, ctx: &egui::Context) {
        if let Some(receiver) = &self.ai_download_progress {
            while let Ok((file, received, total)) = receiver.try_recv() {
                self.ai_download_status = format!(
                    "{}: {:.1} / {:.1} MiB",
                    file,
                    received as f64 / 1_048_576.0,
                    total as f64 / 1_048_576.0
                );
            }
        }
        if let Some(receiver) = &self.ai_download_job {
            if let Ok(result) = receiver.try_recv() {
                self.ai_download_job = None;
                self.ai_download_progress = None;
                self.ai_download_cancel = None;
                match result {
                    Ok(model) => {
                        if self.project.ai.model_dir.as_ref() != Some(&model.directory)
                            || self.project.ai.transformer_weights != model.weights
                        {
                            self.project.ai.model_dir = Some(model.directory);
                            self.project.ai.transformer_weights = model.weights;
                            self.changed(false);
                        }
                        self.ai_download_status = "Model verified and selected. CUDA readiness still requires a working isolated Python runtime and inference self-test.".into();
                    }
                    Err(error) => {
                        self.ai_download_status = error;
                    }
                }
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
            }
        }
    }

    fn new() -> Self {
        let mut project = Project::default();
        if let Some(last_output_dir) = settings::load_last_output_dir() {
            project.output_dir = last_output_dir;
        }
        Self {
            history: vec![project.clone()],
            history_index: 0,
            saved_history_index: Some(0),
            project,
            project_path: None,
            selected_id: None,
            layout: None,
            layout_stale: true,
            unsaved: false,
            status: "Add Albedo images to begin.".into(),
            error: None,
            job: None,
            cancel_token: None,
            revision: 0,
            job_revision: 0,
            last_export: None,
            export_warnings: Vec::new(),
            last_export_stem: None,
            last_export_revision: 0,
            preview_mode: PreviewMode::Layout,
            preview_scale: None,
            preview_pan: Vec2::ZERO,
            preview_textures: HashMap::new(),
            preview_job: None,
            preview_error: None,
            failed_preview_path: None,
            thumbnails: HashMap::new(),
            show_help: false,
            show_ai_settings: false,
            ai_model_choice: "gguf-q8-0",
            ai_download_job: None,
            ai_download_progress: None,
            ai_download_cancel: None,
            ai_download_status: String::new(),
            ai_runtime_job: None,
            ai_runtime_progress: None,
            ai_runtime_cancel: None,
            ai_runtime_status: String::new(),
            pending_action: None,
            pending_export_conflict: false,
            pending_drop: Vec::new(),
        }
    }
    fn remember_output_dir(&mut self) {
        if let Err(error) = settings::save_last_output_dir(&self.project.output_dir) {
            self.status = format!(
                "{} · Could not remember output folder: {error}",
                self.status
            );
        }
    }
    fn reset_new_project(&mut self) {
        if let Some(cancel) = &self.ai_download_cancel {
            cancel.store(true, Ordering::Relaxed);
        }
        if let Some(cancel) = &self.ai_runtime_cancel {
            cancel.store(true, Ordering::Relaxed);
        }
        let output_dir = self.project.output_dir.clone();
        *self = Self::new();
        if output_dir.is_dir() {
            self.project.output_dir = output_dir;
            self.history[0] = self.project.clone();
            self.remember_output_dir();
        }
    }
    fn changed(&mut self, layout: bool) {
        self.pending_export_conflict = false;
        self.history.truncate(self.history_index + 1);
        if self
            .saved_history_index
            .is_some_and(|index| index > self.history_index)
        {
            self.saved_history_index = None;
        }
        self.history.push(self.project.clone());
        self.history_index += 1;
        if self.history.len() > 100 {
            self.history.remove(0);
            self.history_index -= 1;
            self.saved_history_index = self
                .saved_history_index
                .and_then(|index| index.checked_sub(1));
        }
        self.revision = self.revision.wrapping_add(1);
        self.unsaved = self.saved_history_index != Some(self.history_index);
        if layout {
            self.layout_stale = true;
        }
        self.error = None;
    }
    fn restore_history(&mut self) {
        self.project = self.history[self.history_index].clone();
        self.revision = self.revision.wrapping_add(1);
        self.unsaved = self.saved_history_index != Some(self.history_index);
        self.layout_stale = true;
        self.error = None;
        self.thumbnails.clear();
        if !self
            .project
            .materials
            .iter()
            .any(|material| Some(material.id) == self.selected_id)
        {
            self.selected_id = self.project.materials.first().map(|material| material.id);
        }
    }
    fn undo(&mut self) {
        if self.job.is_none() && self.history_index > 0 {
            self.history_index -= 1;
            self.restore_history();
            self.status = "Project edit undone. Optimize the layout before generating.".into();
        }
    }
    fn redo(&mut self) {
        if self.job.is_none() && self.history_index + 1 < self.history.len() {
            self.history_index += 1;
            self.restore_history();
            self.status = "Project edit redone. Optimize the layout before generating.".into();
        }
    }
    fn add_paths(&mut self, paths: Vec<PathBuf>) {
        let mut added = 0;
        for path in paths {
            match self.project.add_albedo(path) {
                Ok(id) => {
                    self.selected_id = Some(id);
                    added += 1;
                }
                Err(e) => self.error = Some(e),
            }
        }
        if added > 0 {
            self.changed(true);
            self.status = format!(
                "Added {added} material{}.",
                if added == 1 { "" } else { "s" }
            );
        }
    }
    fn save(&mut self, save_as: bool) {
        let path = if save_as || self.project_path.is_none() {
            rfd::FileDialog::new()
                .add_filter("Atlas project", &["atlasproj"])
                .set_file_name("atlas.atlasproj")
                .save_file()
        } else {
            self.project_path.clone()
        };
        let Some(path) = path else {
            return;
        };
        let mut path = path;
        if path.extension().is_none() {
            path.set_extension("atlasproj");
        }
        match serde_json::to_vec_pretty(&self.project)
            .map_err(|e| e.to_string())
            .and_then(|bytes| persist::write_atomic(&path, &bytes))
        {
            Ok(()) => {
                self.project_path = Some(path);
                self.saved_history_index = Some(self.history_index);
                self.unsaved = false;
                self.status = "Project saved.".into();
                self.error = None;
                self.remember_output_dir();
            }
            Err(e) => self.error = Some(format!("Could not save project: {e}")),
        }
    }
    fn open(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Atlas project", &["atlasproj"])
            .pick_file()
        else {
            return;
        };
        let result = std::fs::read(&path)
            .map_err(|e| e.to_string())
            .and_then(|bytes| serde_json::from_slice::<Project>(&bytes).map_err(|e| e.to_string()))
            .and_then(|project| {
                project.validate_structure()?;
                Ok(project)
            });
        match result {
            Ok(mut project) => {
                let upgraded = project.upgrade_legacy_sources();
                self.selected_id = project.materials.first().map(|m| m.id);
                self.history = vec![project.clone()];
                self.history_index = 0;
                self.saved_history_index = if upgraded { None } else { Some(0) };
                self.project = project;
                self.project_path = Some(path);
                self.layout = None;
                self.layout_stale = true;
                self.unsaved = upgraded;
                self.error = None;
                self.thumbnails.clear();
                self.last_export = None;
                self.export_warnings.clear();
                self.last_export_stem = None;
                self.preview_mode = PreviewMode::Layout;
                self.preview_scale = None;
                self.preview_pan = Vec2::ZERO;
                self.preview_textures.clear();
                self.preview_job = None;
                self.preview_error = None;
                self.failed_preview_path = None;
                self.status = if upgraded {
                    "Project opened. Source metadata was updated; save to keep it.".into()
                } else {
                    "Project opened. Optimize the layout to preview it.".into()
                };
                self.remember_output_dir();
            }
            Err(e) => self.error = Some(format!("Could not open project: {e}")),
        }
    }
    fn start_optimize(&mut self) {
        if self.job.is_some() {
            return;
        }
        let project = self.project.clone();
        let token = Arc::new(AtomicBool::new(false));
        let worker_token = token.clone();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(JobMessage::Optimized(layout::optimize_with_cancel(
                &project,
                &worker_token,
            )));
        });
        self.job = Some(rx);
        self.cancel_token = Some(token);
        self.job_revision = self.revision;
        self.error = None;
        self.status = "Searching legal edge-only layouts…".into();
    }
    fn start_generate(&mut self, conflict: export::ExportConflict) {
        if self.job.is_some() {
            return;
        }
        if let Err(e) = self.project.validate() {
            self.error = Some(e);
            return;
        }
        let Some(layout) = self.layout.clone() else {
            self.error = Some("Optimize the layout before generating.".into());
            return;
        };
        if self.layout_stale {
            self.error = Some("The layout changed. Optimize again before generating.".into());
            return;
        }
        let project = self.project.clone();
        let token = Arc::new(AtomicBool::new(false));
        let worker_token = token.clone();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let progress_tx = tx.clone();
            let stem = crate::model::safe_filename(&project.atlas_name);
            let result = export::generate_with_cancel_policy(
                &project,
                &layout,
                &worker_token,
                conflict,
                |message| {
                    let _ = progress_tx.send(JobMessage::Progress(message));
                },
            )
            .map(|outcome| (outcome, stem));
            let _ = tx.send(JobMessage::Generated(result));
        });
        self.job = Some(rx);
        self.cancel_token = Some(token);
        self.job_revision = self.revision;
        self.error = None;
        self.status = "Validating, composing and exporting maps…".into();
    }
    fn poll_job(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.job else {
            return;
        };
        match rx.try_recv() {
            Ok(JobMessage::Progress(message)) => {
                self.status = message;
                ctx.request_repaint();
            }
            Ok(JobMessage::Optimized(Ok(layout))) => {
                if self.revision == self.job_revision {
                    self.status = format!(
                        "Best found: {:.2}% used · {} candidates",
                        layout.coverage_fraction * 100.0,
                        layout.candidates_tested
                    );
                    let summary = LayoutSummary {
                        seed: layout.seed,
                        width: layout.width,
                        height: layout.height,
                        material_count: layout.patches.len(),
                        used_pixels: layout.used_pixels,
                        unused_pixels: layout.unused_pixels,
                        coverage_fraction: layout.coverage_fraction,
                        candidates_tested: layout.candidates_tested,
                        priority_score: layout::priority_score(&self.project, &layout),
                    };
                    if self.project.last_layout.as_ref() != Some(&summary) {
                        self.project.last_layout = Some(summary);
                        self.changed(false);
                    }
                    self.layout = Some(layout);
                    self.layout_stale = false;
                } else {
                    self.status = "Project changed during optimization. Optimize again.".into();
                }
                self.job = None;
                self.cancel_token = None;
            }
            Ok(JobMessage::Optimized(Err(e))) | Ok(JobMessage::Generated(Err(e))) => {
                self.error = Some(e);
                self.status = "Operation failed.".into();
                self.job = None;
                self.cancel_token = None;
            }
            Ok(JobMessage::Generated(Ok((outcome, stem)))) => {
                let current_project = self.revision == self.job_revision;
                self.status = if current_project {
                    format!("Exported to {}", outcome.folder.display())
                } else {
                    format!(
                        "Exported an earlier project state to {}. Generate again for current edits.",
                        outcome.folder.display()
                    )
                };
                self.export_warnings = outcome.warnings;
                self.last_export = Some(outcome.folder);
                if current_project && self.project.pbr_engine_version != outcome.pbr_engine_version
                {
                    self.project.pbr_engine_version = outcome.pbr_engine_version;
                    self.changed(false);
                }
                self.remember_output_dir();
                self.last_export_stem = Some(stem);
                self.last_export_revision = if current_project {
                    self.revision
                } else {
                    self.job_revision
                };
                self.preview_mode = PreviewMode::Map(MapKind::Albedo);
                self.preview_scale = None;
                self.preview_pan = Vec2::ZERO;
                self.preview_textures.clear();
                self.preview_job = None;
                self.preview_error = None;
                self.failed_preview_path = None;
                self.job = None;
                self.cancel_token = None;
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                self.error = Some("Worker stopped unexpectedly.".into());
                self.job = None;
                self.cancel_token = None;
            }
            Err(mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(100))
            }
        }
    }
    fn open_export_folder(&mut self) {
        let Some(path) = self.last_export.as_ref() else {
            return;
        };
        let command = if cfg!(windows) {
            "explorer"
        } else {
            "xdg-open"
        };
        if let Err(e) = std::process::Command::new(command).arg(path).spawn() {
            self.error = Some(format!("Could not open export folder: {e}"));
        }
    }
    fn thumbnail(&mut self, ctx: &egui::Context, source: &Source) -> Option<TextureHandle> {
        if let Some(texture) = self.thumbnails.get(&source.path) {
            return Some(texture.clone());
        }
        let image = decode::load_oriented(&source.path)
            .ok()?
            .thumbnail(160, 160)
            .to_rgba8();
        let size = [image.width() as usize, image.height() as usize];
        let color = egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw());
        let texture = ctx.load_texture(source.filename(), color, egui::TextureOptions::LINEAR);
        self.thumbnails.insert(source.path.clone(), texture.clone());
        Some(texture)
    }
    fn request_preview(&mut self, path: PathBuf) {
        if self.preview_textures.contains_key(&path)
            || self.preview_job.is_some()
            || self.failed_preview_path.as_ref() == Some(&path)
        {
            return;
        }
        let (sender, receiver) = mpsc::channel();
        let worker_path = path.clone();
        std::thread::spawn(move || {
            let result = image::open(&worker_path)
                .map_err(|e| format!("{}: {e}", worker_path.display()))
                .map(|image| {
                    let image = image.thumbnail(1024, 1024).to_rgba8();
                    PreviewPixels {
                        width: image.width() as usize,
                        height: image.height() as usize,
                        rgba: image.into_raw(),
                    }
                });
            let _ = sender.send(result);
        });
        self.preview_job = Some(PreviewJob { path, receiver });
        self.preview_error = None;
        self.failed_preview_path = None;
    }
    fn poll_preview(&mut self, ctx: &egui::Context) {
        let Some(job) = &self.preview_job else {
            return;
        };
        match job.receiver.try_recv() {
            Ok(Ok(pixels)) => {
                let color = egui::ColorImage::from_rgba_unmultiplied(
                    [pixels.width, pixels.height],
                    &pixels.rgba,
                );
                let texture = ctx.load_texture(
                    job.path.to_string_lossy(),
                    color,
                    egui::TextureOptions::LINEAR,
                );
                self.preview_textures.insert(job.path.clone(), texture);
                self.preview_job = None;
                ctx.request_repaint();
            }
            Ok(Err(error)) => {
                self.preview_error = Some(error);
                self.failed_preview_path = Some(job.path.clone());
                self.preview_job = None;
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                self.preview_error = Some("Preview worker stopped unexpectedly.".into());
                self.failed_preview_path = Some(job.path.clone());
                self.preview_job = None;
            }
            Err(mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
            }
        }
    }
    fn top_bar(&mut self, ui: &mut egui::Ui) {
        egui::Panel::top("top_bar").exact_size(56.0).show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                ui.add_space(12.0);
                ui.label(
                    RichText::new("ATLAS  /  STUDIO")
                        .size(17.0)
                        .strong()
                        .color(Color32::from_rgb(240, 185, 83)),
                );
                ui.separator();
                let title = self
                    .project_path
                    .as_ref()
                    .and_then(|p| p.file_name())
                    .map(|x| x.to_string_lossy().to_string())
                    .unwrap_or_else(|| "New project".into());
                ui.label(format!(
                    "{}{}",
                    title,
                    if self.unsaved { "  •" } else { "" }
                ));
                ui.add_space(16.0);
                if ui
                    .add_enabled(self.job.is_none(), egui::Button::new("New"))
                    .clicked()
                {
                    if self.unsaved {
                        self.pending_action = Some(PendingAction::New);
                    } else {
                        self.reset_new_project();
                    }
                }
                if ui
                    .add_enabled(self.job.is_none(), egui::Button::new("Open"))
                    .clicked()
                {
                    if self.unsaved {
                        self.pending_action = Some(PendingAction::Open);
                    } else {
                        self.open();
                    }
                }
                ui.separator();
                if ui
                    .add_enabled(
                        self.job.is_none() && self.history_index > 0,
                        egui::Button::new("Undo"),
                    )
                    .on_hover_text("Undo project edit · Ctrl+Z")
                    .clicked()
                {
                    self.undo();
                }
                if ui
                    .add_enabled(
                        self.job.is_none() && self.history_index + 1 < self.history.len(),
                        egui::Button::new("Redo"),
                    )
                    .on_hover_text("Redo project edit · Ctrl+Y / Ctrl+Shift+Z")
                    .clicked()
                {
                    self.redo();
                }
                ui.separator();
                if ui.button("Save").clicked() {
                    self.save(false);
                }
                if ui.button("Save as").clicked() {
                    self.save(true);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Help").clicked() {
                        self.show_help = !self.show_help;
                    }
                    if ui.button("Upscaling settings").clicked() {
                        self.show_ai_settings = !self.show_ai_settings;
                    }
                });
            });
        });
    }
    fn materials_panel(&mut self, ui: &mut egui::Ui) {
        let ctx = &ui.ctx().clone();
        egui::Panel::left("materials")
            .resizable(true)
            .default_size(255.0)
            .min_size(190.0)
            .show(ui, |ui| {
                ui.add_space(8.0);
                ui.heading("Materials");
                ui.label(
                    RichText::new(format!("{} imported", self.project.materials.len()))
                        .color(Color32::GRAY),
                );
                ui.add_space(6.0);
                if ui.button("＋  Add Albedo images").clicked()
                    && let Some(paths) = rfd::FileDialog::new()
                        .add_filter(
                            "Images",
                            &["png", "jpg", "jpeg", "bmp", "webp", "tif", "tiff", "avif"],
                        )
                        .pick_files()
                {
                    self.add_paths(paths);
                }
                ui.label(
                    RichText::new("or drop image files here")
                        .small()
                        .color(Color32::GRAY),
                );
                ui.separator();
                let items: Vec<_> = self
                    .project
                    .materials
                    .iter()
                    .map(|m| (m.id, m.name.clone(), m.importance, m.sources[0].clone()))
                    .collect();
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for (id, name, importance, source) in items {
                        let selected = self.selected_id == Some(id);
                        egui::Frame::new()
                            .fill(if selected {
                                Color32::from_rgb(45, 55, 72)
                            } else {
                                Color32::from_rgb(29, 34, 44)
                            })
                            .corner_radius(8.0)
                            .inner_margin(7.0)
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    if let Some(source) = source.as_ref()
                                        && let Some(texture) = self.thumbnail(ctx, source)
                                    {
                                        ui.image((texture.id(), Vec2::splat(52.0)));
                                    }
                                    ui.vertical(|ui| {
                                        if ui
                                            .selectable_label(
                                                selected,
                                                RichText::new(&name).strong(),
                                            )
                                            .clicked()
                                        {
                                            self.selected_id = Some(id);
                                        }
                                        ui.label(
                                            RichText::new(format!(
                                                "#{id}  ·  priority {importance}"
                                            ))
                                            .small()
                                            .color(Color32::LIGHT_GRAY),
                                        );
                                    });
                                });
                            });
                        ui.add_space(5.0);
                    }
                });
            });
    }
    fn inspector(&mut self, ui: &mut egui::Ui) {
        let ctx = &ui.ctx().clone();
        egui::Panel::right("inspector")
            .resizable(true)
            .default_size(330.0)
            .min_size(270.0)
            .show(ui, |ui| {
                ui.add_space(8.0);
                ui.heading("Inspector");
                let Some(id) = self.selected_id else {
                    ui.label("Select a material to edit its map sources.");
                    return;
                };
                let Some(index) = self.project.materials.iter().position(|m| m.id == id) else {
                    self.selected_id = None;
                    return;
                };
                let mut layout_changed = false;
                let mut any_changed = false;
                let mut move_direction = 0i32;
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("MATERIAL #{id}"))
                                .small()
                                .color(Color32::from_rgb(240, 185, 83)),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("Remove").clicked() {
                                self.project.materials.remove(index);
                                self.selected_id = self.project.materials.first().map(|m| m.id);
                                layout_changed = true;
                            }
                            if ui
                                .add_enabled(
                                    index + 1 < self.project.materials.len(),
                                    egui::Button::new("↓"),
                                )
                                .on_hover_text("Move down")
                                .clicked()
                            {
                                move_direction = 1;
                            }
                            if ui
                                .add_enabled(index > 0, egui::Button::new("↑"))
                                .on_hover_text("Move up")
                                .clicked()
                            {
                                move_direction = -1;
                            }
                        });
                    });
                    if self.project.materials.iter().all(|m| m.id != id) {
                        return;
                    }
                    ui.add_space(8.0);
                    ui.label("Name");
                    if ui
                        .text_edit_singleline(&mut self.project.materials[index].name)
                        .changed()
                    {
                        any_changed = true;
                    }
                    if self
                        .project
                        .materials
                        .iter()
                        .filter(|m| {
                            m.name
                                .eq_ignore_ascii_case(&self.project.materials[index].name)
                        })
                        .count()
                        > 1
                    {
                        ui.colored_label(Color32::LIGHT_RED, "Name is already used.");
                    }
                    ui.add_space(8.0);
                    ui.label("Description");
                    if ui
                        .add(
                            egui::TextEdit::multiline(
                                &mut self.project.materials[index].description,
                            )
                            .desired_rows(2),
                        )
                        .changed()
                    {
                        any_changed = true;
                    }
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.label("Importance");
                        if ui
                            .add(
                                egui::DragValue::new(&mut self.project.materials[index].importance)
                                    .range(1..=u32::MAX),
                            )
                            .changed()
                        {
                            layout_changed = true;
                        }
                        ui.label(RichText::new("1 is highest").small().color(Color32::GRAY));
                    });
                    if ui
                        .checkbox(
                            &mut self.project.materials[index].normal_directx,
                            "Input Normal uses DirectX -Y",
                        )
                        .changed()
                    {
                        any_changed = true;
                    }
                    if ui
                        .checkbox(
                            &mut self.project.materials[index].seamless,
                            "Seamless source (wrap edges when resizing)",
                        )
                        .changed()
                    {
                        any_changed = true;
                    }
                    let needs_relief = [MapKind::Height, MapKind::Normal].iter().any(|&map| {
                        self.project.selected_maps[map.index()]
                            && self.project.materials[index].source(map).is_none()
                    });
                    let needs_roughness = self.project.selected_maps[MapKind::Roughness.index()]
                        && self.project.materials[index]
                            .source(MapKind::Roughness)
                            .is_none();
                    let needs_metallic = self.project.selected_maps[MapKind::Metallic.index()]
                        && self.project.materials[index]
                            .source(MapKind::Metallic)
                            .is_none();
                    if needs_relief || needs_roughness || needs_metallic {
                        ui.separator();
                        ui.label("AwesomeBump estimates");
                        if needs_relief
                            && ui
                                .add(
                                    egui::Slider::new(
                                        &mut self.project.materials[index]
                                            .pbr_preset
                                            .relief_strength,
                                        0.1..=5.0,
                                    )
                                    .text("Height / Normal relief"),
                                )
                                .changed()
                        {
                            any_changed = true;
                        }
                        if needs_roughness
                            && ui
                                .add(
                                    egui::Slider::new(
                                        &mut self.project.materials[index]
                                            .pbr_preset
                                            .roughness_noise_depth,
                                        0.0..=1.0,
                                    )
                                    .text("Roughness detail"),
                                )
                                .changed()
                        {
                            any_changed = true;
                        }
                        if needs_metallic
                            && ui
                                .add(
                                    egui::Slider::new(
                                        &mut self.project.materials[index]
                                            .pbr_preset
                                            .metallic_noise_depth,
                                        0.0..=1.0,
                                    )
                                    .text("Metallic detail"),
                                )
                                .changed()
                        {
                            any_changed = true;
                        }
                    }
                    ui.separator();
                    for map in MAPS {
                        let slot = ui.scope(|ui| {
                            ui.add_space(5.0);
                            ui.label(
                                RichText::new(map.label().to_uppercase())
                                    .small()
                                    .strong()
                                    .color(if self.project.selected_maps[map.index()] {
                                        Color32::from_rgb(240, 185, 83)
                                    } else {
                                        Color32::GRAY
                                    }),
                            );
                            let source = self.project.materials[index].source(map).cloned();
                            if let Some(source) = source.as_ref() {
                                ui.horizontal(|ui| {
                                    if let Some(texture) = self.thumbnail(ctx, source) {
                                        ui.image((texture.id(), Vec2::splat(48.0)));
                                    }
                                    ui.vertical(|ui| {
                                        ui.label(RichText::new(source.filename()).small());
                                        ui.label(
                                            RichText::new(format!(
                                                "{} × {} · {} · {} · {}",
                                                source.width,
                                                source.height,
                                                source.ratio_label(),
                                                source.format_label(),
                                                if source.has_alpha { "RGBA" } else { "opaque" }
                                            ))
                                            .small()
                                            .color(Color32::LIGHT_GRAY),
                                        );
                                    });
                                });
                                match source.file_status() {
                                    SourceFileStatus::Available => {
                                        ui.label(if self.project.selected_maps[map.index()] {
                                            "Supplied · file available"
                                        } else {
                                            "Supplied · unused in this export"
                                        });
                                    }
                                    SourceFileStatus::Changed => {
                                        ui.colored_label(
                                            Color32::from_rgb(255, 174, 90),
                                            "File changed since import — reattach to confirm",
                                        );
                                    }
                                    SourceFileStatus::Missing => {
                                        ui.colored_label(
                                            Color32::LIGHT_RED,
                                            "File missing — relink below",
                                        );
                                    }
                                }
                                if source.icc_profile_present == Some(true) {
                                    ui.colored_label(
                                        Color32::from_rgb(255, 190, 100),
                                        "Embedded ICC profile is not converted; colors may differ from the source.",
                                    );
                                }
                                if map != MapKind::Albedo {
                                    let a = self.project.materials[index].albedo();
                                    if !matching_ratio(a, source) {
                                        ui.colored_label(
                                            Color32::LIGHT_RED,
                                            format!(
                                                "Ratio mismatch: {}×{} ({}) vs Albedo {}×{} ({})",
                                                source.width,
                                                source.height,
                                                source.ratio_label(),
                                                a.width,
                                                a.height,
                                                a.ratio_label()
                                            ),
                                        );
                                    }
                                }
                            } else if self.project.selected_maps[map.index()] {
                                ui.colored_label(
                                    Color32::from_rgb(255, 174, 90),
                                    "Missing → AwesomeBump required",
                                );
                            } else {
                                ui.label(
                                    RichText::new("Not selected").small().color(Color32::GRAY),
                                );
                            }
                            ui.horizontal(|ui| {
                                if ui
                                    .button(if source.is_some() {
                                        "Replace / Relink"
                                    } else {
                                        "Browse"
                                    })
                                    .clicked()
                                    && let Some(path) = rfd::FileDialog::new()
                                        .add_filter(
                                            "Images",
                                            &[
                                                "png", "jpg", "jpeg", "bmp", "webp", "tif", "tiff",
                                                "avif",
                                            ],
                                        )
                                        .pick_file()
                                {
                                    match Source::open(path) {
                                        Ok(new_source) => {
                                            if let Some(old_source) = source.as_ref() {
                                                self.thumbnails.remove(&old_source.path);
                                            }
                                            self.thumbnails.remove(&new_source.path);
                                            self.project.materials[index].sources[map.index()] =
                                                Some(new_source);
                                            if map == MapKind::Albedo {
                                                layout_changed = true;
                                            } else {
                                                any_changed = true;
                                            }
                                        }
                                        Err(e) => self.error = Some(e),
                                    }
                                }
                                if map != MapKind::Albedo
                                    && source.is_some()
                                    && ui.button("Clear").clicked()
                                {
                                    self.project.materials[index].sources[map.index()] = None;
                                    any_changed = true;
                                }
                            });
                            ui.separator();
                        });
                        if slot.response.hovered() && !self.pending_drop.is_empty() {
                            let path = self.pending_drop.remove(0);
                            match Source::open(path) {
                                Ok(new_source) => {
                                    if let Some(old_path) = self.project.materials[index]
                                        .source(map)
                                        .map(|source| source.path.clone())
                                    {
                                        self.thumbnails.remove(&old_path);
                                    }
                                    self.thumbnails.remove(&new_source.path);
                                    self.project.materials[index].sources[map.index()] =
                                        Some(new_source);
                                    if map == MapKind::Albedo {
                                        layout_changed = true;
                                    } else {
                                        any_changed = true;
                                    }
                                }
                                Err(e) => self.error = Some(e),
                            }
                        }
                    }
                });
                if move_direction != 0 && self.selected_id == Some(id) {
                    self.project
                        .materials
                        .swap(index, (index as i32 + move_direction) as usize);
                    layout_changed = true;
                }
                if layout_changed {
                    self.changed(true);
                } else if any_changed {
                    self.changed(false);
                }
            });
    }
    fn preview(&mut self, ui: &mut egui::Ui) {
        let ctx = &ui.ctx().clone();
        egui::CentralPanel::default().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.heading("Atlas preview");
                let previous_mode = self.preview_mode;
                egui::ComboBox::from_id_salt("preview_mode")
                    .selected_text(match self.preview_mode {
                        PreviewMode::Layout => "Layout",
                        PreviewMode::Map(map) => map.label(),
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.preview_mode, PreviewMode::Layout, "Layout");
                        for map in MAPS {
                            ui.selectable_value(
                                &mut self.preview_mode,
                                PreviewMode::Map(map),
                                map.label(),
                            );
                        }
                    });
                if self.preview_mode != previous_mode {
                    self.preview_scale = None;
                    self.preview_pan = Vec2::ZERO;
                }
                if ui.button("Fit").on_hover_text("Fit the whole atlas in view").clicked() {
                    self.preview_scale = None;
                    self.preview_pan = Vec2::ZERO;
                }
                if ui.button("1:1").on_hover_text("One atlas pixel per screen pixel").clicked() {
                    self.preview_scale = Some(1.0 / ctx.pixels_per_point());
                    self.preview_pan = Vec2::ZERO;
                }
                ui.label(
                    RichText::new(match self.preview_scale {
                        Some(scale) => format!("{:.0}%", scale * ctx.pixels_per_point() * 100.0),
                        None => "Fit".to_owned(),
                    })
                    .small()
                    .color(Color32::GRAY),
                );
                ui.add_space(10.0);
                if let Some(layout) = &self.layout {
                    ui.label(
                        RichText::new(format!("{:.2}% used", layout.coverage_fraction * 100.0))
                            .color(Color32::from_rgb(148, 224, 184)),
                    );
                    if self.layout_stale {
                        ui.colored_label(Color32::from_rgb(255, 174, 90), "Needs optimization");
                    }
                }
            });
            let preview_path = match self.preview_mode {
                PreviewMode::Layout => None,
                PreviewMode::Map(map) => self
                    .last_export
                    .as_ref()
                    .zip(self.last_export_stem.as_ref())
                    .map(|(folder, stem)| folder.join(format!("{stem}-{}.png", map.suffix()))),
            };
            if let Some(path) = preview_path.as_ref()
                && path.is_file()
            {
                self.request_preview(path.clone());
            }
            let texture = preview_path
                .as_ref()
                .and_then(|path| self.preview_textures.get(path))
                .cloned();
            let stale_export = self.last_export_revision != self.revision;
            let caption = match self.preview_mode {
                PreviewMode::Layout => "Best found layout · transparent right / bottom edge slack",
                PreviewMode::Map(_) if self.last_export.is_none() => {
                    "Generate atlas to preview map pixels"
                }
                PreviewMode::Map(_) if stale_export => {
                    "Last export preview · project changed since export"
                }
                PreviewMode::Map(_) => "Last successful export · transparent unassigned edges",
            };
            ui.label(RichText::new(caption).small().color(Color32::GRAY));
            let preview_error = self
                .preview_error
                .as_ref()
                .filter(|_| self.failed_preview_path.as_ref() == preview_path.as_ref())
                .cloned();
            if let Some(error) = preview_error {
                ui.horizontal(|ui| {
                    ui.colored_label(Color32::LIGHT_RED, error);
                    if ui.button("Retry preview").clicked() {
                        self.preview_error = None;
                        self.failed_preview_path = None;
                    }
                });
            }
            ui.add_space(12.0);
            let available = ui.available_size().max(Vec2::splat(1.0));
            let dimensions = if stale_export {
                texture
                    .as_ref()
                    .map(|texture| (texture.size()[0] as u32, texture.size()[1] as u32))
                    .unwrap_or((self.project.width, self.project.height))
            } else {
                (self.project.width, self.project.height)
            };
            let fit_scale = (available.x / dimensions.0.max(1) as f32)
                .min(available.y / dimensions.1.max(1) as f32)
                .min(1.0 / ctx.pixels_per_point())
                .max(f32::MIN_POSITIVE);
            let (response, painter) = ui.allocate_painter(available, egui::Sense::click_and_drag());
            let canvas = response.rect;
            if response.dragged() {
                self.preview_pan += ctx.input(|input| input.pointer.delta());
            }
            let mut scale = self.preview_scale.unwrap_or(fit_scale);
            if response.hovered() {
                let scroll = ctx.input(|input| input.smooth_scroll_delta.y);
                if scroll.abs() > f32::EPSILON {
                    let new_scale = (scale * (scroll * 0.0015).exp())
                        .clamp(fit_scale * 0.1, 16.0 / ctx.pixels_per_point());
                    let pointer = response.hover_pos().unwrap_or(canvas.center());
                    self.preview_pan = zoom_pan_at(
                        self.preview_pan,
                        canvas.center(),
                        pointer,
                        scale,
                        new_scale,
                    );
                    self.preview_scale = Some(new_scale);
                    scale = new_scale;
                }
            }
            let image_size = Vec2::new(dimensions.0 as f32 * scale, dimensions.1 as f32 * scale);
            let image_rect = egui::Rect::from_center_size(canvas.center() + self.preview_pan, image_size);
            let painter = painter.with_clip_rect(canvas);
            painter.rect_filled(canvas, 0.0, Color32::from_rgb(24, 28, 37));
            // A subtle grid makes unused transparent edge pixels visible.
            let cell = 18.0;
            let mut y = canvas.top();
            let mut row = 0;
            while y < canvas.bottom() {
                let mut x = canvas.left();
                let mut col = 0;
                while x < canvas.right() {
                    if (row + col) % 2 == 0 {
                        painter.rect_filled(
                            egui::Rect::from_min_max(
                                egui::pos2(x, y),
                                egui::pos2(
                                    (x + cell).min(canvas.right()),
                                    (y + cell).min(canvas.bottom()),
                                ),
                            ),
                            0.0,
                            Color32::from_rgb(31, 35, 45),
                        );
                    }
                    x += cell;
                    col += 1;
                }
                y += cell;
                row += 1;
            }
            if let Some(texture) = texture.as_ref() {
                painter.image(
                    texture.id(),
                    image_rect,
                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    Color32::WHITE,
                );
            }
            let mut hover_details = None;
            if let Some(layout) = &self.layout
                && (self.preview_mode == PreviewMode::Layout
                    || (!stale_export && !self.layout_stale))
            {
                for patch in &layout.patches {
                    let r = patch.rect;
                    let rect = egui::Rect::from_min_size(
                        image_rect.min + Vec2::new(r.x as f32 * scale, r.y as f32 * scale),
                        Vec2::new(r.width as f32 * scale, r.height as f32 * scale),
                    );
                    let color = export::color_for_id(patch.material_id);
                    if self.preview_mode == PreviewMode::Layout {
                        painter.rect_filled(
                            rect,
                            0.0,
                            Color32::from_rgb(color[0], color[1], color[2]),
                        );
                    }
                    painter.rect_stroke(
                        rect,
                        0.0,
                        Stroke::new(
                            if self.selected_id == Some(patch.material_id) {
                                3.0_f32
                            } else {
                                1.0_f32
                            },
                            Color32::WHITE,
                        ),
                        egui::StrokeKind::Inside,
                    );
                    if self.preview_mode == PreviewMode::Layout
                        && rect.width() > 35.0
                        && rect.height() > 22.0
                    {
                        painter.text(
                            rect.center(),
                            egui::Align2::CENTER_CENTER,
                            format!("#{}", patch.material_id),
                            egui::FontId::proportional(17.0),
                            Color32::WHITE,
                        );
                    }
                    if response.clicked()
                        && rect.contains(response.interact_pointer_pos().unwrap_or_default())
                    {
                        self.selected_id = Some(patch.material_id);
                    }
                    if response.hover_pos().is_some_and(|pointer| rect.contains(pointer))
                        && let Some(material) = self
                            .project
                            .materials
                            .iter()
                            .find(|material| material.id == patch.material_id)
                    {
                        let source = material.albedo();
                        let output_width = if patch.rotation_cw_degrees == 90 {
                            r.height
                        } else {
                            r.width
                        };
                        let output_height = if patch.rotation_cw_degrees == 90 {
                            r.width
                        } else {
                            r.height
                        };
                        hover_details = Some(format!(
                            "{} · #{}\nRect: {},{} · {}×{} px\nUV: ({:.4}, {:.4}) to ({:.4}, {:.4})\nImportance: {} · source scale: {:.2}× / {:.2}× · rotation: {}°",
                            material.name,
                            material.id,
                            r.x,
                            r.y,
                            r.width,
                            r.height,
                            r.x as f64 / self.project.width.max(1) as f64,
                            r.y as f64 / self.project.height.max(1) as f64,
                            (r.x + r.width) as f64 / self.project.width.max(1) as f64,
                            (r.y + r.height) as f64 / self.project.height.max(1) as f64,
                            material.importance,
                            output_width as f64 / source.width.max(1) as f64,
                            output_height as f64 / source.height.max(1) as f64,
                            patch.rotation_cw_degrees
                        ));
                    }
                }
            } else if self.preview_mode == PreviewMode::Layout {
                painter.text(
                    canvas.center(),
                    egui::Align2::CENTER_CENTER,
                    "Add materials, then Optimize layout",
                    egui::FontId::proportional(18.0),
                    Color32::LIGHT_GRAY,
                );
            }
            if self.preview_mode != PreviewMode::Layout && texture.is_none() {
                let message = if self.preview_job.is_some() {
                    "Loading exported map…"
                } else if preview_path.as_ref().is_some_and(|path| path.is_file()) {
                    "Map preview unavailable"
                } else {
                    "Generate this map to preview its pixels"
                };
                painter.text(
                    canvas.center(),
                    egui::Align2::CENTER_CENTER,
                    message,
                    egui::FontId::proportional(17.0),
                    Color32::LIGHT_GRAY,
                );
            }
            painter.rect_stroke(
                image_rect,
                0.0,
                Stroke::new(1.0_f32, Color32::from_rgb(96, 107, 126)),
                egui::StrokeKind::Outside,
            );
            if let Some(details) = hover_details {
                response.on_hover_text(details);
            }
        });
    }
    fn controls(&mut self, ui: &mut egui::Ui) {
        egui::Panel::bottom("controls")
            .min_size(178.0)
            .show(ui, |ui| {
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.label("Atlas name");
                    if ui
                        .add(
                            egui::TextEdit::singleline(&mut self.project.atlas_name)
                                .desired_width(200.0),
                        )
                        .changed()
                    {
                        self.changed(false);
                    }
                    ui.add_space(14.0);
                    ui.label("Canvas");
                    if ui
                        .add(
                            egui::DragValue::new(&mut self.project.width)
                                .range(1..=u32::MAX)
                                .speed(1.0),
                        )
                        .changed()
                    {
                        self.changed(true);
                    }
                    ui.label("×");
                    if ui
                        .add(
                            egui::DragValue::new(&mut self.project.height)
                                .range(1..=u32::MAX)
                                .speed(1.0),
                        )
                        .changed()
                    {
                        self.changed(true);
                    }
                    if ui.button("Swap").clicked() {
                        std::mem::swap(&mut self.project.width, &mut self.project.height);
                        self.changed(true);
                    }
                    egui::ComboBox::from_id_salt("size_presets")
                        .selected_text("Presets")
                        .show_ui(ui, |ui| {
                            for &(w, h) in &[
                                (1024, 1024),
                                (2048, 2048),
                                (4096, 4096),
                                (1920, 1080),
                                (2048, 1024),
                            ] {
                                if ui.button(format!("{w} × {h}")).clicked() {
                                    self.project.width = w;
                                    self.project.height = h;
                                    self.changed(true);
                                    ui.close();
                                }
                            }
                        });
                });
                ui.horizontal(|ui| {
                    ui.label("Maps");
                    for map in MAPS {
                        if map == MapKind::Albedo {
                            ui.add_enabled(
                                false,
                                egui::Checkbox::new(&mut self.project.selected_maps[0], "Albedo"),
                            );
                        } else if ui
                            .checkbox(&mut self.project.selected_maps[map.index()], map.label())
                            .changed()
                        {
                            self.changed(false);
                        }
                    }
                });
                let missing_count = self.project.missing_pbr_maps().len();
                if missing_count > 0 {
                    ui.horizontal(|ui| {
                        ui.label(format!("AwesomeBump helper · {missing_count} missing map(s)"));
                        let mut helper = self
                            .project
                            .pbr_helper_path
                            .as_ref()
                            .map(|path| path.to_string_lossy().to_string())
                            .unwrap_or_default();
                        if ui
                            .add(egui::TextEdit::singleline(&mut helper).desired_width(400.0))
                            .changed()
                        {
                            self.project.pbr_helper_path = (!helper.trim().is_empty())
                                .then(|| PathBuf::from(helper.trim()));
                            self.changed(false);
                        }
                        if ui.button("Browse").clicked()
                            && let Some(path) = rfd::FileDialog::new().pick_file()
                        {
                            self.project.pbr_helper_path = Some(path);
                            self.changed(false);
                        }
                    });
                }
                ui.horizontal(|ui| {
                    ui.label("Output folder");
                    let mut output = self.project.output_dir.to_string_lossy().to_string();
                    let output_response =
                        ui.add(egui::TextEdit::singleline(&mut output).desired_width(460.0));
                    if output_response.changed() {
                        self.project.output_dir = PathBuf::from(output);
                        self.changed(false);
                    }
                    if output_response.lost_focus() && self.project.output_dir.is_dir() {
                        self.remember_output_dir();
                    }
                    if ui.button("Browse").clicked()
                        && let Some(path) = rfd::FileDialog::new().pick_folder()
                    {
                        self.project.output_dir = path;
                        self.changed(false);
                        self.remember_output_dir();
                    }
                    ui.label(
                        RichText::new("Existing export: choose overwrite or numbered folder")
                            .small()
                            .color(Color32::GRAY),
                    );
                });
                ui.horizontal(|ui| {
                    ui.label("Resize");
                    egui::ComboBox::from_id_salt("resize_filter")
                        .selected_text(self.project.resize_filter.label())
                        .show_ui(ui, |ui| {
                            for filter in [
                                ResizeFilter::Lanczos3,
                                ResizeFilter::Bicubic,
                                ResizeFilter::Nearest,
                            ] {
                                if ui
                                    .selectable_value(
                                        &mut self.project.resize_filter,
                                        filter,
                                        filter.label(),
                                    )
                                    .changed()
                                {
                                    self.changed(false);
                                }
                            }
                        });
                    ui.label("Seed");
                    if ui
                        .add(egui::DragValue::new(&mut self.project.seed).speed(1.0))
                        .changed()
                    {
                        self.changed(true);
                    }
                    if ui
                        .add_enabled(self.job.is_none(), egui::Button::new("Optimize layout"))
                        .clicked()
                    {
                        self.start_optimize();
                    }
                    if ui
                        .add_enabled(
                            self.job.is_none(),
                            egui::Button::new(RichText::new("Generate atlas").strong()),
                        )
                        .clicked()
                    {
                        let destination = self
                            .project
                            .output_dir
                            .join(crate::model::safe_filename(&self.project.atlas_name));
                        if std::fs::symlink_metadata(&destination).is_ok() {
                            self.pending_export_conflict = true;
                        } else {
                            self.start_generate(export::ExportConflict::Numbered);
                        }
                    }
                    if self.job.is_some() {
                        ui.spinner();
                        if ui.button("Cancel").clicked() {
                            if let Some(token) = &self.cancel_token {
                                token.store(true, Ordering::Relaxed);
                            }
                            self.status = "Cancelling after the current step…".into();
                        }
                    }
                    if ui
                        .add_enabled(
                            self.last_export.is_some(),
                            egui::Button::new("Open output folder"),
                        )
                        .clicked()
                    {
                        self.open_export_folder();
                    }
                });
                let disk = resource::disk_allowance(&self.project);
                let atlas_map_bytes =
                    u128::from(self.project.width) * u128::from(self.project.height) * 4;
                if let Some(layout) = &self.layout
                    && !self.layout_stale
                {
                    match resource::estimate(&self.project, layout) {
                        Ok(estimate) => {
                            let message = format!(
                                "Resource estimate: Rust image RAM {} · output/staging disk {} · each RGBA atlas map {}",
                                resource::format_size(estimate.peak_ram_bytes),
                                resource::format_size(estimate.disk_bytes),
                                resource::format_size(estimate.atlas_map_bytes)
                            );
                            if estimate.peak_ram_bytes > 2 * 1024 * 1024 * 1024 {
                                ui.colored_label(Color32::from_rgb(255, 174, 90), message);
                            } else {
                                ui.label(RichText::new(message).small().color(Color32::GRAY));
                            }
                            if estimate.ai_staging_bytes > 0 {
                                ui.label(RichText::new("AI estimate includes staged images. Python process RAM and GPU memory depend on the selected model; the worker tests CUDA inference at startup.").small().color(Color32::GRAY));
                            }
                        }
                        Err(error) => {
                            ui.colored_label(Color32::LIGHT_RED, error);
                        }
                    }
                } else {
                    ui.label(
                        RichText::new(format!(
                            "Disk allowance {} · each RGBA atlas map {} · optimize to estimate peak RAM",
                            resource::format_size(disk),
                            resource::format_size(atlas_map_bytes)
                        ))
                        .small()
                        .color(Color32::GRAY),
                    );
                }
                if (self.layout.is_none() || self.layout_stale)
                    && let Some(previous) = &self.project.last_layout
                {
                    ui.label(
                        RichText::new(format!(
                            "Last optimized: {:.2}% used ({} px) · {} candidates · score {:.3} · seed {} · {}×{} · {} materials",
                            previous.coverage_fraction * 100.0,
                            previous.used_pixels,
                            previous.candidates_tested,
                            previous.priority_score,
                            previous.seed,
                            previous.width,
                            previous.height,
                            previous.material_count
                        ))
                        .small()
                        .color(Color32::GRAY),
                    );
                }
                if let Some(layout) = &self.layout
                    && !self.layout_stale
                {
                    let warnings = layout::warnings(&self.project, layout);
                    if !warnings.is_empty() {
                        egui::CollapsingHeader::new(format!(
                            "Layout warnings ({})",
                            warnings.len()
                        ))
                        .default_open(true)
                        .show(ui, |ui| {
                            egui::ScrollArea::vertical()
                                .max_height(90.0)
                                .show(ui, |ui| {
                                    for warning in warnings {
                                        ui.colored_label(
                                            Color32::from_rgb(255, 190, 100),
                                            warning,
                                        );
                                    }
                                });
                        });
                    }
                }
                if let Some(error) = &self.error {
                    ui.colored_label(Color32::LIGHT_RED, error);
                } else {
                    ui.label(RichText::new(&self.status).color(Color32::from_rgb(148, 224, 184)));
                }
                ui.label(
                    RichText::new(export::ZERO_GUTTER_WARNING)
                        .small()
                        .color(Color32::from_rgb(255, 190, 100)),
                );
                if !self.export_warnings.is_empty() {
                    egui::CollapsingHeader::new(format!(
                        "Last export: {} warning(s)",
                        self.export_warnings.len()
                    ))
                    .default_open(true)
                    .show(ui, |ui| {
                        egui::ScrollArea::vertical()
                            .max_height(100.0)
                            .show(ui, |ui| {
                                for warning in &self.export_warnings {
                                    ui.colored_label(Color32::from_rgb(255, 190, 100), warning);
                                }
                            });
                    });
                }
            });
    }
}

impl eframe::App for Studio {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = &ui.ctx().clone();
        self.poll_job(ctx);
        self.poll_preview(ctx);
        self.poll_ai_model_download(ctx);
        self.poll_ai_runtime_install(ctx);
        if !ctx.egui_wants_keyboard_input() {
            let shortcut = ctx.input(|input| {
                if !input.modifiers.command {
                    None
                } else if input.key_pressed(egui::Key::Y)
                    || (input.modifiers.shift && input.key_pressed(egui::Key::Z))
                {
                    Some(true)
                } else if input.key_pressed(egui::Key::Z) {
                    Some(false)
                } else {
                    None
                }
            });
            match shortcut {
                Some(true) => self.redo(),
                Some(false) => self.undo(),
                None => {}
            }
        }
        let dropped = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect::<Vec<_>>()
        });
        self.pending_drop = dropped;
        self.top_bar(ui);
        self.controls(ui);
        self.materials_panel(ui);
        self.inspector(ui);
        if !self.pending_drop.is_empty() {
            let paths = std::mem::take(&mut self.pending_drop);
            self.add_paths(paths);
        }
        self.preview(ui);
        if self.show_help {
            egui::Window::new("About Material Atlas Studio").open(&mut self.show_help).show(ctx, |ui| {
                ui.label("Import Albedo images, attach any selected PBR map sources, optimize, then generate.");
                ui.label("For selected PBR maps without a source, choose a locally built AwesomeBump helper. Supplied maps remain authoritative.");
                ui.label("Exports contain PNG atlases, an ID layout image, and a JSON manifest. Existing folders can be replaced or kept with numbered output.");
            });
        }
        if self.show_ai_settings {
            let mut visible = self.show_ai_settings;
            egui::Window::new("Upscaling settings")
                .open(&mut visible)
                .resizable(true)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Backend");
                        egui::ComboBox::from_id_salt("upscaler")
                            .selected_text(self.project.ai.upscaler.label())
                            .show_ui(ui, |ui| {
                                for backend in [Upscaler::BuiltIn, Upscaler::Kandinsky] {
                                    if ui
                                        .selectable_value(
                                            &mut self.project.ai.upscaler,
                                            backend,
                                            backend.label(),
                                        )
                                        .changed()
                                    {
                                        self.changed(false);
                                    }
                                }
                            });
                    });
                    ui.label("Built-in is always available and works offline.");
                    if self.project.ai.upscaler == Upscaler::Kandinsky {
                        ui.label("Kandinsky uses a local CUDA model and an isolated Python environment. It runs only for Albedo patches that need upscaling or optional native-size enhancement.");
                        ui.label("Download a verified model into your user data folder, or select an existing bundle. An isolated Python runtime is still required.");
                        ui.horizontal(|ui| {
                            ui.label("Managed model");
                            egui::ComboBox::from_id_salt("managed_ai_model")
                                .selected_text(if self.ai_model_choice == "gguf-q8-0" { "GGUF Q8_0 · 4.1 GiB" } else { "BF16 · 7.5 GiB" })
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(&mut self.ai_model_choice, "gguf-q8-0", "GGUF Q8_0 · 4.1 GiB (recommended)");
                                    ui.selectable_value(&mut self.ai_model_choice, "bf16", "BF16 · 7.5 GiB");
                                });
                            if ui.add_enabled(self.ai_download_job.is_none(), egui::Button::new("Download / repair model")).clicked() {
                                self.start_ai_model_download();
                            }
                            if self.ai_download_job.is_some()
                                && ui.button("Cancel task").clicked()
                                && let Some(cancel) = &self.ai_download_cancel
                            {
                                cancel.store(true, Ordering::Relaxed);
                            }
                        });
                        if ui.add_enabled(self.ai_download_job.is_none(), egui::Button::new("Verify selected model")).clicked() {
                            self.start_ai_model_verify();
                        }
                        ui.label("Downloads require several GiB of free disk space and an NVIDIA CUDA GPU for use.");
                        if !self.ai_download_status.is_empty() { ui.label(&self.ai_download_status); }
                        ui.horizontal(|ui| {
                            if ui.add_enabled(self.ai_runtime_job.is_none(), egui::Button::new("Install / repair Python runtime")).clicked() {
                                self.start_ai_runtime_install();
                            }
                            if self.ai_runtime_job.is_some()
                                && ui.button("Cancel runtime install").clicked()
                                && let Some(cancel) = &self.ai_runtime_cancel
                            {
                                cancel.store(true, Ordering::Relaxed);
                            }
                        });
                        ui.label("Isolated Python 3.12.14 and pinned CUDA/PyTorch packages require several more GiB of disk space. Your system Python and PATH are untouched.");
                        if !self.ai_runtime_status.is_empty() { ui.label(&self.ai_runtime_status); }
                        ui.horizontal(|ui| {
                            ui.label("Runtime Python");
                            let mut path = self.project.ai.runtime_python.as_ref().map(|value| value.to_string_lossy().to_string()).unwrap_or_default();
                            if ui.add(egui::TextEdit::singleline(&mut path).desired_width(390.0)).changed() {
                                self.project.ai.runtime_python = (!path.trim().is_empty()).then(|| PathBuf::from(path.trim()));
                                self.changed(false);
                            }
                            if ui.button("Browse").clicked() && let Some(chosen) = rfd::FileDialog::new().pick_file() {
                                self.project.ai.runtime_python = Some(chosen);
                                self.changed(false);
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label("Model bundle");
                            let mut path = self.project.ai.model_dir.as_ref().map(|value| value.to_string_lossy().to_string()).unwrap_or_default();
                            if ui.add(egui::TextEdit::singleline(&mut path).desired_width(390.0)).changed() {
                                self.project.ai.model_dir = (!path.trim().is_empty()).then(|| PathBuf::from(path.trim()));
                                self.changed(false);
                            }
                            if ui.button("Browse").clicked() && let Some(chosen) = rfd::FileDialog::new().pick_folder() {
                                self.project.ai.model_dir = Some(chosen);
                                self.changed(false);
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label("GGUF weights (optional)");
                            let mut path = self.project.ai.transformer_weights.as_ref().map(|value| value.to_string_lossy().to_string()).unwrap_or_default();
                            if ui.add(egui::TextEdit::singleline(&mut path).desired_width(390.0)).changed() {
                                self.project.ai.transformer_weights = (!path.trim().is_empty()).then(|| PathBuf::from(path.trim()));
                                self.changed(false);
                            }
                            if ui.button("Browse").clicked() && let Some(chosen) = rfd::FileDialog::new().pick_file() {
                                self.project.ai.transformer_weights = Some(chosen);
                                self.changed(false);
                            }
                        });
                        if ui.add(egui::Slider::new(&mut self.project.ai.creativity, 0..=8).text("Creativity")).changed() {
                            self.changed(false);
                        }
                        if ui.checkbox(&mut self.project.ai.enhance_native, "Enhance Albedo even when no upscale is needed").changed() {
                            self.changed(false);
                        }
                        ui.label("Kandinsky can shift colors and break seamless edges. The original Albedo alpha is restored by Rust.");
                    }
                });
            self.show_ai_settings = visible;
        }
        if self.pending_export_conflict {
            let destination = self
                .project
                .output_dir
                .join(crate::model::safe_filename(&self.project.atlas_name));
            egui::Window::new("Existing export")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label(format!(
                        "An export destination already exists at {}.",
                        destination.display()
                    ));
                    ui.label("Choose how to save this generation.");
                    ui.horizontal(|ui| {
                        if ui.button("Overwrite").clicked() {
                            self.pending_export_conflict = false;
                            self.start_generate(export::ExportConflict::Overwrite);
                        }
                        if ui.button("Create numbered folder").clicked() {
                            self.pending_export_conflict = false;
                            self.start_generate(export::ExportConflict::Numbered);
                        }
                        if ui.button("Cancel").clicked() {
                            self.pending_export_conflict = false;
                        }
                    });
                });
        }
        if let Some(action) = self.pending_action {
            egui::Window::new("Unsaved project")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label("This project has unsaved changes.");
                    ui.horizontal(|ui| {
                        if ui.button("Cancel").clicked() {
                            self.pending_action = None;
                        }
                        if ui.button("Discard changes").clicked() {
                            self.pending_action = None;
                            match action {
                                PendingAction::New => self.reset_new_project(),
                                PendingAction::Open => self.open(),
                            }
                        }
                    });
                });
        }
    }
}

fn icon() -> Option<egui::IconData> {
    let image = image::load_from_memory(include_bytes!("../AtlasChonker_256.png"))
        .ok()?
        .to_rgba8();
    Some(egui::IconData {
        rgba: image.as_raw().clone(),
        width: image.width(),
        height: image.height(),
    })
}

fn main() -> eframe::Result {
    // Agent-session CLI must never fall through to the GUI. Any mention of
    // `--agent-session` is handled (feature build) or rejected (ordinary
    // build) with a contractual exit code before any window exists.
    // See Constitution/GUI_Testing.md §7.
    #[cfg(feature = "agent-testing")]
    if let Some(code) = agent::cli_maybe() {
        std::process::exit(code);
    }
    #[cfg(not(feature = "agent-testing"))]
    if std::env::args().skip(1).any(|a| a == "--agent-session") {
        eprintln!(
            "error: this executable was built without the `agent-testing` feature; \
             agent session commands are unavailable. Rebuild with \
             `cargo build --features agent-testing` into the dedicated target \
             directory (see scripts/agent-gate.sh) and verify with \
             `--agent-session probe`."
        );
        std::process::exit(3);
    }
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Material Atlas Studio")
        .with_inner_size([1440.0, 850.0])
        .with_min_inner_size([1000.0, 650.0]);
    if let Some(icon) = icon() {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        "Material Atlas Studio",
        options,
        Box::new(|cc| {
            cc.egui_ctx.set_visuals(egui::Visuals::dark());
            Ok(Box::new(Studio::new()))
        }),
    )
}

#[cfg(test)]
mod history_tests {
    use super::*;

    #[test]
    fn undo_redo_restore_project_and_discard_redo_branch() {
        let mut studio = Studio::new();
        let original_width = studio.project.width;
        studio.project.atlas_name = "First".into();
        studio.changed(false);
        studio.project.width = 1024;
        studio.changed(true);
        studio.saved_history_index = Some(studio.history_index);
        studio.unsaved = false;

        studio.undo();
        assert_eq!(studio.project.atlas_name, "First");
        assert_eq!(studio.project.width, original_width);
        assert!(studio.unsaved);
        assert!(studio.layout_stale);
        studio.redo();
        assert_eq!(studio.project.width, 1024);
        assert!(!studio.unsaved);

        studio.undo();
        studio.project.atlas_name = "Branched".into();
        studio.changed(false);
        studio.redo();
        assert_eq!(studio.project.atlas_name, "Branched");
        assert_eq!(studio.history_index + 1, studio.history.len());
        assert!(studio.unsaved);
    }

    #[test]
    fn optimized_layout_metrics_are_saved_in_project_history() {
        let mut studio = Studio::new();
        studio.project.width = 32;
        studio.project.height = 32;
        studio
            .project
            .add_albedo(std::path::PathBuf::from(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tests/fixtures/tiny.avif"
            )))
            .unwrap();
        studio.changed(true);
        let layout = layout::optimize(&studio.project).unwrap();
        let (sender, receiver) = mpsc::channel();
        studio.job = Some(receiver);
        studio.job_revision = studio.revision;
        sender
            .send(JobMessage::Optimized(Ok(layout.clone())))
            .unwrap();
        studio.poll_job(&egui::Context::default());

        assert!(!studio.layout_stale);
        assert!(studio.unsaved);
        assert_eq!(
            studio.project.last_layout.as_ref().unwrap().seed,
            layout.seed
        );
        assert_eq!(
            studio
                .project
                .last_layout
                .as_ref()
                .unwrap()
                .coverage_fraction,
            layout.coverage_fraction
        );
        let history_before_repeat = studio.history_index;
        let (sender, receiver) = mpsc::channel();
        studio.job = Some(receiver);
        studio.job_revision = studio.revision;
        sender
            .send(JobMessage::Optimized(Ok(layout.clone())))
            .unwrap();
        studio.poll_job(&egui::Context::default());
        assert_eq!(studio.history_index, history_before_repeat);
        let saved = serde_json::to_vec(&studio.project).unwrap();
        let restored: Project = serde_json::from_slice(&saved).unwrap();
        assert!(restored.validate_structure().is_ok());
        assert_eq!(
            restored.last_layout.as_ref().unwrap().candidates_tested,
            layout.candidates_tested
        );
        studio.undo();
        assert!(studio.project.last_layout.is_none());
    }
}

#[cfg(test)]
mod preview_tests {
    use super::*;

    #[test]
    fn zoom_keeps_pointer_over_same_atlas_coordinate() {
        let center = egui::pos2(100.0, 100.0);
        let pointer = egui::pos2(125.0, 110.0);
        let pan = Vec2::new(5.0, -4.0);
        let new_pan = zoom_pan_at(pan, center, pointer, 2.0, 4.0);
        let before = (pointer - center - pan) / 2.0;
        let after = (pointer - center - new_pan) / 4.0;
        assert!((before - after).length() < 1e-5);
    }
}
