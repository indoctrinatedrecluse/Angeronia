use serde::Serialize;
use std::collections::VecDeque;
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

pub const MAX_LOG_ENTRIES: usize = 200;
pub const MAX_MESSAGE_CHARS: usize = 1024;
pub const MAX_LOG_FILE_BYTES: u64 = 65_536;

#[derive(Debug, Clone, Serialize)]
pub struct BoundedLogEntry {
    pub timestamp_secs: u64,
    pub level: String,
    pub module: String,
    pub message: String,
}

struct LoggerState {
    entries: VecDeque<BoundedLogEntry>,
    log_file: Option<PathBuf>,
}

static LOGGER: OnceLock<Mutex<LoggerState>> = OnceLock::new();

fn state() -> &'static Mutex<LoggerState> {
    LOGGER.get_or_init(|| {
        let log_file = std::env::temp_dir().join("angeronia-sanctum.log");
        Mutex::new(LoggerState {
            entries: VecDeque::with_capacity(MAX_LOG_ENTRIES),
            log_file: Some(log_file),
        })
    })
}

/// Truncates a string safely at a UTF-8 char boundary with a clear suffix.
pub fn truncate_bounded(input: &str, max_chars: usize) -> String {
    if input.chars().count() <= max_chars {
        return input.to_string();
    }
    let mut out: String = input.chars().take(max_chars.saturating_sub(16)).collect();
    out.push_str("... [truncated]");
    out
}

/// Records a bounded log entry in memory and appends to the size-capped log file.
pub fn log_event(level: &str, module: &str, message: &str) {
    let timestamp_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    let entry = BoundedLogEntry {
        timestamp_secs,
        level: truncate_bounded(level, 16),
        module: truncate_bounded(module, 32),
        message: truncate_bounded(message, MAX_MESSAGE_CHARS),
    };

    if let Ok(mut guard) = state().lock() {
        if guard.entries.len() >= MAX_LOG_ENTRIES {
            guard.entries.pop_front();
        }
        guard.entries.push_back(entry.clone());

        if let Some(ref path) = guard.log_file {
            append_bounded_file(path, &entry, &guard.entries);
        }
    }
}

fn append_bounded_file(
    path: &PathBuf,
    entry: &BoundedLogEntry,
    all_entries: &VecDeque<BoundedLogEntry>,
) {
    let needs_rotate = fs::metadata(path)
        .map(|m| m.len() >= MAX_LOG_FILE_BYTES)
        .unwrap_or(false);

    if needs_rotate {
        if let Ok(mut file) = fs::File::create(path) {
            for e in all_entries
                .iter()
                .rev()
                .take(50)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
            {
                let _ = writeln!(
                    file,
                    "[{}] [{}] [{}] {}",
                    e.timestamp_secs, e.level, e.module, e.message
                );
            }
        }
        return;
    }

    if let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(
            file,
            "[{}] [{}] [{}] {}",
            entry.timestamp_secs, entry.level, entry.module, entry.message
        );
    }
}

/// Returns a snapshot of recent bounded log entries.
pub fn recent_logs() -> Vec<BoundedLogEntry> {
    state()
        .lock()
        .map(|g| g.entries.iter().cloned().collect())
        .unwrap_or_default()
}

/// Clears the in-memory bounded log buffer.
pub fn clear_logs() {
    if let Ok(mut guard) = state().lock() {
        guard.entries.clear();
    }
}

/// Installs a panic hook that logs bounded crash summaries without huge dumps.
pub fn install_panic_hook() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let location = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "unknown".to_string());
        let payload = if let Some(s) = info.payload().downcast_ref::<&str>() {
            (*s).to_string()
        } else if let Some(s) = info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            "non-string panic payload".to_string()
        };
        let msg = format!("PANIC at {location}: {payload}");
        log_event("PANIC", "runtime", &msg);
        default_hook(info);
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncates_overlong_messages() {
        let long = "x".repeat(2000);
        let bounded = truncate_bounded(&long, MAX_MESSAGE_CHARS);
        assert!(bounded.chars().count() <= MAX_MESSAGE_CHARS);
        assert!(bounded.ends_with("... [truncated]"));
    }
}
