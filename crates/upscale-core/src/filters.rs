//! Pure filter, sizing, naming, encode-policy and progress-parsing helpers.
//!
//! This module has no I/O and no child-process dependencies, so every rule that
//! affects output quality or progress reporting is unit-testable.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{CoreError, CoreResult};

/// Supported target short-side resolutions.
pub const TARGET_HEIGHTS: [u32; 3] = [1080, 1440, 2160];
/// Default AI batch size after the small first batch.
pub const AI_BATCH_SIZE: u32 = 240;
/// Small first AI batch so processing starts while frames are still extracting.
pub const AI_FIRST_BATCH: u32 = 24;
/// Default `-j load:proc:save` threads for realesrgan.
pub const AI_JOBS_DEFAULT: &str = "2:2:4";

/// Processing mode selected by the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RunMode {
    /// Enhanced fast filter-based upscaling without neural detail generation.
    #[default]
    Fast,
    /// Middle CPU/iGPU-friendly mode: temporal multi-frame denoising + deblocking + strong edge clarity.
    Smart,
    /// Real-ESRGAN neural reconstruction.
    Ai,
}

impl RunMode {
    /// Returns the lowercase wire representation.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Fast => "fast",
            Self::Smart => "smart",
            Self::Ai => "ai",
        }
    }
}

/// AI resource profile controlling how much CPU/RAM realesrgan may use.
///
/// Useful on systems without a discrete Vulkan GPU where processing falls back
/// to a software renderer (llvmpipe) and consumes system RAM.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AiResource {
    /// Tool defaults (`-t` auto, default threads); environment overrides apply.
    #[default]
    Auto,
    /// Lower RAM and CPU usage: tile 192 and `1:1:2` threads.
    Light,
    /// Lowest pressure, slowest: tile 128 and `1:1:1` threads.
    Eco,
}

impl AiResource {
    /// Returns the lowercase wire representation.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Light => "light",
            Self::Eco => "eco",
        }
    }

    /// Caps llvmpipe rasterizer threads for software rendering (best-effort;
    /// hardware Vulkan drivers ignore it). `None` keeps the tool default.
    pub fn lp_threads(self) -> Option<u32> {
        match self {
            Self::Auto => None,
            Self::Light => Some(4),
            Self::Eco => Some(2),
        }
    }
}

/// Resolves the effective `(tile, jobs)` for an AI run: the environment forms
/// the base (`auto`), explicit profiles override it.
pub fn ai_resource_plan(
    profile: AiResource,
    env_tile: Option<u32>,
    env_jobs: &str,
) -> (Option<u32>, String) {
    match profile {
        AiResource::Auto => (env_tile, env_jobs.to_string()),
        AiResource::Light => (Some(192), "1:1:2".to_string()),
        AiResource::Eco => (Some(128), "1:1:1".to_string()),
    }
}

/// Parses a raw `aiResource` string into a profile (unknown/empty → `Auto`).
pub fn parse_ai_resource(raw: Option<&str>) -> AiResource {
    match raw.map(str::trim) {
        Some("light") => AiResource::Light,
        Some("eco") => AiResource::Eco,
        _ => AiResource::Auto,
    }
}

/// True when every detected Vulkan device is a software renderer, meaning AI
/// processing would run on the CPU and system RAM.
pub fn is_software_gpu(names: &[String]) -> bool {
    !names.is_empty()
        && names.iter().all(|name| {
            let lower = name.to_ascii_lowercase();
            ["llvmpipe", "softpipe", "swiftshader", "lavapipe"]
                .iter()
                .any(|marker| lower.contains(marker))
        })
}

/// x264 / H.265 / AV1 quality preset choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Quality {
    /// Highest quality, largest output.
    Max,
    /// Balanced default.
    #[default]
    Balanced,
    /// Smaller output.
    Fast,
}

impl Quality {
    /// Returns the lowercase wire representation.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Max => "max",
            Self::Balanced => "balanced",
            Self::Fast => "fast",
        }
    }
}

/// Output video codec choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VideoCodec {
    /// H.264 / AVC (universal compatibility, default).
    #[default]
    H264,
    /// H.265 / HEVC (~35–45% smaller at 4K).
    H265,
    /// AV1 (maximum compression, modern players).
    Av1,
}

impl VideoCodec {
    /// Lowercase wire identifier.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::H264 => "h264",
            Self::H265 => "h265",
            Self::Av1 => "av1",
        }
    }

    /// Parses a raw codec string into a [`VideoCodec`], defaulting to `H264`.
    pub fn parse(raw: Option<&str>) -> Self {
        match raw.map(str::trim).map(str::to_ascii_lowercase).as_deref() {
            Some("h265" | "hevc") => Self::H265,
            Some("av1") => Self::Av1,
            _ => Self::H264,
        }
    }

    /// Returns software FFmpeg encoder args for `(codec, quality)` and the codec name used.
    pub fn software_encode_args(
        self,
        quality: Quality,
        prefer_svtav1: bool,
    ) -> (&'static str, Vec<String>) {
        match self {
            Self::H264 => {
                let enc = choose_encode_settings(Some(quality.as_str()));
                (
                    "libx264",
                    vec![
                        "-c:v".into(),
                        "libx264".into(),
                        "-preset".into(),
                        enc.preset.into(),
                        "-crf".into(),
                        enc.crf.to_string(),
                        "-pix_fmt".into(),
                        "yuv420p".into(),
                    ],
                )
            }
            Self::H265 => {
                let (preset, crf) = match quality {
                    Quality::Max => ("slow", "20"),
                    Quality::Balanced => ("medium", "22"),
                    Quality::Fast => ("fast", "24"),
                };
                (
                    "libx265",
                    vec![
                        "-c:v".into(),
                        "libx265".into(),
                        "-preset".into(),
                        preset.into(),
                        "-crf".into(),
                        crf.into(),
                        "-tag:v".into(),
                        "hvc1".into(),
                        "-pix_fmt".into(),
                        "yuv420p".into(),
                    ],
                )
            }
            Self::Av1 => {
                if prefer_svtav1 {
                    let (preset, crf) = match quality {
                        Quality::Max => ("5", "24"),
                        Quality::Balanced => ("6", "28"),
                        Quality::Fast => ("8", "32"),
                    };
                    (
                        "libsvtav1",
                        vec![
                            "-c:v".into(),
                            "libsvtav1".into(),
                            "-preset".into(),
                            preset.into(),
                            "-crf".into(),
                            crf.into(),
                            "-pix_fmt".into(),
                            "yuv420p".into(),
                        ],
                    )
                } else {
                    let (cpu_used, crf) = match quality {
                        Quality::Max => ("4", "26"),
                        Quality::Balanced => ("6", "30"),
                        Quality::Fast => ("8", "34"),
                    };
                    (
                        "libaom-av1",
                        vec![
                            "-c:v".into(),
                            "libaom-av1".into(),
                            "-cpu-used".into(),
                            cpu_used.into(),
                            "-crf".into(),
                            crf.into(),
                            "-b:v".into(),
                            "0".into(),
                            "-row-mt".into(),
                            "1".into(),
                            "-pix_fmt".into(),
                            "yuv420p".into(),
                        ],
                    )
                }
            }
        }
    }
}

/// Structural description of the AI model selected for a job.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AiModelSpec {
    /// Model name passed to `realesrgan-ncnn-vulkan -n`.
    pub name: &'static str,
    /// Integer upscale factor of the model.
    pub scale: u32,
}

/// Output dimensions for a given source and target short side.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OutputDims {
    /// Encoded output width (even).
    pub width: u32,
    /// Encoded output height (even).
    pub height: u32,
    /// Display width after rotation and SAR.
    pub display_width: u32,
    /// Display height after rotation and SAR.
    pub display_height: u32,
}

/// Filter chain and output dimensions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilterOutput {
    /// Comma-separated ffmpeg filter chain.
    pub filter: String,
    /// Target output width.
    pub out_width: u32,
    /// Target output height.
    pub out_height: u32,
}

/// x264 settings for a quality preset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EncodeSettings {
    /// Sanitized quality choice.
    pub quality: Quality,
    /// x264 preset name.
    pub preset: &'static str,
    /// x264 CRF value.
    pub crf: u32,
}

/// How audio is handled during encoding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioMode {
    /// No audio stream.
    None,
    /// Stream copy.
    Copy,
    /// Encode to AAC 192k.
    Aac,
}

/// Audio strategy and the ffmpeg arguments implementing it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioStrategy {
    /// Strategy kind.
    pub mode: AudioMode,
    /// Arguments appended to the ffmpeg command.
    pub args: Vec<&'static str>,
}

/// One parsed `-progress pipe:1` update.
#[derive(Debug, Clone, PartialEq)]
pub struct FfmpegProgress {
    /// Output timestamp in microseconds, when available.
    pub time_us: Option<f64>,
    /// Encoding speed multiplier, when available.
    pub speed: Option<f64>,
    /// True for a `progress=end` block.
    pub done: bool,
}

/// Result of feeding a chunk to the ffmpeg progress parser.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ProgressParse {
    /// Complete progress updates found in the chunk.
    pub updates: Vec<FfmpegProgress>,
    /// Trailing incomplete text to prepend to the next chunk.
    pub rest: String,
}

/// Result of feeding a chunk to the Real-ESRGAN stderr percent parser.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AiPercentParse {
    /// Per-frame percentages in the 0..=100 range, in order.
    pub updates: Vec<f64>,
    /// Trailing incomplete text to prepend to the next chunk.
    pub rest: String,
}

/// Rounds to the nearest even integer, at least 2 (JavaScript `evenRound`).
pub fn even_round(value: f64) -> u32 {
    let v = (value / 2.0).round() * 2.0;
    if !v.is_finite() || v < 2.0 {
        2
    } else {
        v as u32
    }
}

/// Parses an ffprobe ratio such as `4:3` into a number.
pub fn parse_ratio(ratio: &str) -> f64 {
    let s = ratio.trim();
    if s.is_empty() || s == "N/A" || s == "0:1" {
        return 1.0;
    }
    let mut parts = s.split(':');
    let (Some(a), Some(b), None) = (parts.next(), parts.next(), parts.next()) else {
        return 1.0;
    };
    let (Ok(a), Ok(b)) = (a.trim().parse::<f64>(), b.trim().parse::<f64>()) else {
        return 1.0;
    };
    if a == 0.0 || b == 0.0 {
        1.0
    } else {
        a / b
    }
}

/// Normalizes an arbitrary rotation to the 0..360 range.
pub fn normalize_rotation(rotation: f64) -> i32 {
    if !rotation.is_finite() {
        return 0;
    }
    let mut r = (rotation.round() as i32) % 360;
    if r < 0 {
        r += 360;
    }
    r
}

/// Computes output dimensions from display aspect ratio and target short side.
///
/// # Errors
///
/// Returns `INVALID_DIMENSIONS` when width, height or target is zero.
pub fn compute_output_size(
    width: u32,
    height: u32,
    sar: &str,
    rotation: f64,
    target_height: u32,
) -> CoreResult<OutputDims> {
    let rot = normalize_rotation(rotation);
    let (w, h) = if rot == 90 || rot == 270 {
        (height as f64, width as f64)
    } else {
        (width as f64, height as f64)
    };
    let ratio = parse_ratio(sar);
    let eff_w = w * ratio;
    let eff_h = h;
    let target = target_height as f64;
    if eff_w <= 0.0 || eff_h <= 0.0 || target <= 0.0 {
        return Err(CoreError::new("INVALID_DIMENSIONS", ""));
    }
    let (out_w, out_h) = if eff_w < eff_h {
        let out_w = even_round(target);
        let out_h = even_round((out_w as f64 * eff_h) / eff_w);
        (out_w, out_h)
    } else {
        let out_h = even_round(target);
        let out_w = even_round((out_h as f64 * eff_w) / eff_h);
        (out_w, out_h)
    };
    Ok(OutputDims {
        width: out_w,
        height: out_h,
        display_width: eff_w.round() as u32,
        display_height: eff_h.round() as u32,
    })
}

/// Builds the upgraded filter chain for fast mode and its output dimensions.
///
/// Removes light compression blocking, scales cleanly with Spline36, applies
/// AMD Contrast-Adaptive Sharpening (CAS) + controlled edge unsharp + subtle
/// perceptual clarity so improvements are clearly visible while staying very fast.
///
/// # Errors
///
/// Returns `INVALID_DIMENSIONS` for invalid dimensions or target.
pub fn build_fast_filter(
    width: u32,
    height: u32,
    sar: &str,
    rotation: f64,
    target_height: u32,
) -> CoreResult<FilterOutput> {
    let out = compute_output_size(width, height, sar, rotation, target_height)?;
    let filter = [
        "deblock=filter=weak:block=4".to_string(),
        "format=yuv444p".to_string(),
        format!(
            "zscale=w={}:h={}:filter=spline36:dither=error_diffusion",
            out.width, out.height
        ),
        "format=yuv420p".to_string(),
        "setsar=1".to_string(),
        "cas=0.85".to_string(),
        "unsharp=5:5:0.45:5:5:0.0".to_string(),
        "eq=contrast=1.03:saturation=1.04".to_string(),
    ]
    .join(",");
    Ok(FilterOutput {
        filter,
        out_width: out.width,
        out_height: out.height,
    })
}

/// Builds the middle CPU/iGPU-friendly enhancement chain (`smart` mode).
///
/// Combines strong compression deblocking, 7-frame adaptive temporal averaging
/// denoising (`atadenoise`), debanding, Spline36 scaling, strong CAS + micro-detail
/// unsharp, and subtle clarity lift — delivering dramatically cleaner and sharper
/// video at ~15–20× the speed of Real-ESRGAN on Intel CPU / iGPU machines.
///
/// # Errors
///
/// Returns `INVALID_DIMENSIONS` for invalid dimensions or target.
pub fn build_smart_filter(
    width: u32,
    height: u32,
    sar: &str,
    rotation: f64,
    target_height: u32,
) -> CoreResult<FilterOutput> {
    let out = compute_output_size(width, height, sar, rotation, target_height)?;
    let filter = [
        "deblock=filter=strong:block=4:alpha=0.09:beta=0.05".to_string(),
        "atadenoise=0a=0.02:0b=0.04:1a=0.02:1b=0.04:2a=0.02:2b=0.04:s=7".to_string(),
        "deband=1thr=0.012:2thr=0.012:3thr=0.012:range=16:blur=1".to_string(),
        "format=yuv444p".to_string(),
        format!(
            "zscale=w={}:h={}:filter=spline36:dither=error_diffusion",
            out.width, out.height
        ),
        "format=yuv420p".to_string(),
        "setsar=1".to_string(),
        "cas=0.95".to_string(),
        "unsharp=7:7:0.65:5:5:0.0".to_string(),
        "eq=contrast=1.05:saturation=1.06:gamma=1.01".to_string(),
    ]
    .join(",");
    Ok(FilterOutput {
        filter,
        out_width: out.width,
        out_height: out.height,
    })
}

/// Builds the final encode filter for AI frames (RGB full range to BT.709 limited).
///
/// # Errors
///
/// Returns `INVALID_DIMENSIONS` for invalid dimensions or target.
pub fn build_ai_encode_filter(
    width: u32,
    height: u32,
    sar: &str,
    rotation: f64,
    target_height: u32,
) -> CoreResult<FilterOutput> {
    let out = compute_output_size(width, height, sar, rotation, target_height)?;
    let filter = [
        "format=rgb24".to_string(),
        format!(
            "zscale=w={}:h={}:filter=lanczos:matrixin=gbr:transferin=709:primariesin=709:matrix=709:transfer=709:primaries=709:rangein=full:range=limited:dither=error_diffusion",
            out.width, out.height
        ),
        "format=yuv420p".to_string(),
        "setsar=1".to_string(),
        "cas=0.5".to_string(),
    ]
    .join(",");
    Ok(FilterOutput {
        filter,
        out_width: out.width,
        out_height: out.height,
    })
}

/// Builds a non-overwriting output path next to the input file.
pub fn build_output_name(
    input_path: &Path,
    target_height: u32,
    exists: impl Fn(&Path) -> bool,
) -> PathBuf {
    let dir = input_path.parent().unwrap_or_else(|| Path::new(""));
    let stem = input_path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let base = format!("{stem}_enhanced_{target_height}p");
    let mut candidate = dir.join(format!("{base}.mp4"));
    let mut i = 2u32;
    while exists(&candidate) {
        candidate = dir.join(format!("{base} ({i}).mp4"));
        i += 1;
    }
    candidate
}

/// Resolves encode settings, falling back to balanced for unknown values.
pub fn choose_encode_settings(quality: Option<&str>) -> EncodeSettings {
    match quality {
        Some("max") => EncodeSettings {
            quality: Quality::Max,
            preset: "slow",
            crf: 16,
        },
        Some("fast") => EncodeSettings {
            quality: Quality::Fast,
            preset: "fast",
            crf: 18,
        },
        _ => EncodeSettings {
            quality: Quality::Balanced,
            preset: "medium",
            crf: 17,
        },
    }
}

/// Chooses stream copy for AAC/MP3, AAC 192k for other codecs, and none otherwise.
pub fn choose_audio_strategy(audio_codec: Option<&str>) -> AudioStrategy {
    let Some(codec) = audio_codec else {
        return AudioStrategy {
            mode: AudioMode::None,
            args: Vec::new(),
        };
    };
    let lower = codec.to_ascii_lowercase();
    if lower == "aac" || lower == "mp3" {
        AudioStrategy {
            mode: AudioMode::Copy,
            args: vec!["-c:a", "copy"],
        }
    } else {
        AudioStrategy {
            mode: AudioMode::Aac,
            args: vec!["-c:a", "aac", "-b:a", "192k"],
        }
    }
}

/// Returns the Real-ESRGAN model specification used by AI jobs.
pub fn ai_fast_model() -> AiModelSpec {
    AiModelSpec {
        name: "realesr-animevideov3",
        scale: 2,
    }
}

/// Parses Vulkan device names from `realesrgan` stderr lines, preserving order.
pub fn parse_ai_gpu_lines(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for raw in text.lines() {
        let line = raw.trim();
        let Some(inner_start) = line.strip_prefix('[') else {
            continue;
        };
        let Some(close) = inner_start.find(']') else {
            continue;
        };
        let inner = &inner_start[..close];
        let after = inner_start[close + 1..].trim_start();
        let mut chars = after.chars();
        let mut key_len = 0usize;
        let mut has_eq = false;
        for ch in chars.by_ref() {
            if ch == '=' {
                has_eq = true;
                break;
            }
            if ch.is_ascii_alphanumeric() || matches!(ch, '/' | '_' | '-') {
                key_len += 1;
            } else {
                break;
            }
        }
        if !has_eq || key_len == 0 {
            continue;
        }
        let mut parts = inner.splitn(2, char::is_whitespace);
        let Some(index) = parts.next() else { continue };
        if index.is_empty() || !index.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        let Some(name) = parts.next() else { continue };
        let name = name.trim();
        if name.is_empty() || out.iter().any(|existing| existing == name) {
            continue;
        }
        out.push(name.to_string());
    }
    out
}

/// Returns the batch size for the next AI batch: small first batch, larger later.
pub fn ai_batch_limit(next_frame_index: u32, max_batch: u32, first_batch: u32) -> u32 {
    let max = max_batch.max(1);
    let first = first_batch.max(1);
    if next_frame_index <= 1 {
        max.min(first)
    } else {
        max
    }
}

/// Validates a `load:proc:save` thread specification, returning the fallback otherwise.
pub fn normalize_ai_jobs(raw: Option<&str>, fallback: &str) -> String {
    let Some(raw) = raw else {
        return fallback.to_string();
    };
    let s = raw.trim();
    let parts: Vec<&str> = s.split(':').collect();
    if parts.len() != 3 {
        return fallback.to_string();
    }
    let mut parsed = Vec::with_capacity(3);
    for part in &parts {
        if part.is_empty() || part.len() > 3 || !part.chars().all(|c| c.is_ascii_digit()) {
            return fallback.to_string();
        }
        let Ok(n) = (*part).parse::<u32>() else {
            return fallback.to_string();
        };
        if !(1..=64).contains(&n) {
            return fallback.to_string();
        }
        parsed.push(n);
    }
    // Canonicalize leading zeros by formatting the parsed numbers.
    if parts.iter().any(|p| p.starts_with('0')) {
        return fallback.to_string();
    }
    parsed
        .iter()
        .map(u32::to_string)
        .collect::<Vec<_>>()
        .join(":")
}

/// Validates an optional tile size (32..=4096); invalid or empty means auto.
pub fn normalize_ai_tile(raw: Option<&str>) -> Option<u32> {
    let raw = raw?;
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    let n = s.parse::<f64>().ok()?;
    if !n.is_finite() {
        return None;
    }
    let t = n.floor();
    if (32.0..=4096.0).contains(&t) {
        Some(t as u32)
    } else {
        None
    }
}

/// Normalizes a target height to one of the supported values, defaulting to 1080.
pub fn normalize_target_height(value: Option<u32>) -> u32 {
    match value {
        Some(v) if TARGET_HEIGHTS.contains(&v) => v,
        _ => 1080,
    }
}

/// Parses any leading JavaScript-style float from a string (for example `1.5x`).
fn parse_js_float(s: &str) -> Option<f64> {
    let trimmed = s.trim();
    let bytes = trimmed.as_bytes();
    let mut end = 0usize;
    let mut seen_dot = false;
    let mut seen_exp = false;
    let mut seen_digit = false;
    while end < bytes.len() {
        let c = bytes[end] as char;
        if c.is_ascii_digit() {
            seen_digit = true;
            end += 1;
        } else if (c == '+' || c == '-') && (end == 0 && !seen_digit) {
            end += 1;
        } else if c == '.' && !seen_dot && !seen_exp {
            seen_dot = true;
            end += 1;
        } else if (c == 'e' || c == 'E') && seen_digit && !seen_exp {
            seen_exp = true;
            end += 1;
            if end < bytes.len() && (bytes[end] == b'+' || bytes[end] == b'-') {
                end += 1;
            }
            if end >= bytes.len() || !(bytes[end] as char).is_ascii_digit() {
                // Not a valid exponent: stop before 'e' and let parse handle the prefix.
                end = trimmed[..end].rfind(['e', 'E']).unwrap_or(end);
                break;
            }
        } else {
            break;
        }
    }
    if !seen_digit {
        return None;
    }
    let n = trimmed[..end].parse::<f64>().ok()?;
    n.is_finite().then_some(n)
}

/// Parses ffmpeg `-progress pipe:1` text, keeping any incomplete trailing line.
pub fn extract_progress_updates(text: &str) -> ProgressParse {
    let mut updates = Vec::new();
    let mut cur: Vec<(String, String)> = Vec::new();
    let mut start = 0usize;
    let bytes = text.as_bytes();
    while let Some(rel) = text[start..].find('\n') {
        let mut line = &text[start..start + rel];
        if let Some(stripped) = line.strip_suffix('\r') {
            line = stripped;
        }
        start += rel + 1;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Some(eq) = trimmed.find('=') else {
            continue;
        };
        let key = trimmed[..eq].trim();
        let val = trimmed[eq + 1..].trim();
        cur.push((key.to_string(), val.to_string()));
        if key == "progress" {
            let get = |name: &str| {
                cur.iter()
                    .rev()
                    .find(|(k, _)| k == name)
                    .map(|(_, v)| v.as_str())
            };
            let mut time_us = None;
            if let Some(v) = get("out_time_us") {
                if v != "N/A" {
                    if let Ok(n) = v.parse::<f64>() {
                        if n.is_finite() {
                            time_us = Some(n);
                        }
                    }
                }
            } else if let Some(v) = get("out_time_ms") {
                // ffmpeg reports out_time_ms in microseconds despite its name.
                if v != "N/A" {
                    if let Ok(n) = v.parse::<f64>() {
                        if n.is_finite() {
                            time_us = Some(n);
                        }
                    }
                }
            }
            let speed = get("speed")
                .filter(|v| *v != "N/A")
                .and_then(parse_js_float);
            updates.push(FfmpegProgress {
                time_us,
                speed,
                done: val == "end",
            });
            cur.clear();
        }
    }
    let _ = bytes;
    ProgressParse {
        updates,
        rest: text[start..].to_string(),
    }
}

/// Parses Real-ESRGAN stderr percentage lines (`0.00%`, `12.50%`, ...), keeping
/// any incomplete trailing text. Both `\r` and `\n` terminate a line because the
/// tool uses carriage returns for in-place progress updates.
pub fn extract_ai_progress_updates(text: &str) -> AiPercentParse {
    let mut updates = Vec::new();
    let mut line = String::new();
    let mut rest_start = 0usize;
    for (idx, ch) in text.char_indices() {
        if ch == '\n' || ch == '\r' {
            let trimmed = line.trim();
            if let Some(num) = trimmed.strip_suffix('%') {
                if let Ok(v) = num.trim().parse::<f64>() {
                    if v.is_finite() && (0.0..=100.0).contains(&v) {
                        updates.push(v);
                    }
                }
            }
            line.clear();
            rest_start = idx + ch.len_utf8();
        } else {
            line.push(ch);
        }
    }
    let rest = if rest_start <= text.len() {
        text[rest_start..].to_string()
    } else {
        String::new()
    };
    AiPercentParse { updates, rest }
}

/// Clamps a percentage to 0..=100; NaN becomes 0.
pub fn clamp_percent(value: f64) -> f64 {
    if !value.is_finite() {
        return 0.0;
    }
    value.clamp(0.0, 100.0)
}

/// Converts an output timestamp to a 0..=100 percentage.
pub fn percent_from_time(time_us: Option<f64>, duration_us: f64) -> f64 {
    let Some(time_us) = time_us else {
        return 0.0;
    };
    if !time_us.is_finite() || !duration_us.is_finite() || duration_us <= 0.0 {
        return 0.0;
    }
    clamp_percent((time_us / duration_us) * 100.0)
}

/// Estimates remaining seconds from current time, duration and speed.
pub fn etas_from_speed(time_us: Option<f64>, duration_us: f64, speed: Option<f64>) -> Option<f64> {
    let speed = speed?;
    if !speed.is_finite() || speed <= 0.0 || !duration_us.is_finite() || duration_us <= 0.0 {
        return None;
    }
    let time = time_us.filter(|v| v.is_finite()).unwrap_or(0.0);
    let remaining_us = (duration_us - time).max(0.0);
    Some(remaining_us / 1e6 / speed)
}

/// Normalized time-trim window in seconds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrimRange {
    /// Start offset in seconds (`>= 0`).
    pub start_sec: f64,
    /// End offset in seconds (`> start_sec`).
    pub end_sec: f64,
    /// Effective clipped duration (`end_sec - start_sec`).
    pub duration_sec: f64,
}

/// Normalizes optional trim bounds against a video's total duration.
///
/// Returns `None` when no effective trim is requested (e.g. full clip, invalid
/// numbers, or inverted range where start >= end).
pub fn normalize_trim(
    start_sec: Option<f64>,
    end_sec: Option<f64>,
    total_duration_sec: f64,
) -> Option<TrimRange> {
    if !total_duration_sec.is_finite() || total_duration_sec <= 0.1 {
        return None;
    }
    let start = start_sec
        .filter(|v| v.is_finite() && *v > 0.0)
        .unwrap_or(0.0)
        .min(total_duration_sec);
    let end = end_sec
        .filter(|v| v.is_finite() && *v > 0.0)
        .map(|v| v.min(total_duration_sec))
        .unwrap_or(total_duration_sec);
    if end - start < 0.1 {
        return None;
    }
    if start <= 0.01 && (total_duration_sec - end) <= 0.05 {
        return None;
    }
    Some(TrimRange {
        start_sec: start,
        end_sec: end,
        duration_sec: end - start,
    })
}

/// Picks a safe preview timestamp (seconds) for thumbnails and comparisons.
pub fn pick_preview_time(duration_sec: f64) -> f64 {
    let d = if duration_sec.is_finite() && duration_sec > 0.0 {
        duration_sec
    } else {
        0.0
    };
    if d <= 0.0 {
        return 0.0;
    }
    let t = (d * 0.25).clamp(0.2, 30.0);
    t.min((d - 0.1).max(0.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dims(width: u32, height: u32, sar: &str, rotation: f64, target: u32) -> (u32, u32) {
        let d = compute_output_size(width, height, sar, rotation, target).expect("valid dims");
        (d.width, d.height)
    }

    #[test]
    fn trim_normalization_handles_bounds_and_noop_ranges() {
        assert_eq!(normalize_trim(None, None, 10.0), None);
        assert_eq!(normalize_trim(Some(0.0), Some(10.0), 10.0), None);
        assert_eq!(normalize_trim(Some(5.0), Some(4.0), 10.0), None);
        assert_eq!(normalize_trim(Some(5.0), Some(5.05), 10.0), None);
        let t = normalize_trim(Some(2.0), Some(6.5), 10.0).unwrap();
        assert!((t.start_sec - 2.0).abs() < 1e-6);
        assert!((t.end_sec - 6.5).abs() < 1e-6);
        assert!((t.duration_sec - 4.5).abs() < 1e-6);
        // End beyond duration clamps to duration
        let clamped = normalize_trim(Some(3.0), Some(99.0), 10.0).unwrap();
        assert!((clamped.end_sec - 10.0).abs() < 1e-6);
        assert!((clamped.duration_sec - 7.0).abs() < 1e-6);
    }

    #[test]
    fn output_size_landscape_presets() {
        for (target, want) in [
            (1080, (1920, 1080)),
            (1440, (2560, 1440)),
            (2160, (3840, 2160)),
        ] {
            assert_eq!(dims(1280, 720, "1:1", 0.0, target), want);
        }
    }

    #[test]
    fn output_size_portrait_uses_short_side() {
        assert_eq!(dims(720, 1280, "1:1", 0.0, 1080), (1080, 1920));
        assert_eq!(dims(1080, 1920, "1:1", 0.0, 1080), (1080, 1920));
        assert_eq!(dims(2160, 3840, "1:1", 0.0, 1080), (1080, 1920));
        assert_eq!(dims(720, 1280, "1:1", 0.0, 2160), (2160, 3840));
    }

    #[test]
    fn output_size_rotation_swaps_axes() {
        let out = compute_output_size(1920, 1080, "1:1", 90.0, 1080).unwrap();
        assert_eq!(
            (out.width, out.height, out.display_width, out.display_height),
            (1080, 1920, 1080, 1920)
        );
        assert_eq!(dims(1920, 1080, "1:1", -90.0, 1080), (1080, 1920));
        assert_eq!(dims(1920, 1080, "1:1", 270.0, 1080), (1080, 1920));
        assert_eq!(dims(1280, 720, "1:1", 90.0, 1080), (1080, 1920));
    }

    #[test]
    fn output_size_non_square_sar() {
        assert_eq!(dims(720, 576, "4:3", 0.0, 1080), (1800, 1080));
    }

    #[test]
    fn output_size_always_even_width() {
        for (w, h) in [(640, 360), (853, 480), (1000, 563), (321, 241)] {
            let (out_w, _) = dims(w, h, "N/A", 0.0, 1080);
            assert_eq!(out_w % 2, 0, "{w}x{h}");
        }
    }

    #[test]
    fn output_size_invalid_inputs_error() {
        let e = compute_output_size(0, 0, "1:1", 0.0, 1080).unwrap_err();
        assert_eq!(e.code, "INVALID_DIMENSIONS");
        let e = compute_output_size(1280, 720, "1:1", 0.0, 0).unwrap_err();
        assert_eq!(e.code, "INVALID_DIMENSIONS");
    }

    #[test]
    fn fast_and_smart_filters_contain_expected_stages_in_order() {
        let out = build_fast_filter(1280, 720, "1:1", 0.0, 1080).unwrap();
        assert_eq!((out.out_width, out.out_height), (1920, 1080));
        let parts: Vec<&str> = out.filter.split(',').collect();
        assert!(parts[0].starts_with("deblock="));
        assert!(parts.contains(&"format=yuv444p"));
        let z_idx = parts
            .iter()
            .position(|p| *p == "zscale=w=1920:h=1080:filter=spline36:dither=error_diffusion")
            .expect("zscale stage");
        let four_four = parts.iter().position(|p| *p == "format=yuv444p").unwrap();
        let four_two = parts.iter().position(|p| *p == "format=yuv420p").unwrap();
        let cas = parts.iter().position(|p| p.starts_with("cas=")).unwrap();
        let unsharp = parts
            .iter()
            .position(|p| p.starts_with("unsharp="))
            .unwrap();
        assert!(z_idx > four_four && four_two > z_idx && cas > four_two && unsharp > cas);
        assert!(parts.contains(&"setsar=1"));

        let smart = build_smart_filter(1280, 720, "1:1", 0.0, 1080).unwrap();
        assert_eq!((smart.out_width, smart.out_height), (1920, 1080));
        assert!(smart.filter.contains("deblock=filter=strong"));
        assert!(smart.filter.contains("atadenoise="));
        assert!(smart.filter.contains("cas=0.95"));
    }

    #[test]
    fn ai_encode_filter_converts_rgb_full_to_bt709_limited() {
        let out = build_ai_encode_filter(640, 360, "1:1", 0.0, 1440).unwrap();
        assert_eq!((out.out_width, out.out_height), (2560, 1440));
        assert!(out
            .filter
            .starts_with("format=rgb24,zscale=w=2560:h=1440:filter=lanczos:matrixin=gbr"));
        assert!(out.filter.contains("rangein=full:range=limited"));
        assert!(out.filter.ends_with("format=yuv420p,setsar=1,cas=0.5"));
    }

    #[test]
    fn output_name_base_and_mp4_extension() {
        let name = build_output_name(Path::new("/videos/My Clip.mov"), 1080, |_| false);
        assert_eq!(name, Path::new("/videos/My Clip_enhanced_1080p.mp4"));
    }

    #[test]
    fn output_name_never_overwrites() {
        let existing = ["/v/a_enhanced_1080p.mp4", "/v/a_enhanced_1080p (2).mp4"];
        let name = build_output_name(Path::new("/v/a.mp4"), 1080, |p| {
            existing.iter().any(|e| Path::new(e) == p)
        });
        assert_eq!(name, Path::new("/v/a_enhanced_1080p (3).mp4"));
    }

    #[test]
    fn output_name_differs_by_resolution() {
        assert_eq!(
            build_output_name(Path::new("/v/a.mp4"), 2160, |_| false),
            Path::new("/v/a_enhanced_2160p.mp4")
        );
        assert_eq!(
            build_output_name(Path::new("/v/a.mp4"), 1440, |_| false),
            Path::new("/v/a_enhanced_1440p.mp4")
        );
    }

    #[test]
    fn encode_presets_and_fallback() {
        for (name, quality, preset, crf) in [
            (Some("max"), Quality::Max, "slow", 16),
            (Some("balanced"), Quality::Balanced, "medium", 17),
            (Some("fast"), Quality::Fast, "fast", 18),
            (Some("bogus"), Quality::Balanced, "medium", 17),
            (None, Quality::Balanced, "medium", 17),
        ] {
            let e = choose_encode_settings(name);
            assert_eq!((e.quality, e.preset, e.crf), (quality, preset, crf));
        }
    }

    #[test]
    fn audio_strategy_copy_or_aac() {
        for codec in [Some("aac"), Some("AAC"), Some("mp3")] {
            let a = choose_audio_strategy(codec);
            assert_eq!(a.mode, AudioMode::Copy);
            assert_eq!(a.args, vec!["-c:a", "copy"]);
        }
        for codec in [Some("opus"), Some("vorbis")] {
            let a = choose_audio_strategy(codec);
            assert_eq!(a.mode, AudioMode::Aac);
            assert_eq!(a.args, vec!["-c:a", "aac", "-b:a", "192k"]);
        }
        let none = choose_audio_strategy(None);
        assert_eq!(none.mode, AudioMode::None);
        assert!(none.args.is_empty());
    }

    #[test]
    fn ai_model_and_target_normalization() {
        assert_eq!(ai_fast_model().name, "realesr-animevideov3");
        assert_eq!(ai_fast_model().scale, 2);
        assert_eq!(normalize_target_height(Some(2160)), 2160);
        assert_eq!(normalize_target_height(Some(1440)), 1440);
        assert_eq!(normalize_target_height(Some(999)), 1080);
        assert_eq!(normalize_target_height(None), 1080);
    }

    #[test]
    fn ai_resource_plan_overrides_env_only_for_explicit_profiles() {
        let (tile, jobs) = ai_resource_plan(AiResource::Auto, Some(256), "2:2:4");
        assert_eq!(tile, Some(256));
        assert_eq!(jobs, "2:2:4");
        let (tile, jobs) = ai_resource_plan(AiResource::Auto, None, AI_JOBS_DEFAULT);
        assert_eq!(tile, None);
        assert_eq!(jobs, AI_JOBS_DEFAULT);
        let (tile, jobs) = ai_resource_plan(AiResource::Light, Some(256), "2:2:4");
        assert_eq!(tile, Some(192));
        assert_eq!(jobs, "1:1:2");
        let (tile, jobs) = ai_resource_plan(AiResource::Eco, None, AI_JOBS_DEFAULT);
        assert_eq!(tile, Some(128));
        assert_eq!(jobs, "1:1:1");
        assert_eq!(AiResource::Eco.lp_threads(), Some(2));
        assert_eq!(AiResource::Light.lp_threads(), Some(4));
        assert_eq!(AiResource::Auto.lp_threads(), None);
        assert_eq!(parse_ai_resource(Some("eco")), AiResource::Eco);
        assert_eq!(parse_ai_resource(Some(" light ")), AiResource::Light);
        assert_eq!(parse_ai_resource(Some("best")), AiResource::Auto);
        assert_eq!(parse_ai_resource(None), AiResource::Auto);
    }

    #[test]
    fn software_gpu_detection() {
        assert!(is_software_gpu(
            &["llvmpipe (LLVM 15.0.7, 256 bits)".into()]
        ));
        assert!(is_software_gpu(&["llvmpipe".into(), "SwiftShader".into()]));
        assert!(!is_software_gpu(&[
            "llvmpipe".into(),
            "AMD Radeon 780M".into()
        ]));
        assert!(!is_software_gpu(&["NVIDIA GeForce RTX 3060".into()]));
        assert!(!is_software_gpu(&[]));
    }

    #[test]
    fn progress_parser_handles_split_chunks_and_end() {
        let chunk1 = "frame=10\nfps=24\nout_time_us=1000000\nspeed=1.5x\nprogress=continue\nout_time_us=2000";
        let r1 = extract_progress_updates(chunk1);
        assert_eq!(r1.updates.len(), 1);
        assert_eq!(
            r1.updates[0],
            FfmpegProgress {
                time_us: Some(1_000_000.0),
                speed: Some(1.5),
                done: false
            }
        );
        assert_eq!(r1.rest, "out_time_us=2000");
        let r2 = extract_progress_updates(
            &(r1.rest + "000\nspeed=N/A\nprogress=continue\nprogress=end\n"),
        );
        assert_eq!(r2.updates.len(), 2);
        assert_eq!(
            r2.updates[0],
            FfmpegProgress {
                time_us: Some(2_000_000.0),
                speed: None,
                done: false
            }
        );
        assert!(r2.updates[1].done);
        assert_eq!(r2.updates[1].time_us, None);
    }

    #[test]
    fn progress_parser_supports_out_time_ms_in_microseconds() {
        let r = extract_progress_updates(
            "\n\ngarbage line\nout_time_ms=500000\nspeed=0.5x\nprogress=continue\n",
        );
        assert_eq!(r.updates.len(), 1);
        assert_eq!(r.updates[0].time_us, Some(500_000.0));
        assert_eq!(r.updates[0].speed, Some(0.5));
    }

    #[test]
    fn percent_eta_and_clamp() {
        assert_eq!(percent_from_time(Some(25_000_000.0), 100_000_000.0), 25.0);
        assert_eq!(percent_from_time(Some(200_000_000.0), 100_000_000.0), 100.0);
        assert_eq!(percent_from_time(None, 100_000_000.0), 0.0);
        assert_eq!(percent_from_time(Some(1.0), 0.0), 0.0);
        assert_eq!(clamp_percent(-5.0), 0.0);
        assert_eq!(clamp_percent(150.0), 100.0);
        assert_eq!(clamp_percent(f64::NAN), 0.0);
        assert_eq!(
            etas_from_speed(Some(40_000_000.0), 100_000_000.0, Some(2.0)),
            Some(30.0)
        );
        assert_eq!(etas_from_speed(Some(0.0), 10_000_000.0, Some(0.0)), None);
        assert_eq!(etas_from_speed(Some(0.0), 10_000_000.0, None), None);
    }

    #[test]
    fn preview_time_stays_inside_clip() {
        assert_eq!(pick_preview_time(40.25), 10.0625);
        assert_eq!(pick_preview_time(4.08), 1.02);
        assert_eq!(pick_preview_time(0.5), 0.2);
        assert_eq!(pick_preview_time(0.0), 0.0);
        for d in [0.1, 0.3, 1.0, 4.0, 40.0, 3600.0] {
            let t = pick_preview_time(d);
            assert!(t >= 0.0 && t < d, "duration {d} -> {t}");
        }
    }

    #[test]
    fn gpu_lines_are_deduplicated_in_order() {
        let stderr = [
            "[0 Intel(R) Graphics (RPL-P)]  queueC=1[2]  queueG=0[1]  queueT=0[1]",
            "[0 Intel(R) Graphics (RPL-P)]  bugsbn1=0  bugbilz=0  bugcopc=0  bugihfa=0",
            "[0 Intel(R) Graphics (RPL-P)]  fp16-p/s/a=1/1/1  int8-p/s/a=1/1/1",
            "[0 Intel(R) Graphics (RPL-P)]  subgroup=32  basic=1  vote=1  ballot=1  shuffle=1",
            "[1 NVIDIA GeForce RTX 4060 Ti]  queueC=0[1]  queueG=0[1]  queueT=0[1]",
            "[1 NVIDIA GeForce RTX 4060 Ti]  fp16-p/s/a=1/1/1  int8-p/s/a=1/1/1",
            "0.00%",
            "50.00%",
        ]
        .join("\n");
        assert_eq!(
            parse_ai_gpu_lines(&stderr),
            vec!["Intel(R) Graphics (RPL-P)", "NVIDIA GeForce RTX 4060 Ti"]
        );
        assert!(parse_ai_gpu_lines("").is_empty());
        assert!(parse_ai_gpu_lines("0.00%\nprogress=continue\n").is_empty());
    }

    #[test]
    fn ai_batch_limit_first_small_then_large() {
        assert_eq!(ai_batch_limit(1, 240, 24), 24);
        assert_eq!(ai_batch_limit(25, 240, 24), 240);
        assert_eq!(ai_batch_limit(1, 12, 24), 12);
        assert_eq!(ai_batch_limit(1, 240, 8), 8);
        assert_eq!(ai_batch_limit(1, 0, 24), 1);
        assert_eq!(ai_batch_limit(2, 240, 8), 240);
    }

    #[test]
    fn ai_jobs_and_tile_normalization() {
        assert_eq!(normalize_ai_jobs(None, AI_JOBS_DEFAULT), "2:2:4");
        assert_eq!(normalize_ai_jobs(Some("1:2:2"), AI_JOBS_DEFAULT), "1:2:2");
        assert_eq!(normalize_ai_jobs(Some("0:2:2"), AI_JOBS_DEFAULT), "2:2:4");
        assert_eq!(normalize_ai_jobs(Some("2:2"), AI_JOBS_DEFAULT), "2:2:4");
        assert_eq!(normalize_ai_jobs(Some("2:2:999"), AI_JOBS_DEFAULT), "2:2:4");
        assert_eq!(normalize_ai_jobs(Some("02:2:4"), AI_JOBS_DEFAULT), "2:2:4");
        assert_eq!(normalize_ai_tile(None), None);
        assert_eq!(normalize_ai_tile(Some("")), None);
        assert_eq!(normalize_ai_tile(Some("400")), Some(400));
        assert_eq!(normalize_ai_tile(Some("10")), None);
        assert_eq!(normalize_ai_tile(Some("abc")), None);
        assert_eq!(normalize_ai_tile(Some("32")), Some(32));
        assert_eq!(normalize_ai_tile(Some("4096")), Some(4096));
    }

    #[test]
    fn ai_percent_parser_splits_chunks_and_both_line_endings() {
        let p = extract_ai_progress_updates("12.5");
        assert!(p.updates.is_empty());
        assert_eq!(p.rest, "12.5");
        let p = extract_ai_progress_updates(&(p.rest + "0%\r25.00%\ngarbage\n150%\n-1%\n-"));
        assert_eq!(p.updates, vec![12.5, 25.0]);
        assert_eq!(p.rest, "-");
        let p = extract_ai_progress_updates(&(p.rest + "5.5%\n"));
        assert!(p.updates.is_empty());
    }

    #[test]
    fn ai_percent_parser_reads_multiple_frames() {
        let text = "0.00%\r12.50%\r25.00%\r0.00%\r50.00%\r100.00%\n";
        let p = extract_ai_progress_updates(text);
        assert_eq!(p.updates, vec![0.0, 12.5, 25.0, 0.0, 50.0, 100.0]);
        assert!(p.rest.is_empty());
    }
}
