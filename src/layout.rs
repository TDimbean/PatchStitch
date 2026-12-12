use crate::model::{MAPS, Material, Project};
use serde::Serialize;
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Debug, Serialize)]
pub struct Patch {
    pub material_id: u64,
    pub rect: Rect,
    pub rotation_cw_degrees: u16,
    pub aspect_error_fraction: f64,
    pub ideal_uniform_scale: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct Layout {
    pub width: u32,
    pub height: u32,
    pub patches: Vec<Patch>,
    pub unused_regions_px: Vec<Rect>,
    pub used_pixels: u64,
    pub unused_pixels: u64,
    pub coverage_fraction: f64,
    pub candidates_tested: u64,
    pub seed: u64,
}

pub fn warnings(project: &Project, layout: &Layout) -> Vec<String> {
    let mut warnings = Vec::new();
    for patch in &layout.patches {
        let Some(material) = project
            .materials
            .iter()
            .find(|material| material.id == patch.material_id)
        else {
            continue;
        };
        let area = u64::from(patch.rect.width) * u64::from(patch.rect.height);
        if area < 512 * 512 {
            warnings.push(format!(
                "{}: allocated {}×{} pixels, below the 512×512-equivalent area target.",
                material.name, patch.rect.width, patch.rect.height
            ));
        }
        let target = if patch.rotation_cw_degrees == 90 {
            (patch.rect.height, patch.rect.width)
        } else {
            (patch.rect.width, patch.rect.height)
        };
        for map in MAPS {
            if project.selected_maps[map.index()]
                && let Some(source) = material.source(map)
                && source.width > 0
                && source.height > 0
            {
                let scale = (f64::from(target.0) / f64::from(source.width))
                    .max(f64::from(target.1) / f64::from(source.height));
                if scale > 1.0 {
                    warnings.push(format!(
                        "{} / {}: upscaled {:.2}× from {}×{} to {}×{} pixels.",
                        material.name,
                        map.label(),
                        scale,
                        source.width,
                        source.height,
                        target.0,
                        target.1
                    ));
                }
            }
        }
    }
    warnings
}

fn patch_width(material: &Material, height: u32, rotate: bool) -> Option<(u32, f64)> {
    if height == 0 {
        return None;
    }
    let a = material.albedo();
    let (sw, sh) = if rotate {
        (a.height, a.width)
    } else {
        (a.width, a.height)
    };
    let ideal = f64::from(height) * f64::from(sw) / f64::from(sh);
    if ideal < 0.5 || ideal > f64::from(u32::MAX) {
        return None;
    }
    let width = ideal.round() as u32;
    if width == 0 || (f64::from(width) - ideal).abs() > 0.5000001 {
        return None;
    }
    let error =
        ((f64::from(width) / f64::from(height)) / (f64::from(sw) / f64::from(sh)) - 1.0).abs();
    (error <= 0.0025 + 1e-12).then_some((width, error))
}

fn widths(
    project: &Project,
    order: &[usize],
    rotated: &[bool],
    start: usize,
    end: usize,
    height: u32,
) -> Option<Vec<(u32, f64)>> {
    let mut result = Vec::new();
    let mut total = 0u64;
    for pos in start..end {
        let item = patch_width(&project.materials[order[pos]], height, rotated[pos])?;
        total += u64::from(item.0);
        if total > u64::from(project.width) {
            return None;
        }
        result.push(item);
    }
    Some(result)
}

fn best_height(
    project: &Project,
    order: &[usize],
    rotated: &[bool],
    start: usize,
    end: usize,
    target: u32,
) -> Option<(u32, Vec<(u32, f64)>)> {
    // Ratios impose a monotonic upper bound on row width; only rounding can make
    // individual heights infeasible near that bound.
    let ratio_sum: f64 = (start..end)
        .map(|pos| {
            let a = project.materials[order[pos]].albedo();
            if rotated[pos] {
                f64::from(a.height) / f64::from(a.width)
            } else {
                f64::from(a.width) / f64::from(a.height)
            }
        })
        .sum();
    let cap = ((f64::from(project.width) + (end - start) as f64 * 0.5) / ratio_sum).floor() as u32;
    let cap = cap.min(project.height).min(target);
    for h in (1..=cap).rev() {
        if let Some(items) = widths(project, order, rotated, start, end, h) {
            return Some((h, items));
        }
    }
    None
}

fn construct(
    project: &Project,
    order: &[usize],
    rotated: &[bool],
    groups: &[(usize, usize)],
    mode: usize,
) -> Option<Layout> {
    let rows = groups.len();
    let mut caps = Vec::with_capacity(rows);
    for &(a, b) in groups {
        caps.push(best_height(project, order, rotated, a, b, project.height)?.0);
    }
    let mut targets = vec![1u32; rows];
    let total_caps: u64 = caps.iter().map(|&x| u64::from(x)).sum();
    if total_caps <= u64::from(project.height) {
        targets.clone_from(&caps);
    } else if mode == 0 {
        // Balanced heights favor readable patches; the area-first score still
        // decides which complete candidate wins.
        let factor = f64::from(project.height) / total_caps as f64;
        for i in 0..rows {
            targets[i] = ((f64::from(caps[i]) * factor).floor() as u32).max(1);
        }
    } else {
        // Give one row most of the height. This catches high-coverage layouts
        // that proportional allocation misses.
        let dominant = (mode - 1) % rows;
        for i in 0..rows {
            targets[i] = if i == dominant { caps[i] } else { 1 };
        }
        while targets.iter().map(|&x| u64::from(x)).sum::<u64>() > u64::from(project.height) {
            if targets[dominant] <= 1 {
                return None;
            }
            targets[dominant] -= 1;
        }
    }
    let mut patches = Vec::new();
    let mut y = 0u32;
    for (row, &(start, end)) in groups.iter().enumerate() {
        let remaining = project.height.checked_sub(y)?;
        let (height, row_widths) = best_height(
            project,
            order,
            rotated,
            start,
            end,
            targets[row].min(remaining),
        )?;
        let mut x = 0u32;
        for (local, &(width, error)) in row_widths.iter().enumerate() {
            let pos = start + local;
            let material = &project.materials[order[pos]];
            let a = material.albedo();
            patches.push(Patch {
                material_id: material.id,
                rect: Rect {
                    x,
                    y,
                    width,
                    height,
                },
                rotation_cw_degrees: if rotated[pos] { 90 } else { 0 },
                aspect_error_fraction: error,
                ideal_uniform_scale: f64::from(height)
                    / f64::from(if rotated[pos] { a.width } else { a.height }),
            });
            x += width;
        }
        y += height;
    }
    let mut layout = Layout {
        width: project.width,
        height: project.height,
        patches,
        unused_regions_px: vec![],
        used_pixels: 0,
        unused_pixels: 0,
        coverage_fraction: 0.0,
        candidates_tested: 0,
        seed: project.seed,
    };
    validate(project, &mut layout).ok()?;
    Some(layout)
}

pub fn priority_score(project: &Project, layout: &Layout) -> f64 {
    let weight_sum: f64 = project
        .materials
        .iter()
        .map(|m| 1.0 / f64::from(m.importance))
        .sum();
    layout
        .patches
        .iter()
        .map(|patch| {
            let material = project
                .materials
                .iter()
                .find(|m| m.id == patch.material_id)
                .unwrap();
            let weight = 1.0 / f64::from(material.importance);
            let target = layout.used_pixels as f64 * weight / weight_sum;
            let actual = f64::from(patch.rect.width) * f64::from(patch.rect.height);
            weight * (actual / target).ln().powi(2)
        })
        .sum()
}

#[cfg(test)]
pub fn optimize(project: &Project) -> Result<Layout, String> {
    optimize_with_cancel(project, &AtomicBool::new(false))
}

pub fn optimize_with_cancel(project: &Project, cancel: &AtomicBool) -> Result<Layout, String> {
    project.validate_structure()?;
    if project.materials.is_empty() {
        return Err("Add materials before optimizing.".into());
    }
    let n = project.materials.len();
    if n > 100 {
        return Err("This build supports up to 100 materials.".into());
    }
    let mut base: Vec<usize> = (0..n).collect();
    base.sort_by_key(|&i| (project.materials[i].importance, project.materials[i].id));
    let mut orders = vec![base.clone()];
    let mut by_id = base.clone();
    by_id.sort_by_key(|&i| project.materials[i].id);
    orders.push(by_id);
    let mut reverse = base.clone();
    reverse.reverse();
    orders.push(reverse);
    let mut rng = project.seed.max(1);
    for _ in 0..if n <= 6 { 8 } else { 16 } {
        let mut shuffled = base.clone();
        for i in (1..n).rev() {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            shuffled.swap(i, (rng as usize) % (i + 1));
        }
        orders.push(shuffled);
    }
    let mut best: Option<Layout> = None;
    let mut best_cost = f64::INFINITY;
    let mut tested = 0u64;
    let rotation_variants = if n <= 4 { 1usize << n } else { 8 };
    let split_variants = if n <= 8 { 1usize << (n - 1) } else { 64 };
    'search: for order in orders {
        for rot_mask in 0..rotation_variants {
            let rotated: Vec<bool> = (0..n).map(|i| (rot_mask >> (i % 8)) & 1 == 1).collect();
            for split_mask in 0..split_variants {
                let mut groups = Vec::new();
                let mut start = 0;
                for i in 0..n - 1 {
                    if (split_mask >> (i % 8)) & 1 == 1 {
                        groups.push((start, i + 1));
                        start = i + 1;
                    }
                }
                groups.push((start, n));
                for mode in 0..=groups.len() {
                    if cancel.load(Ordering::Relaxed) {
                        return Err("Layout optimization cancelled.".into());
                    }
                    tested += 1;
                    if let Some(candidate) = construct(project, &order, &rotated, &groups, mode) {
                        let cost = priority_score(project, &candidate);
                        if best.as_ref().is_none_or(|b| {
                            candidate.used_pixels > b.used_pixels
                                || (candidate.used_pixels == b.used_pixels && cost < best_cost)
                        }) {
                            best_cost = cost;
                            best = Some(candidate);
                        }
                    }
                    if tested >= 20_000 {
                        break 'search;
                    }
                }
            }
        }
    }
    let mut result = best.ok_or_else(|| "No valid edge-only layout found. Increase the atlas size, change the materials, or try a different seed.".to_owned())?;
    result.candidates_tested = tested;
    Ok(result)
}

pub fn validate(project: &Project, layout: &mut Layout) -> Result<(), String> {
    if layout.width != project.width
        || layout.height != project.height
        || layout.patches.len() != project.materials.len()
    {
        return Err("Layout canvas or material count differs from project.".into());
    }
    let mut ids = HashSet::new();
    let mut edges = vec![0, layout.height];
    let mut used = 0u64;
    for patch in &layout.patches {
        let material = project
            .materials
            .iter()
            .find(|m| m.id == patch.material_id)
            .ok_or("Layout contains an unknown material ID.")?;
        if !ids.insert(patch.material_id) {
            return Err("Layout repeats a material ID.".into());
        }
        let r = patch.rect;
        if r.width == 0
            || r.height == 0
            || r.x.checked_add(r.width).is_none_or(|x| x > layout.width)
            || r.y.checked_add(r.height).is_none_or(|y| y > layout.height)
        {
            return Err("Patch is empty or outside the canvas.".into());
        }
        if patch.rotation_cw_degrees != 0 && patch.rotation_cw_degrees != 90 {
            return Err("Unsupported patch rotation.".into());
        }
        let (expected, error) = patch_width(material, r.height, patch.rotation_cw_degrees == 90)
            .ok_or("Patch aspect ratio exceeds raster tolerance.")?;
        if expected != r.width || (error - patch.aspect_error_fraction).abs() > 1e-8 {
            return Err("Patch geometry does not match Albedo aspect ratio.".into());
        }
        edges.push(r.y);
        edges.push(r.y + r.height);
        used += u64::from(r.width) * u64::from(r.height);
    }
    edges.sort_unstable();
    edges.dedup();
    let mut unused = Vec::<Rect>::new();
    let mut empty_started = false;
    let mut scanline_used = 0u64;
    for pair in edges.windows(2) {
        let (y0, y1) = (pair[0], pair[1]);
        if y0 == y1 {
            continue;
        }
        let mut intervals: Vec<(u32, u32)> = layout
            .patches
            .iter()
            .filter(|p| p.rect.y <= y0 && p.rect.y + p.rect.height >= y1)
            .map(|p| (p.rect.x, p.rect.x + p.rect.width))
            .collect();
        intervals.sort_unstable();
        if intervals.is_empty() {
            empty_started = true;
        } else if empty_started {
            return Err("An occupied row occurs below an empty row.".into());
        }
        let mut right = 0u32;
        for (start, end) in intervals {
            if start != right {
                return Err("Layout contains a gap or overlap in a scanline.".into());
            }
            right = end;
        }
        scanline_used += u64::from(right) * u64::from(y1 - y0);
        if right < layout.width {
            let width = layout.width - right;
            if let Some(previous) = unused.last_mut()
                && previous.x == right
                && previous.width == width
                && previous.y + previous.height == y0
            {
                previous.height += y1 - y0;
                continue;
            }
            unused.push(Rect {
                x: right,
                y: y0,
                width,
                height: y1 - y0,
            });
        }
    }
    if scanline_used != used {
        return Err("Layout area does not match its scanlines.".into());
    }
    let total = u64::from(layout.width) * u64::from(layout.height);
    layout.used_pixels = used;
    layout.unused_pixels = total - used;
    layout.coverage_fraction = used as f64 / total as f64;
    layout.unused_regions_px = unused;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Source;
    use std::path::PathBuf;
    fn project(size: (u32, u32), ratios: &[(u32, u32)]) -> Project {
        let mut p = Project {
            width: size.0,
            height: size.1,
            next_id: ratios.len() as u64 + 1,
            ..Project::default()
        };
        for (i, &(w, h)) in ratios.iter().enumerate() {
            p.materials.push(Material {
                id: i as u64 + 1,
                name: format!("M{i}"),
                description: String::new(),
                importance: 1,
                sources: [
                    Some(Source {
                        path: PathBuf::new(),
                        width: w,
                        height: h,
                        has_alpha: false,
                        icc_profile_present: Some(false),
                        format: String::new(),
                        sha256: String::new(),
                        file_size: 0,
                        modified_ns: None,
                    }),
                    None,
                    None,
                    None,
                    None,
                ],
                normal_directx: false,
                seamless: true,
                pbr_preset: Default::default(),
            });
        }
        p
    }
    #[test]
    fn two_squares_fill_wide_canvas() {
        let p = project((2048, 1024), &[(512, 512), (512, 512)]);
        let l = optimize(&p).unwrap();
        assert_eq!(l.coverage_fraction, 1.0);
        assert!(l.unused_regions_px.is_empty());
    }
    #[test]
    fn square_leaves_right_edge_only() {
        let p = project((1920, 1080), &[(512, 512)]);
        let l = optimize(&p).unwrap();
        assert_eq!(
            l.patches[0].rect,
            Rect {
                x: 0,
                y: 0,
                width: 1080,
                height: 1080
            }
        );
        assert_eq!(
            l.unused_regions_px,
            vec![Rect {
                x: 1080,
                y: 0,
                width: 840,
                height: 1080
            }]
        );
    }
    #[test]
    fn warns_for_small_allocation_and_upscaled_source() {
        let project = project((256, 256), &[(128, 128)]);
        let layout = optimize(&project).unwrap();
        let warnings = warnings(&project, &layout);
        assert_eq!(warnings.len(), 2);
        assert!(warnings[0].contains("below the 512×512-equivalent area target"));
        assert!(warnings[1].contains("upscaled 2.00×"));
    }
    #[test]
    fn validator_rejects_internal_scanline_gap() {
        let project = project((4, 2), &[(1, 1), (1, 1)]);
        let mut layout = Layout {
            width: 4,
            height: 2,
            seed: 1,
            candidates_tested: 1,
            patches: vec![
                Patch {
                    material_id: 1,
                    rect: Rect {
                        x: 0,
                        y: 0,
                        width: 2,
                        height: 2,
                    },
                    rotation_cw_degrees: 0,
                    aspect_error_fraction: 0.0,
                    ideal_uniform_scale: 2.0,
                },
                Patch {
                    material_id: 2,
                    rect: Rect {
                        x: 3,
                        y: 0,
                        width: 1,
                        height: 1,
                    },
                    rotation_cw_degrees: 0,
                    aspect_error_fraction: 0.0,
                    ideal_uniform_scale: 1.0,
                },
            ],
            unused_regions_px: vec![],
            used_pixels: 0,
            unused_pixels: 0,
            coverage_fraction: 0.0,
        };
        assert!(validate(&project, &mut layout).is_err());
    }
}
