//! Hardware capability detection (Vulkan GPUs & FFmpeg H.264 hardware encoders).
//!
//! Probes are fast, side-effect-free, and run once at startup (cached by the
//! desktop shell). Every detected hardware encoder is verified with a tiny
//! 1-frame null encode so broken or missing drivers are never advertised.

use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::filters::{is_software_gpu, parse_ai_gpu_lines, Quality, VideoCodec};
use crate::process::run_simple;
use crate::tools::tool_path;

/// Supported H.264 hardware video encoders in priority order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HwEncoder {
    /// NVIDIA NVENC (`h264_nvenc`).
    Nvenc,
    /// Intel Quick Sync Video (`h264_qsv`).
    Qsv,
    /// AMD AMF (`h264_amf`, Windows).
    Amf,
    /// Video Acceleration API (`h264_vaapi`, Linux).
    Vaapi,
}

impl HwEncoder {
    /// Priority order when selecting the preferred hardware encoder.
    pub const ALL: [HwEncoder; 4] = [
        HwEncoder::Nvenc,
        HwEncoder::Qsv,
        HwEncoder::Amf,
        HwEncoder::Vaapi,
    ];

    /// Lowercase wire identifier.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Nvenc => "nvenc",
            Self::Qsv => "qsv",
            Self::Amf => "amf",
            Self::Vaapi => "vaapi",
        }
    }

    /// Short human-readable label for UI badges.
    pub fn label(self) -> &'static str {
        match self {
            Self::Nvenc => "NVENC",
            Self::Qsv => "QSV",
            Self::Amf => "AMF",
            Self::Vaapi => "VAAPI",
        }
    }

    /// Exact FFmpeg `-c:v` codec name for H.264.
    pub fn ffmpeg_codec(self) -> &'static str {
        self.ffmpeg_codec_for(VideoCodec::H264)
    }

    /// Exact FFmpeg `-c:v` codec name for a given [`VideoCodec`].
    pub fn ffmpeg_codec_for(self, codec: VideoCodec) -> &'static str {
        match (self, codec) {
            (Self::Nvenc, VideoCodec::H264) => "h264_nvenc",
            (Self::Nvenc, VideoCodec::H265) => "hevc_nvenc",
            (Self::Nvenc, VideoCodec::Av1) => "av1_nvenc",
            (Self::Qsv, VideoCodec::H264) => "h264_qsv",
            (Self::Qsv, VideoCodec::H265) => "hevc_qsv",
            (Self::Qsv, VideoCodec::Av1) => "av1_qsv",
            (Self::Amf, VideoCodec::H264) => "h264_amf",
            (Self::Amf, VideoCodec::H265) => "hevc_amf",
            (Self::Amf, VideoCodec::Av1) => "av1_amf",
            (Self::Vaapi, VideoCodec::H264) => "h264_vaapi",
            (Self::Vaapi, VideoCodec::H265) => "hevc_vaapi",
            (Self::Vaapi, VideoCodec::Av1) => "av1_vaapi",
        }
    }

    /// Optional input-level arguments placed before `-i`.
    pub fn pre_input_args(self) -> Vec<String> {
        match self {
            Self::Vaapi => vec!["-vaapi_device".into(), "/dev/dri/renderD128".into()],
            _ => Vec::new(),
        }
    }

    /// Optional filter suffix appended to `-vf` for GPU surface upload.
    pub fn vf_suffix(self) -> Option<&'static str> {
        match self {
            Self::Vaapi => Some("format=nv12,hwupload"),
            _ => None,
        }
    }

    /// Returns `-c:v` and quality-mapped encoder arguments for FFmpeg (H.264).
    pub fn encode_args(self, quality: Quality) -> Vec<String> {
        self.encode_args_for(VideoCodec::H264, quality)
    }

    /// Returns `-c:v` and quality-mapped encoder arguments for FFmpeg for any [`VideoCodec`].
    pub fn encode_args_for(self, codec: VideoCodec, quality: Quality) -> Vec<String> {
        let ff_codec = self.ffmpeg_codec_for(codec);
        let mut args = match self {
            Self::Nvenc => {
                let (preset, cq) = match quality {
                    Quality::Max => ("p6", "18"),
                    Quality::Balanced => ("p5", "20"),
                    Quality::Fast => ("p4", "23"),
                };
                vec![
                    "-c:v".into(),
                    ff_codec.into(),
                    "-preset".into(),
                    preset.into(),
                    "-rc".into(),
                    "vbr".into(),
                    "-cq".into(),
                    cq.into(),
                    "-b:v".into(),
                    "0".into(),
                    "-pix_fmt".into(),
                    "yuv420p".into(),
                ]
            }
            Self::Qsv => {
                let (preset, q) = match quality {
                    Quality::Max => ("slow", "18"),
                    Quality::Balanced => ("medium", "20"),
                    Quality::Fast => ("fast", "23"),
                };
                vec![
                    "-c:v".into(),
                    ff_codec.into(),
                    "-preset".into(),
                    preset.into(),
                    "-global_quality".into(),
                    q.into(),
                    "-pix_fmt".into(),
                    "nv12".into(),
                ]
            }
            Self::Amf => {
                let (q_mode, qp) = match quality {
                    Quality::Max => ("quality", "18"),
                    Quality::Balanced => ("balanced", "20"),
                    Quality::Fast => ("speed", "23"),
                };
                vec![
                    "-c:v".into(),
                    ff_codec.into(),
                    "-quality".into(),
                    q_mode.into(),
                    "-rc".into(),
                    "cqp".into(),
                    "-qp_i".into(),
                    qp.into(),
                    "-qp_p".into(),
                    qp.into(),
                    "-pix_fmt".into(),
                    "yuv420p".into(),
                ]
            }
            Self::Vaapi => {
                let qp = match quality {
                    Quality::Max => "18",
                    Quality::Balanced => "20",
                    Quality::Fast => "23",
                };
                vec!["-c:v".into(), ff_codec.into(), "-qp".into(), qp.into()]
            }
        };
        if codec == VideoCodec::H265 {
            args.push("-tag:v".into());
            args.push("hvc1".into());
        }
        args
    }
}

/// Detected GPU and hardware video encoder capabilities of the current host.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HardwareCapabilities {
    /// Vulkan device names reported by `realesrgan-ncnn-vulkan`.
    pub gpu_devices: Vec<String>,
    /// Primary (first non-software, or first overall) Vulkan device name.
    pub primary_gpu: Option<String>,
    /// True when Vulkan devices were found and all of them are software renderers.
    pub is_software_gpu: bool,
    /// True when at least one hardware Vulkan GPU was detected.
    pub has_hardware_gpu: bool,
    /// Verified working H.264 hardware encoders.
    pub hw_encoders: Vec<HwEncoder>,
    /// Best verified hardware encoder, if any.
    pub preferred_encoder: Option<HwEncoder>,
}

/// Parses `ffmpeg -hide_banner -encoders` output and returns compiled-in
/// hardware H.264 encoders in priority order.
pub fn parse_ffmpeg_h264_hw_encoders(encoders_stdout: &str) -> Vec<HwEncoder> {
    let mut found = Vec::new();
    for enc in HwEncoder::ALL {
        let codec = enc.ffmpeg_codec();
        let present = encoders_stdout.lines().any(|line| {
            let trimmed = line.trim_start();
            // FFmpeg encoder list lines look like: " V....D h264_nvenc ..."
            trimmed.starts_with('V') && trimmed.split_whitespace().nth(1) == Some(codec)
        });
        if present {
            found.push(enc);
        }
    }
    found
}

/// Picks the most useful display name from a list of Vulkan devices:
/// prefers the first non-software device, falling back to the first device.
pub fn pick_primary_gpu(devices: &[String]) -> Option<String> {
    if devices.is_empty() {
        return None;
    }
    devices
        .iter()
        .find(|d| !is_software_gpu(std::slice::from_ref(*d)))
        .or_else(|| devices.first())
        .cloned()
}

/// Probes Vulkan devices via `realesrgan-ncnn-vulkan` without creating any files.
pub fn probe_vulkan_devices(tools_dir: &Path) -> Vec<String> {
    let exe = tool_path(tools_dir, "realesrgan-ncnn-vulkan");
    if !exe.is_file() {
        return Vec::new();
    }
    let abs_exe = exe.canonicalize().unwrap_or(exe);
    let abs_dir = tools_dir
        .canonicalize()
        .unwrap_or_else(|_| tools_dir.to_path_buf());
    let dummy_in = std::env::temp_dir().join("ups-gpu-probe-nonexistent.png");
    let dummy_out = std::env::temp_dir().join("ups-gpu-probe-nonexistent-out.png");
    let args: Vec<String> = vec![
        "-i".into(),
        dummy_in.to_string_lossy().into_owned(),
        "-o".into(),
        dummy_out.to_string_lossy().into_owned(),
        "-n".into(),
        "realesr-animevideov3".into(),
        "-s".into(),
        "2".into(),
    ];
    let res = run_simple(
        &abs_exe,
        &args,
        Some(&abs_dir),
        Some(Duration::from_secs(5)),
    );
    parse_ai_gpu_lines(&res.stderr)
}

/// Smoke-tests a single hardware encoder with a 1-frame 256×256 null encode.
fn smoke_test_hw_encoder(ffmpeg: &Path, encoder: HwEncoder) -> bool {
    let mut args: Vec<String> = vec!["-hide_banner".into(), "-loglevel".into(), "error".into()];
    args.extend(encoder.pre_input_args());
    args.extend(
        [
            "-f",
            "lavfi",
            "-i",
            "color=c=black:s=256x256:r=25:d=0.04",
            "-frames:v",
            "1",
        ]
        .into_iter()
        .map(str::to_string),
    );
    if let Some(vf) = encoder.vf_suffix() {
        args.push("-vf".into());
        args.push(vf.into());
    }
    args.extend(encoder.encode_args(Quality::Fast));
    args.extend(["-f".into(), "null".into(), "-".into()]);
    let res = run_simple(ffmpeg, &args, None, Some(Duration::from_secs(4)));
    res.code == 0
}

/// Probes compiled-in and runtime-working H.264 hardware encoders.
pub fn probe_hw_encoders(tools_dir: &Path) -> Vec<HwEncoder> {
    let ffmpeg = tool_path(tools_dir, "ffmpeg");
    if !ffmpeg.is_file() {
        return Vec::new();
    }
    let list_res = run_simple(
        &ffmpeg,
        &["-hide_banner".into(), "-encoders".into()],
        None,
        Some(Duration::from_secs(4)),
    );
    if list_res.code != 0 {
        return Vec::new();
    }
    let candidates = parse_ffmpeg_h264_hw_encoders(&list_res.stdout);
    candidates
        .into_iter()
        .filter(|enc| smoke_test_hw_encoder(&ffmpeg, *enc))
        .collect()
}

/// Detects both Vulkan GPU devices and verified FFmpeg hardware encoders.
pub fn detect_hardware(tools_dir: &Path) -> HardwareCapabilities {
    let gpu_devices = probe_vulkan_devices(tools_dir);
    let software = is_software_gpu(&gpu_devices);
    let has_hardware_gpu = !gpu_devices.is_empty() && !software;
    let primary_gpu = pick_primary_gpu(&gpu_devices);
    let hw_encoders = probe_hw_encoders(tools_dir);
    let preferred_encoder = hw_encoders.first().copied();
    HardwareCapabilities {
        gpu_devices,
        primary_gpu,
        is_software_gpu: software,
        has_hardware_gpu,
        hw_encoders,
        preferred_encoder,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_compiled_in_hw_encoders_in_priority_order() {
        let sample = "\
Encoders:
 V..... = Video
 ------
 V....D libx264              libx264 H.264 / AVC / MPEG-4 AVC / MPEG-4 part 10
 V..... h264_vaapi           H.264/AVC (VAAPI) (codec h264)
 V....D h264_nvenc           NVIDIA NVENC H.264 encoder (codec h264)
 V..... h264_qsv             H.264 / AVC / MPEG-4 AVC / MPEG-4 part 10 (Intel Quick Sync Video acceleration)
 A....D aac                  AAC (Advanced Audio Coding)
";
        assert_eq!(
            parse_ffmpeg_h264_hw_encoders(sample),
            vec![HwEncoder::Nvenc, HwEncoder::Qsv, HwEncoder::Vaapi]
        );
        assert!(parse_ffmpeg_h264_hw_encoders(" V....D libx264  x264\n").is_empty());
    }

    #[test]
    fn primary_gpu_prefers_hardware_over_llvmpipe() {
        let mixed = vec![
            "llvmpipe (LLVM 20.1.2, 256 bits)".to_string(),
            "Intel(R) Graphics (RPL-P)".to_string(),
        ];
        assert_eq!(
            pick_primary_gpu(&mixed).as_deref(),
            Some("Intel(R) Graphics (RPL-P)")
        );
        let sw_only = vec!["llvmpipe (LLVM 20.1.2, 256 bits)".to_string()];
        assert_eq!(
            pick_primary_gpu(&sw_only).as_deref(),
            Some("llvmpipe (LLVM 20.1.2, 256 bits)")
        );
        assert_eq!(pick_primary_gpu(&[]), None);
    }

    #[test]
    fn encoder_args_include_expected_codecs() {
        for enc in HwEncoder::ALL {
            let args = enc.encode_args(Quality::Balanced);
            assert!(args.contains(&"-c:v".to_string()));
            assert!(args.contains(&enc.ffmpeg_codec().to_string()));
        }
        assert_eq!(HwEncoder::Vaapi.vf_suffix(), Some("format=nv12,hwupload"));
        assert_eq!(HwEncoder::Nvenc.vf_suffix(), None);
    }
}
