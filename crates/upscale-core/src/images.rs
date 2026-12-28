//! Still-image probing, output naming, filter chains, thumbnails, and before/after
//! comparisons for UpscaleStudio's Photo tab and CLI.
//!
//! Uses the bundled `ffprobe` / `ffmpeg` / `realesrgan-ncnn-vulkan` tools with
//! zero extra runtime dependencies, keeping the app lightweight and 100% offline.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::compare::{read_as_data_url, CompareResult, ThumbnailResult};
use crate::error::{CoreError, CoreResult};
use crate::paths::{make_temp_dir, remove_dir_with_retry};
use crate::process::run_simple;
use crate::tools::tool_path;

/// Supported still-image file extensions (lowercase, without leading dot).
pub const IMAGE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "webp", "bmp", "tif", "tiff", "avif"];

/// Supported integer image upscale factors.
pub const IMAGE_SCALES: &[u32] = &[2, 4];

/// Output file format for upscaled still images.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ImageFormat {
    /// Lossless PNG (default).
    #[default]
    Png,
    /// High-quality JPEG (95%).
    Jpg,
    /// Modern compact WebP.
    Webp,
}

impl ImageFormat {
    /// Parses a format string, defaulting to [`ImageFormat::Png`].
    pub fn parse(raw: Option<&str>) -> Self {
        match raw.map(str::trim).map(str::to_ascii_lowercase).as_deref() {
            Some("jpg" | "jpeg") => Self::Jpg,
            Some("webp") => Self::Webp,
            _ => Self::Png,
        }
    }

    /// Lowercase wire name and file extension.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpg => "jpg",
            Self::Webp => "webp",
        }
    }

    /// Human-readable uppercase label.
    pub fn label(self) -> &'static str {
        match self {
            Self::Png => "PNG",
            Self::Jpg => "JPG",
            Self::Webp => "WebP",
        }
    }

    /// FFmpeg encoder arguments for writing a single still frame in this format.
    pub fn ffmpeg_encode_args(self) -> Vec<String> {
        match self {
            Self::Png => vec![
                "-c:v".into(),
                "png".into(),
                "-compression_level".into(),
                "6".into(),
            ],
            Self::Jpg => vec!["-c:v".into(), "mjpeg".into(), "-q:v".into(), "2".into()],
            Self::Webp => vec![
                "-c:v".into(),
                "libwebp".into(),
                "-quality".into(),
                "92".into(),
            ],
        }
    }
}

/// Returns true when `path` has a recognized still-image extension.
pub fn is_image_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|ext| IMAGE_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

/// Normalizes an image scale factor to `2` or `4` (default `2`).
pub fn normalize_image_scale(scale: Option<u32>) -> u32 {
    match scale {
        Some(4) => 4,
        _ => 2,
    }
}

/// Computes target `(width, height)` for an image upscale factor.
pub fn compute_image_output_size(width: u32, height: u32, scale: u32) -> CoreResult<(u32, u32)> {
    if width == 0 || height == 0 {
        return Err(CoreError::new("INVALID_DIMENSIONS", "empty image size"));
    }
    let s = normalize_image_scale(Some(scale));
    let out_w = width.saturating_mul(s).max(2);
    let out_h = height.saturating_mul(s).max(2);
    Ok((out_w, out_h))
}

/// Probed metadata for a still image.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageInfo {
    /// Original file path.
    pub path: String,
    /// File basename.
    pub name: String,
    /// File size in bytes.
    pub size_bytes: u64,
    /// Image width in pixels.
    pub width: u32,
    /// Image height in pixels.
    pub height: u32,
    /// Display width (mirrors `width` for UI compatibility).
    pub display_width: u32,
    /// Display height (mirrors `height` for UI compatibility).
    pub display_height: u32,
    /// Uppercase format label (e.g. `PNG`, `JPEG`, `WEBP`).
    pub format: String,
    /// Pixel format reported by ffprobe (e.g. `rgb24`, `yuvj420p`).
    pub pix_fmt: String,
    /// Discriminator (`"image"`).
    pub media_type: String,
}

fn format_label_from_codec(codec: &str, path: &Path) -> String {
    match codec.to_ascii_lowercase().as_str() {
        "mjpeg" | "jpeg" => "JPEG".into(),
        "png" => "PNG".into(),
        "webp" => "WebP".into(),
        "bmp" => "BMP".into(),
        "tiff" => "TIFF".into(),
        "av1" => "AVIF".into(),
        _ => path
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_ascii_uppercase())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "IMAGE".into()),
    }
}

/// Probes a still image file via `ffprobe`.
///
/// # Errors
///
/// Returns `INVALID_PATH`, `NOT_FOUND`, `NO_IMAGE`, or `PROBE_FAILED`.
pub fn probe_image(tools_dir: &Path, file_path: &str) -> CoreResult<ImageInfo> {
    if file_path.trim().is_empty() {
        return Err(CoreError::new("INVALID_PATH", ""));
    }
    let path = Path::new(file_path);
    let meta = fs::metadata(path).map_err(|_| CoreError::new("NOT_FOUND", file_path))?;
    if !meta.is_file() {
        return Err(CoreError::new("NOT_FOUND", file_path));
    }

    let ffprobe = tool_path(tools_dir, "ffprobe");
    let args = vec![
        "-v".to_string(),
        "error".to_string(),
        "-select_streams".to_string(),
        "v:0".to_string(),
        "-show_entries".to_string(),
        "stream=width,height,codec_name,pix_fmt,side_data_list:stream_tags=rotate".to_string(),
        "-of".to_string(),
        "json".to_string(),
        file_path.to_string(),
    ];
    let res = run_simple(&ffprobe, &args, None, Some(Duration::from_secs(15)));
    if res.code != 0 {
        return Err(CoreError::new("PROBE_FAILED", res.stderr.trim()));
    }
    let parsed: Value = serde_json::from_str(&res.stdout)
        .map_err(|e| CoreError::new("PROBE_FAILED", e.to_string()))?;
    let stream = parsed
        .get("streams")
        .and_then(Value::as_array)
        .and_then(|arr| arr.first())
        .ok_or_else(|| CoreError::new("NO_IMAGE", "no image stream found"))?;

    let raw_w = stream.get("width").and_then(Value::as_u64).unwrap_or(0) as u32;
    let raw_h = stream.get("height").and_then(Value::as_u64).unwrap_or(0) as u32;
    if raw_w == 0 || raw_h == 0 {
        return Err(CoreError::new("NO_IMAGE", "invalid image dimensions"));
    }

    // Account for EXIF/display-matrix 90°/270° rotation when present.
    let mut rotation = stream
        .get("tags")
        .and_then(|t| t.get("rotate"))
        .and_then(|v| {
            v.as_str()
                .and_then(|s| s.parse::<i32>().ok())
                .or_else(|| v.as_i64().map(|n| n as i32))
        })
        .unwrap_or(0);
    if rotation == 0 {
        if let Some(list) = stream.get("side_data_list").and_then(Value::as_array) {
            for sd in list {
                if let Some(rot) = sd.get("rotation").and_then(Value::as_i64) {
                    rotation = rot as i32;
                    break;
                }
            }
        }
    }
    let norm_rot = ((rotation % 360) + 360) % 360;
    let (width, height) = if norm_rot == 90 || norm_rot == 270 {
        (raw_h, raw_w)
    } else {
        (raw_w, raw_h)
    };

    let codec = stream
        .get("codec_name")
        .and_then(Value::as_str)
        .unwrap_or("");
    let pix_fmt = stream
        .get("pix_fmt")
        .and_then(Value::as_str)
        .unwrap_or("rgb24")
        .to_string();
    let name = path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();

    Ok(ImageInfo {
        path: file_path.to_string(),
        name,
        size_bytes: meta.len(),
        width,
        height,
        display_width: width,
        display_height: height,
        format: format_label_from_codec(codec, path),
        pix_fmt,
        media_type: "image".to_string(),
    })
}

/// Builds a non-colliding output image filename beside `input_path`, e.g.
/// `photo_upscaled_4x.png`.
pub fn build_image_output_name<F>(
    input_path: &Path,
    scale: u32,
    format: ImageFormat,
    mut exists: F,
) -> PathBuf
where
    F: FnMut(&Path) -> bool,
{
    let dir = input_path.parent().unwrap_or_else(|| Path::new(""));
    let stem = input_path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "image".to_string());
    let s = normalize_image_scale(Some(scale));
    let ext = format.as_str();
    let mut candidate = dir.join(format!("{stem}_upscaled_{s}x.{ext}"));
    let mut counter = 2u32;
    while exists(&candidate) {
        candidate = dir.join(format!("{stem}_upscaled_{s}x_{counter}.{ext}"));
        counter += 1;
    }
    candidate
}

/// Builds the FFmpeg filter chain for still-image Fast or Smart enhancement.
///
/// Works in full-chroma `yuv444p` (never subsamples to 4:2:0) and finishes in
/// `rgb24` so sharp edges, text, and fine textures stay clean across PNG/JPG/WebP.
pub fn build_image_filter(out_w: u32, out_h: u32, smart: bool) -> String {
    if smart {
        [
            "format=yuv444p".to_string(),
            "deblock=filter=strong:block=4:alpha=0.09:beta=0.05".to_string(),
            "hqdn3d=3.0:2.5:0:0".to_string(),
            "deband=1thr=0.012:2thr=0.012:3thr=0.012:range=16:blur=1".to_string(),
            format!("zscale=w={out_w}:h={out_h}:filter=spline36:dither=error_diffusion"),
            "cas=0.95".to_string(),
            "unsharp=7:7:0.65:5:5:0.0".to_string(),
            "eq=contrast=1.04:saturation=1.05:gamma=1.01".to_string(),
            "format=rgb24".to_string(),
        ]
        .join(",")
    } else {
        [
            "format=yuv444p".to_string(),
            "deblock=filter=weak:block=4".to_string(),
            format!("zscale=w={out_w}:h={out_h}:filter=spline36:dither=error_diffusion"),
            "cas=0.85".to_string(),
            "unsharp=5:5:0.45:5:5:0.0".to_string(),
            "eq=contrast=1.03:saturation=1.04".to_string(),
            "format=rgb24".to_string(),
        ]
        .join(",")
    }
}

struct TempGuard(PathBuf);

impl Drop for TempGuard {
    fn drop(&mut self) {
        remove_dir_with_retry(&self.0);
    }
}

/// Generates a 480px-wide JPEG thumbnail data URL for a still image.
pub fn make_image_thumbnail(tools_dir: &Path, file_path: &str) -> ThumbnailResult {
    if file_path.trim().is_empty() {
        return ThumbnailResult {
            ok: false,
            data_url: None,
        };
    }
    let Ok(dir) = make_temp_dir("upscalestudio-imgthumb-") else {
        return ThumbnailResult {
            ok: false,
            data_url: None,
        };
    };
    let _guard = TempGuard(dir.clone());
    let file = dir.join("thumb.jpg");
    let args = vec![
        "-hide_banner".to_string(),
        "-loglevel".to_string(),
        "error".to_string(),
        "-i".to_string(),
        file_path.to_string(),
        "-frames:v".to_string(),
        "1".to_string(),
        "-vf".to_string(),
        "scale=480:-2:flags=lanczos".to_string(),
        "-q:v".to_string(),
        "4".to_string(),
        "-y".to_string(),
        file.to_string_lossy().into_owned(),
    ];
    let res = run_simple(
        &tool_path(tools_dir, "ffmpeg"),
        &args,
        None,
        Some(Duration::from_secs(15)),
    );
    if res.code != 0 {
        return ThumbnailResult {
            ok: false,
            data_url: None,
        };
    }
    match read_as_data_url(&file, "image/jpeg") {
        Ok(data_url) => ThumbnailResult {
            ok: true,
            data_url: Some(data_url),
        },
        Err(_) => ThumbnailResult {
            ok: false,
            data_url: None,
        },
    }
}

/// Builds a real before/after comparison for two still image files.
///
/// The "before" image is scaled with simple Lanczos to match the output image
/// dimensions (capped to 2048px on the long edge for fast webview rendering),
/// and "after" comes directly from the real upscaled output file.
pub fn make_image_compare(tools_dir: &Path, input_path: &str, output_path: &str) -> CompareResult {
    let fail = |code: &str| CompareResult {
        ok: false,
        error: Some(code.to_string()),
        time_sec: None,
        duration_sec: None,
        width: None,
        height: None,
        before: None,
        after: None,
        output_path: None,
    };

    if input_path.is_empty() || !Path::new(input_path).exists() {
        return fail("INPUT_NOT_FOUND");
    }
    if output_path.is_empty() || !Path::new(output_path).exists() {
        return fail("OUTPUT_NOT_FOUND");
    }
    let Ok(out_info) = probe_image(tools_dir, output_path) else {
        return fail("OUTPUT_NOT_FOUND");
    };

    // Cap preview dimensions to 2048px long edge so 8K images stay snappy in the modal.
    let max_dim = 2048u32;
    let (prev_w, prev_h) = if out_info.width.max(out_info.height) > max_dim {
        let ratio = f64::from(max_dim) / f64::from(out_info.width.max(out_info.height));
        (
            ((f64::from(out_info.width) * ratio).round() as u32).max(2),
            ((f64::from(out_info.height) * ratio).round() as u32).max(2),
        )
    } else {
        (out_info.width, out_info.height)
    };

    let Ok(dir) = make_temp_dir("upscalestudio-imgcmp-") else {
        return fail("PREVIEW_FAILED");
    };
    let _guard = TempGuard(dir.clone());
    let before_file = dir.join("before.jpg");
    let after_file = dir.join("after.jpg");
    let ffmpeg = tool_path(tools_dir, "ffmpeg");
    let scale_vf = format!("scale={prev_w}:{prev_h}:flags=lanczos");

    let run_one = |src: &str, dst: &Path, vf: Option<&str>| -> bool {
        let mut args = vec![
            "-hide_banner".to_string(),
            "-loglevel".to_string(),
            "error".to_string(),
            "-i".to_string(),
            src.to_string(),
            "-frames:v".to_string(),
            "1".to_string(),
        ];
        if let Some(f) = vf {
            args.push("-vf".to_string());
            args.push(f.to_string());
        }
        args.push("-q:v".to_string());
        args.push("2".to_string());
        args.push("-y".to_string());
        args.push(dst.to_string_lossy().into_owned());
        let r = run_simple(&ffmpeg, &args, None, Some(Duration::from_secs(20)));
        r.code == 0 && fs::metadata(dst).map(|m| m.len() > 0).unwrap_or(false)
    };

    let after_vf = if prev_w != out_info.width || prev_h != out_info.height {
        Some(scale_vf.as_str())
    } else {
        None
    };

    let (ok_b, ok_a) = std::thread::scope(|s| {
        let tb = s.spawn(|| run_one(input_path, &before_file, Some(&scale_vf)));
        let ta = s.spawn(|| run_one(output_path, &after_file, after_vf));
        (tb.join().unwrap_or(false), ta.join().unwrap_or(false))
    });
    if !ok_b || !ok_a {
        return fail("PREVIEW_FAILED");
    }
    let (Ok(before), Ok(after)) = (
        read_as_data_url(&before_file, "image/jpeg"),
        read_as_data_url(&after_file, "image/jpeg"),
    ) else {
        return fail("PREVIEW_FAILED");
    };

    CompareResult {
        ok: true,
        error: None,
        time_sec: None,
        duration_sec: None,
        width: Some(out_info.width),
        height: Some(out_info.height),
        before: Some(before),
        after: Some(after),
        output_path: Some(output_path.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_image_extensions_case_insensitively() {
        assert!(is_image_path(Path::new("/tmp/photo.JPG")));
        assert!(is_image_path(Path::new("art.png")));
        assert!(is_image_path(Path::new("scan.WebP")));
        assert!(is_image_path(Path::new("frame.avif")));
        assert!(!is_image_path(Path::new("clip.mp4")));
        assert!(!is_image_path(Path::new("movie.mkv")));
        assert!(!is_image_path(Path::new("noext")));
    }

    #[test]
    fn output_name_uses_scale_format_and_avoids_collisions() {
        let p = Path::new("/photos/portrait.jpg");
        let first = build_image_output_name(p, 4, ImageFormat::Png, |_| false);
        assert_eq!(first, PathBuf::from("/photos/portrait_upscaled_4x.png"));

        let second = build_image_output_name(p, 2, ImageFormat::Webp, |cand| {
            cand == Path::new("/photos/portrait_upscaled_2x.webp")
        });
        assert_eq!(second, PathBuf::from("/photos/portrait_upscaled_2x_2.webp"));
    }

    #[test]
    fn builds_full_chroma_image_filters() {
        let fast = build_image_filter(1600, 1200, false);
        assert!(fast.contains("format=yuv444p"));
        assert!(fast.contains("zscale=w=1600:h=1200:filter=spline36"));
        assert!(fast.contains("cas=0.85"));
        assert!(fast.contains("format=rgb24"));
        assert!(!fast.contains("yuv420p"));

        let smart = build_image_filter(3200, 2400, true);
        assert!(smart.contains("deblock=filter=strong"));
        assert!(smart.contains("hqdn3d"));
        assert!(smart.contains("deband"));
        assert!(smart.contains("cas=0.95"));
    }

    #[test]
    fn computes_image_output_dimensions() {
        assert_eq!(compute_image_output_size(640, 480, 2).unwrap(), (1280, 960));
        assert_eq!(
            compute_image_output_size(640, 480, 4).unwrap(),
            (2560, 1920)
        );
        assert_eq!(
            compute_image_output_size(640, 480, 99).unwrap(),
            (1280, 960)
        );
        assert!(compute_image_output_size(0, 480, 2).is_err());
    }
}
