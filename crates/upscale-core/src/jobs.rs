//! Job manager: runs one processing job at a time in fast or AI mode.
//!
//! * **Fast mode** runs a single ffmpeg command with the v2 filter chain and
//!   x264 encoding, with live progress parsed from `-progress pipe:1`.
//! * **AI mode** extracts lossless PNG frames in a background thread while
//!   Real-ESRGAN processes them in batches (small first batch, large later
//!   batches), then encodes the upscaled frames with the original audio.
//!   An `AI_FAILED` error automatically falls back to fast mode.
//!
//! Phase 3 progress fixes live here:
//! * an `ai` stage event at 5% is emitted right before the first batch starts,
//!   and the extraction thread never emits `extract` events after that;
//! * realesrgan stderr percentages are parsed live and emitted (throttled)
//!   as `activeFramePercent`, with the estimated overall percent capped at 90.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::error::{CoreError, CoreResult};
use crate::filters::{
    ai_batch_limit, ai_resource_plan, build_ai_encode_filter, build_fast_filter, build_output_name,
    build_smart_filter, choose_audio_strategy, choose_encode_settings, clamp_percent,
    etas_from_speed, extract_ai_progress_updates, extract_progress_updates, normalize_ai_jobs,
    normalize_ai_tile, normalize_target_height, normalize_trim, parse_ai_gpu_lines,
    parse_ai_resource, percent_from_time, AiResource, EncodeSettings, TrimRange, VideoCodec,
    AI_FIRST_BATCH, AI_JOBS_DEFAULT,
};
use crate::hardware::{probe_hw_encoders, HwEncoder};
use crate::images::{
    build_image_filter, build_image_output_name, compute_image_output_size, is_image_path,
    normalize_image_scale, probe_image, ImageFormat, ImageInfo,
};
use crate::models::resolve_ai_model;
use crate::paths::{make_temp_dir, remove_dir_with_retry};
use crate::probe::{probe_video, VideoInfo};
use crate::process::{lock, run_streaming, JobShared, PipedChild, StreamOpts};
use crate::tools::tool_path;

/// Reason `start` returned no job: another job is already running.
pub const ERR_BUSY: &str = "BUSY";

/// Options sent by the renderer when starting a job.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JobOptions {
    /// Input video path (required).
    pub input_path: Option<String>,
    /// `"ai"` selects Real-ESRGAN; anything else selects fast mode.
    pub mode: Option<String>,
    /// Target short-side resolution (1080, 1440 or 2160; default 1080).
    pub target_height: Option<u32>,
    /// AI resource profile (`auto`, `light` or `eco`); anything else is `auto`.
    pub ai_resource: Option<String>,
    /// Optional AI model id (e.g. `realesr-animevideov3` or a custom NCNN model).
    pub ai_model: Option<String>,
    /// Output quality preset (`max`, `balanced`, `fast`).
    pub quality: Option<String>,
    /// Output video codec (`h264`, `h265`, `av1`; default `h264`).
    pub codec: Option<String>,
    /// Preserve subtitles and chapters when present (default true).
    pub preserve_streams: Option<bool>,
    /// Use verified hardware video encoding (NVENC/QSV/AMF/VAAPI) when available (default true).
    pub hw_encode: Option<bool>,
    /// Optional clip start time in seconds.
    pub trim_start_sec: Option<f64>,
    /// Optional clip end time in seconds.
    pub trim_end_sec: Option<f64>,
    /// Optional media type (`"video"` or `"image"`). Auto-detected from extension when omitted.
    pub media_type: Option<String>,
    /// Still-image upscale factor (`2` or `4`; default `2`).
    pub image_scale: Option<u32>,
    /// Still-image output format (`"png"`, `"jpg"`, `"webp"`; default `"png"`).
    pub image_format: Option<String>,
}

impl JobOptions {
    /// Returns true when this job targets a still image.
    pub fn is_image(&self) -> bool {
        if let Some(kind) = self.media_type.as_deref() {
            return kind.eq_ignore_ascii_case("image");
        }
        self.input_path
            .as_deref()
            .map(|p| is_image_path(Path::new(p)))
            .unwrap_or(false)
    }

    /// Normalized mode string (`"ai"`, `"smart"`, or `"fast"`).
    pub fn normalized_mode(&self) -> &'static str {
        match self.mode.as_deref() {
            Some("ai") => "ai",
            Some("smart") => "smart",
            _ => "fast",
        }
    }

    /// Normalized AI resource profile.
    pub fn normalized_ai_resource(&self) -> AiResource {
        parse_ai_resource(self.ai_resource.as_deref())
    }

    /// Normalized target short-side resolution.
    pub fn normalized_target_height(&self) -> u32 {
        normalize_target_height(self.target_height)
    }
}

/// Per-stage timings in milliseconds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiTimings {
    /// Frame extraction duration (measured until extraction finishes).
    pub extract: u64,
    /// Batched Real-ESRGAN processing duration.
    pub ai: u64,
    /// Final H.264 encode duration.
    pub encode: u64,
    /// Whole job duration.
    pub total: u64,
}

/// Diagnostics recorded for AI jobs in `ai:stats`, `job:done` and the result.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiStats {
    /// Frames processed by Real-ESRGAN.
    pub frames: u32,
    /// Number of batches run.
    pub batches: u32,
    /// First batch size cap.
    pub first_batch: u32,
    /// Later batch size cap.
    pub batch_size: u32,
    /// `load:proc:save` thread specification.
    pub ai_jobs: String,
    /// Tile size or `"auto"`.
    pub tile: Value,
    /// Vulkan device names parsed from realesrgan stderr.
    pub gpu_devices: Vec<String>,
    /// Stage timings.
    pub timings_ms: AiTimings,
    /// AI frames per second over the batch loop.
    pub ai_fps: Option<f64>,
}

/// Successful job outcome serialized to the renderer as `job:done`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JobOutcome {
    /// Job identifier.
    pub job_id: u64,
    /// Always `"done"`.
    pub status: &'static str,
    /// `"video"` or `"image"`.
    pub media_type: &'static str,
    /// Path of the final output file.
    pub output_path: String,
    /// Encoded output width.
    pub out_width: u32,
    /// Encoded output height.
    pub out_height: u32,
    /// Output file size in bytes.
    pub size_bytes: u64,
    /// Whole job duration in milliseconds.
    pub elapsed_ms: u64,
    /// `"fast"` or `"ai"`.
    pub mode: &'static str,
    /// Sanitized target short side.
    pub target_height: u32,
    /// Sanitized quality preset.
    pub quality: &'static str,
    /// True when AI failed and fast mode produced the output instead.
    pub fallback: bool,
    /// Output codec family (`"h264"`, `"h265"`, or `"av1"`).
    pub codec: &'static str,
    /// Video encoder actually used (e.g. `"libx264"`, `"libx265"`, `"h264_nvenc"`).
    pub encoder_used: String,
    /// Number of frames processed in AI mode.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frames_processed: Option<u32>,
    /// AI diagnostics for successful AI jobs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ai_stats: Option<AiStats>,
}

/// Callback for `job:progress` payloads.
pub type ProgressFn = Arc<dyn Fn(Value) + Send + Sync>;
/// Callback for `job:notice` payloads.
pub type NoticeFn = Arc<dyn Fn(Value) + Send + Sync>;
/// Callback for diagnostic events `(type, data)` appended to `app.log`.
pub type EventFn = Arc<dyn Fn(&str, &Value) + Send + Sync>;
/// Callback for the final `job:done` payload.
pub type DoneFn = Arc<dyn Fn(Value) + Send + Sync>;

/// Persian user-facing error message for a stable error code.
pub fn human_error(code: &str) -> &'static str {
    match code {
        "NOT_FOUND" => "فایل انتخاب‌شده پیدا نشد یا قابل دسترسی نیست.",
        "NO_VIDEO" => "این فایل شامل هیچ جریان ویدیویی نیست.",
        "NO_IMAGE" => "این فایل یک تصویر معتبر نیست یا قابل خواندن نیست.",
        "PROBE_FAILED" => "اطلاعات ویدیو خوانده نشد؛ ممکن است فایل خراب یا پشتیبانی‌نشده باشد.",
        "ENCODE_FAILED" => "پردازش ویدیو با خطا مواجه شد. مطمئن شوید فضای کافی دیسک وجود دارد.",
        "SPAWN_FAILED" => "ابزار پردازش اجرا نشد. ممکن است فایل‌های برنامه ناقص باشند.",
        "INVALID_INPUT" => "درخواست نامعتبر است.",
        _ => "خطای غیرمنتظره‌ای رخ داد. دوباره تلاش کنید.",
    }
}

#[derive(Default)]
struct ManagerInner {
    current: Option<Arc<ActiveJob>>,
    seq: u64,
}

/// Completion state of a running job, shared with callers that wait for it.
#[derive(Default)]
struct Completion {
    done: Mutex<Option<Value>>,
    cv: Condvar,
}

impl Completion {
    fn signal(&self, value: Value) {
        let mut guard = lock(&self.done);
        if guard.is_none() {
            *guard = Some(value);
        }
        drop(guard);
        self.cv.notify_all();
    }

    fn wait(&self) -> Value {
        let mut guard = lock(&self.done);
        loop {
            if let Some(value) = guard.as_ref() {
                return value.clone();
            }
            guard = self
                .cv
                .wait(guard)
                .unwrap_or_else(|poison| poison.into_inner());
        }
    }
}

/// A single in-flight job.
pub struct ActiveJob {
    id: u64,
    started: Instant,
    shared: Arc<JobShared>,
    completion: Arc<Completion>,
}

/// Handle returned by [`JobManager::start`].
pub struct StartedJob {
    job: Arc<ActiveJob>,
}

impl StartedJob {
    /// Job identifier sent to the renderer.
    pub fn job_id(&self) -> u64 {
        self.job.id
    }

    /// Blocks until the job finishes (result delivered to callback first) and
    /// returns the final `job:done` payload.
    pub fn wait(&self) -> Value {
        self.job.completion.wait()
    }
}

/// Parameters derived from the environment when a manager is created.
#[derive(Debug, Clone)]
struct AiConfig {
    batch_size: u32,
    ai_jobs: String,
    tile: Option<u32>,
    force_ai_fail: bool,
}

impl AiConfig {
    fn from_env() -> Self {
        let batch_size = std::env::var("UPS_AI_BATCH")
            .ok()
            .and_then(|v| v.trim().parse::<u32>().ok())
            .filter(|v| *v > 0)
            .unwrap_or(240)
            .max(1);
        let ai_jobs = normalize_ai_jobs(
            std::env::var("UPS_AI_JOBS").ok().as_deref(),
            AI_JOBS_DEFAULT,
        );
        let tile = normalize_ai_tile(std::env::var("UPS_AI_TILE").ok().as_deref());
        let force_ai_fail = std::env::var("UPS_FORCE_AI_FAIL").ok().as_deref() == Some("1");
        Self {
            batch_size,
            ai_jobs,
            tile,
            force_ai_fail,
        }
    }
}

/// Runs and tracks one processing job at a time.
pub struct JobManager {
    tools_dir: PathBuf,
    emit_progress: ProgressFn,
    emit_notice: NoticeFn,
    on_event: EventFn,
    on_done: DoneFn,
    ai: AiConfig,
    /// Cached preferred hardware encoder (`None` = not probed yet).
    hw_encoder_cache: Mutex<Option<Option<HwEncoder>>>,
    /// Optional user-writable models directory (`<user_data_dir>/models`).
    user_models_dir: Mutex<Option<PathBuf>>,
    inner: Mutex<ManagerInner>,
}

impl JobManager {
    /// Creates a manager for the given tools directory with event callbacks.
    pub fn new(
        tools_dir: PathBuf,
        emit_progress: ProgressFn,
        emit_notice: NoticeFn,
        on_event: EventFn,
        on_done: DoneFn,
    ) -> Self {
        Self {
            tools_dir,
            emit_progress,
            emit_notice,
            on_event,
            on_done,
            ai: AiConfig::from_env(),
            hw_encoder_cache: Mutex::new(None),
            user_models_dir: Mutex::new(None),
            inner: Mutex::new(ManagerInner::default()),
        }
    }

    /// Injects a pre-detected preferred hardware encoder so jobs don't re-probe.
    pub fn set_preferred_hw_encoder(&self, encoder: Option<HwEncoder>) {
        *lock(&self.hw_encoder_cache) = Some(encoder);
    }

    /// Configures an extra user-writable directory scanned for custom NCNN AI models.
    pub fn set_user_models_dir(&self, dir: PathBuf) {
        *lock(&self.user_models_dir) = Some(dir);
    }

    fn resolve_hw_encoder(&self, allow_hw: bool) -> Option<HwEncoder> {
        if !allow_hw {
            return None;
        }
        if let Some(cached) = *lock(&self.hw_encoder_cache) {
            return cached;
        }
        let detected = probe_hw_encoders(&self.tools_dir).into_iter().next();
        *lock(&self.hw_encoder_cache) = Some(detected);
        detected
    }

    /// Returns true when a job is currently running.
    pub fn busy(&self) -> bool {
        lock(&self.inner).current.is_some()
    }

    /// Starts a job, or returns `None` when one is already running.
    pub fn start(self: &Arc<Self>, options: JobOptions) -> Option<StartedJob> {
        let job = {
            let mut guard = lock(&self.inner);
            if guard.current.is_some() {
                return None;
            }
            guard.seq += 1;
            let id = guard.seq;
            let job = Arc::new(ActiveJob {
                id,
                started: Instant::now(),
                shared: Arc::new(JobShared::new()),
                completion: Arc::new(Completion::default()),
            });
            guard.current = Some(Arc::clone(&job));
            job
        };
        let manager = Arc::clone(self);
        let worker_job = Arc::clone(&job);
        thread::spawn(move || {
            let result = manager.run_job(&worker_job, options);
            {
                let mut guard = lock(&manager.inner);
                if guard
                    .current
                    .as_ref()
                    .map(|j| j.id == worker_job.id)
                    .unwrap_or(false)
                {
                    guard.current = None;
                }
            }
            worker_job.completion.signal(result.clone());
            manager.call_done(result);
        });
        Some(StartedJob { job })
    }

    /// Requests cancellation of the current job; returns false when idle.
    pub fn cancel(&self) -> bool {
        let job = lock(&self.inner).current.clone();
        match job {
            Some(job) => {
                job.shared.cancel();
                true
            }
            None => false,
        }
    }

    /// Cancels the current job and blocks until its cleanup has finished.
    pub fn cancel_and_wait(&self) -> Option<Value> {
        let job = lock(&self.inner).current.clone()?;
        job.shared.cancel();
        Some(job.completion.wait())
    }

    fn progress(&self, payload: Value) {
        let cb = &self.emit_progress;
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| cb(payload)));
    }

    fn notice(&self, payload: Value) {
        let cb = &self.emit_notice;
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| cb(payload)));
    }

    fn event(&self, event_type: &str, data: &Value) {
        let cb = &self.on_event;
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| cb(event_type, data)));
    }

    fn call_done(&self, payload: Value) {
        let cb = &self.on_done;
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| cb(payload)));
    }

    fn run_job(&self, job: &Arc<ActiveJob>, options: JobOptions) -> Value {
        let outcome = self.run_inner(job, &options);
        job.shared.kill_all();
        match outcome {
            Ok(done) => serde_json::to_value(&done).unwrap_or_else(|_| {
                json!({
                    "jobId": job.id,
                    "status": "error",
                    "errorCode": "ERROR",
                    "error": human_error("ERROR"),
                    "detail": "",
                })
            }),
            Err(err) if err.is_cancelled() => json!({
                "jobId": job.id,
                "status": "cancelled",
            }),
            Err(err) => {
                let raw = if err.detail.is_empty() {
                    err.code.to_string()
                } else {
                    err.detail.clone()
                };
                let detail: String = raw.chars().take(500).collect();
                json!({
                    "jobId": job.id,
                    "status": "error",
                    "errorCode": err.code,
                    "error": human_error(err.code),
                    "detail": detail,
                })
            }
        }
    }

    fn run_inner(&self, job: &Arc<ActiveJob>, options: &JobOptions) -> CoreResult<JobOutcome> {
        let input_path = options
            .input_path
            .as_deref()
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .ok_or_else(|| CoreError::new("INVALID_INPUT", ""))?;
        if options.is_image() {
            return self.run_image_job(job, options, input_path);
        }
        let info = probe_video(&self.tools_dir, &input_path)?;
        if job.shared.is_cancelled() {
            return Err(CoreError::cancelled());
        }
        self.event(
            "job:probe",
            &json!({
                "jobId": job.id,
                "name": info.name,
                "sizeBytes": info.size_bytes,
                "durationSec": info.duration_sec,
                "width": info.width,
                "height": info.height,
                "displayWidth": info.display_width,
                "displayHeight": info.display_height,
                "rotation": info.rotation,
                "fps": info.fps,
                "frameCountEstimate": info.frame_count_estimate,
                "videoCodec": info.video_codec,
                "pixFmt": info.pix_fmt,
                "audioCodec": info.audio_codec,
            }),
        );

        let mode = options.normalized_mode();
        let target_height = options.normalized_target_height();
        let ai_resource = options.normalized_ai_resource();
        let (ai_tile, ai_jobs) = ai_resource_plan(ai_resource, self.ai.tile, &self.ai.ai_jobs);
        let quality = options.quality.clone();
        let codec = VideoCodec::parse(options.codec.as_deref());
        let preserve_streams = options.preserve_streams.unwrap_or(true);
        let ai_model = options.ai_model.clone();
        let trim = normalize_trim(
            options.trim_start_sec,
            options.trim_end_sec,
            info.duration_sec,
        );
        // Hardware encoders are verified for H.264; for H.265/AV1 we only use HW if
        // the encoder is available, and fast mode retries software automatically on failure.
        let hw_encoder = if codec == VideoCodec::H264 {
            self.resolve_hw_encoder(options.hw_encode.unwrap_or(true))
        } else {
            None
        };

        self.progress(json!({
            "jobId": job.id,
            "percent": 0,
            "stage": if mode == "ai" { "extract" } else { "encode" },
            "speed": null,
            "etaSeconds": null,
            "mode": mode,
        }));

        let ctx = JobContext {
            job_id: job.id,
            started: job.started,
            shared: Arc::clone(&job.shared),
            input_path,
            info,
            target_height,
            quality,
            codec,
            preserve_streams,
            ai_resource,
            ai_model,
            ai_tile,
            ai_jobs,
            trim,
            hw_encoder,
        };

        let outcome = if mode == "ai" {
            match self.run_ai(&ctx) {
                Ok(result) => result,
                Err(err) if err.is_cancelled() => return Err(err),
                Err(err) if err.code == "AI_FAILED" => {
                    let detail = if err.detail.is_empty() {
                        err.code.to_string()
                    } else {
                        err.detail.clone()
                    };
                    self.notice(json!({ "type": "ai_fallback", "detail": detail }));
                    self.progress(json!({
                        "jobId": job.id,
                        "percent": 0,
                        "stage": "encode",
                        "speed": null,
                        "etaSeconds": null,
                        "mode": "fast",
                        "fallback": true,
                    }));
                    self.run_fast(&ctx, false, true)?
                }
                Err(err) => return Err(err),
            }
        } else if mode == "smart" {
            self.run_fast(&ctx, true, false)?
        } else {
            self.run_fast(&ctx, false, false)?
        };

        if job.shared.is_cancelled() {
            let _ = fs::remove_file(&outcome.output_path);
            return Err(CoreError::cancelled());
        }
        Ok(outcome)
    }

    /* ---------------------------------------------------------------- */
    /* Fast mode                                                        */
    /* ---------------------------------------------------------------- */

    fn run_fast(&self, ctx: &JobContext, smart: bool, fallback: bool) -> CoreResult<JobOutcome> {
        if ctx.shared.is_cancelled() {
            return Err(CoreError::cancelled());
        }
        let mode_str = if smart { "smart" } else { "fast" };
        let enc = choose_encode_settings(ctx.quality.as_deref());
        let audio = if ctx.trim.is_some() && ctx.info.has_audio {
            // Re-encode audio when trimming to avoid keyframe cut drift.
            choose_audio_strategy(Some("pcm"))
        } else {
            choose_audio_strategy(ctx.info.audio_codec.as_deref())
        };
        let out = if smart {
            build_smart_filter(
                ctx.info.width,
                ctx.info.height,
                &ctx.info.sar,
                f64::from(ctx.info.rotation),
                ctx.target_height,
            )?
        } else {
            build_fast_filter(
                ctx.info.width,
                ctx.info.height,
                &ctx.info.sar,
                f64::from(ctx.info.rotation),
                ctx.target_height,
            )?
        };
        let out_path = build_output_name(Path::new(&ctx.input_path), ctx.target_height, |p| {
            p.exists()
        });
        let out_path_str = out_path.to_string_lossy().into_owned();
        let effective_duration = ctx
            .trim
            .map(|t| t.duration_sec)
            .unwrap_or(ctx.info.duration_sec);
        let duration_us = (effective_duration * 1e6).round().max(1.0);

        let ffmpeg = tool_path(&self.tools_dir, "ffmpeg");
        let run_encode = |hw: Option<HwEncoder>, map_subs: bool| {
            let (codec_label, args) = build_fast_ffmpeg_args(
                ctx,
                &out.filter,
                enc,
                &audio.args,
                &out_path_str,
                hw,
                map_subs,
            );
            let mut buf = String::new();
            let mut on_stdout = |chunk: &str| {
                buf.push_str(chunk);
                let parsed = extract_progress_updates(&buf);
                buf = parsed.rest;
                for update in parsed.updates {
                    let percent = if update.done {
                        100.0
                    } else {
                        percent_from_time(update.time_us, duration_us)
                    };
                    let eta = etas_from_speed(update.time_us, duration_us, update.speed);
                    self.progress(json!({
                        "jobId": ctx.job_id,
                        "percent": clamp_percent(percent),
                        "stage": "encode",
                        "speed": update.speed,
                        "etaSeconds": eta,
                        "mode": mode_str,
                    }));
                }
            };
            let res = run_streaming(
                &ffmpeg,
                &args,
                &ctx.shared,
                StreamOpts {
                    on_stdout: Some(&mut on_stdout),
                    ..Default::default()
                },
            );
            (codec_label, res)
        };

        let (mut encoder_used, mut res) = run_encode(ctx.hw_encoder, ctx.preserve_streams);
        if !ctx.shared.is_cancelled() && (res.code != 0 || !out_path.is_file()) {
            if ctx.hw_encoder.is_some() {
                let _ = fs::remove_file(&out_path);
                self.event(
                    "encode:hw-fallback",
                    &json!({
                        "jobId": ctx.job_id,
                        "failedEncoder": encoder_used,
                        "detail": res.stderr.trim().chars().take(300).collect::<String>(),
                    }),
                );
                let retry = run_encode(None, ctx.preserve_streams);
                encoder_used = retry.0;
                res = retry.1;
            }
            if !ctx.shared.is_cancelled()
                && (res.code != 0 || !out_path.is_file())
                && ctx.preserve_streams
            {
                // Bitmap subtitles (e.g. PGS/VobSub) cannot be transcoded to MP4 mov_text;
                // retry cleanly without subtitle mapping.
                let _ = fs::remove_file(&out_path);
                let retry = run_encode(None, false);
                encoder_used = retry.0;
                res = retry.1;
            }
        }

        if ctx.shared.is_cancelled() {
            let _ = fs::remove_file(&out_path);
            return Err(CoreError::cancelled());
        }
        if res.code != 0 || !out_path.is_file() {
            let _ = fs::remove_file(&out_path);
            return Err(CoreError::new("ENCODE_FAILED", res.stderr.trim()));
        }
        let size_bytes = fs::metadata(&out_path).map(|m| m.len()).unwrap_or(0);
        Ok(JobOutcome {
            job_id: ctx.job_id,
            status: "done",
            media_type: "video",
            output_path: out_path_str,
            out_width: out.out_width,
            out_height: out.out_height,
            size_bytes,
            elapsed_ms: ctx.started.elapsed().as_millis() as u64,
            mode: mode_str,
            target_height: ctx.target_height,
            quality: enc.quality.as_str(),
            fallback,
            codec: ctx.codec.as_str(),
            encoder_used,
            frames_processed: None,
            ai_stats: None,
        })
    }

    /* ---------------------------------------------------------------- */
    /* AI mode                                                          */
    /* ---------------------------------------------------------------- */

    fn run_ai(&self, ctx: &JobContext) -> CoreResult<JobOutcome> {
        if ctx.shared.is_cancelled() {
            return Err(CoreError::cancelled());
        }
        if self.ai.force_ai_fail {
            return Err(CoreError::new("AI_FAILED", "forced failure (test hook)"));
        }

        let ffmpeg = tool_path(&self.tools_dir, "ffmpeg");
        let realesrgan = tool_path(&self.tools_dir, "realesrgan-ncnn-vulkan");
        if !realesrgan.is_file() {
            return Err(CoreError::new("AI_FAILED", "realesrgan binary not found"));
        }
        let user_models = lock(&self.user_models_dir).clone();
        let Some(model) = resolve_ai_model(
            ctx.ai_model.as_deref(),
            &self.tools_dir,
            user_models.as_deref(),
        ) else {
            return Err(CoreError::new(
                "AI_FAILED",
                "no valid AI model files (.bin/.param) found",
            ));
        };

        let fps = if ctx.info.fps > 0.0 {
            ctx.info.fps
        } else {
            25.0
        };
        let effective_duration = ctx
            .trim
            .map(|t| t.duration_sec)
            .unwrap_or(ctx.info.duration_sec);
        let total_frames = if let Some(t) = ctx.trim {
            (t.duration_sec * fps).round().max(1.0) as u32
        } else {
            ctx.info.frame_count_estimate.max(1)
        };

        // Pipelined streaming bounds upscaled temp frames to a single batch at a time
        // (and extracted frames to the remaining window), drastically cutting disk usage.
        {
            let window_frames =
                f64::from(total_frames.min(self.ai.batch_size.saturating_mul(2).max(1)));
            let scale = f64::from(model.scale);
            let sw = (f64::from(ctx.info.width) * scale).round();
            let sh = (f64::from(ctx.info.height) * scale).round();
            let est_bytes = window_frames
                * 1.4
                * (f64::from(ctx.info.width) * f64::from(ctx.info.height) + sw * sh);
            if let Ok(avail) = fs2::available_space(std::env::temp_dir()) {
                let avail = avail as f64;
                if avail > 0.0 && est_bytes > avail * 0.6 {
                    return Err(CoreError::new(
                        "AI_FAILED",
                        format!(
                            "insufficient temp disk space for AI mode (need ~{} GB, available {} GB)",
                            (est_bytes / 1_073_741_824.0).ceil() as u64,
                            (avail / 1_073_741_824.0).floor() as u64
                        ),
                    ));
                }
            }
        }

        let temp_root = make_temp_dir("upscalestudio-")
            .map_err(|e| CoreError::new("AI_FAILED", format!("temp dir failed: {e}")))?;
        // Declared before the extraction guard so the thread is joined (and the
        // child killed) before the temp directory is removed, regardless of which
        // return path is taken.
        let _temp_guard = TempRootGuard(temp_root.clone());
        let in_dir = temp_root.join("in");
        let batch_in = temp_root.join("batch-in");
        let batch_out = temp_root.join("batch-out");
        for dir in [&in_dir, &batch_in, &batch_out] {
            fs::create_dir_all(dir)
                .map_err(|e| CoreError::new("AI_FAILED", format!("temp dir failed: {e}")))?;
        }

        let enc = choose_encode_settings(ctx.quality.as_deref());
        let audio = if ctx.trim.is_some() && ctx.info.has_audio {
            choose_audio_strategy(Some("pcm"))
        } else {
            choose_audio_strategy(ctx.info.audio_codec.as_deref())
        };
        let out = build_ai_encode_filter(
            ctx.info.width,
            ctx.info.height,
            &ctx.info.sar,
            f64::from(ctx.info.rotation),
            ctx.target_height,
        )?;
        let out_path = build_output_name(Path::new(&ctx.input_path), ctx.target_height, |p| {
            p.exists()
        });
        let out_path_str = out_path.to_string_lossy().into_owned();
        let mut piped_encoder: Option<PipedChild> = None;
        let mut encoder_used = String::new();
        let mut encode_started: Option<Instant> = None;

        let duration_us = (effective_duration * 1e6).round().max(1.0);

        /* --- Stage 1: streaming frame extraction (overlaps with AI) --- */
        let extract_started = Instant::now();
        let extract_ms = Arc::new(AtomicU64::new(0));
        let extract_finished = Arc::new(AtomicBool::new(false));
        let extract_exit = Arc::new(Mutex::new(Some(-1i32)));
        let extract_err = Arc::new(Mutex::new(String::new()));
        let ai_started = Arc::new(AtomicBool::new(false));
        let stage_gate = Arc::new(Mutex::new(()));

        let extraction = {
            let ffmpeg = ffmpeg.clone();
            let in_dir = in_dir.clone();
            let input_path = ctx.input_path.clone();
            let shared = Arc::clone(&ctx.shared);
            let emit = Arc::clone(&self.emit_progress);
            let job_id = ctx.job_id;
            let extract_ms = Arc::clone(&extract_ms);
            let extract_finished = Arc::clone(&extract_finished);
            let extract_exit = Arc::clone(&extract_exit);
            let extract_err = Arc::clone(&extract_err);
            let ai_started = Arc::clone(&ai_started);
            let stage_gate = Arc::clone(&stage_gate);
            let trim = ctx.trim;
            let handle = thread::spawn(move || {
                let pattern = in_dir.join("%08d.png").to_string_lossy().into_owned();
                let mut args: Vec<String> = vec![
                    "-hide_banner".into(),
                    "-loglevel".into(),
                    "error".into(),
                    "-nostats".into(),
                ];
                if let Some(t) = trim {
                    args.push("-ss".into());
                    args.push(format!("{:.3}", t.start_sec));
                }
                args.push("-i".into());
                args.push(input_path);
                if let Some(t) = trim {
                    args.push("-t".into());
                    args.push(format!("{:.3}", t.duration_sec));
                }
                args.extend(
                    [
                        "-map",
                        "0:v:0",
                        "-fps_mode",
                        "passthrough",
                        "-start_number",
                        "1",
                        "-compression_level",
                        "1",
                        "-progress",
                        "pipe:1",
                    ]
                    .into_iter()
                    .map(str::to_string),
                );
                args.push(pattern);
                let mut buf = String::new();
                let mut on_stdout = |chunk: &str| {
                    buf.push_str(chunk);
                    let parsed = extract_progress_updates(&buf);
                    buf = parsed.rest;
                    for update in parsed.updates {
                        // Phase 3: once AI starts, extraction must never flip the
                        // UI stage back to `extract`. Both the announcement below
                        // and this emit happen under the same gate so an extraction
                        // update cannot race past the AI announcement.
                        let _gate = lock(&stage_gate);
                        if ai_started.load(Ordering::SeqCst) {
                            continue;
                        }
                        let ep = if update.done {
                            100.0
                        } else {
                            percent_from_time(update.time_us, duration_us)
                        };
                        let payload = json!({
                            "jobId": job_id,
                            "percent": clamp_percent(ep * 0.05),
                            "stage": "extract",
                            "speed": null,
                            "etaSeconds": null,
                            "mode": "ai",
                        });
                        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                            emit(payload)
                        }));
                    }
                };
                let res = run_streaming(
                    &ffmpeg,
                    &args,
                    &shared,
                    StreamOpts {
                        on_stdout: Some(&mut on_stdout),
                        ..Default::default()
                    },
                );
                let trimmed = res.stderr.trim();
                if !trimmed.is_empty() {
                    let mut chars: Vec<char> = trimmed.chars().collect();
                    if chars.len() > 1500 {
                        chars = chars.split_off(chars.len() - 1500);
                    }
                    *lock(&extract_err) = chars.into_iter().collect();
                }
                *lock(&extract_exit) = Some(res.code);
                extract_finished.store(true, Ordering::SeqCst);
                extract_ms.store(
                    extract_started.elapsed().as_millis() as u64,
                    Ordering::SeqCst,
                );
            });
            ExtractionGuard {
                handle: Some(handle),
                shared: Arc::clone(&ctx.shared),
            }
        };
        let _extraction = extraction;

        /* --- Stage 2: batched Real-ESRGAN processing --- */
        let ai_loop_started = Instant::now();
        let mut next: u32 = 1;
        let mut done_count: u32 = 0;
        let mut batch_count: u32 = 0;
        let gpu_devices: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        // Highest AI-stage percent emitted so far. Real-ESRGAN's per-frame
        // percentage can restart between frames; the overall progress reported
        // to the user must never move backwards.
        let ai_pct_gate: Arc<Mutex<f64>> = Arc::new(Mutex::new(5.0));

        loop {
            if ctx.shared.is_cancelled() {
                return Err(CoreError::cancelled());
            }
            // The first batch is small so AI starts quickly and overlaps with
            // extraction; later batches are large to amortize model loading.
            let limit = ai_batch_limit(next, self.ai.batch_size, AI_FIRST_BATCH);

            // Wait until the next batch is completely written and closed.
            let take: u32;
            loop {
                if ctx.shared.is_cancelled() {
                    return Err(CoreError::cancelled());
                }
                if extract_finished.load(Ordering::SeqCst) {
                    let mut n = 0u32;
                    while frame_file(&in_dir, next + n).exists() {
                        n += 1;
                    }
                    take = limit.min(n);
                    break;
                }
                // The frame after the batch existing proves the last batch frame
                // is complete and closed (required before moving on Windows).
                if frame_file(&in_dir, next + limit).exists() {
                    take = limit;
                    break;
                }
                thread::sleep(Duration::from_millis(100));
            }
            if take == 0 {
                break;
            }

            for k in 0..take {
                let from = frame_file(&in_dir, next + k);
                let to = frame_file(&batch_in, next + k);
                if let Err(err) = fs::rename(&from, &to) {
                    return Err(CoreError::new(
                        "AI_FAILED",
                        format!("batch move failed: {err}"),
                    ));
                }
            }

            // Phase 3: announce the AI stage at 5% exactly before the first
            // batch starts. `ai_started` blocks any later `extract` events.
            {
                let _gate = lock(&stage_gate);
                if !ai_started.load(Ordering::SeqCst) {
                    ai_started.store(true, Ordering::SeqCst);
                    self.progress(json!({
                        "jobId": ctx.job_id,
                        "percent": 5,
                        "stage": "ai",
                        "speed": null,
                        "etaSeconds": null,
                        "framesDone": 0,
                        "framesTotal": total_frames,
                        "activeFramePercent": 0,
                        "activePercent": 0,
                        "mode": "ai",
                    }));
                }
            }

            let batch_started = Instant::now();
            let live = Arc::new(Mutex::new(BatchLive {
                active_pct: 0.0,
                last_emit: Instant::now(),
                first_active_emitted: false,
            }));
            let mut stderr_head = String::new();
            let mut ai_buf = String::new();
            let pct_gate = Arc::clone(&ai_pct_gate);
            let mut on_stderr = |chunk: &str| {
                if stderr_head.len() < 16_000 {
                    stderr_head.push_str(chunk);
                    let found = parse_ai_gpu_lines(&stderr_head);
                    if !found.is_empty() {
                        let snapshot = {
                            let mut devices = lock(&gpu_devices);
                            let mut changed = false;
                            for name in found {
                                if !devices.iter().any(|existing| existing == &name) {
                                    devices.push(name);
                                    changed = true;
                                }
                            }
                            if changed {
                                Some(devices.clone())
                            } else {
                                None
                            }
                        };
                        if let Some(devices) = snapshot {
                            self.event(
                                "ai:device",
                                &json!({ "jobId": ctx.job_id, "devices": devices }),
                            );
                        }
                    }
                }
                ai_buf.push_str(chunk);
                let parsed = extract_ai_progress_updates(&ai_buf);
                ai_buf = parsed.rest;
                for value in parsed.updates {
                    let mut guard = lock(&live);
                    guard.active_pct = value;
                    // The first non-zero current-frame percentage is always
                    // emitted immediately; later updates are throttled.
                    let should_emit = if value > 0.0 && !guard.first_active_emitted {
                        true
                    } else {
                        guard.last_emit.elapsed() >= Duration::from_millis(250)
                    };
                    if !should_emit {
                        continue;
                    }
                    guard.last_emit = Instant::now();
                    if value > 0.0 {
                        guard.first_active_emitted = true;
                    }
                    let active = guard.active_pct;
                    drop(guard);
                    let done_in_batch = count_frames(&batch_out, next, take);
                    emit_ai_progress(
                        self,
                        &pct_gate,
                        ctx.job_id,
                        total_frames,
                        done_count,
                        done_in_batch,
                        active,
                        ai_loop_started.elapsed().as_secs_f64(),
                    );
                }
            };
            let live_tick = Arc::clone(&live);
            let batch_out_tick = batch_out.clone();
            let pct_gate_tick = Arc::clone(&ai_pct_gate);
            let mut on_tick = || {
                let done_in_batch = count_frames(&batch_out_tick, next, take);
                let mut guard = lock(&live_tick);
                let active = guard.active_pct;
                if done_in_batch > 0 || active > 0.0 {
                    if active > 0.0 {
                        guard.first_active_emitted = true;
                    }
                    guard.last_emit = Instant::now();
                    drop(guard);
                    emit_ai_progress(
                        self,
                        &pct_gate_tick,
                        ctx.job_id,
                        total_frames,
                        done_count,
                        done_in_batch,
                        active,
                        ai_loop_started.elapsed().as_secs_f64(),
                    );
                }
            };

            let mut ai_args: Vec<String> = vec![
                "-i".into(),
                batch_in.to_string_lossy().into_owned(),
                "-o".into(),
                batch_out.to_string_lossy().into_owned(),
                "-m".into(),
                model.model_dir.to_string_lossy().into_owned(),
                "-n".into(),
                model.id.clone(),
                "-s".into(),
                model.scale.to_string(),
                "-f".into(),
                "png".into(),
                "-j".into(),
                ctx.ai_jobs.clone(),
            ];
            if let Some(tile) = ctx.ai_tile {
                ai_args.push("-t".into());
                ai_args.push(tile.to_string());
            }
            // Software renderers (llvmpipe) rasterize with one worker thread per
            // CPU core by default; cap them for explicit resource profiles so a
            // CPU-only run does not saturate the machine. Hardware drivers and
            // pre-set environments are unaffected.
            let mut ai_env: Vec<(String, String)> = Vec::new();
            if let Some(threads) = ctx.ai_resource.lp_threads() {
                if std::env::var_os("LP_NUM_THREADS").is_none() {
                    ai_env.push(("LP_NUM_THREADS".into(), threads.to_string()));
                }
            }
            let ai_res = run_streaming(
                &realesrgan,
                &ai_args,
                &ctx.shared,
                StreamOpts {
                    cwd: Some(&self.tools_dir),
                    env: Some(&ai_env),
                    on_stderr: Some(&mut on_stderr),
                    tick_ms: Some(350),
                    on_tick: Some(&mut on_tick),
                    ..Default::default()
                },
            );

            if ctx.shared.is_cancelled() {
                if let Some(enc_proc) = piped_encoder.take() {
                    enc_proc.abort();
                }
                let _ = fs::remove_file(&out_path);
                return Err(CoreError::cancelled());
            }
            if ai_res.code != 0 {
                if let Some(enc_proc) = piped_encoder.take() {
                    enc_proc.abort();
                }
                let _ = fs::remove_file(&out_path);
                let mut detail = if ai_res.stderr.trim().is_empty() {
                    format!("realesrgan exit code {}", ai_res.code)
                } else {
                    ai_res.stderr.trim().to_string()
                };
                let devices = lock(&gpu_devices).clone();
                if !devices.is_empty() {
                    detail.push_str(&format!(" [GPU: {}]", devices.join(" | ")));
                }
                return Err(CoreError::new("AI_FAILED", detail));
            }

            // Lazily spawn the pipelined Stage 3 FFmpeg encoder on the first
            // completed batch so upscaled frames stream straight into FFmpeg
            // and are deleted immediately (keeping temp disk bounded to 1 batch).
            if piped_encoder.is_none() {
                let (enc_name, args) = build_ai_piped_ffmpeg_args(
                    ctx,
                    fps,
                    &out.filter,
                    enc,
                    &audio.args,
                    &out_path_str,
                    ctx.hw_encoder,
                );
                encoder_used = enc_name;
                encode_started = Some(Instant::now());
                let proc =
                    PipedChild::spawn(&ffmpeg, &args, None, &ctx.shared, None).map_err(|err| {
                        let _ = fs::remove_file(&out_path);
                        CoreError::new("ENCODE_FAILED", format!("piped ffmpeg spawn failed: {err}"))
                    })?;
                piped_encoder = Some(proc);
            }

            let enc_proc = piped_encoder.as_mut().expect("piped encoder initialized");
            for k in 0..take {
                let idx = next + k;
                let out_frame = frame_file(&batch_out, idx);
                if !out_frame.exists() {
                    if let Some(p) = piped_encoder.take() {
                        p.abort();
                    }
                    let _ = fs::remove_file(&out_path);
                    return Err(CoreError::new(
                        "AI_FAILED",
                        format!("AI output frame missing: {idx}"),
                    ));
                }
                let bytes = match fs::read(&out_frame) {
                    Ok(b) => b,
                    Err(err) => {
                        if let Some(p) = piped_encoder.take() {
                            p.abort();
                        }
                        let _ = fs::remove_file(&out_path);
                        return Err(CoreError::new(
                            "ENCODE_FAILED",
                            format!("read upscaled frame failed: {err}"),
                        ));
                    }
                };
                if let Err(err) = enc_proc.write_all(&bytes) {
                    let tail = piped_encoder
                        .take()
                        .map(PipedChild::finish)
                        .map(|r| r.stderr)
                        .unwrap_or_default();
                    let _ = fs::remove_file(&out_path);
                    return Err(CoreError::new(
                        "ENCODE_FAILED",
                        format!("piped frame write failed: {err} {tail}"),
                    ));
                }
                let _ = fs::remove_file(&out_frame);
                let _ = fs::remove_file(frame_file(&batch_in, idx));
            }
            batch_count += 1;
            done_count += take;
            next += take;
            self.event(
                "ai:batch",
                &json!({
                    "jobId": ctx.job_id,
                    "batch": batch_count,
                    "frames": take,
                    "elapsedMs": batch_started.elapsed().as_millis() as u64,
                    "done": done_count,
                    "total": total_frames,
                }),
            );
            emit_ai_progress(
                self,
                &ai_pct_gate,
                ctx.job_id,
                total_frames,
                done_count,
                0,
                0.0,
                ai_loop_started.elapsed().as_secs_f64(),
            );
        }

        let ai_loop_ms = ai_loop_started.elapsed().as_millis() as u64;
        if ctx.shared.is_cancelled() {
            if let Some(p) = piped_encoder.take() {
                p.abort();
            }
            let _ = fs::remove_file(&out_path);
            return Err(CoreError::cancelled());
        }
        if *lock(&extract_exit) != Some(0) {
            if let Some(p) = piped_encoder.take() {
                p.abort();
            }
            let _ = fs::remove_file(&out_path);
            let detail = lock(&extract_err).clone();
            let detail = if detail.trim().is_empty() {
                "frame extraction failed".to_string()
            } else {
                detail
            };
            return Err(CoreError::new("ENCODE_FAILED", detail));
        }
        if done_count == 0 {
            if let Some(p) = piped_encoder.take() {
                p.abort();
            }
            let _ = fs::remove_file(&out_path);
            return Err(CoreError::new("AI_FAILED", "no frames were processed"));
        }

        /* --- Stage 3: finalize piped encode (close stdin and drain FFmpeg) --- */
        self.progress(json!({
            "jobId": ctx.job_id,
            "percent": 90,
            "stage": "encode",
            "speed": null,
            "etaSeconds": null,
            "mode": "ai",
        }));
        let finalize_started = Instant::now();
        let enc_res = match piped_encoder.take() {
            Some(proc) => proc.finish(),
            None => {
                let _ = fs::remove_file(&out_path);
                return Err(CoreError::new("ENCODE_FAILED", "encoder did not start"));
            }
        };
        let _ = encode_started;

        if ctx.shared.is_cancelled() {
            let _ = fs::remove_file(&out_path);
            return Err(CoreError::cancelled());
        }
        if enc_res.code != 0 || !out_path.is_file() {
            let _ = fs::remove_file(&out_path);
            return Err(CoreError::new("ENCODE_FAILED", enc_res.stderr.trim()));
        }
        self.progress(json!({
            "jobId": ctx.job_id,
            "percent": 100,
            "stage": "encode",
            "speed": null,
            "etaSeconds": 0,
            "mode": "ai",
        }));
        let size_bytes = fs::metadata(&out_path).map(|m| m.len()).unwrap_or(0);
        let encode_ms = finalize_started.elapsed().as_millis() as u64;
        let total_ms = ctx.started.elapsed().as_millis() as u64;
        let ai_stats = AiStats {
            frames: done_count,
            batches: batch_count,
            first_batch: self.ai.batch_size.min(AI_FIRST_BATCH),
            batch_size: self.ai.batch_size,
            ai_jobs: ctx.ai_jobs.clone(),
            tile: match ctx.ai_tile {
                Some(tile) => json!(tile),
                None => json!("auto"),
            },
            gpu_devices: lock(&gpu_devices).clone(),
            timings_ms: AiTimings {
                extract: extract_ms.load(Ordering::SeqCst),
                ai: ai_loop_ms,
                encode: encode_ms,
                total: total_ms,
            },
            ai_fps: if ai_loop_ms > 0 {
                Some(
                    ((f64::from(done_count) / (ai_loop_ms as f64 / 1000.0)) * 100.0).round()
                        / 100.0,
                )
            } else {
                None
            },
        };
        if let Ok(mut stats_value) = serde_json::to_value(&ai_stats) {
            if let Some(map) = stats_value.as_object_mut() {
                map.insert("jobId".to_string(), json!(ctx.job_id));
            }
            self.event("ai:stats", &stats_value);
        }
        Ok(JobOutcome {
            job_id: ctx.job_id,
            status: "done",
            media_type: "video",
            output_path: out_path_str,
            out_width: out.out_width,
            out_height: out.out_height,
            size_bytes,
            elapsed_ms: total_ms,
            mode: "ai",
            target_height: ctx.target_height,
            quality: enc.quality.as_str(),
            fallback: false,
            codec: ctx.codec.as_str(),
            encoder_used,
            frames_processed: Some(done_count),
            ai_stats: Some(ai_stats),
        })
    }

    /* ---------------------------------------------------------------- */
    /* Still-Image mode (fast, smart, and Real-ESRGAN AI)               */
    /* ---------------------------------------------------------------- */

    fn run_image_job(
        &self,
        job: &Arc<ActiveJob>,
        options: &JobOptions,
        input_path: String,
    ) -> CoreResult<JobOutcome> {
        let info = probe_image(&self.tools_dir, &input_path)?;
        if job.shared.is_cancelled() {
            return Err(CoreError::cancelled());
        }
        self.event(
            "job:probe",
            &json!({
                "jobId": job.id,
                "mediaType": "image",
                "name": info.name,
                "sizeBytes": info.size_bytes,
                "width": info.width,
                "height": info.height,
                "format": info.format,
                "pixFmt": info.pix_fmt,
            }),
        );

        let mode = options.normalized_mode();
        let scale = normalize_image_scale(options.image_scale);
        let format = ImageFormat::parse(options.image_format.as_deref());
        let ai_resource = options.normalized_ai_resource();
        let (ai_tile, ai_jobs) = ai_resource_plan(ai_resource, self.ai.tile, &self.ai.ai_jobs);

        self.progress(json!({
            "jobId": job.id,
            "percent": 5,
            "stage": if mode == "ai" { "ai" } else { "encode" },
            "speed": null,
            "etaSeconds": null,
            "mode": mode,
            "mediaType": "image",
        }));

        let outcome = if mode == "ai" {
            match self.run_image_ai(
                job,
                &info,
                scale,
                format,
                options.ai_model.as_deref(),
                ai_tile,
                &ai_jobs,
            ) {
                Ok(res) => res,
                Err(err) if err.is_cancelled() => return Err(err),
                Err(err) if err.code == "AI_FAILED" => {
                    let detail = if err.detail.is_empty() {
                        err.code.to_string()
                    } else {
                        err.detail.clone()
                    };
                    self.notice(json!({ "type": "ai_fallback", "detail": detail }));
                    self.progress(json!({
                        "jobId": job.id,
                        "percent": 10,
                        "stage": "encode",
                        "speed": null,
                        "etaSeconds": null,
                        "mode": "fast",
                        "mediaType": "image",
                        "fallback": true,
                    }));
                    self.run_image_filter(job, &info, scale, format, false, true)?
                }
                Err(err) => return Err(err),
            }
        } else if mode == "smart" {
            self.run_image_filter(job, &info, scale, format, true, false)?
        } else {
            self.run_image_filter(job, &info, scale, format, false, false)?
        };

        if job.shared.is_cancelled() {
            let _ = fs::remove_file(&outcome.output_path);
            return Err(CoreError::cancelled());
        }
        Ok(outcome)
    }

    fn run_image_filter(
        &self,
        job: &Arc<ActiveJob>,
        info: &ImageInfo,
        scale: u32,
        format: ImageFormat,
        smart: bool,
        fallback: bool,
    ) -> CoreResult<JobOutcome> {
        if job.shared.is_cancelled() {
            return Err(CoreError::cancelled());
        }
        let mode_str = if smart { "smart" } else { "fast" };
        let (out_w, out_h) = compute_image_output_size(info.width, info.height, scale)?;
        let filter = build_image_filter(out_w, out_h, smart);
        let out_path =
            build_image_output_name(Path::new(&info.path), scale, format, |p| p.exists());
        let out_path_str = out_path.to_string_lossy().into_owned();
        let ffmpeg = tool_path(&self.tools_dir, "ffmpeg");

        let mut args = vec![
            "-hide_banner".to_string(),
            "-loglevel".to_string(),
            "error".to_string(),
            "-i".to_string(),
            info.path.clone(),
            "-frames:v".to_string(),
            "1".to_string(),
            "-vf".to_string(),
            filter,
        ];
        args.extend(format.ffmpeg_encode_args());
        args.push("-y".to_string());
        args.push(out_path_str.clone());

        let res = run_streaming(&ffmpeg, &args, &job.shared, StreamOpts::default());
        if job.shared.is_cancelled() {
            let _ = fs::remove_file(&out_path);
            return Err(CoreError::cancelled());
        }
        if res.code != 0 || !out_path.is_file() {
            let _ = fs::remove_file(&out_path);
            return Err(CoreError::new("ENCODE_FAILED", res.stderr.trim()));
        }
        self.progress(json!({
            "jobId": job.id,
            "percent": 100,
            "stage": "encode",
            "speed": null,
            "etaSeconds": 0,
            "mode": mode_str,
            "mediaType": "image",
        }));
        let size_bytes = fs::metadata(&out_path).map(|m| m.len()).unwrap_or(0);
        Ok(JobOutcome {
            job_id: job.id,
            status: "done",
            media_type: "image",
            output_path: out_path_str,
            out_width: out_w,
            out_height: out_h,
            size_bytes,
            elapsed_ms: job.started.elapsed().as_millis() as u64,
            mode: mode_str,
            target_height: out_h,
            quality: format.as_str(),
            fallback,
            codec: format.as_str(),
            encoder_used: format.label().to_string(),
            frames_processed: Some(1),
            ai_stats: None,
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn run_image_ai(
        &self,
        job: &Arc<ActiveJob>,
        info: &ImageInfo,
        scale: u32,
        format: ImageFormat,
        ai_model: Option<&str>,
        ai_tile: Option<u32>,
        ai_jobs: &str,
    ) -> CoreResult<JobOutcome> {
        if job.shared.is_cancelled() {
            return Err(CoreError::cancelled());
        }
        if self.ai.force_ai_fail {
            return Err(CoreError::new("AI_FAILED", "forced failure (test hook)"));
        }
        let ffmpeg = tool_path(&self.tools_dir, "ffmpeg");
        let realesrgan = tool_path(&self.tools_dir, "realesrgan-ncnn-vulkan");
        if !realesrgan.is_file() {
            return Err(CoreError::new("AI_FAILED", "realesrgan binary not found"));
        }
        let user_models = lock(&self.user_models_dir).clone();
        let Some(model) = resolve_ai_model(ai_model, &self.tools_dir, user_models.as_deref())
        else {
            return Err(CoreError::new(
                "AI_FAILED",
                "no valid AI model files (.bin/.param) found",
            ));
        };

        let (out_w, out_h) = compute_image_output_size(info.width, info.height, scale)?;
        let temp_root = make_temp_dir("upscalestudio-img-")
            .map_err(|e| CoreError::new("AI_FAILED", format!("temp dir failed: {e}")))?;
        let _temp_guard = TempRootGuard(temp_root.clone());

        // Normalize input to PNG via FFmpeg so EXIF orientation, BMP, TIFF, AVIF, etc.
        // always work cleanly with realesrgan-ncnn-vulkan.
        let prep_in = temp_root.join("in.png");
        let prep_args = vec![
            "-hide_banner".to_string(),
            "-loglevel".to_string(),
            "error".to_string(),
            "-i".to_string(),
            info.path.clone(),
            "-frames:v".to_string(),
            "1".to_string(),
            "-c:v".to_string(),
            "png".to_string(),
            "-y".to_string(),
            prep_in.to_string_lossy().into_owned(),
        ];
        let prep_res = run_streaming(&ffmpeg, &prep_args, &job.shared, StreamOpts::default());
        if job.shared.is_cancelled() {
            return Err(CoreError::cancelled());
        }
        if prep_res.code != 0 || !prep_in.is_file() {
            return Err(CoreError::new("ENCODE_FAILED", prep_res.stderr.trim()));
        }

        let ai_out = temp_root.join("ai_out.png");
        let mut esr_args = vec![
            "-i".to_string(),
            prep_in.to_string_lossy().into_owned(),
            "-o".to_string(),
            ai_out.to_string_lossy().into_owned(),
            "-m".to_string(),
            model.model_dir.to_string_lossy().into_owned(),
            "-n".to_string(),
            model.id.clone(),
            "-s".to_string(),
            model.scale.to_string(),
            "-f".to_string(),
            "png".to_string(),
            "-j".to_string(),
            ai_jobs.to_string(),
        ];
        if let Some(tile) = ai_tile {
            esr_args.push("-t".to_string());
            esr_args.push(tile.to_string());
        }

        let ai_started = Instant::now();
        let mut stderr_buf = String::new();
        let mut gpu_devices: Vec<String> = Vec::new();
        let mut last_pct: f64 = 5.0;
        let mut on_stderr = |chunk: &str| {
            stderr_buf.push_str(chunk);
            for dev in parse_ai_gpu_lines(chunk) {
                if !gpu_devices.contains(&dev) {
                    gpu_devices.push(dev);
                }
            }
            let parsed = extract_ai_progress_updates(&stderr_buf);
            stderr_buf = parsed.rest;
            if let Some(&pct) = parsed.updates.last() {
                let mapped = (5.0 + pct * 0.85).clamp(5.0, 90.0);
                if mapped > last_pct {
                    last_pct = mapped;
                    self.progress(json!({
                        "jobId": job.id,
                        "percent": clamp_percent(mapped),
                        "stage": "ai",
                        "framesDone": 0,
                        "framesTotal": 1,
                        "activeFramePercent": pct.clamp(0.0, 100.0),
                        "mode": "ai",
                        "mediaType": "image",
                    }));
                }
            }
        };

        let ai_res = run_streaming(
            &realesrgan,
            &esr_args,
            &job.shared,
            StreamOpts {
                cwd: Some(&self.tools_dir),
                on_stderr: Some(&mut on_stderr),
                ..Default::default()
            },
        );
        let ai_ms = ai_started.elapsed().as_millis() as u64;
        if job.shared.is_cancelled() {
            return Err(CoreError::cancelled());
        }
        if ai_res.code != 0 || !ai_out.is_file() {
            return Err(CoreError::new("AI_FAILED", ai_res.stderr.trim()));
        }

        self.progress(json!({
            "jobId": job.id,
            "percent": 92,
            "stage": "encode",
            "mode": "ai",
            "mediaType": "image",
        }));

        let out_path =
            build_image_output_name(Path::new(&info.path), scale, format, |p| p.exists());
        let out_path_str = out_path.to_string_lossy().into_owned();
        let encode_started = Instant::now();

        let exact_match = model.scale == scale && format == ImageFormat::Png;
        if exact_match {
            if fs::rename(&ai_out, &out_path).is_err() {
                fs::copy(&ai_out, &out_path).map_err(|e| {
                    CoreError::new("ENCODE_FAILED", format!("write output failed: {e}"))
                })?;
            }
        } else {
            let mut fin_args = vec![
                "-hide_banner".to_string(),
                "-loglevel".to_string(),
                "error".to_string(),
                "-i".to_string(),
                ai_out.to_string_lossy().into_owned(),
                "-frames:v".to_string(),
                "1".to_string(),
            ];
            if model.scale != scale {
                fin_args.push("-vf".to_string());
                fin_args.push(format!(
                    "zscale=w={out_w}:h={out_h}:filter=spline36:dither=error_diffusion"
                ));
            }
            fin_args.extend(format.ffmpeg_encode_args());
            fin_args.push("-y".to_string());
            fin_args.push(out_path_str.clone());

            let fin_res = run_streaming(&ffmpeg, &fin_args, &job.shared, StreamOpts::default());
            if job.shared.is_cancelled() {
                let _ = fs::remove_file(&out_path);
                return Err(CoreError::cancelled());
            }
            if fin_res.code != 0 || !out_path.is_file() {
                let _ = fs::remove_file(&out_path);
                return Err(CoreError::new("ENCODE_FAILED", fin_res.stderr.trim()));
            }
        }

        self.progress(json!({
            "jobId": job.id,
            "percent": 100,
            "stage": "encode",
            "etaSeconds": 0,
            "mode": "ai",
            "mediaType": "image",
        }));

        let size_bytes = fs::metadata(&out_path).map(|m| m.len()).unwrap_or(0);
        let encode_ms = encode_started.elapsed().as_millis() as u64;
        let total_ms = job.started.elapsed().as_millis() as u64;
        let ai_stats = AiStats {
            frames: 1,
            batches: 1,
            first_batch: 1,
            batch_size: 1,
            ai_jobs: ai_jobs.to_string(),
            tile: match ai_tile {
                Some(t) => json!(t),
                None => json!("auto"),
            },
            gpu_devices,
            timings_ms: AiTimings {
                extract: 0,
                ai: ai_ms,
                encode: encode_ms,
                total: total_ms,
            },
            ai_fps: None,
        };

        Ok(JobOutcome {
            job_id: job.id,
            status: "done",
            media_type: "image",
            output_path: out_path_str,
            out_width: out_w,
            out_height: out_h,
            size_bytes,
            elapsed_ms: total_ms,
            mode: "ai",
            target_height: out_h,
            quality: format.as_str(),
            fallback: false,
            codec: format.as_str(),
            encoder_used: format.label().to_string(),
            frames_processed: Some(1),
            ai_stats: Some(ai_stats),
        })
    }
}

fn frame_file(dir: &Path, index: u32) -> PathBuf {
    dir.join(format!("{index:08}.png"))
}

fn count_frames(dir: &Path, next: u32, take: u32) -> u32 {
    let mut count = 0u32;
    for k in 0..take {
        if frame_file(dir, next + k).exists() {
            count += 1;
        }
    }
    count
}

fn format_fps_arg(fps: f64) -> String {
    if (fps - fps.round()).abs() < 1e-9 {
        format!("{}", fps.round() as i64)
    } else {
        format!("{fps}")
    }
}

struct BatchLive {
    active_pct: f64,
    last_emit: Instant,
    first_active_emitted: bool,
}

/// Builds the AI progress payload including the estimated percent (5..=90),
/// real completed frames, and the live current-frame percentage.
/// Emits an AI progress payload while keeping the overall percent monotonic.
///
/// Real-ESRGAN's stderr percentage is for the current frame and restarts at
/// the next frame; combined with worker ticks this can otherwise produce a
/// lower estimate right after a higher one.
#[allow(clippy::too_many_arguments)]
fn emit_ai_progress(
    manager: &JobManager,
    gate: &Mutex<f64>,
    job_id: u64,
    total_frames: u32,
    done_count: u32,
    done_in_batch: u32,
    active_pct: f64,
    elapsed_sec: f64,
) {
    let mut value = ai_progress_value(
        job_id,
        total_frames,
        done_count,
        done_in_batch,
        active_pct,
        elapsed_sec,
    );
    let computed = value.get("percent").and_then(Value::as_f64).unwrap_or(5.0);
    let mut last = lock(gate);
    let monotonic = computed.max(*last);
    if monotonic > *last {
        *last = monotonic;
    }
    drop(last);
    if let Some(obj) = value.as_object_mut() {
        obj.insert("percent".to_string(), json!(monotonic));
    }
    manager.progress(value);
}

fn ai_progress_value(
    job_id: u64,
    total_frames: u32,
    done_count: u32,
    done_in_batch: u32,
    active_pct: f64,
    elapsed_sec: f64,
) -> Value {
    let tf = f64::from(total_frames.max(1));
    let total_done = f64::from(done_count.saturating_add(done_in_batch)).min(tf);
    let elapsed = elapsed_sec.max(0.001);
    let eta = if total_done > 0.0 {
        Some(elapsed / total_done * (tf - total_done).max(0.0))
    } else {
        None
    };
    let active = clamp_percent(active_pct);
    let effective = (total_done + active / 100.0).min(tf);
    let percent = (5.0 + clamp_percent((effective / tf) * 100.0) * 0.85).min(90.0);
    json!({
        "jobId": job_id,
        "percent": clamp_percent(percent),
        "stage": "ai",
        "speed": null,
        "etaSeconds": eta,
        "framesDone": total_done as u32,
        "framesTotal": total_frames,
        "activeFramePercent": (active * 100.0).round() / 100.0,
        "activePercent": (active * 100.0).round() / 100.0,
        "mode": "ai",
    })
}

/// Removes the AI temp directory when the AI run exits (after joining the
/// extraction thread).
struct TempRootGuard(PathBuf);

impl Drop for TempRootGuard {
    fn drop(&mut self) {
        remove_dir_with_retry(&self.0);
    }
}

/// Stops any still-running extraction child and joins the extraction thread
/// before the temp directory is removed. Drop order matters: `TempRootGuard`
/// is declared before the extraction guard, so the guard drops first.
struct ExtractionGuard {
    handle: Option<JoinHandle<()>>,
    shared: Arc<JobShared>,
}

impl Drop for ExtractionGuard {
    fn drop(&mut self) {
        self.shared.kill_all();
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn build_fast_ffmpeg_args(
    ctx: &JobContext,
    filter: &str,
    enc: EncodeSettings,
    audio_args: &[&str],
    out_path_str: &str,
    hw: Option<HwEncoder>,
    map_subs: bool,
) -> (String, Vec<String>) {
    let mut args: Vec<String> = vec![
        "-hide_banner".into(),
        "-loglevel".into(),
        "error".into(),
        "-nostats".into(),
    ];
    if let Some(hw_enc) = hw {
        args.extend(hw_enc.pre_input_args());
    }
    if let Some(t) = ctx.trim {
        args.push("-ss".into());
        args.push(format!("{:.3}", t.start_sec));
    }
    args.push("-i".into());
    args.push(ctx.input_path.clone());
    if let Some(t) = ctx.trim {
        args.push("-t".into());
        args.push(format!("{:.3}", t.duration_sec));
    }
    args.extend(["-map".into(), "0:v:0".into()]);
    if ctx.info.has_audio {
        args.push("-map".into());
        args.push("0:a:0".into());
    }
    if map_subs {
        args.extend([
            "-map".into(),
            "0:s?".into(),
            "-c:s".into(),
            "mov_text".into(),
        ]);
    }
    let vf = match hw.and_then(HwEncoder::vf_suffix) {
        Some(suffix) => format!("{filter},{suffix}"),
        None => filter.to_string(),
    };
    args.extend(
        [
            "-map_metadata",
            "0",
            "-map_chapters",
            "0",
            "-vf",
            &vf,
            "-fps_mode",
            "passthrough",
        ]
        .into_iter()
        .map(str::to_string),
    );
    let encoder_name = if let Some(hw_enc) = hw {
        args.extend(hw_enc.encode_args_for(ctx.codec, enc.quality));
        hw_enc.ffmpeg_codec_for(ctx.codec).to_string()
    } else {
        let (sw_name, sw_args) = ctx.codec.software_encode_args(enc.quality, false);
        args.extend(sw_args);
        sw_name.to_string()
    };
    args.extend(audio_args.iter().map(|s| (*s).to_string()));
    args.extend(
        [
            "-movflags",
            "+faststart",
            "-progress",
            "pipe:1",
            "-y",
            out_path_str,
        ]
        .into_iter()
        .map(str::to_string),
    );
    (encoder_name, args)
}

#[allow(clippy::too_many_arguments)]
fn build_ai_piped_ffmpeg_args(
    ctx: &JobContext,
    fps: f64,
    filter: &str,
    enc: EncodeSettings,
    audio_args: &[&str],
    out_path_str: &str,
    hw: Option<HwEncoder>,
) -> (String, Vec<String>) {
    let mut args: Vec<String> = vec![
        "-hide_banner".into(),
        "-loglevel".into(),
        "error".into(),
        "-nostats".into(),
    ];
    if let Some(hw_enc) = hw {
        args.extend(hw_enc.pre_input_args());
    }
    args.extend([
        "-f".into(),
        "image2pipe".into(),
        "-vcodec".into(),
        "png".into(),
        "-framerate".into(),
        format_fps_arg(fps),
        "-i".into(),
        "pipe:0".into(),
    ]);
    if let Some(t) = ctx.trim {
        args.push("-ss".into());
        args.push(format!("{:.3}", t.start_sec));
        args.push("-t".into());
        args.push(format!("{:.3}", t.duration_sec));
    }
    args.extend([
        "-i".into(),
        ctx.input_path.clone(),
        "-map".into(),
        "0:v:0".into(),
    ]);
    if ctx.info.has_audio {
        args.push("-map".into());
        args.push("1:a:0".into());
    }
    let vf = match hw.and_then(HwEncoder::vf_suffix) {
        Some(suffix) => format!("{filter},{suffix}"),
        None => filter.to_string(),
    };
    args.extend([
        "-map_metadata".into(),
        "1".into(),
        "-map_chapters".into(),
        "1".into(),
        "-vf".into(),
        vf,
    ]);
    let encoder_name = if let Some(hw_enc) = hw {
        args.extend(hw_enc.encode_args_for(ctx.codec, enc.quality));
        hw_enc.ffmpeg_codec_for(ctx.codec).to_string()
    } else {
        let (sw_name, sw_args) = ctx.codec.software_encode_args(enc.quality, false);
        args.extend(sw_args);
        sw_name.to_string()
    };
    args.extend(audio_args.iter().map(|s| (*s).to_string()));
    args.extend(
        ["-shortest", "-movflags", "+faststart", "-y", out_path_str]
            .into_iter()
            .map(str::to_string),
    );
    (encoder_name, args)
}

struct JobContext {
    job_id: u64,
    started: Instant,
    shared: Arc<JobShared>,
    input_path: String,
    info: VideoInfo,
    target_height: u32,
    quality: Option<String>,
    codec: VideoCodec,
    preserve_streams: bool,
    ai_resource: AiResource,
    ai_model: Option<String>,
    ai_tile: Option<u32>,
    ai_jobs: String,
    trim: Option<TrimRange>,
    hw_encoder: Option<HwEncoder>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn human_errors_cover_all_known_codes() {
        assert!(human_error("NOT_FOUND").contains("پیدا نشد"));
        assert!(human_error("NO_VIDEO").contains("جریان ویدیویی"));
        assert!(human_error("PROBE_FAILED").contains("اطلاعات ویدیو"));
        assert!(human_error("ENCODE_FAILED").contains("فضای کافی"));
        assert!(human_error("SPAWN_FAILED").contains("اجرا نشد"));
        assert_eq!(human_error("INVALID_INPUT"), "درخواست نامعتبر است.");
        assert!(human_error("SOMETHING_ELSE").contains("خطای غیرمنتظره"));
        // AI_FAILED is internal (falls back to fast) but must still map to a safe string.
        assert!(!human_error("AI_FAILED").is_empty());
    }

    #[test]
    fn ai_progress_estimates_with_completed_and_current_frame() {
        let p = ai_progress_value(7, 10, 0, 0, 50.0, 1.0);
        assert_eq!(p["stage"], "ai");
        assert_eq!(p["jobId"], 7);
        assert_eq!(p["framesDone"], 0);
        assert_eq!(p["framesTotal"], 10);
        assert_eq!(p["activeFramePercent"], 50.0);
        assert!((p["percent"].as_f64().unwrap() - 9.25).abs() < 1e-9);
        assert!(p["etaSeconds"].is_null());

        let p = ai_progress_value(7, 6, 0, 0, 100.0, 2.0);
        assert_eq!(p["framesDone"], 0);
        assert_eq!(p["activeFramePercent"], 100.0);
        assert!((p["percent"].as_f64().unwrap() - 19.1666666).abs() < 0.01);

        let p = ai_progress_value(7, 6, 4, 0, 100.0, 4.0);
        assert_eq!(p["framesDone"], 4);
        assert!((p["percent"].as_f64().unwrap() - 75.8333).abs() < 0.01);
        assert!((p["etaSeconds"].as_f64().unwrap() - 2.0).abs() < 1e-9);

        let p = ai_progress_value(7, 6, 4, 2, 100.0, 4.0);
        assert_eq!(p["framesDone"], 6);
        assert_eq!(p["percent"].as_f64().unwrap(), 90.0);

        let p = ai_progress_value(7, 6, 6, 0, 0.0, 4.0);
        assert_eq!(p["framesDone"], 6);
        assert_eq!(p["percent"].as_f64().unwrap(), 90.0);
        assert_eq!(p["activeFramePercent"], 0.0);
        assert_eq!(p["etaSeconds"].as_f64().unwrap(), 0.0);
    }

    #[test]
    fn ai_progress_clamps_out_of_range_active_percent() {
        let p = ai_progress_value(1, 4, 0, 0, 250.0, 1.0);
        assert_eq!(p["activeFramePercent"], 100.0);
        assert!(p["percent"].as_f64().unwrap() <= 90.0);
        let p = ai_progress_value(1, 4, 0, 0, -5.0, 1.0);
        assert_eq!(p["activeFramePercent"], 0.0);
        assert!(p["percent"].as_f64().unwrap() >= 5.0);
        let p = ai_progress_value(1, 4, 0, 0, f64::NAN, 1.0);
        assert_eq!(p["activeFramePercent"], 0.0);
    }

    #[test]
    fn job_options_normalize_like_javascript() {
        let opts = JobOptions::default();
        assert_eq!(opts.normalized_mode(), "fast");
        assert_eq!(opts.normalized_ai_resource(), AiResource::Auto);
        assert_eq!(opts.normalized_target_height(), 1080);
        let opts = JobOptions {
            input_path: Some("/v/a.mp4".into()),
            mode: Some("ai".into()),
            target_height: Some(2160),
            ai_resource: Some("eco".into()),
            quality: Some("max".into()),
            ..Default::default()
        };
        assert_eq!(opts.normalized_mode(), "ai");
        assert_eq!(opts.normalized_ai_resource(), AiResource::Eco);
        assert_eq!(opts.normalized_target_height(), 2160);
        let opts = JobOptions {
            mode: Some("weird".into()),
            target_height: Some(123),
            ai_resource: Some("light".into()),
            ..Default::default()
        };
        assert_eq!(opts.normalized_mode(), "fast");
        assert_eq!(opts.normalized_ai_resource(), AiResource::Light);
        assert_eq!(opts.normalized_target_height(), 1080);
        let opts = JobOptions {
            ai_resource: Some("best".into()),
            ..Default::default()
        };
        assert_eq!(opts.normalized_ai_resource(), AiResource::Auto);
    }

    #[test]
    fn ai_progress_never_moves_backwards_when_frame_percent_restarts() {
        let events: Arc<Mutex<Vec<Value>>> = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&events);
        let manager = JobManager::new(
            PathBuf::from("."),
            Arc::new(move |payload| lock(&sink).push(payload)),
            Arc::new(|_| {}),
            Arc::new(|_, _| {}),
            Arc::new(|_| {}),
        );
        let gate = Mutex::new(5.0);
        // Frame 5 is 37.5% done after 4 frames → 66.98%.
        emit_ai_progress(&manager, &gate, 1, 6, 4, 0, 37.5, 1.0);
        // Per-frame percent restarts at 0 while framesDone is still 4 → the
        // raw estimate drops to 61.67% but the emitted percent must not.
        emit_ai_progress(&manager, &gate, 1, 6, 4, 0, 0.0, 1.0);
        // The next completed frame raises the real estimate again.
        emit_ai_progress(&manager, &gate, 1, 6, 5, 0, 25.0, 1.0);
        let captured = lock(&events);
        assert_eq!(captured.len(), 3);
        let percents: Vec<f64> = captured
            .iter()
            .map(|v| v["percent"].as_f64().unwrap())
            .collect();
        assert!(
            percents.windows(2).all(|w| w[0] <= w[1]),
            "AI percent moved backwards: {percents:?}"
        );
        assert!((percents[0] - 5.0 - (4.375 / 6.0) * 85.0).abs() < 0.01);
        assert!((percents[1] - percents[0]).abs() < 1e-9);
        assert_eq!(captured[1]["activeFramePercent"], 0.0);
        assert_eq!(captured[1]["framesDone"], 4);
        assert!(percents[2] > percents[1]);
    }

    #[test]
    fn fps_argument_is_integer_when_whole() {
        assert_eq!(format_fps_arg(24.0), "24");
        assert_eq!(format_fps_arg(8.0), "8");
        assert_eq!(format_fps_arg(29.97002997), "29.97002997");
    }
}
