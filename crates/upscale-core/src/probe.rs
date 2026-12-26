//! Probe videos with `ffprobe -print_format json` and parse the result.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{CoreError, CoreResult};
use crate::filters::{normalize_rotation, parse_ratio};
use crate::process::run_simple;
use crate::tools::tool_path;

/// Metadata extracted from a video file by ffprobe.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoInfo {
    /// Full input path.
    pub path: String,
    /// Base file name.
    pub name: String,
    /// File size in bytes.
    pub size_bytes: u64,
    /// Container duration in seconds.
    pub duration_sec: f64,
    /// Overall bitrate in bits per second.
    pub bit_rate: f64,
    /// Coded video width.
    pub width: u32,
    /// Coded video height.
    pub height: u32,
    /// Display rotation normalized to 0..=359.
    pub rotation: i32,
    /// Sample aspect ratio string from ffprobe (for example `1:1`).
    pub sar: String,
    /// Display width after rotation and SAR.
    pub display_width: u32,
    /// Display height after rotation and SAR.
    pub display_height: u32,
    /// Frames per second.
    pub fps: f64,
    /// Human-friendly FPS text (for example `24` or `29.97`).
    pub fps_text: String,
    /// Video codec name.
    pub video_codec: String,
    /// Video pixel format.
    pub pix_fmt: String,
    /// Audio codec name when an audio stream exists.
    pub audio_codec: Option<String>,
    /// Whether the file contains an audio stream.
    pub has_audio: bool,
    /// Estimated frame count (from metadata or duration × fps).
    pub frame_count_estimate: u32,
    /// Container format names reported by ffprobe.
    pub container: String,
}

/// Parses an ffprobe fraction such as `24000/1001`; invalid input yields 0.
pub fn parse_fraction(value: &str) -> f64 {
    let s = value.trim();
    if s.is_empty() || s == "0/0" || s == "N/A" {
        return 0.0;
    }
    let mut parts = s.split('/');
    let a = parts.next().and_then(|v| v.trim().parse::<f64>().ok());
    let b = match parts.next() {
        Some(v) => v.trim().parse::<f64>().ok(),
        None => Some(1.0),
    };
    match (a, b) {
        (Some(a), Some(b)) if b != 0.0 => a / b,
        (Some(a), _) if a.is_finite() => a,
        _ => 0.0,
    }
}

/// Formats FPS like the previous JavaScript helper.
pub fn format_fps(fps: f64) -> String {
    if !fps.is_finite() || fps <= 0.0 {
        return String::new();
    }
    if (fps - fps.round()).abs() < 0.01 {
        return format!("{}", fps.round() as i64);
    }
    let text = format!("{fps:.2}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    text.to_string()
}

fn f64_of(value: Option<&Value>) -> Option<f64> {
    let v = value?;
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse::<f64>().ok(),
        _ => None,
    }
    .filter(|n| n.is_finite())
}

fn u32_of(value: Option<&Value>) -> u32 {
    f64_of(value)
        .filter(|n| *n > 0.0)
        .map(|n| n as u32)
        .unwrap_or(0)
}

/// Converts ffprobe JSON into [`VideoInfo`].
///
/// # Errors
///
/// Returns `NO_VIDEO` when no usable video stream with dimensions exists.
pub fn parse_probe(data: &Value, file_path: &Path, size_bytes: u64) -> CoreResult<VideoInfo> {
    let streams = data
        .get("streams")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let video = streams
        .iter()
        .find(|s| {
            s.get("codec_type").and_then(Value::as_str) == Some("video")
                && s.pointer("/disposition/attached_pic")
                    .and_then(Value::as_i64)
                    .unwrap_or(0)
                    == 0
        })
        .ok_or_else(|| CoreError::new("NO_VIDEO", ""))?;
    let audio = streams
        .iter()
        .find(|s| s.get("codec_type").and_then(Value::as_str) == Some("audio"));

    let width = u32_of(video.get("width"));
    let height = u32_of(video.get("height"));
    if width == 0 || height == 0 {
        return Err(CoreError::new("NO_VIDEO", ""));
    }
    let fps = {
        let r = parse_fraction(
            video
                .get("r_frame_rate")
                .and_then(Value::as_str)
                .unwrap_or(""),
        );
        if r > 0.0 {
            r
        } else {
            parse_fraction(
                video
                    .get("avg_frame_rate")
                    .and_then(Value::as_str)
                    .unwrap_or(""),
            )
        }
    };
    let format = data.get("format");
    let duration_sec = f64_of(format.and_then(|f| f.get("duration")))
        .or_else(|| f64_of(video.get("duration")))
        .unwrap_or(0.0);
    let format_size = f64_of(format.and_then(|f| f.get("size"))).unwrap_or(0.0);

    let mut rotation = 0i32;
    if let Some(side) = video.get("side_data_list").and_then(Value::as_array) {
        if let Some(sd) = side.iter().find(|x| x.get("rotation").is_some()) {
            rotation = f64_of(sd.get("rotation")).unwrap_or(0.0) as i32;
        }
    }
    if rotation == 0 {
        if let Some(tag_rot) = video.pointer("/tags/rotate").and_then(Value::as_str) {
            rotation = tag_rot.trim().parse::<f64>().unwrap_or(0.0) as i32;
        }
    }
    rotation = normalize_rotation(rotation as f64);

    let (mut dw, mut dh) = (width, height);
    if rotation == 90 || rotation == 270 {
        std::mem::swap(&mut dw, &mut dh);
    }
    let sar_raw = video.get("sample_aspect_ratio").and_then(Value::as_str);
    let sar = sar_raw
        .filter(|s| !s.trim().is_empty() && *s != "N/A" && *s != "0:1")
        .unwrap_or("1:1")
        .to_string();
    let ratio = parse_ratio(&sar);
    let display_width = (dw as f64 * ratio).round() as u32;
    let display_height = dh;

    let mut frame_count = u32_of(video.get("nb_frames"));
    if frame_count == 0 {
        frame_count = ((duration_sec * if fps > 0.0 { fps } else { 25.0 }).round() as u32).max(1);
    }

    let name = file_path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();

    Ok(VideoInfo {
        path: file_path.to_string_lossy().into_owned(),
        name,
        size_bytes: if size_bytes > 0 {
            size_bytes
        } else {
            format_size as u64
        },
        duration_sec,
        bit_rate: f64_of(format.and_then(|f| f.get("bit_rate"))).unwrap_or(0.0),
        width,
        height,
        rotation,
        sar,
        display_width,
        display_height,
        fps,
        fps_text: format_fps(fps),
        video_codec: video
            .get("codec_name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        pix_fmt: video
            .get("pix_fmt")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        audio_codec: audio
            .and_then(|a| a.get("codec_name"))
            .and_then(Value::as_str)
            .map(str::to_string),
        has_audio: audio.is_some(),
        frame_count_estimate: frame_count,
        container: format
            .and_then(|f| f.get("format_name"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
    })
}

/// Probes a video file with ffprobe.
///
/// # Errors
///
/// * `INVALID_PATH` for an empty or non-string path.
/// * `NOT_FOUND` when the file is missing or not a regular file.
/// * `PROBE_FAILED` when ffprobe fails or returns invalid JSON.
/// * `NO_VIDEO` when the file has no usable video stream.
pub fn probe_video(tools_dir: &Path, file_path: &str) -> CoreResult<VideoInfo> {
    if file_path.trim().is_empty() {
        return Err(CoreError::new("INVALID_PATH", ""));
    }
    let path = PathBuf::from(file_path);
    let meta = fs::metadata(&path).map_err(|_| CoreError::new("NOT_FOUND", ""))?;
    if !meta.is_file() {
        return Err(CoreError::new("NOT_FOUND", ""));
    }
    let args = vec![
        "-v".to_string(),
        "error".to_string(),
        "-print_format".to_string(),
        "json".to_string(),
        "-show_format".to_string(),
        "-show_streams".to_string(),
        file_path.to_string(),
    ];
    let res = run_simple(&tool_path(tools_dir, "ffprobe"), &args, None, None);
    if res.code != 0 {
        let detail = res.stderr.trim();
        return Err(CoreError::new(
            "PROBE_FAILED",
            if detail.is_empty() {
                format!("exit {}", res.code)
            } else {
                detail.to_string()
            },
        ));
    }
    let data: Value = serde_json::from_str(&res.stdout)
        .map_err(|_| CoreError::new("PROBE_FAILED", "invalid ffprobe output"))?;
    parse_probe(&data, &path, meta.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parse_fraction_handles_ratios_and_numbers() {
        assert_eq!(parse_fraction("24000/1001"), 24000.0 / 1001.0);
        assert_eq!(parse_fraction("25/1"), 25.0);
        assert_eq!(parse_fraction("30"), 30.0);
        assert_eq!(parse_fraction("0/0"), 0.0);
        assert_eq!(parse_fraction("N/A"), 0.0);
        assert_eq!(parse_fraction(""), 0.0);
        assert_eq!(parse_fraction("abc"), 0.0);
    }

    #[test]
    fn format_fps_matches_expected_text() {
        assert_eq!(format_fps(24.0), "24");
        assert_eq!(format_fps(29.97), "29.97");
        assert_eq!(format_fps(23.976), "23.98");
        assert_eq!(format_fps(0.0), "");
        assert_eq!(format_fps(f64::NAN), "");
        assert_eq!(format_fps(59.94), "59.94");
    }

    fn sample_probe(extra_video: Value) -> Value {
        let mut video = json!({
            "codec_type": "video",
            "codec_name": "h264",
            "width": 1280,
            "height": 720,
            "pix_fmt": "yuv420p",
            "sample_aspect_ratio": "1:1",
            "r_frame_rate": "24/1",
            "avg_frame_rate": "24/1",
            "nb_frames": "96",
            "duration": "4.0"
        });
        if let (Some(dst), Some(src)) = (video.as_object_mut(), extra_video.as_object()) {
            for (k, v) in src {
                dst.insert(k.clone(), v.clone());
            }
        }
        json!({
            "streams": [
                video,
                {"codec_type": "audio", "codec_name": "aac"},
                {"codec_type": "data"}
            ],
            "format": {"duration": "4.08", "size": "123456", "bit_rate": "240000", "format_name": "mov,mp4,m4a,3gp,3g2,mj2"}
        })
    }

    #[test]
    fn parse_probe_extracts_expected_fields() {
        let info = parse_probe(
            &sample_probe(json!({})),
            Path::new("/videos/My Clip.mp4"),
            999,
        )
        .unwrap();
        assert_eq!(info.name, "My Clip.mp4");
        assert_eq!(info.size_bytes, 999);
        assert!((info.duration_sec - 4.08).abs() < 1e-9);
        assert_eq!((info.width, info.height), (1280, 720));
        assert_eq!((info.display_width, info.display_height), (1280, 720));
        assert_eq!(info.rotation, 0);
        assert_eq!(info.fps, 24.0);
        assert_eq!(info.fps_text, "24");
        assert_eq!(info.video_codec, "h264");
        assert_eq!(info.pix_fmt, "yuv420p");
        assert_eq!(info.audio_codec.as_deref(), Some("aac"));
        assert!(info.has_audio);
        assert_eq!(info.frame_count_estimate, 96);
        assert!(info.container.contains("mp4"));
    }

    #[test]
    fn parse_probe_rotation_sar_and_side_data() {
        let data = sample_probe(json!({
            "sample_aspect_ratio": "4:3",
            "side_data_list": [{"rotation": -90}]
        }));
        let info = parse_probe(&data, Path::new("/v/a.mp4"), 0).unwrap();
        assert_eq!(info.rotation, 270);
        assert_eq!((info.width, info.height), (1280, 720));
        // Rotated then SAR: display = swap(720,1280) * 4/3 => 960x1280.
        assert_eq!((info.display_width, info.display_height), (960, 1280));
        assert_eq!(info.sar, "4:3");
        // Legacy tags.rotate fallback.
        let data = sample_probe(json!({"tags": {"rotate": "90"}}));
        let info = parse_probe(&data, Path::new("/v/a.mp4"), 0).unwrap();
        assert_eq!((info.display_width, info.display_height), (720, 1280));
        // Non-square SAR without rotation.
        let data = sample_probe(json!({"sample_aspect_ratio": "4:3"}));
        let info = parse_probe(&data, Path::new("/v/a.mp4"), 0).unwrap();
        assert_eq!((info.display_width, info.display_height), (1707, 720));
    }

    #[test]
    fn parse_probe_frame_estimate_and_no_audio() {
        let data = json!({
            "streams": [{"codec_type": "video", "width": 640, "height": 360, "r_frame_rate": "8/1", "duration": "0.75"}],
            "format": {"duration": "0.75", "size": "5000"}
        });
        let info = parse_probe(&data, Path::new("/v/a.mp4"), 0).unwrap();
        assert_eq!(info.frame_count_estimate, 6);
        assert_eq!(info.fps_text, "8");
        assert!(!info.has_audio);
        assert_eq!(info.audio_codec, None);
        assert_eq!(info.size_bytes, 5000);
        assert_eq!(info.sar, "1:1");
    }

    #[test]
    fn parse_probe_rejects_missing_or_attached_pic_video() {
        let err = parse_probe(&json!({"streams": []}), Path::new("/v/a.mp4"), 0).unwrap_err();
        assert_eq!(err.code, "NO_VIDEO");
        let err = parse_probe(
            &json!({"streams": [{"codec_type": "video", "width": 1280, "height": 720, "disposition": {"attached_pic": 1}}]}),
            Path::new("/v/a.mp4"),
            0,
        )
        .unwrap_err();
        assert_eq!(err.code, "NO_VIDEO");
        let err = parse_probe(
            &json!({"streams": [{"codec_type": "video", "width": 0, "height": 720}]}),
            Path::new("/v/a.mp4"),
            0,
        )
        .unwrap_err();
        assert_eq!(err.code, "NO_VIDEO");
    }

    #[test]
    fn parse_probe_ignores_attached_pic_when_real_video_exists() {
        let data = json!({
            "streams": [
                {"codec_type": "video", "width": 600, "height": 600, "disposition": {"attached_pic": 1}},
                {"codec_type": "video", "width": 640, "height": 360, "r_frame_rate": "25/1", "nb_frames": "10"}
            ],
            "format": {"duration": "0.4"}
        });
        let info = parse_probe(&data, Path::new("/v/a.mp4"), 0).unwrap();
        assert_eq!((info.width, info.height), (640, 360));
    }

    #[test]
    fn parse_probe_uses_avg_frame_rate_when_r_rate_is_missing() {
        let data = json!({
            "streams": [{"codec_type": "video", "width": 640, "height": 360, "r_frame_rate": "0/0", "avg_frame_rate": "30000/1001"}],
            "format": {"duration": "1.0"}
        });
        let info = parse_probe(&data, Path::new("/v/a.mp4"), 0).unwrap();
        assert!((info.fps - 30000.0 / 1001.0).abs() < 1e-9);
        assert_eq!(info.fps_text, "29.97");
        assert_eq!(info.frame_count_estimate, 30);
    }
}
