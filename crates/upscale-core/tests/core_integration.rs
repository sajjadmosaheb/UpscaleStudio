//! Real-tool integration tests for `upscale-core`.
//!
//! These tests run the bundled ffmpeg/ffprobe/Real-ESRGAN binaries (Linux build
//! by default; set `UPS_TOOLS_DIR` to override) against generated clips. They
//! exercise the same job manager, compare/thumbnail generators, settings and
//! logging code that the Tauri shell calls.
//!
//! Run with:
//!   cargo test -p upscale-core --test core_integration -- --nocapture
//!
//! The AI tests take a few seconds each because they actually run
//! `realesrgan-ncnn-vulkan` on the CPU/GPU available to this machine.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use upscale_core::compare::{make_compare, make_thumbnail, CompareOptions};
use upscale_core::jobs::{JobManager, JobOptions};
use upscale_core::logging::log_event;
use upscale_core::probe::probe_video;
use upscale_core::settings::{load_settings, sanitize, save_settings, Settings};

static ENV_LOCK: Mutex<()> = Mutex::new(());

fn env_guard() -> MutexGuard<'static, ()> {
    ENV_LOCK.lock().unwrap_or_else(|p| p.into_inner())
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(3)
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."))
}

fn tools_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("UPS_TOOLS_DIR") {
        if !dir.is_empty() {
            return PathBuf::from(dir);
        }
    }
    repo_root()
        .join("UpscaleStudio")
        .join("tools")
        .join("linux-x64")
}

fn require_tools() -> PathBuf {
    let tools = tools_dir();
    assert!(
        tools.join("ffmpeg").is_file() && tools.join("ffprobe").is_file(),
        "ffmpeg/ffprobe not found in {} — set UPS_TOOLS_DIR",
        tools.display()
    );
    tools
}

fn work_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "upscale-core-it-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    fs::create_dir_all(&dir).expect("create work dir");
    dir
}

fn run_ffmpeg(tools: &Path, args: &[&str]) {
    let out = Command::new(tools.join("ffmpeg"))
        .args(args)
        .output()
        .expect("spawn ffmpeg");
    assert!(
        out.status.success(),
        "ffmpeg failed ({}):\n{}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
}

fn ffprobe_json(tools: &Path, file: &str) -> Value {
    let out = Command::new(tools.join("ffprobe"))
        .args([
            "-v",
            "error",
            "-print_format",
            "json",
            "-show_format",
            "-show_streams",
            file,
        ])
        .output()
        .expect("spawn ffprobe");
    assert!(out.status.success(), "ffprobe failed for {file}");
    serde_json::from_slice(&out.stdout).expect("ffprobe json")
}

fn stream_of<'a>(data: &'a Value, codec_type: &str) -> Option<&'a Value> {
    data.get("streams")?
        .as_array()?
        .iter()
        .find(|s| s.get("codec_type").and_then(Value::as_str) == Some(codec_type))
}

#[derive(Clone)]
struct Recorded {
    progress: Arc<Mutex<Vec<Value>>>,
    notices: Arc<Mutex<Vec<Value>>>,
    events: Arc<Mutex<Vec<(String, Value)>>>,
    dones: Arc<Mutex<Vec<Value>>>,
    jobs: Arc<JobManager>,
}

impl Recorded {
    fn new(tools: &Path) -> Self {
        let progress = Arc::new(Mutex::new(Vec::new()));
        let notices = Arc::new(Mutex::new(Vec::new()));
        let events = Arc::new(Mutex::new(Vec::new()));
        let dones = Arc::new(Mutex::new(Vec::new()));
        let (p, n, e, d) = (
            Arc::clone(&progress),
            Arc::clone(&notices),
            Arc::clone(&events),
            Arc::clone(&dones),
        );
        let jobs = Arc::new(JobManager::new(
            tools.to_path_buf(),
            Arc::new(move |payload| p.lock().unwrap().push(payload)),
            Arc::new(move |payload| n.lock().unwrap().push(payload)),
            Arc::new(move |kind, data| e.lock().unwrap().push((kind.to_string(), data.clone()))),
            Arc::new(move |payload| d.lock().unwrap().push(payload)),
        ));
        Self {
            progress,
            notices,
            events,
            dones,
            jobs,
        }
    }

    fn start(&self, opts: JobOptions) -> Value {
        let started = self
            .jobs
            .clone()
            .start(opts)
            .expect("job should start (no other job running)");
        let result = started.wait();
        // Ensure the done callback ran before assertions read `dones`.
        let deadline = Instant::now() + Duration::from_secs(2);
        while self.dones.lock().unwrap().is_empty() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(10));
        }
        result
    }

    fn progress(&self) -> Vec<Value> {
        self.progress.lock().unwrap().clone()
    }

    fn notices(&self) -> Vec<Value> {
        self.notices.lock().unwrap().clone()
    }

    fn event_types(&self) -> Vec<String> {
        self.events
            .lock()
            .unwrap()
            .iter()
            .map(|(kind, _)| kind.clone())
            .collect()
    }
}

fn opts(input: &Path, mode: &str) -> JobOptions {
    JobOptions {
        input_path: Some(input.to_string_lossy().into_owned()),
        mode: Some(mode.to_string()),
        target_height: Some(1080),
        ai_resource: None,
        quality: Some("fast".to_string()),
        ..Default::default()
    }
}

fn clear_test_env() {
    for key in [
        "UPS_AI_BATCH",
        "UPS_AI_JOBS",
        "UPS_AI_TILE",
        "UPS_FORCE_AI_FAIL",
    ] {
        std::env::remove_var(key);
    }
}

fn make_main_clip(tools: &Path, dir: &Path) -> PathBuf {
    let out = dir.join("Sample Video (تست) 4s.mp4");
    run_ffmpeg(
        tools,
        &[
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=1280x720:rate=24:duration=4",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:duration=4",
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-crf",
            "22",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-b:a",
            "96k",
            "-shortest",
            out.to_str().unwrap(),
        ],
    );
    out
}

fn make_ai_clip(tools: &Path, dir: &Path) -> PathBuf {
    let out = dir.join("AI Clip.mp4");
    run_ffmpeg(
        tools,
        &[
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=640x360:rate=8:duration=0.75",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:duration=0.75",
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-shortest",
            out.to_str().unwrap(),
        ],
    );
    out
}

/* ------------------------------------------------------------------ */
/* Probe, thumbnail, compare, settings, logging                       */
/* ------------------------------------------------------------------ */

#[test]
fn probe_thumbnail_compare_and_settings_roundtrip() {
    let tools = require_tools();
    let dir = work_dir("probe");
    let main = make_main_clip(&tools, &dir);

    let info = probe_video(&tools, main.to_str().unwrap()).expect("probe main");
    assert_eq!(info.width, 1280);
    assert_eq!(info.height, 720);
    assert_eq!(info.display_width, 1280);
    assert_eq!(info.display_height, 720);
    assert!(info.has_audio);
    assert_eq!(info.audio_codec.as_deref(), Some("aac"));
    assert!(
        (info.duration_sec - 4.0).abs() < 0.15,
        "duration {}",
        info.duration_sec
    );

    // Missing / invalid paths produce stable error codes.
    assert_eq!(probe_video(&tools, "").unwrap_err().code, "INVALID_PATH");
    assert_eq!(
        probe_video(&tools, dir.join("missing.mp4").to_str().unwrap())
            .unwrap_err()
            .code,
        "NOT_FOUND"
    );
    let junk = dir.join("junk.mp4");
    fs::write(&junk, b"not a video").unwrap();
    assert_eq!(
        probe_video(&tools, junk.to_str().unwrap())
            .unwrap_err()
            .code,
        "PROBE_FAILED"
    );

    let thumb = make_thumbnail(&tools, main.to_str().unwrap(), 1.5);
    assert!(thumb.ok, "thumbnail should be generated");
    let url = thumb.data_url.expect("thumbnail data url");
    assert!(url.starts_with("data:image/jpeg;base64,"));

    // Build a real output via fast mode so compare uses genuine files.
    let _guard = env_guard();
    clear_test_env();
    let rec = Recorded::new(&tools);
    let result = rec.start(opts(&main, "fast"));
    assert_eq!(result["status"], "done", "fast result: {result}");
    let output = result["outputPath"]
        .as_str()
        .expect("output path")
        .to_string();

    let cmp_opts = CompareOptions {
        input_path: Some(main.to_string_lossy().into_owned()),
        output_path: Some(output.clone()),
        target_height: Some(1080),
        info: Some(info.clone()),
        time_sec: None,
        media_type: None,
    };
    let cmp = make_compare(&tools, &cmp_opts);
    assert!(cmp.ok, "compare should succeed: {:?}", cmp.error);
    assert!(cmp.duration_sec.unwrap_or(0.0) > 1.0);
    // Explicit timestamp seek (Compare 2.0)
    let seek_cmp = make_compare(
        &tools,
        &CompareOptions {
            time_sec: Some(2.0),
            ..cmp_opts.clone()
        },
    );
    assert!(seek_cmp.ok);
    assert!((seek_cmp.time_sec.unwrap_or(0.0) - 2.0).abs() < 0.1);
    assert_eq!(cmp.width, Some(1920));
    assert_eq!(cmp.height, Some(1080));
    let before = cmp.before.expect("before");
    let after = cmp.after.expect("after");
    assert!(before.starts_with("data:image/jpeg;base64,"));
    assert!(after.starts_with("data:image/jpeg;base64,"));
    assert_ne!(before, after, "before and after frames must be distinct");
    assert_eq!(cmp.output_path.as_deref(), Some(output.as_str()));

    // Compare must fail clearly when the output is missing or the input is gone.
    let missing_out = CompareOptions {
        output_path: Some(dir.join("nope.mp4").to_string_lossy().into_owned()),
        ..cmp_opts.clone()
    };
    let fail = make_compare(&tools, &missing_out);
    assert!(!fail.ok);
    assert_eq!(fail.error.as_deref(), Some("OUTPUT_NOT_FOUND"));
    let missing_in = CompareOptions {
        input_path: Some(dir.join("nope-in.mp4").to_string_lossy().into_owned()),
        ..cmp_opts.clone()
    };
    assert_eq!(
        make_compare(&tools, &missing_in).error.as_deref(),
        Some("INPUT_NOT_FOUND")
    );

    // Settings persistence and sanitization.
    let cfg = dir.join("config");
    assert_eq!(load_settings(&cfg), Settings::default());
    let saved = save_settings(
        &cfg,
        &json!({ "targetHeight": 1440, "mode": "ai", "aiResource": "light", "quality": "max" }),
    );
    assert_eq!(saved.target_height, 1440);
    assert_eq!(load_settings(&cfg), saved);
    let clean = sanitize(Some(
        &json!({ "targetHeight": 999, "mode": "bogus", "quality": 3 }),
    ));
    assert_eq!(clean, Settings::default());

    // Logging writes JSON lines and rotates at 1 MB.
    let log = cfg.join("app.log");
    log_event(&log, "test:event", &json!({ "value": 42 }));
    let text = fs::read_to_string(&log).unwrap();
    let line: Value = serde_json::from_str(text.trim()).unwrap();
    assert_eq!(line["type"], "test:event");
    assert_eq!(line["value"], 42);
    let big = "x".repeat(700_000);
    for _ in 0..3 {
        log_event(&log, "test:big", &json!({ "blob": big }));
    }
    assert!(
        cfg.join("app.log.old").is_file(),
        "log must rotate to app.log.old"
    );
    assert!(fs::metadata(&log).unwrap().len() < 1_100_000);

    let _ = fs::remove_dir_all(&dir);
}

/* ------------------------------------------------------------------ */
/* Fast mode                                                          */
/* ------------------------------------------------------------------ */

#[test]
fn fast_mode_produces_valid_1080p_and_never_overwrites() {
    let tools = require_tools();
    let _guard = env_guard();
    clear_test_env();
    let dir = work_dir("fast");
    let main = make_main_clip(&tools, &dir);
    let rec = Recorded::new(&tools);

    let result = rec.start(opts(&main, "fast"));
    assert_eq!(result["status"], "done", "result: {result}");
    assert_eq!(result["mode"], "fast");
    assert_eq!(result["outWidth"], 1920);
    assert_eq!(result["outHeight"], 1080);
    let expected = dir.join("Sample Video (تست) 4s_enhanced_1080p.mp4");
    assert_eq!(result["outputPath"], expected.to_string_lossy().as_ref());
    assert!(expected.is_file());

    let data = ffprobe_json(&tools, expected.to_str().unwrap());
    let video = stream_of(&data, "video").expect("video stream");
    let audio = stream_of(&data, "audio").expect("audio stream");
    assert_eq!(video["width"], 1920);
    assert_eq!(video["height"], 1080);
    assert_eq!(video["codec_name"], "h264");
    assert_eq!(video["pix_fmt"], "yuv420p");
    assert_eq!(audio["codec_name"], "aac");
    let duration: f64 = data["format"]["duration"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    assert!((duration - 4.0).abs() < 0.2, "duration {duration}");

    let progress = rec.progress();
    assert!(
        progress.len() >= 2,
        "expected live progress events, got {}",
        progress.len()
    );
    assert!(progress
        .iter()
        .any(|p| p["percent"].as_f64().unwrap_or(0.0) > 0.0));
    assert!(progress.iter().any(|p| p["stage"] == "encode"));
    assert_eq!(rec.dones.lock().unwrap().len(), 1);
    assert_eq!(rec.event_types(), vec!["job:probe".to_string()]);

    // Starting the same input again must not overwrite the first output.
    let second = rec.start(opts(&main, "fast"));
    assert_eq!(second["status"], "done");
    let second_path = second["outputPath"].as_str().unwrap();
    assert_eq!(
        second_path,
        dir.join("Sample Video (تست) 4s_enhanced_1080p (2).mp4")
            .to_string_lossy()
    );
    assert!(expected.is_file() && Path::new(second_path).is_file());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn fast_mode_handles_formats_rotation_and_silent_inputs() {
    let tools = require_tools();
    let _guard = env_guard();
    clear_test_env();
    let dir = work_dir("formats");
    let rec = Recorded::new(&tools);

    // Portrait: short side is width; 720x1280 → 1080x1920.
    let portrait = dir.join("portrait.mp4");
    run_ffmpeg(
        &tools,
        &[
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=720x1280:rate=16:duration=1",
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-pix_fmt",
            "yuv420p",
            "-an",
            portrait.to_str().unwrap(),
        ],
    );
    let r = rec.start(opts(&portrait, "fast"));
    assert_eq!(r["status"], "done", "{r}");
    assert_eq!(
        (r["outWidth"].as_u64(), r["outHeight"].as_u64()),
        (Some(1080), Some(1920))
    );
    let data = ffprobe_json(&tools, r["outputPath"].as_str().unwrap());
    assert_eq!(stream_of(&data, "video").unwrap()["width"], 1080);
    assert!(
        stream_of(&data, "audio").is_none(),
        "silent input must stay silent"
    );

    // Rotated input: 640x360 flagged 90° → display 360x640 → 1080x1920.
    let base = dir.join("base.mp4");
    run_ffmpeg(
        &tools,
        &[
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=640x360:rate=16:duration=1",
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-pix_fmt",
            "yuv420p",
            "-an",
            base.to_str().unwrap(),
        ],
    );
    let rot = dir.join("rot90.mp4");
    run_ffmpeg(
        &tools,
        &[
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-display_rotation",
            "90",
            "-i",
            base.to_str().unwrap(),
            "-c",
            "copy",
            rot.to_str().unwrap(),
        ],
    );
    let info = probe_video(&tools, rot.to_str().unwrap()).unwrap();
    assert_eq!(info.rotation, 90);
    assert_eq!((info.display_width, info.display_height), (360, 640));
    let r = rec.start(opts(&rot, "fast"));
    assert_eq!(r["status"], "done", "{r}");
    assert_eq!(
        (r["outWidth"].as_u64(), r["outHeight"].as_u64()),
        (Some(1080), Some(1920))
    );
    let data = ffprobe_json(&tools, r["outputPath"].as_str().unwrap());
    let video = stream_of(&data, "video").unwrap();
    assert_eq!(video["width"], 1080);
    assert_eq!(video["height"], 1920);

    // WebM VP9 + Opus → MP4 H.264 + AAC (Opus cannot be copied into MP4).
    let webm = dir.join("clip.webm");
    run_ffmpeg(
        &tools,
        &[
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=320x180:rate=16:duration=1",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:duration=1",
            "-c:v",
            "libvpx-vp9",
            "-deadline",
            "realtime",
            "-cpu-used",
            "8",
            "-b:v",
            "300k",
            "-c:a",
            "libopus",
            "-shortest",
            webm.to_str().unwrap(),
        ],
    );
    let r = rec.start(opts(&webm, "fast"));
    assert_eq!(r["status"], "done", "{r}");
    let data = ffprobe_json(&tools, r["outputPath"].as_str().unwrap());
    assert_eq!(stream_of(&data, "video").unwrap()["codec_name"], "h264");
    assert_eq!(
        stream_of(&data, "audio").expect("audio")["codec_name"],
        "aac"
    );
    assert_eq!(stream_of(&data, "video").unwrap()["width"], 1920);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn cancel_during_fast_job_removes_partial_output() {
    let tools = require_tools();
    let _guard = env_guard();
    clear_test_env();
    let dir = work_dir("cancel");
    let main = make_main_clip(&tools, &dir);
    let rec = Recorded::new(&tools);

    let started = rec
        .jobs
        .clone()
        .start(JobOptions {
            input_path: Some(main.to_string_lossy().into_owned()),
            mode: Some("fast".to_string()),
            target_height: Some(2160),
            ai_resource: None,
            quality: Some("max".to_string()),
            ..Default::default()
        })
        .expect("start cancel job");
    thread::sleep(Duration::from_millis(220));
    assert!(rec.jobs.cancel(), "cancel should report an active job");
    let result = started.wait();
    assert_eq!(result["status"], "cancelled", "result: {result}");
    assert!(!rec.jobs.busy());
    thread::sleep(Duration::from_millis(300));
    let partial = dir.join("Sample Video (تست) 4s_enhanced_2160p.mp4");
    assert!(!partial.exists(), "cancelled 4K output must not remain");

    // A new job can start after cancellation.
    let fresh = rec.start(JobOptions {
        mode: Some("fast".to_string()),
        target_height: Some(1080),
        quality: Some("fast".to_string()),
        ..opts(&main, "fast")
    });
    assert_eq!(fresh["status"], "done", "{fresh}");

    let _ = fs::remove_dir_all(&dir);
}

/* ------------------------------------------------------------------ */
/* AI mode                                                            */
/* ------------------------------------------------------------------ */

#[test]
fn ai_resource_profiles_limit_tile_and_threads() {
    let tools = require_tools();
    let _guard = env_guard();
    clear_test_env();
    let dir = work_dir("ai-resource");
    let clip = make_ai_clip(&tools, &dir);
    let rec = Recorded::new(&tools);

    // «خیلی کم»: tile 128 and a single processing thread.
    let mut eco = opts(&clip, "ai");
    eco.ai_resource = Some("eco".to_string());
    let result = rec.start(eco);
    assert_eq!(result["status"], "done", "eco result: {result}");
    assert_eq!(result["aiStats"]["tile"], 128);
    assert_eq!(result["aiStats"]["aiJobs"], "1:1:1");

    // «کم‌مصرف»: tile 192 and reduced threads.
    let mut light = opts(&clip, "ai");
    light.ai_resource = Some("light".to_string());
    let result = rec.start(light);
    assert_eq!(result["status"], "done", "light result: {result}");
    assert_eq!(result["aiStats"]["tile"], 192);
    assert_eq!(result["aiStats"]["aiJobs"], "1:1:2");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn ai_job_reports_stage_order_active_frame_percent_and_stats() {
    let tools = require_tools();
    let _guard = env_guard();
    clear_test_env();
    let dir = work_dir("ai-real");
    let clip = make_ai_clip(&tools, &dir);
    let rec = Recorded::new(&tools);

    let result = rec.start(opts(&clip, "ai"));
    assert_eq!(result["status"], "done", "AI result: {result}");
    assert_eq!(result["mode"], "ai");
    assert_eq!(result["fallback"], false);
    assert_eq!(result["framesProcessed"], 6);
    assert_eq!(
        (result["outWidth"].as_u64(), result["outHeight"].as_u64()),
        (Some(1920), Some(1080))
    );

    let output = result["outputPath"].as_str().unwrap();
    assert_eq!(
        output,
        dir.join("AI Clip_enhanced_1080p.mp4").to_string_lossy()
    );
    let data = ffprobe_json(&tools, output);
    let video = stream_of(&data, "video").unwrap();
    let audio = stream_of(&data, "audio").expect("audio");
    assert_eq!(video["width"], 1920);
    assert_eq!(video["height"], 1080);
    assert_eq!(video["codec_name"], "h264");
    assert_eq!(audio["codec_name"], "aac");
    let frames: u64 = video["nb_frames"]
        .as_str()
        .unwrap_or("0")
        .parse()
        .unwrap_or(0);
    assert_eq!(frames, 6, "nb_frames {frames}");

    let stats = &result["aiStats"];
    assert_eq!(stats["frames"], 6);
    assert!(stats["batches"].as_u64().unwrap_or(0) >= 1);
    assert_eq!(stats["firstBatch"], 24);
    assert_eq!(stats["batchSize"], 240);
    assert_eq!(stats["aiJobs"], "2:2:4");
    assert_eq!(stats["tile"], "auto");
    assert!(stats["timingsMs"]["ai"].as_u64().unwrap_or(0) > 0);
    assert!(stats["timingsMs"]["total"].as_u64().unwrap_or(0) > 0);
    assert!(
        stats["gpuDevices"]
            .as_array()
            .map(|a| !a.is_empty())
            .unwrap_or(false),
        "gpuDevices: {}",
        stats["gpuDevices"]
    );

    // Progress ordering: extract events only before the first ai event, the
    // first ai event is exactly at 5% with 0 frames done, ai frames increase,
    // and encode events come after.
    let progress = rec.progress();
    let first_ai = progress
        .iter()
        .position(|p| p["stage"] == "ai")
        .expect("an ai stage event must be emitted");
    let first_encode = progress
        .iter()
        .position(|p| p["stage"] == "encode")
        .expect("an encode stage event must be emitted");
    assert!(first_ai < first_encode, "ai must come before encode");
    for (idx, p) in progress.iter().enumerate() {
        if idx > first_ai {
            assert_ne!(
                p["stage"], "extract",
                "extract must not appear after ai: {p}"
            );
        }
    }
    assert_eq!(progress[first_ai]["percent"], 5);
    assert_eq!(progress[first_ai]["framesDone"], 0);
    assert_eq!(progress[first_ai]["framesTotal"], 6);
    assert_eq!(progress[first_ai]["activeFramePercent"], 0);
    assert_eq!(progress[first_ai]["mode"], "ai");
    let ai_events: Vec<&Value> = progress[first_ai..first_encode]
        .iter()
        .filter(|p| p["stage"] == "ai")
        .collect();
    assert!(
        ai_events.len() >= 2,
        "expected multiple ai progress events: {ai_events:?}"
    );
    assert!(
        ai_events
            .iter()
            .any(|p| p["framesDone"].as_u64().unwrap_or(0) > 0),
        "framesDone must increase during ai: {ai_events:?}"
    );
    for p in &ai_events {
        let pct = p["percent"].as_f64().unwrap();
        assert!((5.0..=90.0).contains(&pct), "ai percent out of range: {p}");
    }
    let ai_percents: Vec<f64> = ai_events
        .iter()
        .map(|p| p["percent"].as_f64().unwrap())
        .collect();
    assert!(
        ai_percents.windows(2).all(|w| w[0] <= w[1] + 0.001),
        "ai percent should not move backwards: {ai_percents:?}"
    );

    let events = rec.event_types();
    for required in ["job:probe", "ai:device", "ai:batch", "ai:stats"] {
        assert!(
            events.iter().any(|e| e == required),
            "missing event {required}: {events:?}"
        );
    }
    assert!(
        rec.notices().is_empty(),
        "successful AI job must not emit a fallback notice"
    );
    assert_eq!(rec.dones.lock().unwrap().len(), 1);

    let _ = fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn ai_progress_emits_active_frame_percent_before_first_completed_frame() {
    let tools = require_tools();
    let _guard = env_guard();
    clear_test_env();
    let dir = work_dir("ai-order");
    let clip = make_ai_clip(&tools, &dir);

    // Deterministic wrapper around the real Real-ESRGAN binary: it prints a
    // fake Vulkan GPU banner and progress percentages with short pauses before
    // delegating to the real binary. This proves the job manager emits
    // `activeFramePercent > 0` before `framesDone` increases and never reverts
    // to `extract` after the `ai` stage starts.
    let wrapper_dir = dir.join("tools");
    fs::create_dir_all(wrapper_dir.join("models")).unwrap();
    std::os::unix::fs::symlink(tools.join("ffmpeg"), wrapper_dir.join("ffmpeg")).unwrap();
    std::os::unix::fs::symlink(tools.join("ffprobe"), wrapper_dir.join("ffprobe")).unwrap();
    let real_models = tools.join("models");
    for entry in fs::read_dir(&real_models).unwrap() {
        let entry = entry.unwrap();
        let dest = wrapper_dir.join("models").join(entry.file_name());
        std::os::unix::fs::symlink(entry.path(), dest).unwrap();
    }
    let real_bin = tools.join("realesrgan-ncnn-vulkan");
    let script = format!(
        "#!/bin/sh\n\
         echo '[0 Test Vulkan GPU] queueC=1[0]' >&2\n\
         printf '0.00%%\\r' >&2\n\
         sleep 0.15\n\
         printf '12.50%%\\r' >&2\n\
         sleep 0.45\n\
         printf '50.00%%\\r' >&2\n\
         sleep 0.45\n\
         printf '100.00%%\\r' >&2\n\
         exec '{}' \"$@\"\n",
        real_bin.display()
    );
    let wrapper = wrapper_dir.join("realesrgan-ncnn-vulkan");
    fs::write(&wrapper, script).unwrap();
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = fs::metadata(&wrapper).unwrap().permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&wrapper, perms).unwrap();
    }

    let rec = Recorded::new(&wrapper_dir);
    let result = rec.start(opts(&clip, "ai"));
    assert_eq!(result["status"], "done", "wrapped AI result: {result}");
    assert_eq!(result["framesProcessed"], 6);
    let stats = &result["aiStats"];
    assert_eq!(
        stats["gpuDevices"][0], "Test Vulkan GPU",
        "gpuDevices: {stats}"
    );

    let progress = rec.progress();
    let first_ai = progress
        .iter()
        .position(|p| p["stage"] == "ai")
        .expect("ai stage");
    let first_encode = progress
        .iter()
        .position(|p| p["stage"] == "encode")
        .expect("encode stage");
    assert_eq!(progress[first_ai]["percent"], 5);
    assert_eq!(progress[first_ai]["framesDone"], 0);

    let active_idx = progress
        .iter()
        .enumerate()
        .skip(first_ai + 1)
        .take_while(|(idx, _)| *idx < first_encode)
        .find(|(_, p)| p["stage"] == "ai" && p["activeFramePercent"].as_f64().unwrap_or(0.0) > 0.0)
        .map(|(idx, _)| idx)
        .expect("an ai event with activeFramePercent > 0 must be emitted");
    let active = &progress[active_idx];
    assert_eq!(
        active["framesDone"], 0,
        "active frame percent must be visible before the first completed frame: {active}"
    );
    assert!(
        active["percent"].as_f64().unwrap() > 5.0,
        "estimated percent should move with active frame: {active}"
    );
    let progressed_idx = progress
        .iter()
        .enumerate()
        .skip(first_ai + 1)
        .take_while(|(idx, _)| *idx < first_encode)
        .find(|(_, p)| p["stage"] == "ai" && p["framesDone"].as_u64().unwrap_or(0) > 0)
        .map(|(idx, _)| idx)
        .expect("framesDone must increase");
    assert!(active_idx < progressed_idx);
    for (idx, p) in progress.iter().enumerate() {
        if idx > first_ai {
            assert_ne!(
                p["stage"], "extract",
                "extract after ai at index {idx}: {p}"
            );
        }
    }
    // Batch completion resets the active percentage and reports real frames.
    let batch_done = progress[first_ai..first_encode]
        .iter()
        .find(|p| p["stage"] == "ai" && p["framesDone"] == 6)
        .expect("final framesDone=6 event");
    assert_eq!(batch_done["activeFramePercent"], 0.0);
    assert_eq!(batch_done["framesTotal"], 6);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn ai_failure_falls_back_to_fast_mode_with_notice() {
    let tools = require_tools();
    let _guard = env_guard();
    clear_test_env();
    let dir = work_dir("ai-fallback");
    let clip = make_ai_clip(&tools, &dir);
    std::env::set_var("UPS_FORCE_AI_FAIL", "1");
    let rec = Recorded::new(&tools);
    std::env::remove_var("UPS_FORCE_AI_FAIL");

    let result = rec.start(opts(&clip, "ai"));
    assert_eq!(result["status"], "done", "fallback result: {result}");
    assert_eq!(result["mode"], "fast");
    assert_eq!(result["fallback"], true);
    assert!(
        result.get("aiStats").is_none(),
        "fallback output has no AI stats"
    );
    let output = result["outputPath"].as_str().unwrap();
    assert!(Path::new(output).is_file());
    let data = ffprobe_json(&tools, output);
    assert_eq!(stream_of(&data, "video").unwrap()["width"], 1920);

    let notices = rec.notices();
    assert!(
        notices.iter().any(|n| n["type"] == "ai_fallback"),
        "expected ai_fallback notice: {notices:?}"
    );
    let progress = rec.progress();
    assert!(
        progress
            .iter()
            .any(|p| { p["stage"] == "encode" && p["mode"] == "fast" && p["fallback"] == true }),
        "expected fast fallback progress: {progress:?}"
    );
    // The forced failure happens before AI starts, so no ai stage may appear.
    assert!(progress.iter().all(|p| p["stage"] != "ai"));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn detect_hardware_probes_vulkan_and_encoders_cleanly() {
    let tools = require_tools();
    let caps = upscale_core::detect_hardware(&tools);
    assert_eq!(caps.preferred_encoder, caps.hw_encoders.first().copied());
    if caps.has_hardware_gpu {
        assert!(!caps.is_software_gpu);
        assert!(caps.primary_gpu.is_some());
    }
}

#[test]
fn fast_mode_trim_produces_clipped_duration_and_reports_encoder() {
    let tools = require_tools();
    let _guard = env_guard();
    clear_test_env();
    let dir = work_dir("trim");
    let main = make_main_clip(&tools, &dir);
    let rec = Recorded::new(&tools);

    let mut job_opts = opts(&main, "fast");
    job_opts.trim_start_sec = Some(1.0);
    job_opts.trim_end_sec = Some(2.5);
    job_opts.hw_encode = Some(false);
    let result = rec.start(job_opts);
    assert_eq!(result["status"], "done", "trim result: {result}");
    assert_eq!(result["encoderUsed"], "libx264");
    let output = result["outputPath"].as_str().unwrap();
    let probed = probe_video(&tools, output).expect("probe trimmed output");
    assert!(
        (1.1..=2.0).contains(&probed.duration_sec),
        "expected ~1.5s trimmed duration, got {}",
        probed.duration_sec
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn fast_mode_h265_codec_produces_valid_hevc_output() {
    let tools = require_tools();
    let _guard = env_guard();
    clear_test_env();
    let dir = work_dir("h265");
    let clip = make_ai_clip(&tools, &dir);
    let rec = Recorded::new(&tools);

    let mut job_opts = opts(&clip, "fast");
    job_opts.codec = Some("h265".into());
    job_opts.hw_encode = Some(false);
    let result = rec.start(job_opts);
    assert_eq!(result["status"], "done", "h265 result: {result}");
    assert_eq!(result["codec"], "h265");
    assert_eq!(result["encoderUsed"], "libx265");
    let output = result["outputPath"].as_str().unwrap();
    let probed = probe_video(&tools, output).expect("probe h265 output");
    assert_eq!(probed.video_codec, "hevc");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn smart_middle_mode_produces_valid_1080p_output() {
    let tools = require_tools();
    let _guard = env_guard();
    clear_test_env();
    let dir = work_dir("smart-mode");
    let clip = make_ai_clip(&tools, &dir);
    let rec = Recorded::new(&tools);

    let mut job_opts = opts(&clip, "smart");
    job_opts.hw_encode = Some(false);
    let result = rec.start(job_opts);
    assert_eq!(result["status"], "done", "smart result: {result}");
    assert_eq!(result["mode"], "smart");
    assert_eq!(result["outWidth"], 1920);
    assert_eq!(result["outHeight"], 1080);
    let output = result["outputPath"].as_str().unwrap();
    assert!(Path::new(output).is_file());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn still_image_upscaling_fast_smart_ai_and_compare() {
    let tools = require_tools();
    let _guard = env_guard();
    clear_test_env();
    let dir = work_dir("image-upscale");
    let photo = dir.join("sample.jpg");
    run_ffmpeg(
        &tools,
        &[
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=160x120:duration=0.1",
            "-frames:v",
            "1",
            "-q:v",
            "5",
            photo.to_str().unwrap(),
        ],
    );

    let info = upscale_core::probe_image(&tools, photo.to_str().unwrap()).expect("probe_image");
    assert_eq!((info.width, info.height), (160, 120));
    assert_eq!(info.format, "JPEG");

    let rec = Recorded::new(&tools);

    // 1. Fast 2x PNG
    let r_fast = rec.start(JobOptions {
        input_path: Some(photo.to_string_lossy().into_owned()),
        media_type: Some("image".into()),
        mode: Some("fast".into()),
        image_scale: Some(2),
        image_format: Some("png".into()),
        ..Default::default()
    });
    assert_eq!(r_fast["status"], "done", "fast image: {r_fast}");
    assert_eq!(r_fast["mediaType"], "image");
    assert_eq!(
        (r_fast["outWidth"].as_u64(), r_fast["outHeight"].as_u64()),
        (Some(320), Some(240))
    );

    // 2. Smart 4x JPG
    let r_smart = rec.start(JobOptions {
        input_path: Some(photo.to_string_lossy().into_owned()),
        media_type: Some("image".into()),
        mode: Some("smart".into()),
        image_scale: Some(4),
        image_format: Some("jpg".into()),
        ..Default::default()
    });
    assert_eq!(r_smart["status"], "done", "smart image: {r_smart}");
    assert_eq!(
        (r_smart["outWidth"].as_u64(), r_smart["outHeight"].as_u64()),
        (Some(640), Some(480))
    );
    let smart_out = r_smart["outputPath"].as_str().unwrap();
    let probed_smart = upscale_core::probe_image(&tools, smart_out).expect("probe smart output");
    assert_eq!((probed_smart.width, probed_smart.height), (640, 480));

    // 3. Real-ESRGAN AI 2x PNG
    let r_ai = rec.start(JobOptions {
        input_path: Some(photo.to_string_lossy().into_owned()),
        media_type: Some("image".into()),
        mode: Some("ai".into()),
        image_scale: Some(2),
        image_format: Some("png".into()),
        ..Default::default()
    });
    assert_eq!(r_ai["status"], "done", "ai image: {r_ai}");
    assert_eq!(
        (r_ai["outWidth"].as_u64(), r_ai["outHeight"].as_u64()),
        (Some(320), Some(240))
    );

    // 4. Image Before/After compare + thumbnail
    let thumb = upscale_core::make_image_thumbnail(&tools, photo.to_str().unwrap());
    assert!(
        thumb.ok
            && thumb
                .data_url
                .unwrap()
                .starts_with("data:image/jpeg;base64,")
    );
    let cmp = upscale_core::make_image_compare(&tools, photo.to_str().unwrap(), smart_out);
    assert!(cmp.ok, "image compare failed: {:?}", cmp.error);
    assert_eq!((cmp.width, cmp.height), (Some(640), Some(480)));
    assert!(cmp.before.unwrap().starts_with("data:image/jpeg;base64,"));
    assert!(cmp.after.unwrap().starts_with("data:image/jpeg;base64,"));

    let _ = fs::remove_dir_all(&dir);
}
