use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use serde::{Deserialize, Serialize};

const MAX_LOG_BYTES: u64 = 2 * 1024 * 1024; // 2 MiB rolling cap

static LOG_FILE: OnceLock<Mutex<PathBuf>> = OnceLock::new();

/// High-level root-cause category inspired by `libreget`'s `root_cause` classifier.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCategory {
    YouTubeForbidden403,
    RateLimited429,
    NetworkTimeout,
    BinaryMissing,
    AudioBackend,
    Offline,
    Unknown,
}

/// Structured, user-actionable diagnosis for a raw backend/extractor error.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ErrorDiagnosis {
    pub category: ErrorCategory,
    pub summary: String,
    pub hint: String,
    pub retryable: bool,
}

/// Classifies raw error messages into actionable root causes.
pub fn diagnose_error(raw: &str) -> ErrorDiagnosis {
    let lower = raw.to_ascii_lowercase();

    if lower.contains("403") || lower.contains("forbidden") || lower.contains("cipher") {
        return ErrorDiagnosis {
            category: ErrorCategory::YouTubeForbidden403,
            summary: "YouTube rejected the stream request (HTTP 403)".to_string(),
            hint: "Switch to yt-dlp fallback or update yt-dlp in Settings.".to_string(),
            retryable: true,
        };
    }

    if lower.contains("429") || lower.contains("too many requests") {
        return ErrorDiagnosis {
            category: ErrorCategory::RateLimited429,
            summary: "Upstream service rate-limited requests (HTTP 429)".to_string(),
            hint: "Wait a moment before retrying this action.".to_string(),
            retryable: true,
        };
    }

    if lower.contains("timed out")
        || lower.contains("timeout")
        || lower.contains("dns")
        || lower.contains("connection refused")
        || lower.contains("connection reset")
    {
        return ErrorDiagnosis {
            category: ErrorCategory::NetworkTimeout,
            summary: "Network connection timed out or was interrupted".to_string(),
            hint: "Check your internet connection or proxy settings and retry.".to_string(),
            retryable: true,
        };
    }

    if lower.contains("yt-dlp unavailable")
        || lower.contains("failed to load libmpv")
        || lower.contains("not found")
    {
        return ErrorDiagnosis {
            category: ErrorCategory::BinaryMissing,
            summary: "Required media binary (libmpv or yt-dlp) is missing".to_string(),
            hint: "Verify binaries in the app folder or reinstall Nocturne.".to_string(),
            retryable: false,
        };
    }

    if lower.contains("mpv") || lower.contains("audio") {
        return ErrorDiagnosis {
            category: ErrorCategory::AudioBackend,
            summary: "Audio playback engine encountered an error".to_string(),
            hint: "Check your audio output device and try playing again.".to_string(),
            retryable: true,
        };
    }

    if lower.contains("offline") || lower.contains("network unreachable") {
        return ErrorDiagnosis {
            category: ErrorCategory::Offline,
            summary: "Device appears to be offline".to_string(),
            hint: "Connect to the internet or play from Offline Downloads.".to_string(),
            retryable: true,
        };
    }

    ErrorDiagnosis {
        category: ErrorCategory::Unknown,
        summary: "Unexpected playback or extraction error".to_string(),
        hint: "Check recent logs in Settings for details.".to_string(),
        retryable: true,
    }
}

/// Structured log severity level for Nocturne diagnostics.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogLevel {
    Info,
    Warn,
    Error,
}

impl LogLevel {
    fn as_str(self) -> &'static str {
        match self {
            LogLevel::Info => "INFO",
            LogLevel::Warn => "WARN",
            LogLevel::Error => "ERROR",
        }
    }
}

/// Initializes the rolling file logger under `log_dir/nocturne.log` and installs
/// a lightweight `tracing` subscriber so `tracing::{info,warn,error}!` macros also
/// flow into the rolling diagnostic log.
pub fn init_file_logger(log_dir: PathBuf) {
    if fs::create_dir_all(&log_dir).is_err() {
        return;
    }
    let path = log_dir.join("nocturne.log");
    let _ = LOG_FILE.set(Mutex::new(path));
    let _ = tracing::subscriber::set_global_default(NocturneTracingSubscriber);
}

/// Appends a structured timestamped line (`[ts] [LEVEL] [component] msg`) to stderr
/// and the rolling `nocturne.log` file.
pub fn log_event(level: LogLevel, component: &str, msg: &str) {
    let ts = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    let formatted = format!("[{ts}] [{}] [{component}] {msg}", level.as_str());
    eprintln!("{formatted}");
    let Some(lock) = LOG_FILE.get() else {
        return;
    };
    let Ok(path) = lock.lock() else {
        return;
    };
    if let Ok(meta) = fs::metadata(&*path) {
        if meta.len() >= MAX_LOG_BYTES {
            let rotated = path.with_extension("log.1");
            let _ = fs::remove_file(&rotated);
            let _ = fs::rename(&*path, &rotated);
        }
    }
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(&*path) {
        let _ = writeln!(file, "{formatted}");
    }
}

/// Appends a timestamped line to both stderr and the rolling `nocturne.log` file.
pub fn log_line(msg: &str) {
    let level = if msg.contains("ERROR") || msg.contains("failed") || msg.contains("Failed") {
        LogLevel::Error
    } else if msg.contains("WARN") || msg.contains("retrying") || msg.contains("fallback") {
        LogLevel::Warn
    } else {
        LogLevel::Info
    };
    log_event(level, "nocturne", msg);
}

struct NocturneTracingSubscriber;

impl tracing::Subscriber for NocturneTracingSubscriber {
    fn enabled(&self, metadata: &tracing::Metadata<'_>) -> bool {
        *metadata.level() <= tracing::Level::INFO
    }

    fn new_span(&self, _span: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        tracing::span::Id::from_u64(1)
    }

    fn record(&self, _span: &tracing::span::Id, _values: &tracing::span::Record<'_>) {}
    fn record_follows_from(&self, _span: &tracing::span::Id, _follows: &tracing::span::Id) {}

    fn event(&self, event: &tracing::Event<'_>) {
        struct MsgVisitor(String);
        impl tracing::field::Visit for MsgVisitor {
            fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
                if field.name() == "message" {
                    self.0 = format!("{value:?}");
                } else if self.0.is_empty() {
                    self.0 = format!("{}={value:?}", field.name());
                } else {
                    self.0.push_str(&format!(" {}={value:?}", field.name()));
                }
            }
        }
        let mut visitor = MsgVisitor(String::new());
        event.record(&mut visitor);
        let level = match *event.metadata().level() {
            tracing::Level::ERROR => LogLevel::Error,
            tracing::Level::WARN => LogLevel::Warn,
            _ => LogLevel::Info,
        };
        log_event(level, event.metadata().target(), &visitor.0);
    }

    fn enter(&self, _span: &tracing::span::Id) {}
    fn exit(&self, _span: &tracing::span::Id) {}
}

/// Reads up to `max_lines` from the end of `nocturne.log` for in-app diagnostics.
pub fn read_recent_logs(max_lines: usize) -> Vec<String> {
    let Some(lock) = LOG_FILE.get() else {
        return Vec::new();
    };
    let Ok(path) = lock.lock() else {
        return Vec::new();
    };
    let Ok(content) = fs::read_to_string(&*path) else {
        return Vec::new();
    };
    let lines: Vec<String> = content.lines().map(ToString::to_string).collect();
    let start = lines.len().saturating_sub(max_lines);
    lines[start..].to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagnose_error_classifies_common_failures() {
        assert_eq!(
            diagnose_error("[curl] HTTP error 403").category,
            ErrorCategory::YouTubeForbidden403
        );
        assert_eq!(
            diagnose_error("Translation failed with HTTP 429 Too Many Requests").category,
            ErrorCategory::RateLimited429
        );
        assert_eq!(
            diagnose_error("request timed out after 10s").category,
            ErrorCategory::NetworkTimeout
        );
        assert_eq!(
            diagnose_error("yt-dlp unavailable (yt-dlp.exe): not found").category,
            ErrorCategory::BinaryMissing
        );
    }
}
