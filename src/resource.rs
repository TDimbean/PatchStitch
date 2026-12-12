use crate::layout::Layout;
use crate::model::{MAPS, Project, ResizeFilter, Upscaler};
use image::RgbaImage;

pub struct Estimate {
    pub disk_bytes: u128,
    pub peak_ram_bytes: u128,
    pub atlas_map_bytes: u128,
    pub ai_staging_bytes: u128,
}

pub fn rgba_image(width: u32, height: u32) -> Result<RgbaImage, String> {
    let len = u64::from(width)
        .checked_mul(u64::from(height))
        .and_then(|pixels| pixels.checked_mul(4))
        .and_then(|bytes| usize::try_from(bytes).ok())
        .filter(|&bytes| bytes <= isize::MAX as usize)
        .ok_or("RGBA image dimensions exceed this platform's allocation limit.")?;
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(len)
        .map_err(|_| "Not enough memory to allocate an RGBA image.")?;
    bytes.resize(len, 0);
    RgbaImage::from_raw(width, height, bytes)
        .ok_or_else(|| "RGBA image dimensions are invalid.".to_owned())
}

pub fn disk_allowance(project: &Project) -> u128 {
    let images = project
        .selected_maps
        .iter()
        .filter(|&&selected| selected)
        .count() as u128
        + 1;
    let scanline = u128::from(project.width) * 4 + 1;
    let raw = scanline * u128::from(project.height) * images;
    raw + raw / 20 + 1024 * 1024
}

pub fn estimate(project: &Project, layout: &Layout) -> Result<Estimate, String> {
    let atlas_map_bytes = u128::from(project.width) * u128::from(project.height) * 4;
    let mut peak_ram_bytes = atlas_map_bytes + 64 * 1024 * 1024;
    let mut ai_staging_bytes = 0_u128;
    for patch in &layout.patches {
        let material = project
            .materials
            .iter()
            .find(|material| material.id == patch.material_id)
            .ok_or("Layout references an unknown material.")?;
        let rotated = patch.rotation_cw_degrees == 90;
        let target = if rotated {
            (patch.rect.height, patch.rect.width)
        } else {
            (patch.rect.width, patch.rect.height)
        };
        let target_pixels = u128::from(target.0) * u128::from(target.1);
        if project.ai.upscaler == Upscaler::Kandinsky {
            let source = material.albedo();
            if let Some(factor) = crate::ai::factor_for(
                (source.width, source.height),
                target,
                project.ai.enhance_native,
            ) {
                let produced_width = source
                    .width
                    .checked_mul(u32::from(factor))
                    .ok_or("Kandinsky intermediate dimensions exceed the supported image size.")?;
                let produced_height = source
                    .height
                    .checked_mul(u32::from(factor))
                    .ok_or("Kandinsky intermediate dimensions exceed the supported image size.")?;
                let produced_pixels = u128::from(produced_width) * u128::from(produced_height);
                if produced_pixels > 100_000_000 {
                    return Err(
                        "Kandinsky intermediate exceeds the 100 million pixel safety limit.".into(),
                    );
                }
                let source_pixels = u128::from(source.width) * u128::from(source.height);
                // Input, model output and final tile remain staged until composition.
                ai_staging_bytes += (source_pixels + produced_pixels + target_pixels) * 5 + 4096;
                // Rust holds the source, decoded model result, alpha and resized tile at once.
                // This excludes the separate Python process and GPU memory.
                let ai_buffers = source_pixels * 8 + produced_pixels * 4 + target_pixels * 12;
                peak_ram_bytes =
                    peak_ram_bytes.max(atlas_map_bytes + ai_buffers + 64 * 1024 * 1024);
            }
        }
        for map in MAPS {
            if !project.selected_maps[map.index()] {
                continue;
            }
            let Some(source) = material.source(map) else {
                continue;
            };
            let source_pixels = u128::from(source.width) * u128::from(source.height);
            let intermediate = if project.resize_filter == ResizeFilter::Nearest
                || (source.width, source.height) == target
            {
                0
            } else {
                u128::from(target.0) * u128::from(source.height) * 16
            };
            let buffers =
                source_pixels * 12 + intermediate + target_pixels * if rotated { 8 } else { 4 };
            peak_ram_bytes = peak_ram_bytes.max(atlas_map_bytes + buffers + 64 * 1024 * 1024);
        }
    }
    if peak_ram_bytes > isize::MAX as u128 {
        return Err("Estimated working memory exceeds this platform's address-space limit.".into());
    }
    Ok(Estimate {
        disk_bytes: disk_allowance(project) + ai_staging_bytes,
        peak_ram_bytes,
        atlas_map_bytes,
        ai_staging_bytes,
    })
}

pub fn format_size(bytes: u128) -> String {
    let unit = 1024.0 * 1024.0;
    let mib = bytes as f64 / unit;
    if mib >= 1024.0 {
        format!("{:.1} GiB", mib / 1024.0)
    } else {
        format!("{mib:.1} MiB")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{Patch, Rect};
    use crate::model::{Material, Source};
    use std::path::PathBuf;

    #[test]
    fn oversized_image_is_rejected_before_allocation() {
        assert!(rgba_image(u32::MAX, u32::MAX).is_err());
    }

    #[test]
    fn disk_allowance_tracks_selected_maps_and_dimensions() {
        let mut project = Project {
            width: 2048,
            height: 1024,
            ..Project::default()
        };
        let one = disk_allowance(&project);
        project.selected_maps[3] = true;
        assert!(disk_allowance(&project) > one);
        assert!(one > u128::from(project.width) * u128::from(project.height) * 4 * 2);
    }

    #[test]
    fn ai_estimate_includes_intermediate_images_only_when_used() {
        let albedo = Source {
            path: PathBuf::from("unused-source.png"),
            width: 128,
            height: 128,
            has_alpha: true,
            icc_profile_present: None,
            format: "PNG".into(),
            sha256: String::new(),
            file_size: 0,
            modified_ns: None,
        };
        let mut project = Project {
            width: 512,
            height: 512,
            materials: vec![Material {
                id: 1,
                name: "Fixture".into(),
                description: String::new(),
                importance: 1,
                sources: [Some(albedo), None, None, None, None],
                normal_directx: false,
                seamless: true,
                pbr_preset: Default::default(),
            }],
            ..Project::default()
        };
        let layout = Layout {
            width: 512,
            height: 512,
            patches: vec![Patch {
                material_id: 1,
                rect: Rect {
                    x: 0,
                    y: 0,
                    width: 512,
                    height: 512,
                },
                rotation_cw_degrees: 0,
                aspect_error_fraction: 0.0,
                ideal_uniform_scale: 4.0,
            }],
            unused_regions_px: vec![],
            used_pixels: 512 * 512,
            unused_pixels: 0,
            coverage_fraction: 1.0,
            candidates_tested: 1,
            seed: 42,
        };
        let builtin = estimate(&project, &layout).unwrap();
        project.ai.upscaler = Upscaler::Kandinsky;
        let ai = estimate(&project, &layout).unwrap();
        assert_eq!(builtin.ai_staging_bytes, 0);
        assert!(ai.ai_staging_bytes > 512 * 512 * 4);
        assert!(ai.disk_bytes > builtin.disk_bytes);
        assert!(ai.peak_ram_bytes > builtin.peak_ram_bytes);
    }
}
