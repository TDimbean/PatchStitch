use image::{DynamicImage, ImageDecoder};
use std::io::BufReader;
use std::path::Path;

fn is_avif(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("avif"))
}

fn avif_bytes(path: &Path) -> Result<Vec<u8>, String> {
    let size = std::fs::metadata(path)
        .map_err(|e| format!("{}: {e}", path.display()))?
        .len();
    if size > 256 * 1024 * 1024 {
        return Err(format!(
            "{}: AVIF file exceeds the 256 MiB input limit",
            path.display()
        ));
    }
    std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))
}

#[derive(Clone, Copy)]
struct AvifTransform {
    rotation_ccw: u16,
    mirror_axis: Option<u8>,
}

fn avif_metadata(bytes: &[u8], path: &Path) -> Result<((u32, u32), AvifTransform), String> {
    let parsed = zenavif_parse::AvifParser::from_bytes(bytes)
        .map_err(|e| format!("{}: invalid AVIF: {e}", path.display()))?;
    if parsed.animation_info().is_some() {
        return Err(format!(
            "{}: animated AVIF is unsupported; choose a still image",
            path.display()
        ));
    }
    if parsed.grid_config().is_some() {
        return Err(format!(
            "{}: tiled AVIF grid is unsupported",
            path.display()
        ));
    }
    if parsed.clean_aperture().is_some() {
        return Err(format!(
            "{}: AVIF clean aperture would crop the source",
            path.display()
        ));
    }
    if parsed
        .pixel_aspect_ratio()
        .is_some_and(|ratio| ratio.h_spacing != ratio.v_spacing)
    {
        return Err(format!(
            "{}: AVIF non-square pixels are unsupported",
            path.display()
        ));
    }
    let metadata = parsed
        .primary_metadata()
        .map_err(|e| format!("{}: invalid AVIF metadata: {e}", path.display()))?;
    Ok((
        (
            metadata.max_frame_width.get(),
            metadata.max_frame_height.get(),
        ),
        AvifTransform {
            rotation_ccw: parsed.rotation().map_or(0, |rotation| rotation.angle),
            mirror_axis: parsed.mirror().map(|mirror| mirror.axis),
        },
    ))
}

pub fn probe(path: &Path) -> Result<(u32, u32), String> {
    if is_avif(path) {
        let bytes = avif_bytes(path)?;
        return Ok(avif_metadata(&bytes, path)?.0);
    }
    let reader = image::ImageReader::open(path)
        .map_err(|e| format!("{}: {e}", path.display()))?
        .with_guessed_format()
        .map_err(|e| format!("{}: {e}", path.display()))?;
    reader
        .into_dimensions()
        .map_err(|e| format!("{}: {e}", path.display()))
}

pub fn has_icc_profile(path: &Path) -> Result<bool, String> {
    if is_avif(path) {
        let bytes = avif_bytes(path)?;
        let parsed = zenavif_parse::AvifParser::from_bytes(&bytes)
            .map_err(|e| format!("{}: invalid AVIF: {e}", path.display()))?;
        return Ok(matches!(
            parsed.color_info(),
            Some(zenavif_parse::ColorInformation::IccProfile(_))
        ));
    }
    let reader = image::ImageReader::open(path)
        .map_err(|e| format!("{}: {e}", path.display()))?
        .with_guessed_format()
        .map_err(|e| format!("{}: {e}", path.display()))?;
    let mut decoder = reader
        .into_decoder()
        .map_err(|e| format!("{}: {e}", path.display()))?;
    decoder
        .icc_profile()
        .map(|profile| profile.is_some())
        .map_err(|e| format!("{}: ICC metadata: {e}", path.display()))
}

fn avif_to_image(path: &Path) -> Result<DynamicImage, String> {
    use avif_decode::Image;
    let bytes = avif_bytes(path)?;
    let (_, transform) = avif_metadata(&bytes, path)?;
    let decoded = avif_decode::Decoder::from_avif(&bytes)
        .and_then(avif_decode::Decoder::to_image)
        .map_err(|e| format!("{}: AVIF decode failed: {e}", path.display()))?;
    macro_rules! buffer {
        ($pixels:expr, $format:ty, $kind:ident, $components:expr) => {{
            let pixels = $pixels;
            let (w, h) = (pixels.width() as u32, pixels.height() as u32);
            let raw = pixels.pixels().flat_map($components).collect();
            let image = image::ImageBuffer::<$format, _>::from_raw(w, h, raw)
                .ok_or_else(|| format!("{}: invalid AVIF raster dimensions", path.display()))?;
            DynamicImage::$kind(image)
        }};
    }
    let mut image = match decoded {
        Image::Rgb8(p) => buffer!(p, image::Rgb<u8>, ImageRgb8, |v| [v.r, v.g, v.b]),
        Image::Rgba8(p) => buffer!(p, image::Rgba<u8>, ImageRgba8, |v| [v.r, v.g, v.b, v.a]),
        Image::Gray8(p) => buffer!(p, image::Luma<u8>, ImageLuma8, |v| [v.value()]),
        Image::Rgb16(p) => buffer!(p, image::Rgb<u16>, ImageRgb16, |v| [v.r, v.g, v.b]),
        Image::Rgba16(p) => buffer!(p, image::Rgba<u16>, ImageRgba16, |v| [v.r, v.g, v.b, v.a]),
        Image::Gray16(p) => buffer!(p, image::Luma<u16>, ImageLuma16, |v| [v.value()]),
    };
    image = match transform.rotation_ccw {
        0 => image,
        90 => image.rotate270(),
        180 => image.rotate180(),
        270 => image.rotate90(),
        _ => return Err(format!("{}: invalid AVIF rotation", path.display())),
    };
    image = match transform.mirror_axis {
        None => image,
        Some(0) => image.fliph(),
        Some(1) => image.flipv(),
        _ => return Err(format!("{}: invalid AVIF mirror axis", path.display())),
    };
    Ok(image)
}

fn orientation(path: &Path) -> u32 {
    let Ok(file) = std::fs::File::open(path) else {
        return 1;
    };
    let Ok(exif) = exif::Reader::new().read_from_container(&mut BufReader::new(file)) else {
        return 1;
    };
    exif.get_field(exif::Tag::Orientation, exif::In::PRIMARY)
        .and_then(|field| field.value.get_uint(0))
        .filter(|value| (1..=8).contains(value))
        .unwrap_or(1)
}

fn apply_orientation(image: DynamicImage, orientation: u32) -> DynamicImage {
    match orientation {
        2 => image.fliph(),
        3 => image.rotate180(),
        4 => image.flipv(),
        5 => image.fliph().rotate270(),
        6 => image.rotate90(),
        7 => image.fliph().rotate90(),
        8 => image.rotate270(),
        _ => image,
    }
}

pub fn load_oriented(path: &Path) -> Result<DynamicImage, String> {
    if is_avif(path) {
        avif_to_image(path)
    } else {
        let image = image::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(apply_orientation(image, orientation(path)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};
    #[test]
    fn exif_transpose_and_transverse_swap_axes() {
        let mut pixels = RgbaImage::new(2, 3);
        for y in 0..3 {
            for x in 0..2 {
                pixels.put_pixel(x, y, Rgba([(x + 2 * y) as u8, 0, 0, 255]));
            }
        }
        let a = apply_orientation(DynamicImage::ImageRgba8(pixels.clone()), 5).to_rgba8();
        let b = apply_orientation(DynamicImage::ImageRgba8(pixels), 7).to_rgba8();
        assert_eq!((a.width(), a.height()), (3, 2));
        assert_eq!(a.get_pixel(0, 0)[0], 0);
        assert_eq!(a.get_pixel(2, 1)[0], 5);
        assert_eq!(b.get_pixel(0, 0)[0], 5);
        assert_eq!(b.get_pixel(2, 1)[0], 0);
    }

    #[test]
    fn avif_fixture_decodes_without_system_library() {
        let path = Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/tiny.avif"
        ));
        assert_eq!(probe(path).unwrap(), (16, 16));
        let image = load_oriented(path).unwrap();
        assert_eq!((image.width(), image.height()), (16, 16));
        assert_eq!(image.to_rgba8().len(), 16 * 16 * 4);
    }

    #[test]
    fn avif_alpha_fixture_keeps_transparency() {
        let path = Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/alpha_irot.avif"
        ));
        let bytes = std::fs::read(path).unwrap();
        let parsed = zenavif_parse::AvifParser::from_bytes(&bytes).unwrap();
        let rotation = parsed.rotation().expect("fixture has irot").angle;
        assert!(rotation == 90 || rotation == 270);
        let raw_dimensions = probe(path).unwrap();
        let image = load_oriented(path).unwrap();
        assert_eq!(
            (image.width(), image.height()),
            (raw_dimensions.1, raw_dimensions.0)
        );
        assert!(image.color().has_alpha());
        assert!(image.to_rgba8().pixels().any(|pixel| pixel[3] < 255));
        let source = crate::model::Source::open(path.to_path_buf()).unwrap();
        assert_eq!(
            (source.width, source.height),
            (image.width(), image.height())
        );
    }

    #[test]
    fn avif_high_bit_depth_fixture_decodes() {
        let path = Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/highbit.avif"
        ));
        let image = load_oriented(path).unwrap();
        assert!(image.width() > 0 && image.height() > 0);
    }
}
