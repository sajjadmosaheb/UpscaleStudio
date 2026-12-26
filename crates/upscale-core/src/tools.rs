//! Tool-directory and executable-name resolution.

use std::path::{Path, PathBuf};

/// Returns the platform key used by the bundled tools layout (`windows-x64` on Windows).
pub fn platform_key() -> String {
    let os = if cfg!(windows) {
        "win32"
    } else if cfg!(target_os = "macos") {
        "darwin"
    } else {
        "linux"
    };
    let arch = if cfg!(target_arch = "x86_64") {
        "x64"
    } else if cfg!(target_arch = "aarch64") {
        "arm64"
    } else if cfg!(target_arch = "x86") {
        "ia32"
    } else {
        std::env::consts::ARCH
    };
    format!("{os}-{arch}")
}

/// Appends `.exe` on Windows to a tool basename.
pub fn exe_name(base: &str) -> String {
    if cfg!(windows) {
        format!("{base}.exe")
    } else {
        base.to_string()
    }
}

/// Returns the full path to a tool inside a tools directory.
pub fn tool_path(tools_dir: &Path, base: &str) -> PathBuf {
    tools_dir.join(exe_name(base))
}

fn has_ffmpeg_pair(dir: &Path) -> bool {
    dir.join(exe_name("ffmpeg")).is_file() && dir.join(exe_name("ffprobe")).is_file()
}

/// Resolves the tools directory from an explicit environment override, then the
/// packaged exe-relative layout, then development directories.
///
/// Candidate order:
/// 1. `override_dir` (from `UPS_TOOLS_DIR`)
/// 2. `<exe_dir>/tools/<platform-key>`
/// 3. `<app_dir>/tools/<platform-key>`
/// 4. `<app_dir>/resources/<platform-key>` and `<app_dir>/resources/tools/<platform-key>`
pub fn resolve_tools_dir(
    override_dir: Option<&Path>,
    exe_dir: Option<&Path>,
    app_dir: Option<&Path>,
) -> Option<PathBuf> {
    let key = platform_key();
    let mut candidates = Vec::new();
    if let Some(dir) = override_dir {
        candidates.push(dir.to_path_buf());
    }
    if let Some(dir) = exe_dir {
        candidates.push(dir.join("tools").join(&key));
        candidates.push(dir.join("resources").join("tools").join(&key));
        candidates.push(dir.join("resources").join(&key));
    }
    if let Some(dir) = app_dir {
        candidates.push(dir.join("tools").join(&key));
        candidates.push(dir.join("resources").join(&key));
        candidates.push(dir.join("resources").join("tools").join(&key));
    }
    candidates.into_iter().find(|dir| has_ffmpeg_pair(dir))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "ups-tools-test-{tag}-{}-{}",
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
    fn resolve_dev_and_packaged_layouts() {
        let root = temp_dir("resolve");
        let key = platform_key();
        let dev_app = root.join("dev");
        let tools = dev_app.join("tools").join(&key);
        fs::create_dir_all(&tools).unwrap();
        fs::write(tools.join(exe_name("ffmpeg")), "x").unwrap();
        fs::write(tools.join(exe_name("ffprobe")), "x").unwrap();

        assert_eq!(
            resolve_tools_dir(None, None, Some(&dev_app)),
            Some(tools.clone())
        );

        // Packaged exe-relative layout: <exe_dir>/tools/<key>.
        let exe_dir = root.join("pkg");
        let pkg_tools = exe_dir.join("tools").join(&key);
        fs::create_dir_all(&pkg_tools).unwrap();
        fs::write(pkg_tools.join(exe_name("ffmpeg")), "x").unwrap();
        fs::write(pkg_tools.join(exe_name("ffprobe")), "x").unwrap();
        assert_eq!(
            resolve_tools_dir(None, Some(&exe_dir), None),
            Some(pkg_tools.clone())
        );

        // Explicit override wins.
        assert_eq!(
            resolve_tools_dir(Some(&tools), Some(&exe_dir), None),
            Some(tools)
        );
        // Missing dirs return None.
        assert_eq!(
            resolve_tools_dir(None, Some(&root.join("nope")), Some(&root.join("nope2"))),
            None
        );
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn exe_name_matches_target_platform() {
        let ff = exe_name("ffmpeg");
        if cfg!(windows) {
            assert_eq!(ff, "ffmpeg.exe");
        } else {
            assert_eq!(ff, "ffmpeg");
        }
    }
}
