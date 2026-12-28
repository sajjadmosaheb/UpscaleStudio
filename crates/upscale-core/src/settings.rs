//! Persistent user settings stored in a JSON file inside the app data directory.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::filters::{AiResource, Quality, RunMode, VideoCodec, TARGET_HEIGHTS};
use crate::images::{ImageFormat, IMAGE_SCALES};
use crate::models::DEFAULT_AI_MODEL;

/// UI language selection (`fa` = Persian RTL, `en` = English LTR).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    /// Persian (RTL) — default.
    #[default]
    Fa,
    /// English (LTR).
    En,
}

impl Language {
    /// Lowercase wire representation.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Fa => "fa",
            Self::En => "en",
        }
    }
}

fn default_hw_encode() -> bool {
    true
}

fn default_preserve_streams() -> bool {
    true
}

fn default_ai_model() -> String {
    DEFAULT_AI_MODEL.to_string()
}

fn default_image_scale() -> u32 {
    2
}

/// User-facing settings persisted between runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    /// Target output short side (1080, 1440 or 2160).
    pub target_height: u32,
    /// Processing mode.
    pub mode: RunMode,
    /// AI resource profile (how much CPU/RAM AI processing may use).
    pub ai_resource: AiResource,
    /// Selected AI model identifier (e.g. `realesr-animevideov3`).
    #[serde(default = "default_ai_model")]
    pub ai_model: String,
    /// Output quality preset.
    pub quality: Quality,
    /// Output video codec (`h264`, `h265`, or `av1`).
    #[serde(default)]
    pub codec: VideoCodec,
    /// Preserve subtitles and chapters when present.
    #[serde(default = "default_preserve_streams")]
    pub preserve_streams: bool,
    /// UI language (`"fa"` or `"en"`).
    #[serde(default)]
    pub language: Language,
    /// Use verified hardware video encoding (NVENC/QSV/AMF/VAAPI) when available.
    #[serde(default = "default_hw_encode")]
    pub hw_encode: bool,
    /// Still-image upscale factor (`2` or `4`).
    #[serde(default = "default_image_scale")]
    pub image_scale: u32,
    /// Still-image output format (`png`, `jpg`, or `webp`).
    #[serde(default)]
    pub image_format: ImageFormat,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            target_height: 1080,
            mode: RunMode::Fast,
            ai_resource: AiResource::Auto,
            ai_model: default_ai_model(),
            quality: Quality::Balanced,
            codec: VideoCodec::H264,
            preserve_streams: true,
            language: Language::Fa,
            hw_encode: true,
            image_scale: 2,
            image_format: ImageFormat::Png,
        }
    }
}

/// Sanitizes arbitrary JSON into valid settings, using defaults for invalid fields.
pub fn sanitize(input: Option<&Value>) -> Settings {
    let mut s = Settings::default();
    let Some(obj) = input.and_then(Value::as_object) else {
        return s;
    };
    if let Some(th) = obj.get("targetHeight") {
        let n = match th {
            Value::Number(n) => n.as_u64().map(|v| v as u32),
            Value::String(text) => text.trim().parse::<u32>().ok(),
            _ => None,
        };
        if let Some(n) = n {
            if TARGET_HEIGHTS.contains(&n) {
                s.target_height = n;
            }
        }
    }
    if let Some(mode) = obj.get("mode").and_then(Value::as_str) {
        match mode {
            "fast" => s.mode = RunMode::Fast,
            "smart" => s.mode = RunMode::Smart,
            "ai" => s.mode = RunMode::Ai,
            _ => {}
        }
    }
    if let Some(resource) = obj.get("aiResource").and_then(Value::as_str) {
        match resource {
            "light" => s.ai_resource = AiResource::Light,
            "eco" => s.ai_resource = AiResource::Eco,
            _ => {}
        }
    }
    if let Some(quality) = obj.get("quality").and_then(Value::as_str) {
        match quality {
            "max" => s.quality = Quality::Max,
            "balanced" => s.quality = Quality::Balanced,
            "fast" => s.quality = Quality::Fast,
            _ => {}
        }
    }
    if let Some(model) = obj.get("aiModel").and_then(Value::as_str) {
        let m = model.trim();
        if !m.is_empty()
            && !matches!(m, "best" | "fast")
            && m.len() <= 80
            && m.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        {
            s.ai_model = m.to_string();
        }
    }
    if let Some(codec) = obj.get("codec").and_then(Value::as_str) {
        match codec {
            "h264" => s.codec = VideoCodec::H264,
            "h265" | "hevc" => s.codec = VideoCodec::H265,
            "av1" => s.codec = VideoCodec::Av1,
            _ => {}
        }
    }
    if let Some(preserve) = obj.get("preserveStreams").and_then(Value::as_bool) {
        s.preserve_streams = preserve;
    }
    if let Some(lang) = obj.get("language").and_then(Value::as_str) {
        match lang {
            "en" => s.language = Language::En,
            "fa" => s.language = Language::Fa,
            _ => {}
        }
    }
    if let Some(hw) = obj.get("hwEncode").and_then(Value::as_bool) {
        s.hw_encode = hw;
    }
    if let Some(scale) = obj.get("imageScale") {
        let n = match scale {
            Value::Number(n) => n.as_u64().map(|v| v as u32),
            Value::String(text) => text.trim().parse::<u32>().ok(),
            _ => None,
        };
        if let Some(n) = n {
            if IMAGE_SCALES.contains(&n) {
                s.image_scale = n;
            }
        }
    }
    if let Some(fmt) = obj.get("imageFormat").and_then(Value::as_str) {
        match fmt.trim().to_ascii_lowercase().as_str() {
            "png" => s.image_format = ImageFormat::Png,
            "jpg" | "jpeg" => s.image_format = ImageFormat::Jpg,
            "webp" => s.image_format = ImageFormat::Webp,
            _ => {}
        }
    }
    s
}

/// Returns the settings file path inside a user data directory.
pub fn settings_file(user_data_dir: &Path) -> PathBuf {
    user_data_dir.join("settings.json")
}

/// Loads settings, returning defaults for missing or malformed files.
pub fn load_settings(user_data_dir: &Path) -> Settings {
    let Ok(raw) = fs::read_to_string(settings_file(user_data_dir)) else {
        return Settings::default();
    };
    let Ok(value) = serde_json::from_str::<Value>(&raw) else {
        return Settings::default();
    };
    sanitize(Some(&value))
}

/// Sanitizes, writes atomically (`.tmp` then rename), and returns the saved settings.
///
/// Write errors are ignored intentionally; settings are best-effort and must not
/// break the rest of the application.
pub fn save_settings(user_data_dir: &Path, input: &Value) -> Settings {
    let clean = sanitize(Some(input));
    let _ = save_settings_checked(user_data_dir, &clean);
    clean
}

/// Checked variant used by tests that need to assert persistence succeeded.
pub fn save_settings_checked(user_data_dir: &Path, settings: &Settings) -> std::io::Result<()> {
    fs::create_dir_all(user_data_dir)?;
    let file = settings_file(user_data_dir);
    let tmp = user_data_dir.join("settings.json.tmp");
    let text = serde_json::to_string_pretty(settings).map_err(std::io::Error::other)?;
    fs::write(&tmp, text)?;
    fs::rename(&tmp, &file)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "ups-settings-test-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn sanitize_replaces_invalid_fields_with_defaults() {
        assert_eq!(sanitize(None), Settings::default());
        assert_eq!(
            sanitize(Some(
                &json!({"targetHeight": 2160, "mode": "ai", "aiResource": "eco", "aiModel": "realesr-general-x4v3", "quality": "max", "codec": "h265", "preserveStreams": false, "language": "en", "hwEncode": false})
            )),
            Settings {
                target_height: 2160,
                mode: RunMode::Ai,
                ai_resource: AiResource::Eco,
                ai_model: "realesr-general-x4v3".to_string(),
                quality: Quality::Max,
                codec: VideoCodec::H265,
                preserve_streams: false,
                language: Language::En,
                hw_encode: false,
                image_scale: 2,
                image_format: ImageFormat::Png,
            }
        );
        assert_eq!(
            sanitize(Some(
                &json!({"targetHeight": 999, "mode": "hack", "aiResource": "x", "quality": "ultra", "codec": "vp9", "language": "zz", "hwEncode": "yes"})
            )),
            Settings::default()
        );
        // Legacy settings.json from older versions may still carry `aiModel: "best"`;
        // it must be ignored without breaking the new fields.
        assert_eq!(
            sanitize(Some(&json!({"aiModel": "best", "aiResource": "light"}))),
            Settings {
                ai_resource: AiResource::Light,
                ..Settings::default()
            }
        );
        assert_eq!(
            sanitize(Some(
                &json!({"targetHeight": "1440", "mode": "fast", "quality": "fast"})
            )),
            Settings {
                target_height: 1440,
                mode: RunMode::Fast,
                ai_resource: AiResource::Auto,
                quality: Quality::Fast,
                ..Settings::default()
            }
        );
    }

    #[test]
    fn save_and_load_roundtrip_and_corrupt_file() {
        let dir = temp_dir("roundtrip");
        assert_eq!(load_settings(&dir), Settings::default());
        let saved = save_settings(
            &dir,
            &json!({"targetHeight": 1440, "mode": "ai", "aiResource": "light", "quality": "max", "language": "en", "hwEncode": false}),
        );
        assert_eq!(saved, load_settings(&dir));
        assert_eq!(saved.target_height, 1440);
        assert_eq!(saved.language, Language::En);
        assert!(!saved.hw_encode);
        fs::write(settings_file(&dir), "{not json").unwrap();
        assert_eq!(load_settings(&dir), Settings::default());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn serialized_field_names_match_frontend_contract() {
        let text = serde_json::to_string(&Settings::default()).unwrap();
        for key in [
            "targetHeight",
            "mode",
            "aiResource",
            "quality",
            "language",
            "hwEncode",
        ] {
            assert!(text.contains(key), "missing {key} in {text}");
        }
        assert!(!text.contains("target_height"));
        assert!(!text.contains("hw_encode"));
    }
}
