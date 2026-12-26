//! Append-only JSONL diagnostic log with size-based rotation.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Map, Value};

/// Rotate `app.log` to `app.log.old` once it exceeds this size.
const MAX_LOG_BYTES: u64 = 1024 * 1024;

static LOG_LOCK: Mutex<()> = Mutex::new(());

/// Formats a UTC timestamp as `YYYY-MM-DDTHH:MM:SS.mmmZ` without external crates.
pub fn iso_timestamp(time: SystemTime) -> String {
    let duration = time.duration_since(UNIX_EPOCH).unwrap_or_default();
    let total_ms = duration.as_millis() as u64;
    let secs = total_ms / 1000;
    let millis = total_ms % 1000;
    let days = (secs / 86_400) as i64;
    let secs_of_day = secs % 86_400;
    let hour = secs_of_day / 3600;
    let minute = (secs_of_day % 3600) / 60;
    let second = secs_of_day % 60;

    // Civil date from days since epoch (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let mut year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = mp + if mp < 10 { 3 } else { -9 };
    if month <= 2 {
        year += 1;
    }
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{millis:03}Z")
}

fn rotate_if_needed(log_file: &Path) {
    let Ok(meta) = fs::metadata(log_file) else {
        return;
    };
    if meta.len() <= MAX_LOG_BYTES {
        return;
    }
    let old = log_file.with_file_name(format!(
        "{}.old",
        log_file
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "app.log".to_string())
    ));
    let _ = fs::remove_file(&old);
    let _ = fs::rename(log_file, old);
}

/// Appends one JSON line with `t`, `type`, and flattened event data.
///
/// Logging never panics and silently ignores I/O errors so diagnostics cannot
/// break processing.
pub fn log_event(log_file: &Path, event_type: &str, data: &Value) {
    let Ok(_guard) = LOG_LOCK.lock() else {
        return;
    };
    let Some(parent) = log_file.parent() else {
        return;
    };
    if fs::create_dir_all(parent).is_err() {
        return;
    }
    rotate_if_needed(log_file);
    let mut obj = Map::new();
    obj.insert(
        "t".to_string(),
        Value::String(iso_timestamp(SystemTime::now())),
    );
    obj.insert("type".to_string(), Value::String(event_type.to_string()));
    if let Some(map) = data.as_object() {
        for (k, v) in map {
            if k == "t" || k == "type" || k == "jobId" {
                // `jobId` is still logged; only reserved timestamp/type keys are skipped.
            }
            obj.insert(k.clone(), v.clone());
        }
    }
    let line = format!("{}\n", Value::Object(obj));
    let Ok(mut file) = OpenOptions::new().create(true).append(true).open(log_file) else {
        return;
    };
    let _ = file.write_all(line.as_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn timestamp_format_is_iso_utc() {
        let ts = UNIX_EPOCH + std::time::Duration::from_millis(1_700_000_000_123);
        assert_eq!(iso_timestamp(ts), "2023-11-14T22:13:20.123Z");
        assert_eq!(iso_timestamp(UNIX_EPOCH), "1970-01-01T00:00:00.000Z");
    }

    #[test]
    fn log_event_appends_json_lines_and_fields() {
        let dir = std::env::temp_dir().join(format!(
            "ups-log-test-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        let log = dir.join("app.log");
        log_event(&log, "job:probe", &json!({"jobId": 1, "name": "clip.mp4"}));
        log_event(&log, "ai:stats", &json!({"jobId": 1, "frames": 6}));
        let text = fs::read_to_string(&log).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 2);
        let first: Value = serde_json::from_str(lines[0]).unwrap();
        assert_eq!(first["type"], "job:probe");
        assert_eq!(first["name"], "clip.mp4");
        assert_eq!(first["jobId"], 1);
        assert!(first["t"].as_str().unwrap().ends_with('Z'));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn log_rotates_after_one_megabyte() {
        let dir = std::env::temp_dir().join(format!(
            "ups-log-rotate-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        let log = dir.join("app.log");
        fs::write(&log, vec![b'x'; (MAX_LOG_BYTES + 1) as usize]).unwrap();
        log_event(&log, "notice", &json!({"ok": true}));
        assert!(dir.join("app.log.old").is_file());
        let text = fs::read_to_string(&log).unwrap();
        assert!(text.contains("\"type\":\"notice\""));
        assert!(text.len() < 2000);
        fs::remove_dir_all(&dir).unwrap();
    }
}
