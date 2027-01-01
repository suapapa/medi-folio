//! Local image pipeline: HEIC/HEIF decoding via macOS `sips`, EXIF orientation,
//! RGBA-to-white flattening, 320px thumbnails, 1568px AI resizing, and JPEG export.

use crate::config::{ensure_private_dir, write_atomic_private};
use crate::error::CoreError;
use base64::Engine as _;
use claim_domain::models::{is_heic_path, is_jpeg_path};
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::metadata::Orientation;
use image::{DynamicImage, GenericImageView, ImageDecoder, ImageReader, Rgb, RgbImage};
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const THUMBNAIL_MAX_SIDE: u32 = 320;
pub const THUMBNAIL_QUALITY: u8 = 78;
pub const VISION_MAX_SIDE: u32 = 1568;
pub const VISION_QUALITY: u8 = 85;
pub const EXPORT_JPEG_QUALITY: u8 = 92;

struct TempFileGuard(PathBuf);

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// Read the EXIF orientation metadata of an image file without decoding pixels.
fn read_image_orientation(src: &Path) -> Orientation {
    let Ok(reader) = ImageReader::open(src) else {
        return Orientation::NoTransforms;
    };
    let Ok(reader) = reader.with_guessed_format() else {
        return Orientation::NoTransforms;
    };
    let Ok(mut decoder) = reader.into_decoder() else {
        return Orientation::NoTransforms;
    };
    decoder.orientation().unwrap_or(Orientation::NoTransforms)
}

fn decode_raster_oriented(src: &Path) -> Result<DynamicImage, CoreError> {
    let reader = ImageReader::open(src)?.with_guessed_format().map_err(|e| {
        CoreError::Imaging(format!("이미지 포맷 판별 실패 ({}): {e}", src.display()))
    })?;
    let mut decoder = reader
        .into_decoder()
        .map_err(|e| CoreError::Imaging(format!("디코더 초기화 실패 ({}): {e}", src.display())))?;
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let mut img = DynamicImage::from_decoder(decoder)
        .map_err(|e| CoreError::Imaging(format!("이미지 디코딩 실패 ({}): {e}", src.display())))?;
    img.apply_orientation(orientation);
    Ok(img)
}

/// Decode an image from disk and apply EXIF orientation.
/// On macOS, `.heic`/`.heif` are converted to a temporary JPEG via `/usr/bin/sips`.
pub fn decode_image_oriented(src: &Path) -> Result<DynamicImage, CoreError> {
    if is_heic_path(src) {
        return decode_heic_via_sips(src);
    }

    decode_raster_oriented(src)
}

#[cfg(target_os = "macos")]
fn decode_heic_via_sips(src: &Path) -> Result<DynamicImage, CoreError> {
    let tmp_path =
        std::env::temp_dir().join(format!("ic_heic_{}.jpg", uuid::Uuid::new_v4().simple()));
    let _guard = TempFileGuard(tmp_path.clone());

    let output = Command::new("/usr/bin/sips")
        .args(["-s", "format", "jpeg"])
        .arg(src)
        .arg("--out")
        .arg(&tmp_path)
        .output()
        .map_err(|e| CoreError::Imaging(format!("sips 실행 실패: {e}")))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(CoreError::Imaging(format!(
            "HEIC 변환 실패 ({}): {stderr}",
            src.display()
        )));
    }

    // `sips` preserves EXIF orientation tags in the output JPEG; apply them when decoding.
    decode_raster_oriented(&tmp_path)
}

#[cfg(not(target_os = "macos"))]
fn decode_heic_via_sips(src: &Path) -> Result<DynamicImage, CoreError> {
    Err(CoreError::Imaging(format!(
        "현재 OS에서는 HEIC/HEIF 디코딩을 지원하지 않습니다: {}",
        src.display()
    )))
}

/// Composite alpha channel onto solid white background `(255, 255, 255)` for JPEG compatibility.
pub fn flatten_to_rgb(img: DynamicImage) -> RgbImage {
    if !img.color().has_alpha() {
        return img.to_rgb8();
    }

    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    let mut out = RgbImage::from_pixel(w, h, Rgb([255, 255, 255]));
    for (x, y, px) in rgba.enumerate_pixels() {
        let a = u16::from(px[3]);
        if a == 255 {
            out.put_pixel(x, y, Rgb([px[0], px[1], px[2]]));
        } else if a > 0 {
            let inv = 255 - a;
            let r = ((u16::from(px[0]) * a + 255 * inv) / 255) as u8;
            let g = ((u16::from(px[1]) * a + 255 * inv) / 255) as u8;
            let b = ((u16::from(px[2]) * a + 255 * inv) / 255) as u8;
            out.put_pixel(x, y, Rgb([r, g, b]));
        }
    }
    out
}

fn encode_rgb_jpeg(rgb: &RgbImage, quality: u8) -> Result<Vec<u8>, CoreError> {
    let mut buf = Cursor::new(Vec::new());
    let mut encoder = JpegEncoder::new_with_quality(&mut buf, quality);
    encoder
        .encode_image(rgb)
        .map_err(|e| CoreError::Imaging(format!("JPEG 인코딩 실패: {e}")))?;
    Ok(buf.into_inner())
}

fn resize_if_needed(img: DynamicImage, max_side: u32) -> DynamicImage {
    let (w, h) = img.dimensions();
    if w.max(h) > max_side {
        img.resize(max_side, max_side, FilterType::Lanczos3)
    } else {
        img
    }
}

/// Convert any supported image to an EXIF-oriented, white-flattened JPEG atomically.
pub fn convert_to_jpeg(src: &Path, dest: &Path, quality: u8) -> Result<(), CoreError> {
    let img = decode_image_oriented(src)?;
    let rgb = flatten_to_rgb(img);
    let bytes = encode_rgb_jpeg(&rgb, quality)?;
    write_atomic_private(dest, &bytes)
}

/// Expected cached thumbnail path (`<cache_dir>/<filename>.jpg`).
pub fn thumbnail_path(src: &Path, cache_dir: Option<&Path>) -> PathBuf {
    let dir = cache_dir.map_or_else(
        || {
            src.parent()
                .unwrap_or_else(|| Path::new("."))
                .join(".thumbnails")
        },
        Path::to_path_buf,
    );
    let file_name = src.file_name().and_then(|n| n.to_str()).unwrap_or("image");
    dir.join(format!("{file_name}.jpg"))
}

/// Create (or return cached) 320px JPEG thumbnail preserving aspect ratio.
pub fn create_thumbnail(src: &Path, cache_dir: Option<&Path>) -> Result<PathBuf, CoreError> {
    let dest = thumbnail_path(src, cache_dir);
    if dest.is_file() {
        return Ok(dest);
    }
    if let Some(parent) = dest.parent() {
        ensure_private_dir(parent)?;
    }
    let img = decode_image_oriented(src)?;
    let resized = resize_if_needed(img, THUMBNAIL_MAX_SIDE);
    let rgb = flatten_to_rgb(resized);
    let bytes = encode_rgb_jpeg(&rgb, THUMBNAIL_QUALITY)?;
    write_atomic_private(&dest, &bytes)?;
    Ok(dest)
}

/// Return a GPUI-renderable preview image path (`src` directly for unrotated
/// JPG/PNG/WebP/BMP, or cached EXIF-oriented JPEG under `.previews/` for HEIC/HEIF/TIFF
/// and images carrying a non-identity EXIF orientation tag).
pub fn ensure_preview_image(src: &Path) -> Result<PathBuf, CoreError> {
    let ext = src
        .extension()
        .and_then(|e| e.to_str())
        .map_or_default(|s| s.to_ascii_lowercase());
    let parent = src.parent().unwrap_or_else(|| Path::new("."));
    let file_name = src
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("preview");
    let preview = parent.join(".previews").join(format!("{file_name}.jpg"));
    if preview.is_file() {
        return Ok(preview);
    }
    if matches!(ext.as_str(), "jpg" | "jpeg" | "png" | "webp" | "bmp")
        && read_image_orientation(src) == Orientation::NoTransforms
    {
        return Ok(src.to_path_buf());
    }
    convert_to_jpeg(src, &preview, EXPORT_JPEG_QUALITY)?;
    Ok(preview)
}

/// Resize to `max_side` (default 1568) and return raw base64-encoded JPEG bytes.
pub fn image_to_jpeg_base64(src: &Path, max_side: u32, quality: u8) -> Result<String, CoreError> {
    let bytes = image_to_jpeg_bytes(src, max_side, quality)?;
    Ok(base64::engine::general_purpose::STANDARD.encode(bytes))
}

/// Resize to `max_side` and return encoded JPEG bytes.
pub fn image_to_jpeg_bytes(src: &Path, max_side: u32, quality: u8) -> Result<Vec<u8>, CoreError> {
    let img = decode_image_oriented(src)?;
    let resized = resize_if_needed(img, max_side);
    let rgb = flatten_to_rgb(resized);
    encode_rgb_jpeg(&rgb, quality)
}

/// Format bytes for disk usage summaries.
pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

/// Read JPEG bytes or convert non-JPEG image to JPEG bytes in memory (for ZIP export).
pub fn read_or_convert_jpeg_bytes(src: &Path) -> Result<Vec<u8>, CoreError> {
    if is_jpeg_path(src) {
        return Ok(fs::read(src)?);
    }
    let img = decode_image_oriented(src)?;
    let rgb = flatten_to_rgb(img);
    encode_rgb_jpeg(&rgb, EXPORT_JPEG_QUALITY)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::RgbaImage;

    #[test]
    fn convert_to_jpeg_flattens_rgba_to_white_rgb() {
        let dir =
            std::env::temp_dir().join(format!("ic_img_test_{}", uuid::Uuid::new_v4().simple()));
        fs::create_dir_all(&dir).unwrap();
        let src = dir.join("test.png");
        let rgba = RgbaImage::from_pixel(100, 100, image::Rgba([255, 0, 0, 128]));
        DynamicImage::ImageRgba8(rgba).save(&src).unwrap();

        let dest = dir.join("converted.jpg");
        convert_to_jpeg(&src, &dest, EXPORT_JPEG_QUALITY).unwrap();
        assert!(dest.is_file());

        let out = ImageReader::open(&dest).unwrap().decode().unwrap();
        assert_eq!(out.dimensions(), (100, 100));
        assert!(!out.color().has_alpha());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn create_thumbnail_preserves_aspect_ratio_and_limits_size() {
        let dir =
            std::env::temp_dir().join(format!("ic_thumb_test_{}", uuid::Uuid::new_v4().simple()));
        fs::create_dir_all(&dir).unwrap();
        let src = dir.join("large.png");
        let rgba = RgbaImage::from_pixel(1200, 600, image::Rgba([255, 0, 0, 128]));
        DynamicImage::ImageRgba8(rgba).save(&src).unwrap();

        let thumb = create_thumbnail(&src, None).unwrap();
        assert_eq!(thumb.parent().unwrap().file_name().unwrap(), ".thumbnails");
        let loaded = ImageReader::open(&thumb).unwrap().decode().unwrap();
        assert_eq!(loaded.dimensions(), (320, 160));
        let _ = fs::remove_dir_all(&dir);
    }
}
