//! Tauri commands mirroring the previous Electron `window.ups` IPC contract.

use std::path::Path;
use std::process::Command;

use serde_json::{json, Value};
use tauri::State;

use upscale_core::compare::{
    make_compare as make_compare_core, make_thumbnail as make_thumbnail_core, CompareOptions,
};
use upscale_core::images::{probe_image as probe_image_core, IMAGE_EXTENSIONS};
use upscale_core::jobs::JobOptions;
use upscale_core::logging::log_event;
use upscale_core::probe::probe_video as probe_video_core;

use crate::state::AppState;

const VIDEO_EXTENSIONS: &[&str] = &[
    "mp4", "mov", "mkv", "avi", "webm", "m4v", "wmv", "flv", "ts", "mts", "mpg", "mpeg", "3gp",
];

fn basename(path: &str) -> String {
    Path::new(path)
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn truncate_chars(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

fn probe_message(code: &str) -> &'static str {
    match code {
        "NOT_FOUND" => "فایل انتخاب‌شده پیدا نشد یا قابل دسترسی نیست.",
        "NO_VIDEO" => "این فایل شامل هیچ جریان ویدیویی نیست.",
        "NO_IMAGE" => "این فایل یک تصویر معتبر نیست یا قابل خواندن نیست.",
        "PROBE_FAILED" => "اطلاعات فایل خوانده نشد؛ ممکن است فایل خراب یا پشتیبانی‌نشده باشد.",
        "INVALID_PATH" => "مسیر فایل نامعتبر است.",
        _ => "اطلاعات فایل خوانده نشد؛ ممکن است فایل خراب یا پشتیبانی‌نشده باشد.",
    }
}

/// Returns app metadata consumed by the renderer at startup.
#[tauri::command]
pub fn get_app_info(state: State<'_, AppState>) -> Value {
    let platform = if cfg!(windows) {
        "win32"
    } else if cfg!(target_os = "macos") {
        "darwin"
    } else {
        "linux"
    };
    json!({
        "version": env!("CARGO_PKG_VERSION"),
        "platform": platform,
        "hasTools": state.paths.has_tools,
        "aiAvailable": state.paths.ai_available,
        "e2e": state.e2e,
    })
}

/// Loads persisted sanitized settings.
#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> Value {
    serde_json::to_value(state.current_settings()).unwrap_or(Value::Null)
}

/// Sanitizes and persists settings, returning the saved values.
#[tauri::command]
pub fn save_settings(state: State<'_, AppState>, settings: Value) -> Value {
    let saved = upscale_core::save_settings(&state.paths.data_dir, &settings);
    {
        let mut guard = state
            .settings
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        *guard = saved.clone();
    }
    serde_json::to_value(saved).unwrap_or(Value::Null)
}

/// Opens the native video file picker (single file).
#[tauri::command]
pub async fn pick_file() -> Value {
    let picked = tauri::async_runtime::spawn_blocking(|| {
        rfd::FileDialog::new()
            .set_title("Select Video / انتخاب ویدیو")
            .add_filter("Video Files", VIDEO_EXTENSIONS)
            .add_filter("All Files", &["*"])
            .pick_file()
    })
    .await;
    match picked {
        Ok(Some(path)) => json!({
            "canceled": false,
            "path": path.to_string_lossy().into_owned(),
        }),
        _ => json!({ "canceled": true }),
    }
}

/// Opens the native video file picker allowing multiple selections for batch queuing.
#[tauri::command]
pub async fn pick_files() -> Value {
    let picked = tauri::async_runtime::spawn_blocking(|| {
        rfd::FileDialog::new()
            .set_title("Select Videos / انتخاب ویدیوها")
            .add_filter("Video Files", VIDEO_EXTENSIONS)
            .add_filter("All Files", &["*"])
            .pick_files()
    })
    .await;
    match picked {
        Ok(Some(paths)) if !paths.is_empty() => {
            let list: Vec<String> = paths
                .into_iter()
                .map(|p| p.to_string_lossy().into_owned())
                .collect();
            json!({
                "canceled": false,
                "paths": list,
            })
        }
        _ => json!({ "canceled": true, "paths": [] }),
    }
}

/// Opens the native still-image file picker allowing multiple selections for batch queuing.
#[tauri::command]
pub async fn pick_image_files() -> Value {
    let picked = tauri::async_runtime::spawn_blocking(|| {
        rfd::FileDialog::new()
            .set_title("Select Image(s) / انتخاب عکس")
            .add_filter("Image Files", IMAGE_EXTENSIONS)
            .add_filter("All Files", &["*"])
            .pick_files()
    })
    .await;
    match picked {
        Ok(Some(paths)) if !paths.is_empty() => {
            let list: Vec<String> = paths
                .into_iter()
                .map(|p| p.to_string_lossy().into_owned())
                .collect();
            json!({
                "canceled": false,
                "paths": list,
            })
        }
        _ => json!({ "canceled": true, "paths": [] }),
    }
}

/// Probes a still image file with ffprobe.
#[tauri::command]
pub async fn probe_image(state: State<'_, AppState>, file_path: String) -> Result<Value, String> {
    let Some(tools) = state.paths.tools_dir.clone() else {
        return Ok(json!({ "ok": false, "error": "ابزارهای پردازش پیدا نشدند." }));
    };
    let log_path = state.paths.log_path.clone();
    let res = tauri::async_runtime::spawn_blocking(move || probe_image_core(&tools, &file_path))
        .await
        .unwrap_or_else(|_| {
            Err(upscale_core::CoreError::new(
                "PROBE_FAILED",
                "image probe task failed",
            ))
        });
    match res {
        Ok(info) => {
            let info_value = serde_json::to_value(&info).unwrap_or(Value::Null);
            Ok(json!({ "ok": true, "info": info_value }))
        }
        Err(err) => {
            let code = err.code;
            log_event(
                &log_path,
                "probe:image-error",
                &json!({
                    "code": code,
                    "detail": truncate_chars(&err.detail, 400),
                }),
            );
            Ok(json!({ "ok": false, "error": probe_message(code), "code": code }))
        }
    }
}

/// Downloads both `.bin` and `.param` for a curated AI model directly into the user models folder.
#[tauri::command]
pub async fn download_ai_model(
    state: State<'_, AppState>,
    model_id: String,
) -> Result<Value, String> {
    let user_dir = upscale_core::user_models_dir(&state.paths.data_dir);
    let tools_dir = state.paths.tools_dir.clone();
    let log_path = state.paths.log_path.clone();
    let id_clone = model_id.clone();
    let res = tauri::async_runtime::spawn_blocking(move || {
        upscale_core::download_curated_model(&id_clone, &user_dir).map(|()| {
            let models = tools_dir
                .as_deref()
                .map(|t| upscale_core::discover_ai_models(t, Some(&user_dir)))
                .unwrap_or_default();
            models
        })
    })
    .await
    .unwrap_or_else(|_| {
        Err(upscale_core::CoreError::new(
            "DOWNLOAD_FAILED",
            "task failed",
        ))
    });

    match res {
        Ok(models) => {
            log_event(
                &log_path,
                "model:downloaded",
                &json!({ "modelId": model_id }),
            );
            Ok(json!({
                "ok": true,
                "modelId": model_id,
                "models": models,
            }))
        }
        Err(err) => {
            log_event(
                &log_path,
                "model:download-error",
                &json!({ "modelId": model_id, "code": err.code, "detail": truncate_chars(&err.detail, 300) }),
            );
            Ok(json!({
                "ok": false,
                "error": err.detail,
                "code": err.code,
            }))
        }
    }
}

/// Lists discovered built-in and user-added offline AI models.
#[tauri::command]
pub fn list_ai_models(state: State<'_, AppState>) -> Value {
    let user_dir = upscale_core::user_models_dir(&state.paths.data_dir);
    let models = match state.paths.tools_dir.as_deref() {
        Some(tools) => upscale_core::discover_ai_models(tools, Some(&user_dir)),
        None => Vec::new(),
    };
    json!({
        "userModelsDir": user_dir.to_string_lossy().into_owned(),
        "models": models,
    })
}

/// Creates (if needed) and opens the local user AI models folder in the OS file manager.
#[tauri::command]
pub fn open_models_dir(state: State<'_, AppState>) -> Value {
    let user_dir = upscale_core::user_models_dir(&state.paths.data_dir);
    let _ = std::fs::create_dir_all(&user_dir);
    let ok = open_impl(&user_dir.to_string_lossy());
    json!({
        "ok": ok,
        "path": user_dir.to_string_lossy().into_owned(),
    })
}

/// Probes and caches Vulkan GPU devices and verified FFmpeg hardware encoders.
#[tauri::command]
pub async fn detect_hardware(state: State<'_, AppState>) -> Result<Value, String> {
    {
        let guard = state
            .hardware
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if let Some(cached) = guard.as_ref() {
            return Ok(serde_json::to_value(cached).unwrap_or(Value::Null));
        }
    }
    let Some(tools) = state.paths.tools_dir.clone() else {
        let empty = upscale_core::HardwareCapabilities::default();
        return Ok(serde_json::to_value(empty).unwrap_or(Value::Null));
    };
    let caps = tauri::async_runtime::spawn_blocking(move || upscale_core::detect_hardware(&tools))
        .await
        .unwrap_or_default();
    state.jobs.set_preferred_hw_encoder(caps.preferred_encoder);
    log_event(
        &state.paths.log_path,
        "hardware:detected",
        &serde_json::to_value(&caps).unwrap_or(Value::Null),
    );
    {
        let mut guard = state
            .hardware
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        *guard = Some(caps.clone());
    }
    Ok(serde_json::to_value(caps).unwrap_or(Value::Null))
}

/// Probes a video file with ffprobe.
#[tauri::command]
pub async fn probe_video(state: State<'_, AppState>, file_path: String) -> Result<Value, String> {
    let Some(tools) = state.paths.tools_dir.clone() else {
        return Ok(json!({ "ok": false, "error": "ابزارهای پردازش پیدا نشدند." }));
    };
    let log_path = state.paths.log_path.clone();
    let res = tauri::async_runtime::spawn_blocking(move || probe_video_core(&tools, &file_path))
        .await
        .unwrap_or_else(|_| {
            Err(upscale_core::CoreError::new(
                "PROBE_FAILED",
                "probe task failed",
            ))
        });
    match res {
        Ok(info) => {
            let info_value = serde_json::to_value(&info).unwrap_or(Value::Null);
            Ok(json!({ "ok": true, "info": info_value }))
        }
        Err(err) => {
            let code = err.code;
            log_event(
                &log_path,
                "probe:error",
                &json!({
                    "code": code,
                    "detail": truncate_chars(&err.detail, 400),
                }),
            );
            Ok(json!({ "ok": false, "error": probe_message(code), "code": code }))
        }
    }
}

/// Generates a JPEG thumbnail data URL for a time position.
#[tauri::command]
pub async fn make_thumbnail(
    state: State<'_, AppState>,
    file_path: String,
    time_sec: f64,
) -> Result<Value, String> {
    let Some(tools) = state.paths.tools_dir.clone() else {
        return Ok(json!({ "ok": false }));
    };
    if file_path.trim().is_empty() {
        return Ok(json!({ "ok": false }));
    }
    let result = tauri::async_runtime::spawn_blocking(move || {
        make_thumbnail_core(&tools, &file_path, time_sec)
    })
    .await;
    match result {
        Ok(res) => Ok(serde_json::to_value(res).unwrap_or_else(|_| json!({ "ok": false }))),
        Err(_) => Ok(json!({ "ok": false })),
    }
}

/// Builds a real before/after JPEG comparison from the input and the real output.
#[tauri::command]
pub async fn make_compare(
    state: State<'_, AppState>,
    opts: CompareOptions,
) -> Result<Value, String> {
    let Some(tools) = state.paths.tools_dir.clone() else {
        return Ok(json!({ "ok": false, "error": "NO_TOOLS" }));
    };
    let log_path = state.paths.log_path.clone();
    let output_name = opts.output_path.as_deref().map(basename);
    let result =
        tauri::async_runtime::spawn_blocking(move || make_compare_core(&tools, &opts)).await;
    let res = match result {
        Ok(res) => res,
        Err(_) => {
            log_event(
                &log_path,
                "compare:error",
                &json!({ "error": "PREVIEW_FAILED", "detail": "compare task failed" }),
            );
            return Ok(json!({ "ok": false, "error": "PREVIEW_FAILED" }));
        }
    };
    if !res.ok {
        log_event(
            &log_path,
            "compare:error",
            &json!({
                "error": res.error.clone().unwrap_or_default(),
                "output": output_name,
            }),
        );
    }
    Ok(serde_json::to_value(res)
        .unwrap_or_else(|_| json!({ "ok": false, "error": "PREVIEW_FAILED" })))
}

/// Starts a fast or AI processing job; returns `BUSY` when another job is running.
#[tauri::command]
pub fn start_job(state: State<'_, AppState>, opts: JobOptions) -> Value {
    if !state.paths.has_tools {
        return json!({
            "ok": false,
            "error": "ابزارهای پردازش پیدا نشدند. لطفاً برنامه را دوباره نصب کنید.",
        });
    }
    let input = match opts.input_path.as_deref() {
        Some(path) if !path.is_empty() => path.to_string(),
        _ => return json!({ "ok": false, "error": "درخواست نامعتبر است." }),
    };
    let log_input = basename(&input);
    let mode = opts.mode.clone();
    let ai_resource = opts.ai_resource.clone();
    let target_height = opts.target_height;
    let quality = opts.quality.clone();
    let tools_label = state
        .paths
        .tools_dir
        .as_ref()
        .and_then(|p| p.file_name())
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let Some(started) = state.jobs.start(opts) else {
        return json!({ "ok": false, "error": "BUSY" });
    };
    let job_id = started.job_id();
    log_event(
        &state.paths.log_path,
        "job:start",
        &json!({
            "input": log_input,
            "mode": mode,
            "aiResource": ai_resource,
            "targetHeight": target_height,
            "quality": quality,
            "toolsDir": tools_label,
        }),
    );
    json!({ "ok": true, "jobId": job_id })
}

/// Requests cancellation of the running job.
#[tauri::command]
pub fn cancel_job(state: State<'_, AppState>) -> Value {
    log_event(&state.paths.log_path, "job:cancel-request", &json!({}));
    json!({ "ok": state.jobs.cancel() })
}

/// Reveals a file in the system file manager.
#[tauri::command]
pub fn reveal_path(file_path: String) -> Value {
    if file_path.is_empty() {
        return json!({ "ok": false });
    }
    json!({ "ok": reveal_impl(&file_path) })
}

/// Opens a validated `https://` URL in the system default browser.
#[tauri::command]
pub fn open_external_url(url: String) -> Value {
    let trimmed = url.trim();
    if !trimmed.starts_with("https://") || trimmed.len() > 2048 {
        return json!({ "ok": false });
    }
    json!({ "ok": open_impl(trimmed) })
}

/// Opens a file with the system default application.
#[tauri::command]
pub fn open_path(file_path: String) -> Value {
    if file_path.is_empty() || !Path::new(&file_path).exists() {
        return json!({ "ok": false });
    }
    json!({ "ok": open_impl(&file_path) })
}

#[cfg(windows)]
fn reveal_impl(path: &str) -> bool {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let p = Path::new(path);
    if p.exists() {
        let arg = format!("/select,\"{}\"", p.to_string_lossy());
        return Command::new("explorer")
            .arg(arg)
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .is_ok();
    }
    if let Some(dir) = p.parent() {
        if dir.exists() {
            return Command::new("explorer")
                .arg(dir)
                .creation_flags(CREATE_NO_WINDOW)
                .spawn()
                .is_ok();
        }
    }
    false
}

#[cfg(not(windows))]
fn reveal_impl(path: &str) -> bool {
    let p = Path::new(path);
    let target = p.parent().unwrap_or(p);
    if !target.exists() {
        return false;
    }
    let program = if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let mut cmd = Command::new(program);
    if cfg!(target_os = "macos") && p.exists() {
        cmd.arg("-R");
        cmd.arg(p);
    } else {
        cmd.arg(target);
    }
    cmd.spawn().is_ok()
}

#[cfg(windows)]
fn open_impl(path: &str) -> bool {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    Command::new("cmd")
        .args(["/C", "start", "", path])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .is_ok()
}

#[cfg(not(windows))]
fn open_impl(path: &str) -> bool {
    let program = if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    Command::new(program).arg(path).spawn().is_ok()
}
