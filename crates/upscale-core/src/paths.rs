//! User-data directory resolution, temporary directory creation and stale-temp cleanup.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// Returns the application user-data directory, matching Electron's `%APPDATA%\UpscaleStudio`.
///
/// `UPS_USER_DATA_DIR` overrides the location for tests and development.
pub fn user_data_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("UPS_USER_DATA_DIR") {
        if !dir.is_empty() {
            return PathBuf::from(dir);
        }
    }
    if cfg!(windows) {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            if !appdata.is_empty() {
                return PathBuf::from(appdata).join("UpscaleStudio");
            }
        }
        if let Some(profile) = std::env::var_os("USERPROFILE") {
            if !profile.is_empty() {
                return PathBuf::from(profile)
                    .join("AppData")
                    .join("Roaming")
                    .join("UpscaleStudio");
            }
        }
    } else {
        if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME") {
            if !xdg.is_empty() {
                return PathBuf::from(xdg).join("UpscaleStudio");
            }
        }
        if let Some(home) = std::env::var_os("HOME") {
            if !home.is_empty() {
                return PathBuf::from(home).join(".config").join("UpscaleStudio");
            }
        }
    }
    std::env::temp_dir().join("UpscaleStudio")
}

fn random_suffix() -> String {
    const ALPHABET: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed) as u128;
    let mut x =
        nanos ^ (seq.wrapping_mul(0x9E37_79B9_7F4A_7C15)) ^ ((std::process::id() as u128) << 32);
    let mut out = String::with_capacity(6);
    for _ in 0..6 {
        x = x
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        out.push(ALPHABET[((x >> 32) as usize) % ALPHABET.len()] as char);
    }
    out
}

/// Creates a unique temporary directory under the system temp directory.
///
/// The directory name is `<prefix><6 random alphanumeric characters>`.
///
/// # Errors
///
/// Returns the underlying I/O error when no directory can be created.
pub fn make_temp_dir(prefix: &str) -> std::io::Result<PathBuf> {
    let base = std::env::temp_dir();
    for _ in 0..64 {
        let candidate = base.join(format!("{prefix}{}", random_suffix()));
        match fs::create_dir(&candidate) {
            Ok(()) => return Ok(candidate),
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(err),
        }
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::AlreadyExists,
        "could not allocate unique temporary directory",
    ))
}

fn is_stale_temp_name(name: &str) -> bool {
    let Some(suffix) = name.strip_prefix("upscalestudio-") else {
        return false;
    };
    let suffix = suffix.strip_prefix("view-").unwrap_or(suffix);
    suffix.len() == 6 && suffix.chars().all(|c| c.is_ascii_alphanumeric())
}

/// Removes leftover temp directories from previous crashed runs, matching only
/// `upscalestudio-<6 alnum>` and `upscalestudio-view-<6 alnum>`.
pub fn sweep_stale_temp(temp_dir: &Path) -> usize {
    let Ok(entries) = fs::read_dir(temp_dir) else {
        return 0;
    };
    let mut removed = 0;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if !is_stale_temp_name(name) {
            continue;
        }
        let path = entry.path();
        if path.is_dir() && fs::remove_dir_all(&path).is_ok() {
            removed += 1;
        }
    }
    removed
}

/// Removes a temporary directory with a few retries for transient Windows locks.
pub fn remove_dir_with_retry(dir: &Path) {
    for attempt in 0..6 {
        if !dir.exists() {
            return;
        }
        if fs::remove_dir_all(dir).is_ok() {
            return;
        }
        if attempt < 5 {
            std::thread::sleep(std::time::Duration::from_millis(120));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn temp_name_pattern_matches_expected_prefixes() {
        assert!(is_stale_temp_name("upscalestudio-abc123"));
        assert!(is_stale_temp_name("upscalestudio-view-A1b2C3"));
        assert!(!is_stale_temp_name("upscalestudio-abc12"));
        assert!(!is_stale_temp_name("upscalestudio-view-abc1234"));
        assert!(!is_stale_temp_name("upscalesomething-abc123"));
        assert!(!is_stale_temp_name("upscalestudio-abc-12"));
    }

    #[test]
    fn sweep_only_removes_matching_temp_dirs() {
        let root = make_temp_dir("ups-sweep-test-").unwrap();
        let stale = root.join("upscalestudio-abc123");
        let stale_view = root.join("upscalestudio-view-XyZ789");
        let keep = root.join("upscalestudio-tools-cache");
        let keep_other = root.join("other-dir");
        for dir in [&stale, &stale_view, &keep, &keep_other] {
            fs::create_dir_all(dir).unwrap();
            fs::write(dir.join("file.txt"), "x").unwrap();
        }
        assert_eq!(sweep_stale_temp(&root), 2);
        assert!(!stale.exists() && !stale_view.exists());
        assert!(keep.exists() && keep_other.exists());
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn make_temp_dir_creates_unique_directories() {
        let a = make_temp_dir("upscalestudio-").unwrap();
        let b = make_temp_dir("upscalestudio-").unwrap();
        assert_ne!(a, b);
        let name = a.file_name().unwrap().to_string_lossy().into_owned();
        assert!(is_stale_temp_name(&name));
        fs::remove_dir_all(a).unwrap();
        fs::remove_dir_all(b).unwrap();
    }
}
