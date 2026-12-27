//! Modular offline AI model discovery for Real-ESRGAN / Real-CUGAN NCNN models.
//!
//! Scans both the bundled `<tools_dir>/models` directory and an optional user
//! models directory (`<user_data_dir>/models`) for `.bin` + `.param` pairs.
//! Users can drop additional NCNN models into their local models folder and
//! select them completely offline without bloating the base installer.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::error::{CoreError, CoreResult};
use crate::process::run_simple;

/// Default bundled AI model name.
pub const DEFAULT_AI_MODEL: &str = "realesr-animevideov3";

/// A curated downloadable NCNN model hosted on official GitHub repositories.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CuratedModel {
    /// Model identifier & filename stem (e.g. `ultrasharp-4x`).
    pub id: &'static str,
    /// Direct HTTPS URL to the `.bin` weights file.
    pub bin_url: &'static str,
    /// Direct HTTPS URL to the `.param` architecture file.
    pub param_url: &'static str,
}

/// Official curated NCNN models that can be downloaded directly into the user models folder.
pub const CURATED_MODELS: &[CuratedModel] = &[
    CuratedModel {
        id: "upscayl-lite-4x",
        bin_url: "https://raw.githubusercontent.com/upscayl/upscayl/main/resources/models/upscayl-lite-4x.bin",
        param_url: "https://raw.githubusercontent.com/upscayl/upscayl/main/resources/models/upscayl-lite-4x.param",
    },
    CuratedModel {
        id: "digital-art-4x",
        bin_url: "https://raw.githubusercontent.com/upscayl/upscayl/main/resources/models/digital-art-4x.bin",
        param_url: "https://raw.githubusercontent.com/upscayl/upscayl/main/resources/models/digital-art-4x.param",
    },
    CuratedModel {
        id: "ultrasharp-4x",
        bin_url: "https://raw.githubusercontent.com/upscayl/upscayl/main/resources/models/ultrasharp-4x.bin",
        param_url: "https://raw.githubusercontent.com/upscayl/upscayl/main/resources/models/ultrasharp-4x.param",
    },
    CuratedModel {
        id: "remacri-4x",
        bin_url: "https://raw.githubusercontent.com/upscayl/upscayl/main/resources/models/remacri-4x.bin",
        param_url: "https://raw.githubusercontent.com/upscayl/upscayl/main/resources/models/remacri-4x.param",
    },
    CuratedModel {
        id: "high-fidelity-4x",
        bin_url: "https://raw.githubusercontent.com/upscayl/upscayl/main/resources/models/high-fidelity-4x.bin",
        param_url: "https://raw.githubusercontent.com/upscayl/upscayl/main/resources/models/high-fidelity-4x.param",
    },
];

/// Looks up a curated downloadable model by id.
pub fn find_curated_model(id: &str) -> Option<&'static CuratedModel> {
    let needle = id.trim();
    CURATED_MODELS.iter().find(|m| m.id == needle)
}

fn download_file_atomic(url: &str, dest: &Path) -> CoreResult<()> {
    let tmp = dest.with_extension("download.tmp");
    let _ = fs::remove_file(&tmp);
    let curl = if cfg!(windows) { "curl.exe" } else { "curl" };
    let args: Vec<String> = vec![
        "-fSL".into(),
        "--retry".into(),
        "2".into(),
        "--connect-timeout".into(),
        "15".into(),
        "-o".into(),
        tmp.to_string_lossy().into_owned(),
        url.into(),
    ];
    let res = run_simple(Path::new(curl), &args, None, Some(Duration::from_secs(300)));
    if res.code != 0 {
        let _ = fs::remove_file(&tmp);
        return Err(CoreError::new(
            "DOWNLOAD_FAILED",
            if res.stderr.trim().is_empty() {
                format!("curl exited with code {}", res.code)
            } else {
                res.stderr.trim().to_string()
            },
        ));
    }
    let size = fs::metadata(&tmp).map(|m| m.len()).unwrap_or(0);
    if size < 100 {
        let _ = fs::remove_file(&tmp);
        return Err(CoreError::new(
            "DOWNLOAD_FAILED",
            "downloaded file is empty",
        ));
    }
    fs::rename(&tmp, dest).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        CoreError::new("DOWNLOAD_FAILED", format!("rename failed: {e}"))
    })?;
    Ok(())
}

/// Downloads both `.param` and `.bin` files for a curated model atomically into `dest_dir`.
pub fn download_curated_model(id: &str, dest_dir: &Path) -> CoreResult<()> {
    let model = find_curated_model(id)
        .ok_or_else(|| CoreError::new("UNKNOWN_MODEL", format!("unknown model: {id}")))?;
    fs::create_dir_all(dest_dir)
        .map_err(|e| CoreError::new("DOWNLOAD_FAILED", format!("create dir failed: {e}")))?;
    let param_dest = dest_dir.join(format!("{}.param", model.id));
    let bin_dest = dest_dir.join(format!("{}.bin", model.id));
    download_file_atomic(model.param_url, &param_dest)?;
    if let Err(err) = download_file_atomic(model.bin_url, &bin_dest) {
        let _ = fs::remove_file(&param_dest);
        return Err(err);
    }
    Ok(())
}

/// A discovered local NCNN super-resolution model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiModelEntry {
    /// Model name passed to `realesrgan-ncnn-vulkan -n` (e.g. `realesr-animevideov3`).
    pub id: String,
    /// Human-readable label shown in the UI.
    pub label: String,
    /// Integer upscale factor passed to `-s` (2, 3, or 4).
    pub scale: u32,
    /// Directory passed to `-m` containing `<id>[-x<scale>].{bin,param}`.
    pub model_dir: PathBuf,
    /// True when bundled with the app; false for user-added models.
    pub builtin: bool,
}

/// Returns the user-writable local models directory inside `user_data_dir`.
pub fn user_models_dir(user_data_dir: &Path) -> PathBuf {
    user_data_dir.join("models")
}

/// Parses a model filename stem (without `.bin`/`.param`) into `(id, scale)`.
///
/// Examples:
/// - `realesr-animevideov3-x2` → `("realesr-animevideov3", 2)`
/// - `realesr-animevideov3-x4` → `("realesr-animevideov3", 4)`
/// - `realesrgan-x4plus` → `("realesrgan-x4plus", 4)`
/// - `realesr-general-x4v3` → `("realesr-general-x4v3", 4)`
pub fn parse_model_stem(stem: &str) -> (String, u32) {
    let trimmed = stem.trim();
    for (suffix, scale) in [("-x2", 2u32), ("-x3", 3u32), ("-x4", 4u32)] {
        if let Some(base) = trimmed.strip_suffix(suffix) {
            if !base.is_empty() {
                return (base.to_string(), scale);
            }
        }
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.contains("x4") || lower.contains("4x") {
        (trimmed.to_string(), 4)
    } else if lower.contains("x3") || lower.contains("3x") {
        (trimmed.to_string(), 3)
    } else {
        (trimmed.to_string(), 2)
    }
}

fn friendly_label(id: &str, scale: u32, builtin: bool) -> String {
    let tag = if builtin { "×" } else { "Custom ×" };
    match id {
        "realesr-animevideov3" => format!("Real-ESRGAN Fast ({tag}{scale})"),
        "realesrgan-x4plus" => format!("Real-ESRGAN Photo ({tag}{scale})"),
        "realesrgan-x4plus-anime" => format!("Real-ESRGAN Anime ({tag}{scale})"),
        "realesr-general-x4v3" => format!("Real-ESRGAN General v3 ({tag}{scale})"),
        "upscayl-lite-4x" => format!("Upscayl Lite ({tag}{scale})"),
        "digital-art-4x" => format!("Digital Art / Anime ({tag}{scale})"),
        "ultrasharp-4x" => format!("4x-UltraSharp ({tag}{scale})"),
        "remacri-4x" => format!("4x-Remacri Filmic ({tag}{scale})"),
        "high-fidelity-4x" => format!("High-Fidelity Photo ({tag}{scale})"),
        other => format!("{other} ({tag}{scale})"),
    }
}

fn scan_dir(
    dir: &Path,
    builtin: bool,
    seen: &mut HashSet<(String, u32)>,
    out: &mut Vec<AiModelEntry>,
) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut stems: Vec<String> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) == Some("param") {
            if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                let bin = dir.join(format!("{stem}.bin"));
                if bin.is_file() {
                    stems.push(stem.to_string());
                }
            }
        }
    }
    stems.sort();
    for stem in stems {
        let (id, scale) = parse_model_stem(&stem);
        if seen.insert((id.clone(), scale)) {
            let label = friendly_label(&id, scale, builtin);
            out.push(AiModelEntry {
                id,
                label,
                scale,
                model_dir: dir.to_path_buf(),
                builtin,
            });
        }
    }
}

/// Discovers all valid NCNN models across `<tools_dir>/models` and an optional
/// user models directory. The default bundled model is always placed first.
pub fn discover_ai_models(tools_dir: &Path, user_dir: Option<&Path>) -> Vec<AiModelEntry> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    scan_dir(&tools_dir.join("models"), true, &mut seen, &mut out);
    if let Some(udir) = user_dir {
        scan_dir(udir, false, &mut seen, &mut out);
    }
    // Keep the default fast model first when present.
    out.sort_by(|a, b| {
        let a_def = a.id == DEFAULT_AI_MODEL && a.scale == 2;
        let b_def = b.id == DEFAULT_AI_MODEL && b.scale == 2;
        b_def
            .cmp(&a_def)
            .then_with(|| b.builtin.cmp(&a.builtin))
            .then_with(|| a.id.cmp(&b.id))
            .then_with(|| a.scale.cmp(&b.scale))
    });
    out
}

/// Resolves a requested model id (or falls back to the first discovered model).
pub fn resolve_ai_model(
    requested: Option<&str>,
    tools_dir: &Path,
    user_dir: Option<&Path>,
) -> Option<AiModelEntry> {
    let models = discover_ai_models(tools_dir, user_dir);
    if let Some(req) = requested.map(str::trim).filter(|s| !s.is_empty()) {
        if let Some(found) = models.iter().find(|m| m.id == req) {
            return Some(found.clone());
        }
    }
    models.into_iter().next()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_model_stems_and_scales() {
        assert_eq!(
            parse_model_stem("realesr-animevideov3-x2"),
            ("realesr-animevideov3".into(), 2)
        );
        assert_eq!(
            parse_model_stem("realesr-animevideov3-x4"),
            ("realesr-animevideov3".into(), 4)
        );
        assert_eq!(
            parse_model_stem("realesrgan-x4plus"),
            ("realesrgan-x4plus".into(), 4)
        );
        assert_eq!(
            parse_model_stem("realesr-general-x4v3"),
            ("realesr-general-x4v3".into(), 4)
        );
        assert_eq!(
            parse_model_stem("ultrasharp-4x"),
            ("ultrasharp-4x".into(), 4)
        );
        assert_eq!(
            parse_model_stem("upscayl-lite-4x"),
            ("upscayl-lite-4x".into(), 4)
        );
        assert_eq!(parse_model_stem("custom-model"), ("custom-model".into(), 2));
    }

    #[test]
    fn discovers_builtin_and_user_models_ignoring_incomplete_pairs() {
        let dir = tempfile::tempdir().unwrap();
        let builtin_models = dir.path().join("tools").join("models");
        let user_models = dir.path().join("user-models");
        fs::create_dir_all(&builtin_models).unwrap();
        fs::create_dir_all(&user_models).unwrap();

        fs::write(builtin_models.join("realesr-animevideov3-x2.bin"), b"1").unwrap();
        fs::write(builtin_models.join("realesr-animevideov3-x2.param"), b"1").unwrap();
        // Incomplete user model (missing .bin) must be ignored
        fs::write(user_models.join("broken-x4.param"), b"1").unwrap();
        // Valid custom user model
        fs::write(user_models.join("realesr-general-x4v3.bin"), b"1").unwrap();
        fs::write(user_models.join("realesr-general-x4v3.param"), b"1").unwrap();

        let models = discover_ai_models(&dir.path().join("tools"), Some(&user_models));
        assert_eq!(models.len(), 2);
        assert_eq!(models[0].id, "realesr-animevideov3");
        assert!(models[0].builtin);
        assert_eq!(models[1].id, "realesr-general-x4v3");
        assert_eq!(models[1].scale, 4);
        assert!(!models[1].builtin);

        let resolved = resolve_ai_model(
            Some("realesr-general-x4v3"),
            &dir.path().join("tools"),
            Some(&user_models),
        )
        .unwrap();
        assert_eq!(resolved.id, "realesr-general-x4v3");
        assert_eq!(resolved.model_dir, user_models);
    }
}
