//! Shared application state for the Tauri shell.

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use upscale_core::jobs::JobManager;
use upscale_core::{HardwareCapabilities, Settings};

/// Resolved filesystem locations and tool availability.
#[derive(Debug, Clone)]
pub struct AppPaths {
    /// User data directory (settings.json, app.log).
    pub data_dir: PathBuf,
    /// Log file inside [`AppPaths::data_dir`].
    pub log_path: PathBuf,
    /// Resolved tools directory when ffmpeg/ffprobe were found.
    pub tools_dir: Option<PathBuf>,
    /// True when a usable tools directory was resolved.
    pub has_tools: bool,
    /// True when Real-ESRGAN exists in the tools directory.
    pub ai_available: bool,
}

/// State managed by Tauri and shared with commands and callbacks.
pub struct AppState {
    /// Resolved paths.
    pub paths: AppPaths,
    /// Processing job manager.
    pub jobs: Arc<JobManager>,
    /// Last loaded/saved sanitized settings.
    pub settings: Mutex<Settings>,
    /// Cached hardware capabilities (Vulkan GPU & verified HW encoders).
    pub hardware: Mutex<Option<HardwareCapabilities>>,
    /// True when `UPS_E2E=1` (exposes renderer test hooks).
    pub e2e: bool,
    /// Set once a quit-while-busy cleanup has started.
    pub closing: AtomicBool,
}

impl AppState {
    /// Returns the current settings, falling back to defaults on lock poisoning.
    pub fn current_settings(&self) -> Settings {
        self.settings
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone()
    }
}
