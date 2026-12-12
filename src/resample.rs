use crate::model::ResizeFilter;
use image::{Rgba, RgbaImage};
use std::sync::atomic::{AtomicBool, Ordering};

fn sinc(x: f64) -> f64 {
    if x.abs() < 1e-12 {
        1.0
    } else {
        let t = std::f64::consts::PI * x;
        t.sin() / t
    }
}

fn lanczos3(x: f64) -> f64 {
    if x.abs() < 3.0 {
        sinc(x) * sinc(x / 3.0)
    } else {
        0.0
    }
}

fn bicubic(x: f64) -> f64 {
    let x = x.abs();
    if x < 1.0 {
        (1.5 * x - 2.5) * x * x + 1.0
    } else if x < 2.0 {
        ((-0.5 * x + 2.5) * x - 4.0) * x + 2.0
    } else {
        0.0
    }
}

fn axis_weights(
    source: u32,
    target: u32,
    periodic: bool,
    filter: ResizeFilter,
    cancel: &AtomicBool,
) -> Result<Vec<Vec<(u32, f32)>>, String> {
    let scale = f64::from(source) / f64::from(target);
    let support = scale.max(1.0);
    let radius = if filter == ResizeFilter::Bicubic {
        2.0
    } else {
        3.0
    };
    let mut result = Vec::new();
    for out in 0..target {
        if out % 256 == 0 && cancel.load(Ordering::Relaxed) {
            return Err("Generation cancelled.".into());
        }
        let center = (f64::from(out) + 0.5) * scale - 0.5;
        let left = (center - radius * support).ceil() as i64;
        let right = (center + radius * support).floor() as i64;
        let mut taps = Vec::with_capacity((right - left + 1) as usize);
        let mut sum = 0.0;
        for position in left..=right {
            let distance = (center - position as f64) / support;
            let weight = if filter == ResizeFilter::Bicubic {
                bicubic(distance)
            } else {
                lanczos3(distance)
            };
            if weight.abs() < 1e-12 {
                continue;
            }
            let index = if periodic {
                position.rem_euclid(i64::from(source)) as u32
            } else {
                position.clamp(0, i64::from(source) - 1) as u32
            };
            taps.push((index, weight as f32));
            sum += weight;
        }
        if sum.abs() > 1e-12 {
            for (_, weight) in &mut taps {
                *weight /= sum as f32;
            }
        } else {
            taps.clear();
            taps.push((center.round().clamp(0.0, f64::from(source - 1)) as u32, 1.0));
        }
        result.push(taps);
    }
    Ok(result)
}

fn srgb_to_linear(value: f32) -> f32 {
    if value <= 0.04045 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_to_srgb(value: f32) -> f32 {
    if value <= 0.0031308 {
        value * 12.92
    } else {
        1.055 * value.powf(1.0 / 2.4) - 0.055
    }
}

pub fn resize(
    source: &RgbaImage,
    width: u32,
    height: u32,
    periodic: bool,
    srgb_color: bool,
    filter: ResizeFilter,
    cancel: &AtomicBool,
) -> Result<RgbaImage, String> {
    if cancel.load(Ordering::Relaxed) {
        return Err("Generation cancelled.".into());
    }
    if source.width() == 0 || source.height() == 0 || width == 0 || height == 0 {
        return Err("Cannot resize an empty image.".into());
    }
    if source.width() == width && source.height() == height {
        return Ok(source.clone());
    }
    if filter == ResizeFilter::Nearest {
        let mut output = crate::resource::rgba_image(width, height)?;
        for y in 0..height {
            if cancel.load(Ordering::Relaxed) {
                return Err("Generation cancelled.".into());
            }
            let source_y = (((2 * u128::from(y) + 1) * u128::from(source.height()))
                / (2 * u128::from(height))) as u32;
            for x in 0..width {
                let source_x = (((2 * u128::from(x) + 1) * u128::from(source.width()))
                    / (2 * u128::from(width))) as u32;
                output.put_pixel(x, y, *source.get_pixel(source_x, source_y));
            }
        }
        return Ok(output);
    }
    let horizontal = axis_weights(source.width(), width, periodic, filter, cancel)?;
    let vertical = axis_weights(source.height(), height, periodic, filter, cancel)?;
    let intermediate_len = (width as usize)
        .checked_mul(source.height() as usize)
        .ok_or("Resized image is too large.")?;
    let mut intermediate: Vec<[f32; 4]> = Vec::new();
    intermediate
        .try_reserve_exact(intermediate_len)
        .map_err(|_| "Not enough memory to resize this image.")?;
    intermediate.resize(intermediate_len, [0.0; 4]);

    for y in 0..source.height() {
        if cancel.load(Ordering::Relaxed) {
            return Err("Generation cancelled.".into());
        }
        for (x, taps) in horizontal.iter().enumerate() {
            let mut pixel = [0.0_f32; 4];
            for &(source_x, weight) in taps {
                let input = source.get_pixel(source_x, y);
                let alpha = f32::from(input[3]) / 255.0;
                for channel in 0..3 {
                    let value = f32::from(input[channel]) / 255.0;
                    pixel[channel] += weight
                        * alpha
                        * if srgb_color {
                            srgb_to_linear(value)
                        } else {
                            value
                        };
                }
                pixel[3] += weight * alpha;
            }
            intermediate[y as usize * width as usize + x] = pixel;
        }
    }

    let mut output = crate::resource::rgba_image(width, height)?;
    for (y, taps) in vertical.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return Err("Generation cancelled.".into());
        }
        for x in 0..width {
            let mut pixel = [0.0_f32; 4];
            for &(source_y, weight) in taps {
                let input = intermediate[source_y as usize * width as usize + x as usize];
                for channel in 0..4 {
                    pixel[channel] += input[channel] * weight;
                }
            }
            let alpha = pixel[3].clamp(0.0, 1.0);
            let mut encoded = [0_u8; 4];
            if alpha > 1e-6 {
                for channel in 0..3 {
                    let value = (pixel[channel] / alpha).clamp(0.0, 1.0);
                    let value = if srgb_color {
                        linear_to_srgb(value)
                    } else {
                        value
                    };
                    encoded[channel] = (value * 255.0).round() as u8;
                }
            }
            encoded[3] = (alpha * 255.0).round() as u8;
            output.put_pixel(x, y as u32, Rgba(encoded));
        }
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn not_cancelled() -> AtomicBool {
        AtomicBool::new(false)
    }

    #[test]
    fn periodic_filter_samples_opposite_edge() {
        let mut source = RgbaImage::from_pixel(4, 1, Rgba([255, 255, 255, 255]));
        source.put_pixel(0, 0, Rgba([0, 0, 0, 255]));
        let wrapped = resize(
            &source,
            16,
            1,
            true,
            false,
            ResizeFilter::Lanczos3,
            &not_cancelled(),
        )
        .unwrap();
        let clamped = resize(
            &source,
            16,
            1,
            false,
            false,
            ResizeFilter::Lanczos3,
            &not_cancelled(),
        )
        .unwrap();
        assert!(wrapped.get_pixel(0, 0)[0] > clamped.get_pixel(0, 0)[0]);
        assert!(wrapped.get_pixel(15, 0)[0] < clamped.get_pixel(15, 0)[0]);
    }

    #[test]
    fn transparent_black_does_not_darken_red_edge() {
        let mut source = RgbaImage::new(2, 1);
        source.put_pixel(0, 0, Rgba([255, 0, 0, 255]));
        source.put_pixel(1, 0, Rgba([0, 0, 0, 0]));
        let output = resize(
            &source,
            8,
            1,
            true,
            true,
            ResizeFilter::Lanczos3,
            &not_cancelled(),
        )
        .unwrap();
        for pixel in output.pixels().filter(|pixel| pixel[3] > 0) {
            assert_eq!(pixel[0], 255);
            assert_eq!(pixel[1], 0);
            assert_eq!(pixel[2], 0);
        }
    }

    #[test]
    fn cancelled_resize_stops_before_allocating_output() {
        let source = RgbaImage::from_pixel(8, 8, Rgba([1, 2, 3, 255]));
        let cancelled = AtomicBool::new(true);
        assert_eq!(
            resize(
                &source,
                128,
                128,
                true,
                true,
                ResizeFilter::Lanczos3,
                &cancelled
            )
            .unwrap_err(),
            "Generation cancelled."
        );
    }

    #[test]
    fn nearest_preserves_exact_pixel_values_and_bicubic_preserves_constant_color() {
        let mut source = RgbaImage::new(2, 1);
        source.put_pixel(0, 0, Rgba([17, 33, 99, 127]));
        source.put_pixel(1, 0, Rgba([205, 230, 15, 255]));
        let nearest = resize(
            &source,
            4,
            1,
            true,
            true,
            ResizeFilter::Nearest,
            &not_cancelled(),
        )
        .unwrap();
        assert_eq!(*nearest.get_pixel(0, 0), *source.get_pixel(0, 0));
        assert_eq!(*nearest.get_pixel(1, 0), *source.get_pixel(0, 0));
        assert_eq!(*nearest.get_pixel(2, 0), *source.get_pixel(1, 0));
        let constant = RgbaImage::from_pixel(5, 3, Rgba([120, 80, 40, 255]));
        let bicubic = resize(
            &constant,
            11,
            7,
            true,
            true,
            ResizeFilter::Bicubic,
            &not_cancelled(),
        )
        .unwrap();
        assert!(
            bicubic
                .pixels()
                .all(|pixel| *pixel == Rgba([120, 80, 40, 255]))
        );
    }
}
