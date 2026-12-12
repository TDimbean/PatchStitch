use crate::ai::{AiBridge, AiRequest};
use crate::layout::{Layout, Patch, Rect};
use crate::model::{MAPS, MapKind, Material, Project, Upscaler, safe_filename};
use crate::pbr::{AwesomeBumpBridge, PbrGenerator, PbrRequest};
use image::{DynamicImage, ImageFormat, Rgba, RgbaImage, imageops};
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

pub const ZERO_GUTTER_WARNING: &str = "Zero-gutter atlas: adjacent materials can bleed with filtering and mipmaps. Use patch-clamped UV sampling, explicit LOD control, or an atlas-aware mipmap strategy in your engine.";

pub fn color_for_id(id: u64) -> Rgba<u8> {
    let hash = id.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    Rgba([
        70 + (hash as u8 % 130),
        80 + ((hash >> 16) as u8 % 125),
        85 + ((hash >> 32) as u8 % 120),
        255,
    ])
}

const DIGITS: [[u8; 7]; 10] = [
    [
        0b11111, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b11111,
    ],
    [
        0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
    ],
    [
        0b11111, 0b00001, 0b00001, 0b11111, 0b10000, 0b10000, 0b11111,
    ],
    [
        0b11111, 0b00001, 0b00001, 0b01111, 0b00001, 0b00001, 0b11111,
    ],
    [
        0b10001, 0b10001, 0b10001, 0b11111, 0b00001, 0b00001, 0b00001,
    ],
    [
        0b11111, 0b10000, 0b10000, 0b11111, 0b00001, 0b00001, 0b11111,
    ],
    [
        0b11111, 0b10000, 0b10000, 0b11111, 0b10001, 0b10001, 0b11111,
    ],
    [
        0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000,
    ],
    [
        0b11111, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b11111,
    ],
    [
        0b11111, 0b10001, 0b10001, 0b11111, 0b00001, 0b00001, 0b11111,
    ],
];

fn draw_id(canvas: &mut RgbaImage, rect: Rect, id: u64) {
    let digits = id.to_string();
    let unit_width = digits.len() as u32 * 6 - 1;
    let scale = ((rect.width / (unit_width + 4)).min(rect.height / 11)).clamp(0, 12);
    if scale == 0 {
        return;
    }
    let text_width = unit_width * scale;
    let text_height = 7 * scale;
    let x0 = rect.x + (rect.width - text_width) / 2;
    let y0 = rect.y + (rect.height - text_height) / 2;
    let bg = color_for_id(id);
    let luminance = u32::from(bg.0[0]) * 299 + u32::from(bg.0[1]) * 587 + u32::from(bg.0[2]) * 114;
    let fg = if luminance > 140_000 {
        Rgba([15, 20, 33, 255])
    } else {
        Rgba([255, 255, 255, 255])
    };
    for (i, ch) in digits.bytes().enumerate() {
        let rows = &DIGITS[(ch - b'0') as usize];
        for (row, bits) in rows.iter().enumerate() {
            for col in 0..5 {
                if bits & (1 << (4 - col)) != 0 {
                    for dy in 0..scale {
                        for dx in 0..scale {
                            canvas.put_pixel(
                                x0 + (i as u32 * 6 + col) * scale + dx,
                                y0 + row as u32 * scale + dy,
                                fg,
                            );
                        }
                    }
                }
            }
        }
    }
}

fn output_image(
    project: &Project,
    layout: &Layout,
    map: MapKind,
    derived: &HashMap<(u64, MapKind), PathBuf>,
    cancel: &AtomicBool,
) -> Result<(RgbaImage, HashMap<u64, String>), String> {
    let mut atlas = crate::resource::rgba_image(project.width, project.height)?;
    let mut alpha_hashes = HashMap::with_capacity(layout.patches.len());
    for patch in &layout.patches {
        if cancel.load(Ordering::Relaxed) {
            return Err("Generation cancelled.".into());
        }
        let material = project
            .materials
            .iter()
            .find(|m| m.id == patch.material_id)
            .ok_or("Unknown material in layout")?;
        let tile = if let Some(path) = derived.get(&(material.id, map)) {
            let tile = image::open(path)
                .map_err(|error| format!("Cannot read derived {}: {error}", map.label()))?
                .to_rgba8();
            if tile.dimensions() != (patch.rect.width, patch.rect.height) {
                return Err(format!("Derived {} tile dimensions changed.", map.label()));
            }
            tile
        } else {
            prepared_source_tile(project, material, patch, map, cancel)?
        };
        alpha_hashes.insert(material.id, alpha_hash(&tile, cancel)?);
        imageops::overlay(
            &mut atlas,
            &tile,
            i64::from(patch.rect.x),
            i64::from(patch.rect.y),
        );
    }
    Ok((atlas, alpha_hashes))
}

fn prepared_source_tile(
    project: &Project,
    material: &Material,
    patch: &Patch,
    map: MapKind,
    cancel: &AtomicBool,
) -> Result<RgbaImage, String> {
    let source = material
        .source(map)
        .ok_or_else(|| format!("{} / {} is missing", material.name, map.label()))?;
    source.verify_unchanged()?;
    let image = crate::decode::load_oriented(&source.path)?;
    if (image.width(), image.height()) != (source.width, source.height) {
        return Err(format!(
            "{} changed size since import. Reattach it.",
            source.filename()
        ));
    }
    let rotated = patch.rotation_cw_degrees == 90;
    let target = if rotated {
        (patch.rect.height, patch.rect.width)
    } else {
        (patch.rect.width, patch.rect.height)
    };
    let resized = crate::resample::resize(
        &image.to_rgba8(),
        target.0,
        target.1,
        material.seamless,
        map == MapKind::Albedo,
        project.resize_filter,
        cancel,
    )?;
    let mut tile = if rotated {
        imageops::rotate90(&resized)
    } else {
        resized
    };
    if map == MapKind::Normal {
        normalize_normals(&mut tile, rotated, material.normal_directx);
    } else if map != MapKind::Albedo {
        scalar_rgb(&mut tile);
    }
    Ok(tile)
}

fn alpha_hash(tile: &RgbaImage, cancel: &AtomicBool) -> Result<String, String> {
    let mut hash = crate::sha256::Sha256::new();
    let mut bytes = [0_u8; 8192];
    let mut count = 0;
    for pixel in tile.pixels() {
        bytes[count] = pixel[3];
        count += 1;
        if count == bytes.len() {
            if cancel.load(Ordering::Relaxed) {
                return Err("Generation cancelled.".into());
            }
            hash.update(&bytes);
            count = 0;
        }
    }
    hash.update(&bytes[..count]);
    Ok(hash.finalize_hex())
}

fn scalar_rgb(image: &mut RgbaImage) {
    for p in image.pixels_mut() {
        let value = (0.2126 * f64::from(p[0]) + 0.7152 * f64::from(p[1]) + 0.0722 * f64::from(p[2]))
            .round() as u8;
        p[0] = value;
        p[1] = value;
        p[2] = value;
    }
}

fn normalize_normals(image: &mut RgbaImage, rotated: bool, input_directx: bool) {
    for p in image.pixels_mut() {
        let mut x = f64::from(p[0]) / 127.5 - 1.0;
        let mut y = f64::from(p[1]) / 127.5 - 1.0;
        let z = f64::from(p[2]) / 127.5 - 1.0;
        if input_directx {
            y = -y;
        }
        if rotated {
            (x, y) = (y, -x);
        }
        let length = (x * x + y * y + z * z).sqrt();
        let (x, y, z) = if length > 1e-10 {
            (x / length, y / length, z / length)
        } else {
            (0.0, 0.0, 1.0)
        };
        p[0] = ((x + 1.0) * 127.5).round().clamp(0.0, 255.0) as u8;
        p[1] = ((y + 1.0) * 127.5).round().clamp(0.0, 255.0) as u8;
        p[2] = ((z + 1.0) * 127.5).round().clamp(0.0, 255.0) as u8;
    }
}

#[derive(Default)]
struct DerivedWork {
    tiles: HashMap<(u64, MapKind), PathBuf>,
    work_root: Option<PathBuf>,
    engine_version: Option<String>,
}

#[derive(Default)]
struct AiWork {
    tiles: HashMap<(u64, MapKind), PathBuf>,
    factors: HashMap<u64, u8>,
    work_root: Option<PathBuf>,
    warnings: Vec<String>,
}

fn restore_albedo_alpha(enhanced: &mut RgbaImage, original: &RgbaImage) -> Result<(), String> {
    if enhanced.dimensions() != original.dimensions() {
        return Err("AI color and original Albedo alpha dimensions differ.".into());
    }
    for (color, source) in enhanced.pixels_mut().zip(original.pixels()) {
        color[3] = source[3];
    }
    Ok(())
}

fn prepare_ai_albedo(
    project: &Project,
    layout: &Layout,
    staging: &Path,
    cancel: &AtomicBool,
    progress: &mut impl FnMut(String),
) -> Result<AiWork, String> {
    if project.ai.upscaler != Upscaler::Kandinsky {
        return Ok(AiWork::default());
    }
    let pending = layout
        .patches
        .iter()
        .filter_map(|patch| {
            let material = project
                .materials
                .iter()
                .find(|item| item.id == patch.material_id)?;
            let target = if patch.rotation_cw_degrees == 90 {
                (patch.rect.height, patch.rect.width)
            } else {
                (patch.rect.width, patch.rect.height)
            };
            crate::ai::factor_for(
                (material.albedo().width, material.albedo().height),
                target,
                project.ai.enhance_native,
            )
            .map(|factor| (patch, material, target, factor))
        })
        .collect::<Vec<_>>();
    if pending.is_empty() {
        return Ok(AiWork::default());
    }
    let python = project
        .ai
        .runtime_python
        .as_ref()
        .ok_or("Select an isolated Kandinsky Python runtime or switch to Built-in resize.")?;
    let model =
        project.ai.model_dir.as_ref().ok_or(
            "Select a complete local Kandinsky model bundle or switch to Built-in resize.",
        )?;
    let work_root = staging.join(".ai-work");
    fs::create_dir(&work_root).map_err(|error| format!("Cannot stage AI work: {error}"))?;
    progress("Verifying Kandinsky model, then testing CUDA inference…".into());
    let mut bridge = AiBridge::start(
        python,
        model,
        project.ai.transformer_weights.as_deref(),
        &work_root,
        cancel,
    )?;
    let mut result = AiWork {
        work_root: Some(work_root.clone()),
        ..AiWork::default()
    };
    for (patch, material, target, factor) in pending {
        if cancel.load(Ordering::Relaxed) {
            return Err("Generation cancelled.".into());
        }
        progress(format!("Kandinsky ×{factor} for {}…", material.name));
        let source = material.albedo();
        source.verify_unchanged()?;
        let original = crate::decode::load_oriented(&source.path)?.to_rgba8();
        if original.dimensions() != (source.width, source.height) {
            return Err(format!(
                "{} changed size since import. Reattach it.",
                source.filename()
            ));
        }
        let produced = (
            source.width.checked_mul(u32::from(factor)),
            source.height.checked_mul(u32::from(factor)),
        );
        let (Some(produced_width), Some(produced_height)) = produced else {
            return Err(format!(
                "Kandinsky output would exceed image dimensions for {}.",
                material.name
            ));
        };
        if u64::from(produced_width) * u64::from(produced_height) > 100_000_000 {
            return Err(format!(
                "Kandinsky intermediate for {} exceeds the 100 million pixel safety limit.",
                material.name
            ));
        }
        let folder = work_root.join(material.id.to_string());
        fs::create_dir(&folder).map_err(|error| format!("Cannot stage AI material: {error}"))?;
        let input = folder.join("input.png");
        let output = folder.join("output.png");
        save_png(opaque_processor_input(&original), &input)?;
        let output = bridge.upscale(AiRequest {
            input: &input,
            output: &output,
            factor,
            creativity: project.ai.creativity,
            seed: project.seed ^ material.id,
            size: (produced_width, produced_height),
            cancel,
        })?;
        let enhanced = image::open(&output)
            .map_err(|error| format!("Cannot decode Kandinsky result: {error}"))?
            .to_rgba8();
        let mut final_rgb = crate::resample::resize(
            &enhanced,
            target.0,
            target.1,
            material.seamless,
            true,
            project.resize_filter,
            cancel,
        )?;
        let final_alpha = crate::resample::resize(
            &original,
            target.0,
            target.1,
            material.seamless,
            true,
            project.resize_filter,
            cancel,
        )?;
        restore_albedo_alpha(&mut final_rgb, &final_alpha)?;
        let tile = if patch.rotation_cw_degrees == 90 {
            imageops::rotate90(&final_rgb)
        } else {
            final_rgb
        };
        let final_path = folder.join("final.png");
        save_png(tile, &final_path)?;
        result
            .tiles
            .insert((material.id, MapKind::Albedo), final_path);
        result.factors.insert(material.id, factor);
        if material.seamless {
            result.warnings.push(format!(
                "{} used Kandinsky; seamless opposite edges are not guaranteed after AI enhancement.",
                material.name
            ));
        }
    }
    progress("Unloading Kandinsky before PBR generation…".into());
    bridge.finish()?;
    Ok(result)
}

fn opaque_processor_input(source: &RgbaImage) -> RgbaImage {
    let (width, height) = source.dimensions();
    let mut image = source.clone();
    let mut populated_rows = vec![false; height as usize];
    for y in 0..height {
        let Some(mut previous) = (0..width)
            .find(|&x| source.get_pixel(x, y)[3] != 0)
            .map(|x| {
                let pixel = source.get_pixel(x, y);
                [pixel[0], pixel[1], pixel[2]]
            })
        else {
            continue;
        };
        populated_rows[y as usize] = true;
        for x in 0..width {
            let pixel = source.get_pixel(x, y);
            if pixel[3] != 0 {
                previous = [pixel[0], pixel[1], pixel[2]];
            } else {
                image.get_pixel_mut(x, y).0[..3].copy_from_slice(&previous);
            }
        }
    }
    let mut previous_row = None;
    for y in 0..height {
        if populated_rows[y as usize] {
            previous_row = Some(y);
        } else if let Some(from) = previous_row {
            for x in 0..width {
                let rgb = image.get_pixel(x, from).0;
                image.get_pixel_mut(x, y).0[..3].copy_from_slice(&rgb[..3]);
            }
        }
    }
    let first_populated = populated_rows
        .iter()
        .position(|&value| value)
        .map(|y| y as u32);
    if first_populated.is_none() {
        for pixel in image.pixels_mut() {
            pixel.0[..3].fill(0);
        }
    }
    let mut next_row = None;
    for y in (0..height).rev() {
        if populated_rows[y as usize] {
            next_row = Some(y);
        } else if let Some(from) = next_row
            && first_populated.is_some_and(|first| y < first)
        {
            for x in 0..width {
                let rgb = image.get_pixel(x, from).0;
                image.get_pixel_mut(x, y).0[..3].copy_from_slice(&rgb[..3]);
            }
        }
    }
    for pixel in image.pixels_mut() {
        pixel[3] = 255;
    }
    image
}

fn derive_missing(
    project: &Project,
    layout: &Layout,
    staging: &Path,
    ai_tiles: &HashMap<(u64, MapKind), PathBuf>,
    cancel: &AtomicBool,
    progress: &mut impl FnMut(String),
) -> Result<DerivedWork, String> {
    let missing = project.missing_pbr_maps();
    if missing.is_empty() {
        return Ok(DerivedWork::default());
    }
    let helper = project
        .pbr_helper_path
        .as_ref()
        .ok_or("Select an AwesomeBump helper to generate missing selected maps.")?;
    progress("Starting AwesomeBump for missing PBR maps…".into());
    let mut bridge = AwesomeBumpBridge::start(helper, cancel)?;
    let work_root = staging.join(".pbr-work");
    fs::create_dir(&work_root).map_err(|error| error.to_string())?;
    let mut tiles = HashMap::with_capacity(missing.len());
    for patch in &layout.patches {
        if cancel.load(Ordering::Relaxed) {
            return Err("Generation cancelled.".into());
        }
        let channels = missing
            .iter()
            .filter(|item| item.material_id == patch.material_id)
            .map(|item| item.map)
            .collect::<Vec<_>>();
        if channels.is_empty() {
            continue;
        }
        let material = project
            .materials
            .iter()
            .find(|item| item.id == patch.material_id)
            .ok_or("Layout references an unknown material")?;
        progress(format!(
            "Deriving {} for {}…",
            channels
                .iter()
                .map(|map| map.label())
                .collect::<Vec<_>>()
                .join(", "),
            material.name
        ));
        let albedo = if let Some(path) = ai_tiles.get(&(material.id, MapKind::Albedo)) {
            image::open(path)
                .map_err(|error| format!("Cannot read AI Albedo tile: {error}"))?
                .to_rgba8()
        } else {
            prepared_source_tile(project, material, patch, MapKind::Albedo, cancel)?
        };
        let folder = work_root.join(material.id.to_string());
        fs::create_dir(&folder).map_err(|error| error.to_string())?;
        let input_path = folder.join("albedo.png");
        save_png(opaque_processor_input(&albedo), &input_path)?;
        let generated = bridge.generate(PbrRequest {
            material_id: material.id,
            albedo_path: &input_path,
            staging_dir: &folder,
            maps: &channels,
            preset: material.pbr_preset,
            size: albedo.dimensions(),
            cancel,
        })?;
        for map in channels {
            let mut tile = generated
                .get(&map)
                .ok_or_else(|| {
                    format!("AwesomeBump omitted {} for {}.", map.label(), material.name)
                })?
                .clone();
            for (pixel, source) in tile.pixels_mut().zip(albedo.pixels()) {
                pixel[3] = source[3];
            }
            if map == MapKind::Normal {
                normalize_normals(&mut tile, false, false);
            } else {
                scalar_rgb(&mut tile);
            }
            let path = folder.join(format!("{}.png", map.key()));
            save_png(tile, &path)?;
            tiles.insert((material.id, map), path);
        }
    }
    let engine_version = bridge.engine_version().to_owned();
    bridge.finish()?;
    Ok(DerivedWork {
        tiles,
        work_root: Some(work_root),
        engine_version: Some(engine_version),
    })
}

fn layout_image(project: &Project, layout: &Layout) -> Result<RgbaImage, String> {
    let mut image = crate::resource::rgba_image(project.width, project.height)?;
    for patch in &layout.patches {
        let color = color_for_id(patch.material_id);
        let r = patch.rect;
        for y in r.y..r.y + r.height {
            for x in r.x..r.x + r.width {
                image.put_pixel(x, y, color);
            }
        }
        draw_id(&mut image, r, patch.material_id);
    }
    Ok(image)
}

fn uv(project: &Project, rect: Rect, inset: bool) -> Value {
    let add = if inset { 0.5 } else { 0.0 };
    json!({
        "u0": (f64::from(rect.x)+add)/f64::from(project.width),
        "v0": (f64::from(rect.y)+add)/f64::from(project.height),
        "u1": (f64::from(rect.x+rect.width)-add)/f64::from(project.width),
        "v1": (f64::from(rect.y+rect.height)-add)/f64::from(project.height),
    })
}

fn material_json(project: &Project, patch: &Patch, ai_factors: &HashMap<u64, u8>) -> Value {
    let material = project
        .materials
        .iter()
        .find(|m| m.id == patch.material_id)
        .unwrap();
    let mut sources = Map::new();
    let mut provenance = Map::new();
    let mut pbr_parameters = Map::new();
    for map in MAPS {
        if let Some(source) = material.source(map) {
            let mut item = json!({"filename":source.filename(),"width_px":source.width,"height_px":source.height,"has_alpha":source.has_alpha,"icc_profile_present":source.icc_profile_present,"format":source.format_label(),"sha256":source.sha256});
            if map == MapKind::Normal {
                item["normal_y_convention"] = json!(if material.normal_directx {
                    "directx_negative_y"
                } else {
                    "opengl_positive_y"
                });
            }
            sources.insert(map.key().into(), item);
        }
        if project.selected_maps[map.index()] {
            let origin = if material.source(map).is_some() {
                "user_supplied"
            } else {
                "awesomebump_estimate"
            };
            provenance.insert(map.key().into(), json!(origin));
            if material.source(map).is_none() {
                let parameters = match map {
                    MapKind::Height | MapKind::Normal => {
                        json!({"relief_strength":material.pbr_preset.relief_strength})
                    }
                    MapKind::Roughness => {
                        json!({"noise_depth":material.pbr_preset.roughness_noise_depth})
                    }
                    MapKind::Metallic => {
                        json!({"noise_depth":material.pbr_preset.metallic_noise_depth})
                    }
                    MapKind::Albedo => unreachable!(),
                };
                pbr_parameters.insert(map.key().into(), parameters);
            }
        }
    }
    let r = patch.rect;
    let mut value = json!({
        "id": material.id, "name": material.name, "description": material.description,
        "importance": material.importance, "source_maps": sources,
        "seamless_source": material.seamless,
        "rect_px": r, "uv_bounds": uv(project,r,false), "uv_inset_bounds": uv(project,r,true),
        "rotation_cw_degrees": patch.rotation_cw_degrees,
        "aspect_error_fraction": patch.aspect_error_fraction,
        "source_to_atlas_uv_transform": {"description":"source uv [0,1] maps to the patch in the stated rotation","rotation_cw_degrees":patch.rotation_cw_degrees},
        "pixel_area": u64::from(r.width)*u64::from(r.height), "map_provenance": provenance
    });
    if !pbr_parameters.is_empty() {
        value["pbr_parameters"] = json!(pbr_parameters);
    }
    if let Some(factor) = ai_factors.get(&material.id) {
        value["albedo_ai"] = json!({
            "backend":"kandinsky_imagesr_2_0", "factor":factor,
            "creativity":project.ai.creativity,
            "alpha_source":"original_albedo_resampled_in_rust"
        });
    }
    value
}

fn manifest(
    project: &Project,
    layout: &Layout,
    stem: &str,
    warnings: &[String],
    engine_version: Option<&str>,
    ai_factors: &HashMap<u64, u8>,
) -> Value {
    let mut maps = Map::new();
    for map in MAPS {
        if !project.selected_maps[map.index()] {
            continue;
        }
        let semantic = match map {
            MapKind::Albedo => "srgb_color_alpha",
            MapKind::Normal => "linear_tangent_normal_alpha",
            _ => "linear_scalar_rgb_with_alpha",
        };
        let mut value = json!({"file":format!("{stem}-{}.png",map.suffix()),"encoding":"rgba8","semantic":semantic});
        if map == MapKind::Normal {
            value["y_convention"] = json!("opengl_positive_y");
        }
        maps.insert(map.key().into(), value);
    }
    let mut document = json!({
        "schema":"material-atlas-studio/v1", "schema_version":1,
        "atlas_name":project.atlas_name, "atlas_size_px":{"width":project.width,"height":project.height},
        "coordinate_system":{"pixel_origin":"top_left","pixel_bounds":"half_open","uv_origin":"top_left","uv_bounds":"inclusive_endpoints_of_half_open_pixel_extent","rotation_direction":"clockwise"},
        "maps":maps, "layout_image":format!("{stem}-layout.png"),
        "warnings":warnings,
        "packing":{"mode":"edge_only","padding_px":0,"used_pixels":layout.used_pixels,"unused_pixels":layout.unused_pixels,
            "unused_regions_px":layout.unused_regions_px,"coverage_fraction":layout.coverage_fraction,
            "sampling_warning":ZERO_GUTTER_WARNING,
            "layout_warnings":crate::layout::warnings(project,layout),
            "max_aspect_error_fraction":0.0025,"layout_seed":layout.seed,"optimizer_version":"0.1.0",
            "candidates_tested":layout.candidates_tested,"score":crate::layout::priority_score(project,layout)},
        "generation":{"application_version":env!("CARGO_PKG_VERSION"),"resizer":project.resize_filter.key(),"resizer_alpha_mode":if project.resize_filter == crate::model::ResizeFilter::Nearest {"exact_nearest"} else {"premultiplied"},"periodic_by_material":true,"upscaler":if ai_factors.is_empty() {"none"} else {"kandinsky_imagesr_2_0"},"pbr_engine":null},
        "materials":layout.patches.iter().map(|p|material_json(project,p,ai_factors)).collect::<Vec<_>>()
    });
    if !ai_factors.is_empty() {
        document["generation"]["ai_source_revision"] =
            json!("908daa1a26cf942b1ecb06a0b02cab5776e39bb6");
    }
    if let Some(version) = engine_version {
        document["generation"]["pbr_engine"] = json!("AwesomeBump");
        document["generation"]["pbr_engine_version"] = json!(version);
        document["generation"]["pbr_engine_source_revision"] =
            json!("f9fad16e066e366636dad05cb4c53c9e0aa2d729");
        document["generation"]["pbr_preset"] = json!("per_material_atlas_v1");
        document["generation"]["missing_map_generation_source"] =
            json!("post_resize_oriented_albedo");
        document["generation"]["derived_map_policy"] = json!("selected_missing_only");
    }
    document
}

fn save_png(image: RgbaImage, path: &Path) -> Result<(), String> {
    DynamicImage::ImageRgba8(image)
        .save_with_format(path, ImageFormat::Png)
        .map_err(|e| format!("{}: {e}", path.display()))
}

fn next_folder(base: &Path, stem: &str) -> PathBuf {
    let candidate = base.join(stem);
    if matches!(fs::symlink_metadata(&candidate), Err(error) if error.kind() == std::io::ErrorKind::NotFound)
    {
        return candidate;
    }
    for n in 2..10_000 {
        let candidate = base.join(format!("{stem}-{n}"));
        if matches!(fs::symlink_metadata(&candidate), Err(error) if error.kind() == std::io::ErrorKind::NotFound)
        {
            return candidate;
        }
    }
    base.join(format!("{stem}-{}", std::process::id()))
}

#[derive(Clone, Copy)]
pub enum ExportConflict {
    Numbered,
    Overwrite,
}

fn commit_staging(
    staging: &Path,
    output_dir: &Path,
    stem: &str,
    conflict: ExportConflict,
) -> Result<(PathBuf, Option<String>), String> {
    let final_dir = match conflict {
        ExportConflict::Numbered => next_folder(output_dir, stem),
        ExportConflict::Overwrite => output_dir.join(stem),
    };
    let existing = match fs::symlink_metadata(&final_dir) {
        Ok(metadata) => Some(metadata),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return Err(format!("Cannot inspect export destination: {error}")),
    };
    if matches!(conflict, ExportConflict::Numbered) || existing.is_none() {
        fs::rename(staging, &final_dir)
            .map_err(|error| format!("Cannot commit export: {error}"))?;
        return Ok((final_dir, None));
    }
    let metadata = existing.expect("checked above");
    if !metadata.is_dir() || metadata.file_type().is_symlink() {
        return Err(format!(
            "Cannot overwrite {} because it is not a regular folder.",
            final_dir.display()
        ));
    }
    let backup = (0..1000)
        .map(|index| output_dir.join(format!(".{stem}-{}-{index}-backup", std::process::id())))
        .find(|path| {
            matches!(fs::symlink_metadata(path), Err(error) if error.kind() == std::io::ErrorKind::NotFound)
        })
        .ok_or("No free backup folder name is available for this export")?;
    fs::rename(&final_dir, &backup)
        .map_err(|error| format!("Cannot preserve the previous export: {error}"))?;
    if let Err(error) = fs::rename(staging, &final_dir) {
        return match fs::rename(&backup, &final_dir) {
            Ok(()) => Err(format!(
                "Cannot commit replacement export: {error}. The previous export was restored."
            )),
            Err(restore_error) => Err(format!(
                "Cannot commit replacement export: {error}. Restore the previous export from {}: {restore_error}",
                backup.display()
            )),
        };
    }
    let warning = fs::remove_dir_all(&backup).err().map(|error| {
        format!(
            "The new export succeeded, but the previous export remains at {} because cleanup failed: {error}",
            backup.display()
        )
    });
    Ok((final_dir, warning))
}

fn prepare_staging(output_dir: &Path, stem: &str) -> Result<PathBuf, String> {
    fs::create_dir_all(output_dir).map_err(|error| {
        format!(
            "Cannot use output folder {}: {error}. Choose another folder.",
            output_dir.display()
        )
    })?;
    let staging = output_dir.join(format!(".{stem}-{}-staging", std::process::id()));
    if staging.exists() {
        return Err(format!(
            "A staging folder already exists: {}. Remove it or choose another output folder.",
            staging.display()
        ));
    }
    fs::create_dir(&staging).map_err(|error| {
        format!(
            "Cannot write in output folder {}: {error}. Choose another folder.",
            output_dir.display()
        )
    })?;
    let probe_path = staging.join(".write-probe");
    let probe_result = (|| -> Result<(), std::io::Error> {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&probe_path)?;
        file.write_all(b"atlas output check")?;
        drop(file);
        fs::remove_file(&probe_path)
    })();
    if let Err(error) = probe_result {
        let _ = fs::remove_dir_all(&staging);
        return Err(format!(
            "Cannot write files in output folder {}: {error}. Choose another folder.",
            output_dir.display()
        ));
    }
    Ok(staging)
}

#[cfg(test)]
pub fn generate(project: &Project, layout: &Layout) -> Result<PathBuf, String> {
    generate_with_cancel(project, layout, &AtomicBool::new(false), |_| {})
        .map(|outcome| outcome.folder)
}

pub struct ExportOutcome {
    pub folder: PathBuf,
    pub warnings: Vec<String>,
    pub pbr_engine_version: Option<String>,
}

#[cfg(test)]
pub fn generate_with_cancel(
    project: &Project,
    layout: &Layout,
    cancel: &AtomicBool,
    progress: impl FnMut(String),
) -> Result<ExportOutcome, String> {
    generate_with_cancel_policy(project, layout, cancel, ExportConflict::Numbered, progress)
}

pub fn generate_with_cancel_policy(
    project: &Project,
    layout: &Layout,
    cancel: &AtomicBool,
    conflict: ExportConflict,
    mut progress: impl FnMut(String),
) -> Result<ExportOutcome, String> {
    project.validate()?;
    let mut validated = layout.clone();
    crate::layout::validate(project, &mut validated)?;
    let estimate = crate::resource::estimate(project, &validated)?;
    progress(format!(
        "Estimated Rust image RAM {} · output/staging disk allowance {}",
        crate::resource::format_size(estimate.peak_ram_bytes),
        crate::resource::format_size(estimate.disk_bytes)
    ));
    let stem = safe_filename(&project.atlas_name);
    let staging = prepare_staging(&project.output_dir, &stem)?;
    let result = (|| {
        let mut albedo_alpha = HashMap::new();
        let mut derived = DerivedWork::default();
        let ai_work = prepare_ai_albedo(project, &validated, &staging, cancel, &mut progress)?;
        let mut warnings = ai_work.warnings.clone();
        for map in MAPS {
            if project.selected_maps[map.index()] {
                if cancel.load(Ordering::Relaxed) {
                    return Err("Generation cancelled.".into());
                }
                progress(format!("Composing {}…", map.label()));
                let tiles = if map == MapKind::Albedo {
                    &ai_work.tiles
                } else {
                    &derived.tiles
                };
                let (image, alpha_hashes) = output_image(project, &validated, map, tiles, cancel)?;
                if map == MapKind::Albedo {
                    albedo_alpha = alpha_hashes;
                } else {
                    for patch in &validated.patches {
                        if alpha_hashes.get(&patch.material_id)
                            != albedo_alpha.get(&patch.material_id)
                        {
                            let material = project
                                .materials
                                .iter()
                                .find(|m| m.id == patch.material_id)
                                .ok_or("Unknown material in layout")?;
                            warnings.push(format!(
                                "{} / {} alpha differs from Albedo after resizing; supplied alpha was preserved.",
                                material.name,
                                map.label()
                            ));
                        }
                    }
                }
                save_png(image, &staging.join(format!("{stem}-{}.png", map.suffix())))?;
                if map == MapKind::Albedo {
                    derived = derive_missing(
                        project,
                        &validated,
                        &staging,
                        &ai_work.tiles,
                        cancel,
                        &mut progress,
                    )?;
                }
            }
        }
        for material in &project.materials {
            for map in MAPS {
                if project.selected_maps[map.index()]
                    && let Some(source) = material.source(map)
                    && crate::decode::has_icc_profile(&source.path)?
                {
                    warnings.push(format!(
                        "{} / {} embeds an ICC profile that this build does not convert; colors may differ from the source.",
                        material.name,
                        map.label()
                    ));
                }
            }
        }
        if cancel.load(Ordering::Relaxed) {
            return Err("Generation cancelled.".into());
        }
        progress("Writing layout and manifest…".into());
        save_png(
            layout_image(project, &validated)?,
            &staging.join(format!("{stem}-layout.png")),
        )?;
        let manifest_path = staging.join(format!("{stem}-atlas.json"));
        let document = manifest(
            project,
            &validated,
            &stem,
            &warnings,
            derived.engine_version.as_deref(),
            &ai_work.factors,
        );
        crate::schema::validate_manifest(&document)
            .map_err(|error| format!("Manifest schema validation failed: {error}"))?;
        let json = serde_json::to_vec_pretty(&document).map_err(|e| e.to_string())?;
        fs::write(&manifest_path, json).map_err(|e| format!("Manifest: {e}"))?;
        let written: Value = serde_json::from_slice(
            &fs::read(&manifest_path).map_err(|e| format!("Manifest verification: {e}"))?,
        )
        .map_err(|e| format!("Manifest verification: {e}"))?;
        crate::schema::validate_manifest(&written)
            .map_err(|error| format!("Written manifest schema validation failed: {error}"))?;
        if let Some(work_root) = derived.work_root {
            fs::remove_dir_all(&work_root)
                .map_err(|error| format!("Cannot clean temporary PBR files: {error}"))?;
        }
        if let Some(work_root) = ai_work.work_root {
            fs::remove_dir_all(&work_root)
                .map_err(|error| format!("Cannot clean temporary AI files: {error}"))?;
        }
        // Verify every staged PNG can be decoded before committing the folder.
        for entry in fs::read_dir(&staging).map_err(|e| e.to_string())? {
            if cancel.load(Ordering::Relaxed) {
                return Err("Generation cancelled.".into());
            }
            let path = entry.map_err(|e| e.to_string())?.path();
            if path.extension().is_some_and(|x| x == "png") {
                image::open(&path).map_err(|e| format!("Staged PNG verification failed: {e}"))?;
            }
        }
        if cancel.load(Ordering::Relaxed) {
            return Err("Generation cancelled.".into());
        }
        progress("Committing export…".into());
        let (final_dir, cleanup_warning) =
            commit_staging(&staging, &project.output_dir, &stem, conflict)?;
        if let Some(warning) = cleanup_warning {
            warnings.push(warning);
        }
        Ok(ExportOutcome {
            folder: final_dir,
            warnings,
            pbr_engine_version: derived.engine_version,
        })
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(&staging);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Source;
    use image::ImageEncoder;
    use std::sync::Mutex;
    use std::time::{SystemTime, UNIX_EPOCH};

    static GL_HELPER_TEST_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn output_preflight_checks_path_and_removes_probe() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "atlas-studio-output-test-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir_all(&root).unwrap();
        let invalid = root.join("output-is-a-file");
        fs::write(&invalid, b"keep me").unwrap();
        let error = prepare_staging(&invalid, "Fixture").unwrap_err();
        assert!(error.contains("Choose another folder"));
        assert!(error.contains("output-is-a-file"));
        assert_eq!(fs::read(&invalid).unwrap(), b"keep me");
        let staging = prepare_staging(&root, "Fixture").unwrap();
        assert!(staging.is_dir());
        assert!(!staging.join(".write-probe").exists());
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn ai_backend_skips_worker_without_upscale_and_requires_runtime_for_upscale() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "atlas-studio-ai-gate-test-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir_all(&root).unwrap();
        let source = root.join("albedo.png");
        RgbaImage::from_pixel(8, 8, Rgba([180, 90, 40, 77]))
            .save(&source)
            .unwrap();
        let mut project = Project {
            atlas_name: "AI gate".into(),
            width: 8,
            height: 8,
            output_dir: root.clone(),
            ..Project::default()
        };
        project.add_albedo(source).unwrap();
        project.ai.upscaler = Upscaler::Kandinsky;
        let layout = crate::layout::optimize(&project).unwrap();
        let folder = generate(&project, &layout).unwrap();
        let built_in_manifest: Value =
            serde_json::from_slice(&fs::read(folder.join("AI-gate-atlas.json")).unwrap()).unwrap();
        assert_eq!(built_in_manifest["generation"]["upscaler"], "none");

        project.width = 16;
        project.height = 16;
        let layout = crate::layout::optimize(&project).unwrap();
        let factors = HashMap::from([(project.materials[0].id, 2)]);
        let ai_manifest = manifest(&project, &layout, "AI-gate", &[], None, &factors);
        crate::schema::validate_manifest(&ai_manifest).unwrap();
        assert_eq!(
            ai_manifest["generation"]["upscaler"],
            "kandinsky_imagesr_2_0"
        );
        assert_eq!(ai_manifest["materials"][0]["albedo_ai"]["factor"], 2);
        assert_eq!(
            ai_manifest["materials"][0]["map_provenance"]["albedo"],
            "user_supplied"
        );
        let error = generate(&project, &layout).unwrap_err();
        assert!(error.contains("isolated Kandinsky Python runtime"));
        assert!(
            !root
                .join(format!(".AI-gate-{}-staging", std::process::id()))
                .exists()
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn ai_color_restores_exact_original_alpha() {
        let mut enhanced = RgbaImage::from_raw(2, 1, vec![5, 6, 7, 255, 8, 9, 10, 255]).unwrap();
        let original = RgbaImage::from_raw(2, 1, vec![20, 30, 40, 17, 50, 60, 70, 233]).unwrap();
        restore_albedo_alpha(&mut enhanced, &original).unwrap();
        assert_eq!(enhanced.as_raw(), &[5, 6, 7, 17, 8, 9, 10, 233]);
        let wrong = RgbaImage::new(1, 1);
        assert!(restore_albedo_alpha(&mut enhanced, &wrong).is_err());
    }

    #[test]
    fn overwrite_restores_previous_output_if_commit_fails() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "atlas-studio-overwrite-test-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir_all(root.join("Fixture")).unwrap();
        fs::write(root.join("Fixture/old.txt"), b"old export").unwrap();
        let missing_stage = root.join("missing-stage");
        let error = commit_staging(&missing_stage, &root, "Fixture", ExportConflict::Overwrite)
            .unwrap_err();
        assert!(error.contains("previous export was restored"));
        assert_eq!(
            fs::read(root.join("Fixture/old.txt")).unwrap(),
            b"old export"
        );

        let stage = root.join("staging");
        fs::create_dir(&stage).unwrap();
        fs::write(stage.join("new.txt"), b"new export").unwrap();
        let (folder, warning) =
            commit_staging(&stage, &root, "Fixture", ExportConflict::Overwrite).unwrap();
        assert!(warning.is_none());
        assert_eq!(folder, root.join("Fixture"));
        assert_eq!(fs::read(folder.join("new.txt")).unwrap(), b"new export");
        assert!(!folder.join("old.txt").exists());
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn normal_rotation_keeps_unit_vector() {
        let mut tile = RgbaImage::from_pixel(1, 1, Rgba([255, 128, 128, 42]));
        normalize_normals(&mut tile, true, false);
        assert_eq!(tile.get_pixel(0, 0)[3], 42);
        assert!(tile.get_pixel(0, 0)[1] < 5);
    }
    #[test]
    fn helper_input_extrapolates_opaque_color_through_transparency() {
        let mut source = RgbaImage::from_pixel(3, 2, Rgba([0, 0, 255, 0]));
        source.put_pixel(1, 0, Rgba([220, 30, 40, 77]));
        let input = opaque_processor_input(&source);
        for pixel in input.pixels() {
            assert_eq!(pixel.0, [220, 30, 40, 255]);
        }
    }
    #[test]
    fn supplied_maps_export_with_shared_geometry_and_alpha() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root =
            std::env::temp_dir().join(format!("atlas-studio-test-{}-{nonce}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let albedo = root.join("albedo.png");
        let normal = root.join("normal.png");
        RgbaImage::from_pixel(8, 8, Rgba([220, 70, 30, 77]))
            .save(&albedo)
            .unwrap();
        RgbaImage::from_pixel(16, 16, Rgba([128, 128, 255, 31]))
            .save(&normal)
            .unwrap();
        let mut project = Project {
            atlas_name: "Fixture".into(),
            width: 8,
            height: 8,
            output_dir: root.clone(),
            selected_maps: [true, false, false, true, false],
            ..Project::default()
        };
        project.add_albedo(albedo).unwrap();
        project.materials[0].sources[MapKind::Normal.index()] =
            Some(Source::open(normal.clone()).unwrap());
        let layout = crate::layout::optimize(&project).unwrap();
        let outcome =
            generate_with_cancel(&project, &layout, &AtomicBool::new(false), |_| {}).unwrap();
        assert!(outcome.pbr_engine_version.is_none());
        assert_eq!(outcome.warnings.len(), 1);
        assert!(outcome.warnings[0].contains("Normal alpha differs from Albedo"));
        let folder = outcome.folder;
        let color = image::open(folder.join("Fixture-albedo.png"))
            .unwrap()
            .to_rgba8();
        let normals = image::open(folder.join("Fixture-normal.png"))
            .unwrap()
            .to_rgba8();
        assert_eq!((color.width(), color.height()), (8, 8));
        assert_eq!(color.get_pixel(4, 4)[3], 77);
        assert_eq!(normals.get_pixel(4, 4)[3], 31);
        let value: Value =
            serde_json::from_slice(&fs::read(folder.join("Fixture-atlas.json")).unwrap()).unwrap();
        crate::schema::validate_manifest(&value).unwrap();
        let mut malformed = value.clone();
        malformed["materials"][0]["rect_px"]["width"] = json!(0);
        assert!(
            crate::schema::validate_manifest(&malformed)
                .unwrap_err()
                .contains("rect_px.width")
        );
        let mut incomplete = value.clone();
        incomplete["maps"].as_object_mut().unwrap().remove("albedo");
        assert!(
            crate::schema::validate_manifest(&incomplete)
                .unwrap_err()
                .contains("missing required property albedo")
        );
        let mut wrong_semantic = value.clone();
        wrong_semantic["maps"]["albedo"]["semantic"] = json!("linear_scalar_rgb_with_alpha");
        assert!(
            crate::schema::validate_manifest(&wrong_semantic)
                .unwrap_err()
                .contains("maps.albedo.semantic")
        );
        assert_eq!(
            value["materials"][0]["map_provenance"]["normal"],
            "user_supplied"
        );
        assert_eq!(value["materials"][0]["rect_px"]["width"], 8);
        assert_eq!(value["packing"]["unused_pixels"], 0);
        assert_eq!(value["packing"]["sampling_warning"], ZERO_GUTTER_WARNING);
        assert_eq!(value["warnings"][0], outcome.warnings[0]);
        assert_eq!(
            value["materials"][0]["source_maps"]["normal"]["sha256"]
                .as_str()
                .unwrap()
                .len(),
            64
        );
        RgbaImage::from_pixel(16, 16, Rgba([128, 128, 255, 77]))
            .save(&normal)
            .unwrap();
        project.materials[0].sources[MapKind::Normal.index()] =
            Some(Source::open(normal.clone()).unwrap());
        let matching =
            generate_with_cancel(&project, &layout, &AtomicBool::new(false), |_| {}).unwrap();
        assert!(matching.warnings.is_empty());
        let matching_manifest: Value =
            serde_json::from_slice(&fs::read(matching.folder.join("Fixture-atlas.json")).unwrap())
                .unwrap();
        assert!(matching_manifest["warnings"].as_array().unwrap().is_empty());
        project.materials[0].sources[MapKind::Normal.index()]
            .as_mut()
            .unwrap()
            .sha256
            .clear();
        assert!(project.upgrade_legacy_sources());
        assert_eq!(
            project.materials[0]
                .source(MapKind::Normal)
                .unwrap()
                .sha256
                .len(),
            64
        );
        RgbaImage::from_pixel(16, 16, Rgba([255, 0, 0, 31]))
            .save(&normal)
            .unwrap();
        let error = generate(&project, &layout).unwrap_err();
        assert!(error.contains("changed since import"));
        assert!(folder.join("Fixture-normal.png").exists());
        assert!(
            !root
                .join(format!(".Fixture-{}-staging", std::process::id()))
                .exists()
        );
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn embedded_icc_profile_is_disclosed_in_export() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "atlas-studio-icc-test-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir_all(&root).unwrap();
        let albedo = root.join("profiled.png");
        let file = fs::File::create(&albedo).unwrap();
        let mut encoder = image::codecs::png::PngEncoder::new(file);
        encoder.set_icc_profile(vec![0; 128]).unwrap();
        encoder
            .write_image(&[220, 70, 30, 255], 1, 1, image::ExtendedColorType::Rgba8)
            .unwrap();
        let mut project = Project {
            atlas_name: "Profiled".into(),
            width: 1,
            height: 1,
            output_dir: root.clone(),
            ..Project::default()
        };
        project.add_albedo(albedo).unwrap();
        assert_eq!(
            project.materials[0].albedo().icc_profile_present,
            Some(true)
        );
        project.materials[0].sources[0]
            .as_mut()
            .unwrap()
            .icc_profile_present = None;
        assert!(project.upgrade_legacy_sources());
        assert_eq!(
            project.materials[0].albedo().icc_profile_present,
            Some(true)
        );
        let layout = crate::layout::optimize(&project).unwrap();
        let outcome =
            generate_with_cancel(&project, &layout, &AtomicBool::new(false), |_| {}).unwrap();
        assert_eq!(outcome.warnings.len(), 1);
        assert!(outcome.warnings[0].contains("ICC profile"));
        let value: Value =
            serde_json::from_slice(&fs::read(outcome.folder.join("Profiled-atlas.json")).unwrap())
                .unwrap();
        assert_eq!(value["warnings"][0], outcome.warnings[0]);
        assert_eq!(
            value["materials"][0]["source_maps"]["albedo"]["icc_profile_present"],
            true
        );
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn mixed_sources_use_the_real_helper_when_available() {
        let Ok(helper) = std::env::var("ATLAS_PBR_HELPER") else {
            return;
        };
        let _gl_guard = GL_HELPER_TEST_LOCK
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "atlas-studio-pbr-test-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir_all(&root).unwrap();
        let first = root.join("first.png");
        let second = root.join("second.png");
        let supplied_normal = root.join("normal.png");
        let supplied_rough = root.join("rough.png");
        RgbaImage::from_fn(64, 64, |x, y| {
            Rgba([x as u8 * 3, y as u8 * 2, 80, if x < 4 { 0 } else { 77 }])
        })
        .save(&first)
        .unwrap();
        RgbaImage::from_fn(64, 64, |x, y| {
            Rgba([90, x as u8 * 2, y as u8 * 3, if y < 4 { 0 } else { 200 }])
        })
        .save(&second)
        .unwrap();
        RgbaImage::from_pixel(64, 64, Rgba([128, 128, 255, 31]))
            .save(&supplied_normal)
            .unwrap();
        RgbaImage::from_pixel(64, 64, Rgba([180, 180, 180, 44]))
            .save(&supplied_rough)
            .unwrap();
        let mut project = Project {
            atlas_name: "Mixed".into(),
            width: 128,
            height: 64,
            output_dir: root.clone(),
            selected_maps: [true; 5],
            pbr_helper_path: Some(PathBuf::from(helper)),
            ..Project::default()
        };
        project.add_albedo(first).unwrap();
        project.add_albedo(second).unwrap();
        let first_id = project.materials[0].id;
        let second_id = project.materials[1].id;
        project.materials[0].pbr_preset.relief_strength = 2.0;
        project.materials[0].pbr_preset.roughness_noise_depth = 0.8;
        project.materials[1].pbr_preset.metallic_noise_depth = 0.1;
        project.materials[0].sources[MapKind::Normal.index()] =
            Some(Source::open(supplied_normal).unwrap());
        project.materials[1].sources[MapKind::Roughness.index()] =
            Some(Source::open(supplied_rough).unwrap());
        let layout = crate::layout::optimize(&project).unwrap();
        let outcome =
            generate_with_cancel(&project, &layout, &AtomicBool::new(false), |_| {}).unwrap();
        assert_eq!(outcome.pbr_engine_version.as_deref(), Some("5.1"));
        let maps = MAPS
            .iter()
            .map(|&map| {
                (
                    map,
                    image::open(outcome.folder.join(format!("Mixed-{}.png", map.suffix())))
                        .unwrap()
                        .to_rgba8(),
                )
            })
            .collect::<HashMap<_, _>>();
        for patch in &layout.patches {
            for y in patch.rect.y..patch.rect.y + patch.rect.height {
                for x in patch.rect.x..patch.rect.x + patch.rect.width {
                    let albedo_alpha = maps[&MapKind::Albedo].get_pixel(x, y)[3];
                    for map in [
                        MapKind::Height,
                        MapKind::Roughness,
                        MapKind::Normal,
                        MapKind::Metallic,
                    ] {
                        let supplied = (patch.material_id == first_id && map == MapKind::Normal)
                            || (patch.material_id == second_id && map == MapKind::Roughness);
                        let alpha = maps[&map].get_pixel(x, y)[3];
                        if supplied {
                            assert_eq!(alpha, if map == MapKind::Normal { 31 } else { 44 });
                        } else {
                            assert_eq!(alpha, albedo_alpha, "{} alpha", map.label());
                        }
                    }
                }
            }
        }
        let manifest: Value =
            serde_json::from_slice(&fs::read(outcome.folder.join("Mixed-atlas.json")).unwrap())
                .unwrap();
        assert_eq!(manifest["generation"]["pbr_engine"], "AwesomeBump");
        assert_eq!(manifest["generation"]["pbr_engine_version"], "5.1");
        assert_eq!(
            manifest["generation"]["pbr_preset"],
            "per_material_atlas_v1"
        );
        assert_eq!(
            manifest["materials"][0]["map_provenance"]["normal"],
            "user_supplied"
        );
        assert_eq!(
            manifest["materials"][1]["map_provenance"]["roughness"],
            "user_supplied"
        );
        assert_eq!(
            manifest["materials"][0]["map_provenance"]["roughness"],
            "awesomebump_estimate"
        );
        assert_eq!(
            manifest["materials"][1]["map_provenance"]["normal"],
            "awesomebump_estimate"
        );
        assert_eq!(
            manifest["materials"][0]["pbr_parameters"]["height"]["relief_strength"],
            2.0
        );
        assert_eq!(
            manifest["materials"][0]["pbr_parameters"]["roughness"]["noise_depth"],
            0.8
        );
        assert_eq!(
            manifest["materials"][1]["pbr_parameters"]["metallic"]["noise_depth"],
            0.1
        );
        assert!(manifest["materials"][0]["pbr_parameters"]["normal"].is_null());
        let mut invalid_parameters = manifest.clone();
        invalid_parameters["materials"][0]["pbr_parameters"]["roughness"]["noise_depth"] =
            json!(2.0);
        assert!(crate::schema::validate_manifest(&invalid_parameters).is_err());
        assert!(!outcome.folder.join(".pbr-work").exists());
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn ai_albedo_is_used_for_missing_pbr_after_worker_shutdown() {
        let (Ok(python), Ok(helper)) = (
            std::env::var("ATLAS_AI_FAKE_PYTHON"),
            std::env::var("ATLAS_PBR_HELPER"),
        ) else {
            return;
        };
        let _gl_guard = GL_HELPER_TEST_LOCK
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "atlas-studio-ai-pbr-test-{}-{nonce}",
            std::process::id()
        ));
        let model = root.join("model");
        crate::ai::write_test_model(&model);
        let albedo = root.join("albedo.png");
        RgbaImage::from_fn(64, 64, |x, y| {
            Rgba([x as u8 * 3, y as u8 * 2, 80, if x < 8 { 0 } else { 77 }])
        })
        .save(&albedo)
        .unwrap();
        let mut project = Project {
            atlas_name: "AI-PBR".into(),
            width: 128,
            height: 128,
            output_dir: root.clone(),
            selected_maps: [true, false, false, true, false],
            pbr_helper_path: Some(PathBuf::from(helper)),
            ..Project::default()
        };
        project.add_albedo(albedo).unwrap();
        project.ai.upscaler = Upscaler::Kandinsky;
        project.ai.runtime_python = Some(PathBuf::from(python));
        project.ai.model_dir = Some(model);
        let layout = crate::layout::optimize(&project).unwrap();
        let folder = generate(&project, &layout).unwrap();
        let albedo_map = image::open(folder.join("AI-PBR-albedo.png"))
            .unwrap()
            .to_rgba8();
        let normal_map = image::open(folder.join("AI-PBR-normal.png"))
            .unwrap()
            .to_rgba8();
        assert_eq!(albedo_map.dimensions(), (128, 128));
        for (color, normal) in albedo_map.pixels().zip(normal_map.pixels()) {
            assert_eq!(color[3], normal[3]);
        }
        let manifest: Value =
            serde_json::from_slice(&fs::read(folder.join("AI-PBR-atlas.json")).unwrap()).unwrap();
        assert_eq!(manifest["generation"]["upscaler"], "kandinsky_imagesr_2_0");
        assert_eq!(manifest["generation"]["pbr_engine"], "AwesomeBump");
        assert_eq!(manifest["materials"][0]["albedo_ai"]["factor"], 2);
        assert_eq!(
            manifest["materials"][0]["map_provenance"]["normal"],
            "awesomebump_estimate"
        );
        assert!(!folder.join(".ai-work").exists());
        assert!(!folder.join(".pbr-work").exists());
        fs::remove_dir_all(root).unwrap();
    }
}
