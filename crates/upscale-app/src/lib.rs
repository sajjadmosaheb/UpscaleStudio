//! Tauri 2 desktop shell for UpscaleStudio.
//!
//! Wires the platform-independent [`upscale_core`] job manager to Tauri
//! commands and events, provides settings/log paths under the same user-data
//! directory as the previous Electron build, and handles close-while-busy
//! cleanup.

mod commands;
mod state;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{json, Value};
use tauri::{Emitter, Manager, WindowEvent};

use upscale_core::jobs::JobManager;
use upscale_core::logging::log_event;
use upscale_core::paths::{sweep_stale_temp, user_data_dir};
use upscale_core::settings::load_settings;
use upscale_core::tools::{platform_key, resolve_tools_dir, tool_path};

use crate::state::{AppPaths, AppState};

fn basename(path: &str) -> String {
    Path::new(path)
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Builds the `job:done` log summary mirroring the previous Electron main process.
fn summarize_done(payload: &Value) -> Value {
    let mut obj = serde_json::Map::new();
    for key in [
        "status",
        "mode",
        "fallback",
        "encoderUsed",
        "outWidth",
        "outHeight",
        "sizeBytes",
        "elapsedMs",
        "errorCode",
        "error",
        "framesProcessed",
        "aiStats",
    ] {
        if let Some(v) = payload.get(key) {
            if !v.is_null() {
                obj.insert(key.to_string(), v.clone());
            }
        }
    }
    if let Some(out) = payload.get("outputPath").and_then(Value::as_str) {
        obj.insert("out".to_string(), Value::String(basename(out)));
    }
    if let Some(detail) = payload.get("detail").and_then(Value::as_str) {
        obj.insert(
            "detail".to_string(),
            Value::String(detail.chars().take(800).collect()),
        );
    }
    Value::Object(obj)
}

/// Runs the Tauri application.
pub fn run() {
    let e2e = std::env::var("UPS_E2E").ok().as_deref() == Some("1");
    let data_dir: PathBuf = user_data_dir();
    let log_path = data_dir.join("app.log");

    // Panics are written to app.log as `uncaught` events instead of being lost
    // in a GUI process without a console.
    {
        let panic_log = log_path.clone();
        std::panic::set_hook(Box::new(move |info| {
            log_event(
                &panic_log,
                "uncaught",
                &json!({ "message": info.to_string() }),
            );
        }));
    }

    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.show();
                let _ = window.set_focus();
            }
        }))
        .setup(move |app| {
            sweep_stale_temp(&std::env::temp_dir());

            let exe_dir = std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(Path::to_path_buf));
            let override_dir = std::env::var_os("UPS_TOOLS_DIR")
                .filter(|s| !s.is_empty())
                .map(PathBuf::from);
            let tools_dir = resolve_tools_dir(
                override_dir.as_deref(),
                exe_dir.as_deref(),
                exe_dir.as_deref(),
            );
            let ai_available = tools_dir
                .as_ref()
                .map(|dir| tool_path(dir, "realesrgan-ncnn-vulkan").is_file())
                .unwrap_or(false);
            let settings = load_settings(&data_dir);
            let paths = AppPaths {
                data_dir: data_dir.clone(),
                log_path: log_path.clone(),
                has_tools: tools_dir.is_some(),
                tools_dir: tools_dir.clone(),
                ai_available,
            };

            let jobs_tools_dir =
                tools_dir.unwrap_or_else(|| data_dir.join("tools").join(platform_key()));

            let app_handle = app.handle().clone();
            let progress_handle = app_handle.clone();
            let emit_progress = Arc::new(move |payload: Value| {
                let _ = progress_handle.emit("job:progress", payload);
            });

            let notice_handle = app_handle.clone();
            let notice_log = log_path.clone();
            let emit_notice = Arc::new(move |payload: Value| {
                log_event(&notice_log, "notice", &payload);
                let _ = notice_handle.emit("job:notice", payload);
            });

            let event_log = log_path.clone();
            let on_event = Arc::new(move |event_type: &str, data: &Value| {
                log_event(&event_log, event_type, data);
            });

            let done_handle = app_handle.clone();
            let done_log = log_path.clone();
            let on_done = Arc::new(move |payload: Value| {
                let summary = summarize_done(&payload);
                log_event(&done_log, "job:done", &summary);
                let _ = done_handle.emit("job:done", payload);
            });

            let jobs = Arc::new(JobManager::new(
                jobs_tools_dir,
                emit_progress,
                emit_notice,
                on_event,
                on_done,
            ));
            jobs.set_user_models_dir(upscale_core::user_models_dir(&data_dir));

            let state = AppState {
                paths,
                jobs,
                settings: Mutex::new(settings),
                hardware: Mutex::new(None),
                e2e,
                closing: AtomicBool::new(false),
            };
            app.manage(state);

            // Close-while-busy: cancel the running job, wait for cleanup (up to
            // 10 seconds) and only then exit. Incomplete output and temp folders
            // are removed by the job manager during cancellation.
            if let Some(window) = app.get_webview_window("main") {
                let handle = app_handle.clone();
                window.on_window_event(move |event| {
                    if let WindowEvent::CloseRequested { api, .. } = event {
                        let state = handle.state::<AppState>();
                        if !state.jobs.busy() {
                            return;
                        }
                        api.prevent_close();
                        if state.closing.swap(true, Ordering::SeqCst) {
                            return;
                        }
                        let quit_log = state.paths.log_path.clone();
                        log_event(&quit_log, "app:quit-while-busy", &json!({}));
                        let h = handle.clone();
                        std::thread::spawn(move || {
                            let finished = Arc::new(AtomicBool::new(false));
                            let timeout_done = Arc::clone(&finished);
                            let h_timeout = h.clone();
                            std::thread::spawn(move || {
                                std::thread::sleep(Duration::from_secs(10));
                                if !timeout_done.swap(true, Ordering::SeqCst) {
                                    let st = h_timeout.state::<AppState>();
                                    log_event(&st.paths.log_path, "app:quit-timeout", &json!({}));
                                    h_timeout.exit(0);
                                }
                            });
                            {
                                let st = h.state::<AppState>();
                                let _ = st.jobs.cancel_and_wait();
                            }
                            if !finished.swap(true, Ordering::SeqCst) {
                                let st = h.state::<AppState>();
                                log_event(&st.paths.log_path, "app:quit-clean", &json!({}));
                                h.exit(0);
                            }
                        });
                    }
                });
            }

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_app_info,
            commands::get_settings,
            commands::save_settings,
            commands::detect_hardware,
            commands::list_ai_models,
            commands::download_ai_model,
            commands::open_models_dir,
            commands::pick_file,
            commands::pick_files,
            commands::pick_image_files,
            commands::probe_video,
            commands::probe_image,
            commands::make_thumbnail,
            commands::make_compare,
            commands::start_job,
            commands::cancel_job,
            commands::reveal_path,
            commands::open_path,
            commands::open_external_url,
        ]);

    builder
        .run(tauri::generate_context!())
        .expect("error while running UpscaleStudio");
}
