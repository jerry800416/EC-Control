use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};

const MAX_LOG_BYTES: u64 = 256 * 1024;
const DEDUP_WINDOW: Duration = Duration::from_secs(60);
const LOG_FILE_NAME: &str = "app.log";
const BACKUP_LOG_FILE_NAME: &str = "app.log.1";

#[derive(Default)]
struct LogState {
    path: Option<PathBuf>,
    last_key: Option<(String, String, String)>,
    repeat_count: usize,
    last_logged_at: Option<Instant>,
}

static LOG_STATE: OnceLock<Mutex<LogState>> = OnceLock::new();

fn state() -> &'static Mutex<LogState> {
    LOG_STATE.get_or_init(|| Mutex::new(LogState::default()))
}

#[cfg(windows)]
fn format_now_timestamp() -> String {
    #[repr(C)]
    struct SystemTimeWin {
        year: u16,
        month: u16,
        day_of_week: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        milliseconds: u16,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetLocalTime(lp_system_time: *mut SystemTimeWin);
    }

    let mut st = SystemTimeWin {
        year: 0,
        month: 0,
        day_of_week: 0,
        day: 0,
        hour: 0,
        minute: 0,
        second: 0,
        milliseconds: 0,
    };
    unsafe {
        GetLocalTime(&mut st);
    }
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        st.year, st.month, st.day, st.hour, st.minute, st.second
    )
}

#[cfg(not(windows))]
fn format_now_timestamp() -> String {
    format_unix_timestamp(current_unix_secs())
}

#[cfg(not(windows))]
fn current_unix_secs() -> u64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

#[cfg(any(test, not(windows)))]
fn format_unix_timestamp(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let hour = rem / 3_600;
    let minute = (rem % 3_600) / 60;
    let second = rem % 60;

    // Howard Hinnant's civil_from_days algorithm.
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let mut year = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    if month <= 2 {
        year += 1;
    }

    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02} UTC")
}

fn normalize_level(level: &str) -> &'static str {
    match level.trim().to_ascii_uppercase().as_str() {
        "WARN" | "WARNING" => "WARN",
        "ERROR" | "ERR" => "ERROR",
        _ => "INFO",
    }
}

fn sanitize_message(message: &str) -> String {
    let joined = message
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" | ");
    if joined.is_empty() {
        "(empty)".to_string()
    } else {
        joined
    }
}

fn backup_path(path: &Path) -> PathBuf {
    match path.parent() {
        Some(parent) => parent.join(BACKUP_LOG_FILE_NAME),
        None => PathBuf::from(BACKUP_LOG_FILE_NAME),
    }
}

pub fn resolve_log_path(app: &AppHandle) -> PathBuf {
    app.path()
        .app_log_dir()
        .unwrap_or_else(|_| std::env::temp_dir().join("ec-control"))
        .join(LOG_FILE_NAME)
}

fn resolve_or_cache_path(state: &mut LogState, app: Option<&AppHandle>) -> PathBuf {
    if let Some(path) = &state.path {
        return path.clone();
    }
    let path = match app {
        Some(handle) => resolve_log_path(handle),
        None => std::env::temp_dir()
            .join("ec-control")
            .join(LOG_FILE_NAME),
    };
    state.path = Some(path.clone());
    path
}

fn write_line_with_rotation(path: &Path, line: &str, max_bytes: u64) {
    if let Some(parent) = path.parent() {
        if fs::create_dir_all(parent).is_err() {
            return;
        }
    }
    if let Ok(metadata) = fs::metadata(path) {
        if metadata.len() >= max_bytes {
            let backup = backup_path(path);
            let _ = fs::remove_file(&backup);
            let _ = fs::rename(path, backup);
        }
    }
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "{line}");
    }
}

fn flush_repeats_with_ts(state: &mut LogState, path: &Path, max_bytes: u64, timestamp: &str) {
    if state.repeat_count > 0 {
        let line = format!(
            "[{timestamp}] [INFO] [logger] Previous message repeated {} more time(s)",
            state.repeat_count
        );
        write_line_with_rotation(path, &line, max_bytes);
        state.repeat_count = 0;
    }
}

#[allow(clippy::too_many_arguments)]
fn append_entry_with_ts(
    state: &mut LogState,
    path: &Path,
    level: &str,
    category: &str,
    message: &str,
    max_bytes: u64,
    dedup_window: Duration,
    now_instant: Instant,
    timestamp: &str,
) {
    let normalized_level = normalize_level(level);
    let sanitized_category = sanitize_message(category);
    let sanitized_message = sanitize_message(message);
    let key = (
        normalized_level.to_string(),
        sanitized_category.clone(),
        sanitized_message.clone(),
    );

    if state.last_key.as_ref() == Some(&key)
        && state
            .last_logged_at
            .is_some_and(|last| now_instant.saturating_duration_since(last) < dedup_window)
    {
        state.repeat_count += 1;
        return;
    }

    flush_repeats_with_ts(state, path, max_bytes, timestamp);
    let line = format!(
        "[{timestamp}] [{normalized_level}] [{sanitized_category}] {sanitized_message}"
    );
    write_line_with_rotation(path, &line, max_bytes);
    state.last_key = Some(key);
    state.last_logged_at = Some(now_instant);
    state.repeat_count = 0;
}

#[cfg(test)]
#[allow(clippy::too_many_arguments)]
fn append_entry(
    state: &mut LogState,
    path: &Path,
    level: &str,
    category: &str,
    message: &str,
    max_bytes: u64,
    dedup_window: Duration,
    now_instant: Instant,
    now_unix_secs: u64,
) {
    let ts = format_unix_timestamp(now_unix_secs);
    append_entry_with_ts(
        state,
        path,
        level,
        category,
        message,
        max_bytes,
        dedup_window,
        now_instant,
        &ts,
    );
}

fn read_combined_with_ts(state: &mut LogState, path: &Path, max_bytes: u64, timestamp: &str) -> String {
    flush_repeats_with_ts(state, path, max_bytes, timestamp);
    let mut parts = Vec::new();
    let backup = backup_path(path);
    if let Ok(content) = fs::read_to_string(backup) {
        let trimmed = content.trim_end_matches(['\r', '\n']);
        if !trimmed.is_empty() {
            parts.push(trimmed.to_string());
        }
    }
    if let Ok(content) = fs::read_to_string(path) {
        let trimmed = content.trim_end_matches(['\r', '\n']);
        if !trimmed.is_empty() {
            parts.push(trimmed.to_string());
        }
    }
    let body = if parts.is_empty() {
        "(No application log entries yet)".to_string()
    } else {
        parts.join("\n")
    };
    format!("# Log file: {}\n{}", path.display(), body)
}

#[cfg(test)]
fn read_combined(state: &mut LogState, path: &Path, max_bytes: u64, now_unix_secs: u64) -> String {
    let ts = format_unix_timestamp(now_unix_secs);
    read_combined_with_ts(state, path, max_bytes, &ts)
}

fn clear_at_with_ts(
    state: &mut LogState,
    path: &Path,
    now_instant: Instant,
    timestamp: &str,
) -> Result<(), String> {
    state.last_key = None;
    state.repeat_count = 0;
    state.last_logged_at = None;

    let backup = backup_path(path);
    if let Err(error) = fs::remove_file(&backup) {
        if error.kind() != std::io::ErrorKind::NotFound {
            return Err(format!("Unable to remove backup log file: {error}"));
        }
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("Unable to create log directory: {error}"))?;
    }
    let message = "Application log cleared";
    let line = format!("[{timestamp}] [INFO] [app] {message}\n");
    fs::write(path, line).map_err(|error| format!("Unable to clear log file: {error}"))?;
    state.last_key = Some(("INFO".to_string(), "app".to_string(), message.to_string()));
    state.last_logged_at = Some(now_instant);
    Ok(())
}

#[cfg(test)]
fn clear_at(
    state: &mut LogState,
    path: &Path,
    now_instant: Instant,
    now_unix_secs: u64,
) -> Result<(), String> {
    let ts = format_unix_timestamp(now_unix_secs);
    clear_at_with_ts(state, path, now_instant, &ts)
}

pub fn init(app: &AppHandle) {
    let path = resolve_log_path(app);
    if let Ok(mut guard) = state().lock() {
        guard.path = Some(path.clone());
        let message = format!(
            "Application started (version {}, os={})",
            env!("CARGO_PKG_VERSION"),
            std::env::consts::OS
        );
        let ts = format_now_timestamp();
        append_entry_with_ts(
            &mut guard,
            &path,
            "INFO",
            "app",
            &message,
            MAX_LOG_BYTES,
            DEDUP_WINDOW,
            Instant::now(),
            &ts,
        );
    }
}

pub fn log_entry(app: Option<&AppHandle>, level: &str, category: &str, message: &str) {
    if let Ok(mut guard) = state().lock() {
        let path = resolve_or_cache_path(&mut guard, app);
        let ts = format_now_timestamp();
        append_entry_with_ts(
            &mut guard,
            &path,
            level,
            category,
            message,
            MAX_LOG_BYTES,
            DEDUP_WINDOW,
            Instant::now(),
            &ts,
        );
    }
}

pub fn info(app: Option<&AppHandle>, category: &str, message: &str) {
    log_entry(app, "INFO", category, message);
}

pub fn warn(app: Option<&AppHandle>, category: &str, message: &str) {
    log_entry(app, "WARN", category, message);
}

pub fn error(app: Option<&AppHandle>, category: &str, message: &str) {
    log_entry(app, "ERROR", category, message);
}

pub fn read_all(app: &AppHandle) -> String {
    if let Ok(mut guard) = state().lock() {
        let path = resolve_or_cache_path(&mut guard, Some(app));
        let ts = format_now_timestamp();
        read_combined_with_ts(&mut guard, &path, MAX_LOG_BYTES, &ts)
    } else {
        "Unable to read application log: logger lock poisoned".to_string()
    }
}

pub fn clear(app: &AppHandle) -> Result<String, String> {
    let mut guard = state()
        .lock()
        .map_err(|_| "Unable to clear application log: logger lock poisoned".to_string())?;
    let path = resolve_or_cache_path(&mut guard, Some(app));
    let ts = format_now_timestamp();
    clear_at_with_ts(&mut guard, &path, Instant::now(), &ts)?;
    Ok(read_combined_with_ts(&mut guard, &path, MAX_LOG_BYTES, &ts))
}

#[cfg(test)]
mod tests {
    use super::{
        append_entry, backup_path, clear_at, format_unix_timestamp, read_combined, LogState,
        LOG_FILE_NAME,
    };
    use std::fs;
    use std::path::PathBuf;
    use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

    fn make_temp_log_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "ec-control-app-log-{label}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn formats_unix_timestamps_accurately() {
        assert_eq!(format_unix_timestamp(0), "1970-01-01 00:00:00 UTC");
        assert_eq!(format_unix_timestamp(1_709_164_800), "2024-02-29 00:00:00 UTC");
        assert_eq!(format_unix_timestamp(1_797_681_600), "2026-12-19 12:00:00 UTC");
    }

    #[test]
    fn deduplicates_consecutive_entries_within_window_and_flushes_count() {
        let dir = make_temp_log_dir("dedup");
        let path = dir.join(LOG_FILE_NAME);
        let mut state = LogState::default();
        let start = Instant::now();
        let window = Duration::from_secs(60);

        append_entry(
            &mut state,
            &path,
            "WARN",
            "fan",
            "transient error\nline two",
            4096,
            window,
            start,
            1_700_000_000,
        );
        append_entry(
            &mut state,
            &path,
            "WARN",
            "fan",
            "transient error\nline two",
            4096,
            window,
            start + Duration::from_secs(5),
            1_700_000_005,
        );
        append_entry(
            &mut state,
            &path,
            "WARN",
            "fan",
            "transient error\nline two",
            4096,
            window,
            start + Duration::from_secs(10),
            1_700_000_010,
        );
        append_entry(
            &mut state,
            &path,
            "INFO",
            "fan",
            "recovered",
            4096,
            window,
            start + Duration::from_secs(15),
            1_700_000_015,
        );

        let content = read_combined(&mut state, &path, 4096, 1_700_000_016);
        assert!(content.contains("[WARN] [fan] transient error | line two"));
        assert!(content.contains("Previous message repeated 2 more time(s)"));
        assert!(content.contains("[INFO] [fan] recovered"));
        assert_eq!(content.matches("transient error | line two").count(), 1);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rotates_log_file_when_exceeding_max_bytes_and_reads_both() {
        let dir = make_temp_log_dir("rotate");
        let path = dir.join(LOG_FILE_NAME);
        let backup = backup_path(&path);
        let mut state = LogState::default();
        let start = Instant::now();
        let window = Duration::from_secs(60);

        append_entry(
            &mut state,
            &path,
            "INFO",
            "app",
            "first entry with enough text to exceed limit",
            60,
            window,
            start,
            1_700_000_000,
        );
        append_entry(
            &mut state,
            &path,
            "ERROR",
            "fan",
            "second entry after rotation",
            60,
            window,
            start + Duration::from_secs(1),
            1_700_000_001,
        );

        assert!(backup.exists());
        assert!(path.exists());
        let combined = read_combined(&mut state, &path, 60, 1_700_000_002);
        assert!(combined.contains("first entry with enough text to exceed limit"));
        assert!(combined.contains("second entry after rotation"));
        assert!(
            combined.find("first entry").unwrap() < combined.find("second entry").unwrap()
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn clears_current_and_backup_logs() {
        let dir = make_temp_log_dir("clear");
        let path = dir.join(LOG_FILE_NAME);
        let backup = backup_path(&path);
        let mut state = LogState::default();
        let start = Instant::now();
        let window = Duration::from_secs(60);

        append_entry(
            &mut state,
            &path,
            "INFO",
            "app",
            "entry one",
            20,
            window,
            start,
            1_700_000_000,
        );
        append_entry(
            &mut state,
            &path,
            "INFO",
            "app",
            "entry two",
            20,
            window,
            start + Duration::from_secs(1),
            1_700_000_001,
        );
        assert!(backup.exists());

        clear_at(&mut state, &path, start + Duration::from_secs(2), 1_700_000_002).unwrap();
        assert!(!backup.exists());
        let combined = read_combined(&mut state, &path, 4096, 1_700_000_003);
        assert!(!combined.contains("entry one"));
        assert!(!combined.contains("entry two"));
        assert!(combined.contains("Application log cleared"));

        let _ = fs::remove_dir_all(&dir);
    }
}
