//! `upscalestudio-cli` — Fast, 100% offline AI video upscaler CLI.
//!
//! Wraps [`upscale_core`] directly with zero GUI dependencies. Ideal for
//! terminal workflows, batch scripting, and headless Linux/Windows/macOS use.

use std::env;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use serde_json::{json, Value};

use upscale_core::images::{is_image_path, ImageFormat};
use upscale_core::jobs::{JobManager, JobOptions};
use upscale_core::models::{discover_ai_models, user_models_dir};
use upscale_core::paths::user_data_dir;
use upscale_core::tools::resolve_tools_dir;
use upscale_core::{detect_hardware, VideoCodec};

fn print_usage() {
    let ver = env!("CARGO_PKG_VERSION");
    eprintln!(
        "\
UpscaleStudio CLI v{ver} — Fast, 100% offline AI video upscaler (Rust)

USAGE:
  upscalestudio-cli <INPUT_VIDEO_OR_IMAGE> [OPTIONS]
  upscalestudio-cli --hardware [--tools-dir <DIR>] [--json]
  upscalestudio-cli --list-models [--tools-dir <DIR>] [--json]

OPTIONS:
  -m, --mode <fast|smart|ai>        Processing mode (default: fast)
  -r, --res <1080|1440|2160|2k|4k>  Video target short-side resolution (default: 1080)
  -q, --quality <max|balanced|fast> Video output quality preset (default: balanced)
  -c, --codec <h264|h265|av1>       Video output codec (default: h264)
  -s, --scale <2|4>                 Image upscale factor (default: 2)
  -f, --format <png|jpg|webp>       Image output format (default: png)
      --ai-resource <auto|light|eco> AI CPU/RAM resource profile (default: auto)
      --model <MODEL_ID>            AI model name (default: realesr-animevideov3)
      --trim <START-END>            Trim range, e.g. 0:10-0:30 or 5-15.5
      --no-hw                       Disable hardware video encoding (force CPU)
      --no-streams                  Do not preserve subtitles/chapters
      --tools-dir <DIR>             Explicit path to bundled ffmpeg/realesrgan tools
      --hardware                    Detect Vulkan GPUs & hardware encoders and exit
      --list-models                 List discovered local AI models and exit
      --json                        Print machine-readable JSON result on stdout
  -h, --help                        Show this help message
  -V, --version                     Show version
"
    );
}

fn parse_time_token(raw: &str) -> Option<f64> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    let parts: Vec<&str> = s.split(':').collect();
    if parts.len() > 3 {
        return None;
    }
    let mut total = 0.0f64;
    for p in parts {
        let v: f64 = p.trim().parse().ok()?;
        if !v.is_finite() || v < 0.0 {
            return None;
        }
        total = total * 60.0 + v;
    }
    Some(total)
}

fn parse_trim_spec(spec: &str) -> Result<(Option<f64>, Option<f64>), String> {
    let (a, b) = spec
        .split_once('-')
        .ok_or_else(|| format!("invalid --trim '{spec}'; expected START-END (e.g. 0:10-0:30)"))?;
    let start = if a.trim().is_empty() {
        None
    } else {
        Some(parse_time_token(a).ok_or_else(|| format!("invalid trim start '{a}'"))?)
    };
    let end = if b.trim().is_empty() {
        None
    } else {
        Some(parse_time_token(b).ok_or_else(|| format!("invalid trim end '{b}'"))?)
    };
    Ok((start, end))
}

fn parse_res(raw: &str) -> Result<u32, String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "1080" | "1080p" | "fhd" => Ok(1080),
        "1440" | "1440p" | "2k" => Ok(1440),
        "2160" | "2160p" | "4k" | "uhd" => Ok(2160),
        other => Err(format!(
            "unsupported --res '{other}'; expected 1080, 1440 (2k), or 2160 (4k)"
        )),
    }
}

#[derive(Default)]
struct CliArgs {
    input: Option<String>,
    mode: String,
    res: u32,
    quality: String,
    codec: VideoCodec,
    image_scale: u32,
    image_format: ImageFormat,
    ai_resource: String,
    ai_model: Option<String>,
    trim_start: Option<f64>,
    trim_end: Option<f64>,
    hw_encode: bool,
    preserve_streams: bool,
    tools_dir: Option<PathBuf>,
    show_hardware: bool,
    list_models: bool,
    json_out: bool,
    show_help: bool,
    show_version: bool,
}

fn parse_args<I: IntoIterator<Item = String>>(iter: I) -> Result<CliArgs, String> {
    let mut cfg = CliArgs {
        mode: "fast".into(),
        res: 1080,
        quality: "balanced".into(),
        codec: VideoCodec::H264,
        image_scale: 2,
        image_format: ImageFormat::Png,
        ai_resource: "auto".into(),
        hw_encode: true,
        preserve_streams: true,
        ..Default::default()
    };
    let mut it = iter.into_iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "-h" | "--help" => cfg.show_help = true,
            "-V" | "--version" => cfg.show_version = true,
            "--hardware" => cfg.show_hardware = true,
            "--list-models" => cfg.list_models = true,
            "--json" => cfg.json_out = true,
            "--no-hw" => cfg.hw_encode = false,
            "--no-streams" => cfg.preserve_streams = false,
            "-m" | "--mode" => {
                let v = it.next().ok_or("missing value for --mode")?;
                cfg.mode = v.to_ascii_lowercase();
            }
            "-r" | "--res" => {
                let v = it.next().ok_or("missing value for --res")?;
                cfg.res = parse_res(&v)?;
            }
            "-q" | "--quality" => {
                let v = it.next().ok_or("missing value for --quality")?;
                cfg.quality = v.to_ascii_lowercase();
            }
            "-c" | "--codec" => {
                let v = it.next().ok_or("missing value for --codec")?;
                cfg.codec = VideoCodec::parse(Some(&v));
            }
            "-s" | "--scale" => {
                let v = it.next().ok_or("missing value for --scale")?;
                let n: u32 = v
                    .trim()
                    .trim_end_matches(['x', 'X'])
                    .parse()
                    .map_err(|_| format!("invalid --scale '{v}'; expected 2 or 4"))?;
                if n != 2 && n != 4 {
                    return Err(format!("unsupported --scale '{v}'; expected 2 or 4"));
                }
                cfg.image_scale = n;
            }
            "-f" | "--format" => {
                let v = it.next().ok_or("missing value for --format")?;
                cfg.image_format = ImageFormat::parse(Some(&v));
            }
            "--ai-resource" => {
                let v = it.next().ok_or("missing value for --ai-resource")?;
                cfg.ai_resource = v.to_ascii_lowercase();
            }
            "--model" => {
                let v = it.next().ok_or("missing value for --model")?;
                cfg.ai_model = Some(v);
            }
            "--trim" => {
                let v = it.next().ok_or("missing value for --trim")?;
                let (s, e) = parse_trim_spec(&v)?;
                cfg.trim_start = s;
                cfg.trim_end = e;
            }
            "--tools-dir" => {
                let v = it.next().ok_or("missing value for --tools-dir")?;
                cfg.tools_dir = Some(PathBuf::from(v));
            }
            flag if flag.starts_with('-') => {
                return Err(format!("unknown flag '{flag}' (run with --help)"));
            }
            positional => {
                if cfg.input.is_some() {
                    return Err(format!("unexpected extra argument '{positional}'"));
                }
                cfg.input = Some(positional.to_string());
            }
        }
    }
    Ok(cfg)
}

fn find_tools(override_dir: Option<&Path>) -> Option<PathBuf> {
    let env_dir = env::var_os("UPS_TOOLS_DIR")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);
    let exe_dir = env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf));
    let cwd = env::current_dir().ok();
    resolve_tools_dir(
        override_dir.or(env_dir.as_deref()),
        exe_dir.as_deref(),
        cwd.as_deref(),
    )
}

fn main() -> ExitCode {
    let args = match parse_args(env::args().skip(1)) {
        Ok(a) => a,
        Err(msg) => {
            eprintln!("error: {msg}");
            return ExitCode::from(2);
        }
    };

    if args.show_help {
        print_usage();
        return ExitCode::SUCCESS;
    }
    if args.show_version {
        println!("upscalestudio-cli {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }

    let Some(tools_dir) = find_tools(args.tools_dir.as_deref()) else {
        eprintln!("error: ffmpeg/ffprobe tools not found (set --tools-dir or UPS_TOOLS_DIR)");
        return ExitCode::from(1);
    };
    let data_dir = user_data_dir();
    let u_models = user_models_dir(&data_dir);

    if args.show_hardware {
        let caps = detect_hardware(&tools_dir);
        if args.json_out {
            println!(
                "{}",
                serde_json::to_string_pretty(&caps).unwrap_or_default()
            );
        } else {
            println!(
                "Primary GPU : {}",
                caps.primary_gpu.as_deref().unwrap_or("none")
            );
            println!("Hardware GPU: {}", caps.has_hardware_gpu);
            println!("Software GPU: {}", caps.is_software_gpu);
            println!(
                "HW Encoders : {}",
                if caps.hw_encoders.is_empty() {
                    "none (CPU software fallback)".to_string()
                } else {
                    caps.hw_encoders
                        .iter()
                        .map(|e| e.label())
                        .collect::<Vec<_>>()
                        .join(", ")
                }
            );
        }
        return ExitCode::SUCCESS;
    }

    if args.list_models {
        let models = discover_ai_models(&tools_dir, Some(&u_models));
        if args.json_out {
            println!(
                "{}",
                serde_json::to_string_pretty(&json!({
                    "userModelsDir": u_models,
                    "models": models,
                }))
                .unwrap_or_default()
            );
        } else {
            println!("User models folder: {}", u_models.display());
            if models.is_empty() {
                println!("No AI models found.");
            } else {
                for m in &models {
                    println!(
                        "  - {:<28} scale=x{}  [{}]",
                        m.id,
                        m.scale,
                        if m.builtin { "builtin" } else { "custom" }
                    );
                }
            }
        }
        return ExitCode::SUCCESS;
    }

    let Some(input_path) = args.input else {
        print_usage();
        return ExitCode::from(2);
    };

    let json_mode = args.json_out;
    let on_progress = Arc::new(move |payload: Value| {
        if json_mode {
            return;
        }
        let pct = payload["percent"].as_f64().unwrap_or(0.0).round() as u32;
        let stage = payload["stage"].as_str().unwrap_or("encode");
        let extra = if stage == "ai" {
            let done = payload["framesDone"].as_u64().unwrap_or(0);
            let total = payload["framesTotal"].as_u64().unwrap_or(0);
            format!(" · frame {done}/{total}")
        } else if let Some(sp) = payload["speed"].as_f64() {
            format!(" · {sp:.1}x")
        } else {
            String::new()
        };
        let mut err = io::stderr().lock();
        let _ = write!(err, "\r[{pct:3}%] {stage:<7}{extra}          ");
        let _ = err.flush();
    });
    let on_notice = Arc::new(move |payload: Value| {
        if !json_mode {
            eprintln!("\nnotice: {}", payload["type"].as_str().unwrap_or("info"));
        }
    });
    let on_event = Arc::new(|_kind: &str, _data: &Value| {});
    let on_done = Arc::new(|_payload: Value| {});

    let manager = Arc::new(JobManager::new(
        tools_dir,
        on_progress,
        on_notice,
        on_event,
        on_done,
    ));
    manager.set_user_models_dir(u_models);

    let is_img = is_image_path(Path::new(&input_path));
    let job_opts = JobOptions {
        input_path: Some(input_path),
        mode: Some(args.mode),
        target_height: Some(args.res),
        ai_resource: Some(args.ai_resource),
        ai_model: args.ai_model,
        quality: Some(args.quality),
        codec: Some(args.codec.as_str().to_string()),
        preserve_streams: Some(args.preserve_streams),
        hw_encode: Some(args.hw_encode),
        trim_start_sec: args.trim_start,
        trim_end_sec: args.trim_end,
        media_type: Some(if is_img { "image" } else { "video" }.to_string()),
        image_scale: Some(args.image_scale),
        image_format: Some(args.image_format.as_str().to_string()),
    };

    let Some(started) = manager.start(job_opts) else {
        eprintln!("error: failed to start job");
        return ExitCode::from(1);
    };
    let result = started.wait();
    if !args.json_out {
        eprintln!();
    }
    if result["status"] == "done" {
        if args.json_out {
            println!(
                "{}",
                serde_json::to_string_pretty(&result).unwrap_or_default()
            );
        } else {
            println!(
                "Done: {} ({}x{}, {}, {:.1}s)",
                result["outputPath"].as_str().unwrap_or(""),
                result["outWidth"].as_u64().unwrap_or(0),
                result["outHeight"].as_u64().unwrap_or(0),
                result["encoderUsed"].as_str().unwrap_or("libx264"),
                result["elapsedMs"].as_f64().unwrap_or(0.0) / 1000.0
            );
        }
        ExitCode::SUCCESS
    } else {
        if args.json_out {
            println!(
                "{}",
                serde_json::to_string_pretty(&result).unwrap_or_default()
            );
        } else {
            eprintln!(
                "error: {} ({})",
                result["error"].as_str().unwrap_or("job failed"),
                result["detail"].as_str().unwrap_or("")
            );
        }
        ExitCode::from(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_cli_flags_and_trim_specs() {
        let cfg = parse_args(
            [
                "clip.mp4",
                "--mode",
                "ai",
                "--res",
                "4k",
                "--codec",
                "h265",
                "--ai-resource",
                "eco",
                "--model",
                "realesr-general-x4v3",
                "--trim",
                "0:05-0:20",
                "--no-hw",
                "--json",
            ]
            .into_iter()
            .map(String::from),
        )
        .unwrap();
        assert_eq!(cfg.input.as_deref(), Some("clip.mp4"));
        assert_eq!(cfg.mode, "ai");
        assert_eq!(cfg.res, 2160);
        assert_eq!(cfg.codec, VideoCodec::H265);
        assert_eq!(cfg.ai_resource, "eco");
        assert_eq!(cfg.ai_model.as_deref(), Some("realesr-general-x4v3"));
        assert_eq!(cfg.trim_start, Some(5.0));
        assert_eq!(cfg.trim_end, Some(20.0));
        assert!(!cfg.hw_encode);
        assert!(cfg.json_out);
    }
}
