//! Real thumbnails and before/after comparisons generated from actual files.
//!
//! The "before" frame is taken from the original video scaled with Lanczos to
//! the output dimensions; the "after" frame is taken from the real output file.
//! Nothing is simulated: when the output file is missing, the comparison
//! reports `OUTPUT_NOT_FOUND`.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use base64::Engine;
use serde::{Deserialize, Serialize};

use crate::filters::{compute_output_size, normalize_target_height, pick_preview_time};
use crate::paths::{make_temp_dir, remove_dir_with_retry};
use crate::probe::{probe_video, VideoInfo};
use crate::process::run_simple;
use crate::tools::tool_path;

/// Result of a thumbnail request; `data_url` is present only on success.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThumbnailResult {
    /// Whether a thumbnail was produced.
    pub ok: bool,
    /// JPEG encoded as a `data:image/jpeg;base64,...` URL.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data_url: Option<String>,
}

/// Options accepted by the compare command (mirrors the renderer payload).
#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CompareOptions {
    /// Original input video path.
    pub input_path: Option<String>,
    /// Final real output video path.
    pub output_path: Option<String>,
    /// Target short-side height used for fallback dimensions.
    pub target_height: Option<u32>,
    /// Previously probed input info; probed again when absent or incomplete.
    pub info: Option<VideoInfo>,
    /// Optional explicit timestamp (seconds) to inspect instead of the default midpoint.
    pub time_sec: Option<f64>,
    /// Optional media type (`"video"` or `"image"`).
    pub media_type: Option<String>,
}

/// Result of a compare request; only `ok` and `error` are set on failure.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompareResult {
    /// Whether both frames were generated.
    pub ok: bool,
    /// Stable error code on failure (`INPUT_NOT_FOUND`, `OUTPUT_NOT_FOUND`, `PREVIEW_FAILED`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// Timestamp (seconds) of the captured frame.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time_sec: Option<f64>,
    /// Common comparable duration (seconds) for the UI scrubber.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_sec: Option<f64>,
    /// Frame width shared by both images.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    /// Frame height shared by both images.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    /// Original frame scaled to the output size (`data:image/jpeg;base64,...`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub before: Option<String>,
    /// Frame captured from the real output file (`data:image/jpeg;base64,...`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
    /// Path of the output the "after" frame came from.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output_path: Option<String>,
}

impl CompareResult {
    fn fail(code: &str) -> Self {
        Self {
            ok: false,
            error: Some(code.to_string()),
            time_sec: None,
            duration_sec: None,
            width: None,
            height: None,
            before: None,
            after: None,
            output_path: None,
        }
    }
}

/// Removes a temporary view directory when dropped.
struct TempGuard(PathBuf);

impl Drop for TempGuard {
    fn drop(&mut self) {
        remove_dir_with_retry(&self.0);
    }
}

fn temp_view_dir() -> std::io::Result<(TempGuard, PathBuf)> {
    let dir = make_temp_dir("upscalestudio-view-")?;
    let file = dir.join("frame.jpg");
    Ok((TempGuard(dir), file))
}

/// Reads a file and returns it as a base64 data URL.
///
/// # Errors
///
/// Returns the underlying I/O error when the file cannot be read.
pub fn read_as_data_url(file: &Path, mime: &str) -> std::io::Result<String> {
    let buf = fs::read(file)?;
    Ok(format!(
        "data:{mime};base64,{}",
        base64::engine::general_purpose::STANDARD.encode(buf)
    ))
}

fn format_seconds(sec: f64) -> String {
    let v = if sec.is_finite() && sec > 0.0 {
        sec
    } else {
        0.0
    };
    if v == 0.0 {
        "0".to_string()
    } else {
        format!("{v}")
    }
}

/// Generates a 480px-wide JPEG thumbnail of `file_path` at `time_sec`.
pub fn make_thumbnail(tools_dir: &Path, file_path: &str, time_sec: f64) -> ThumbnailResult {
    if file_path.trim().is_empty() {
        return ThumbnailResult {
            ok: false,
            data_url: None,
        };
    }
    if crate::images::is_image_path(Path::new(file_path)) {
        return crate::images::make_image_thumbnail(tools_dir, file_path);
    }
    let Ok((_guard, file)) = temp_view_dir() else {
        return ThumbnailResult {
            ok: false,
            data_url: None,
        };
    };
    let sec = if time_sec.is_finite() && time_sec > 0.0 {
        time_sec
    } else {
        0.0
    };
    let args = vec![
        "-hide_banner".to_string(),
        "-loglevel".to_string(),
        "error".to_string(),
        "-ss".to_string(),
        format_seconds(sec),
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
        Some(Duration::from_secs(20)),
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

fn grab_frame(ffmpeg: &Path, input: &str, sec: f64, vf: Option<&str>, file: &Path) -> bool {
    let mut args = vec![
        "-hide_banner".to_string(),
        "-loglevel".to_string(),
        "error".to_string(),
        "-nostats".to_string(),
        "-ss".to_string(),
        format_seconds(sec),
        "-i".to_string(),
        input.to_string(),
        "-frames:v".to_string(),
        "1".to_string(),
    ];
    if let Some(filter) = vf {
        args.push("-vf".to_string());
        args.push(filter.to_string());
    }
    args.push("-q:v".to_string());
    args.push("2".to_string());
    args.push("-an".to_string());
    args.push("-y".to_string());
    args.push(file.to_string_lossy().into_owned());
    let res = run_simple(ffmpeg, &args, None, Some(Duration::from_secs(30)));
    res.code == 0 && fs::metadata(file).map(|m| m.len() > 0).unwrap_or(false)
}

/// Builds a real before/after comparison from the original input and the real
/// output file. Falls back to timestamp 0 when the sampled frame is not
/// available (for example at the very end of a clip).
pub fn make_compare(tools_dir: &Path, opts: &CompareOptions) -> CompareResult {
    let input = opts.input_path.clone().unwrap_or_default();
    if input.is_empty() || !Path::new(&input).exists() {
        return CompareResult::fail("INPUT_NOT_FOUND");
    }
    let output = opts.output_path.clone().unwrap_or_default();
    if output.is_empty() || !Path::new(&output).exists() {
        return CompareResult::fail("OUTPUT_NOT_FOUND");
    }

    if opts.media_type.as_deref() == Some("image")
        || crate::images::is_image_path(Path::new(&output))
    {
        return crate::images::make_image_compare(tools_dir, &input, &output);
    }

    let ffmpeg = tool_path(tools_dir, "ffmpeg");
    let Ok(out_info) = probe_video(tools_dir, &output) else {
        return CompareResult::fail("OUTPUT_NOT_FOUND");
    };
    let src = match opts.info.clone().filter(|i| i.width > 0) {
        Some(info) => info,
        None => match probe_video(tools_dir, &input) {
            Ok(info) => info,
            Err(_) => return CompareResult::fail("PREVIEW_FAILED"),
        },
    };

    let th = normalize_target_height(opts.target_height);
    let fallback =
        match compute_output_size(src.width, src.height, &src.sar, f64::from(src.rotation), th) {
            Ok(dims) => dims,
            Err(_) => return CompareResult::fail("PREVIEW_FAILED"),
        };
    let width = if out_info.display_width > 0 {
        out_info.display_width
    } else if out_info.width > 0 {
        out_info.width
    } else {
        fallback.width
    };
    let height = if out_info.display_height > 0 {
        out_info.display_height
    } else if out_info.height > 0 {
        out_info.height
    } else {
        fallback.height
    };

    let src_dur = src.duration_sec;
    let out_dur = out_info.duration_sec;
    let common_dur = if src_dur > 0.0 && out_dur > 0.0 {
        src_dur.min(out_dur)
    } else if src_dur > 0.0 {
        src_dur
    } else {
        out_dur
    };
    let sample_t = match opts.time_sec {
        Some(t) if t.is_finite() && t >= 0.0 => {
            if common_dur > 0.1 {
                t.min((common_dur - 0.05).max(0.0))
            } else {
                0.0
            }
        }
        _ => pick_preview_time(common_dur),
    };
    let before_filter = format!("scale={width}:{height}:flags=lanczos");

    let Ok((_before_guard, before_file)) = temp_view_dir() else {
        return CompareResult::fail("PREVIEW_FAILED");
    };
    let Ok((_after_guard, after_file)) = temp_view_dir() else {
        return CompareResult::fail("PREVIEW_FAILED");
    };

    let attempts: Vec<f64> = if sample_t > 0.02 {
        vec![sample_t, 0.0]
    } else {
        vec![sample_t]
    };
    let mut used_t = sample_t;
    let mut ok = false;
    for try_t in attempts {
        let _ = fs::remove_file(&before_file);
        let _ = fs::remove_file(&after_file);
        let (ok_before, ok_after) = std::thread::scope(|scope| {
            let before = scope
                .spawn(|| grab_frame(&ffmpeg, &input, try_t, Some(&before_filter), &before_file));
            let after = scope.spawn(|| grab_frame(&ffmpeg, &output, try_t, None, &after_file));
            (
                before.join().unwrap_or(false),
                after.join().unwrap_or(false),
            )
        });
        if ok_before && ok_after {
            used_t = try_t;
            ok = true;
            break;
        }
    }
    if !ok {
        return CompareResult::fail("PREVIEW_FAILED");
    }
    let (Ok(before), Ok(after)) = (
        read_as_data_url(&before_file, "image/jpeg"),
        read_as_data_url(&after_file, "image/jpeg"),
    ) else {
        return CompareResult::fail("PREVIEW_FAILED");
    };
    CompareResult {
        ok: true,
        error: None,
        time_sec: Some(used_t),
        duration_sec: Some(common_dur),
        width: Some(width),
        height: Some(height),
        before: Some(before),
        after: Some(after),
        output_path: Some(output),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compare_reports_missing_input_and_output() {
        let tools = std::env::temp_dir();
        let missing = CompareOptions {
            input_path: Some("/definitely/missing/input.mp4".into()),
            output_path: None,
            target_height: Some(1080),
            info: None,
            time_sec: None,
            media_type: None,
        };
        let res = make_compare(&tools, &missing);
        assert!(!res.ok);
        assert_eq!(res.error.as_deref(), Some("INPUT_NOT_FOUND"));

        let existing = std::env::current_exe()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        let opts = CompareOptions {
            input_path: Some(existing),
            output_path: Some("/definitely/missing/output.mp4".into()),
            target_height: Some(1080),
            info: None,
            time_sec: None,
            media_type: None,
        };
        let res = make_compare(&tools, &opts);
        assert!(!res.ok);
        assert_eq!(res.error.as_deref(), Some("OUTPUT_NOT_FOUND"));
    }

    #[test]
    fn thumbnail_rejects_empty_path() {
        let res = make_thumbnail(Path::new("/nonexistent"), "", 1.0);
        assert!(!res.ok);
        assert!(res.data_url.is_none());
    }

    #[test]
    fn compare_options_deserialize_from_camel_case_renderer_payload() {
        let value = serde_json::json!({
            "inputPath": "/v/a.mp4",
            "outputPath": "/v/a_enhanced_1080p.mp4",
            "targetHeight": 1080,
            "info": {
                "path": "/v/a.mp4", "name": "a.mp4", "sizeBytes": 10, "durationSec": 4.0,
                "bitRate": 1, "width": 1280, "height": 720, "rotation": 0, "sar": "1:1",
                "displayWidth": 1280, "displayHeight": 720, "fps": 24.0, "fpsText": "24",
                "videoCodec": "h264", "pixFmt": "yuv420p", "audioCodec": null,
                "hasAudio": false, "frameCountEstimate": 96, "container": "mp4"
            }
        });
        let opts: CompareOptions = serde_json::from_value(value).unwrap();
        assert_eq!(opts.input_path.as_deref(), Some("/v/a.mp4"));
        assert_eq!(opts.target_height, Some(1080));
        assert_eq!(opts.info.unwrap().width, 1280);
    }
}
