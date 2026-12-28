//! Platform-independent processing core for UpscaleStudio.
//!
//! The crate contains pure helpers ([`filters`]), tool resolution ([`tools`]),
//! ffprobe parsing ([`probe`]), process execution ([`process`]), settings,
//! logging, preview/compare generation and the [`jobs`] manager that drives
//! ffmpeg and Real-ESRGAN. It has no GUI dependencies so all of it is unit and
//! integration testable on any platform.

pub mod compare;
pub mod error;
pub mod filters;
pub mod hardware;
pub mod images;
pub mod jobs;
pub mod logging;
pub mod models;
pub mod paths;
pub mod probe;
pub mod process;
pub mod settings;
pub mod tools;

pub use error::{CoreError, CoreResult};
pub use filters::{
    ai_batch_limit, ai_fast_model, ai_resource_plan, build_ai_encode_filter, build_fast_filter,
    build_output_name, build_smart_filter, choose_audio_strategy, choose_encode_settings,
    clamp_percent, compute_output_size, etas_from_speed, extract_ai_progress_updates,
    extract_progress_updates, is_software_gpu, normalize_ai_jobs, normalize_ai_tile,
    normalize_rotation, normalize_target_height, normalize_trim, parse_ai_gpu_lines,
    parse_ai_resource, parse_ratio, percent_from_time, pick_preview_time, AiModelSpec, AiResource,
    AudioMode, AudioStrategy, EncodeSettings, FfmpegProgress, FilterOutput, OutputDims,
    ProgressParse, Quality, RunMode, TrimRange, VideoCodec, AI_BATCH_SIZE, AI_FIRST_BATCH,
    AI_JOBS_DEFAULT, TARGET_HEIGHTS,
};
pub use hardware::{detect_hardware, HardwareCapabilities, HwEncoder};
pub use images::{
    build_image_filter, build_image_output_name, compute_image_output_size, is_image_path,
    make_image_compare, make_image_thumbnail, normalize_image_scale, probe_image, ImageFormat,
    ImageInfo, IMAGE_EXTENSIONS, IMAGE_SCALES,
};
pub use models::{
    discover_ai_models, download_curated_model, find_curated_model, parse_model_stem,
    resolve_ai_model, user_models_dir, AiModelEntry, CuratedModel, CURATED_MODELS,
    DEFAULT_AI_MODEL,
};
pub use probe::{format_fps, parse_fraction, parse_probe, probe_video, VideoInfo};
pub use settings::{
    load_settings, sanitize, save_settings, save_settings_checked, Language, Settings,
};
