use serde::{Deserialize, Serialize};

/// Audio output device descriptor reported by `libmpv`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AudioDeviceInfo {
    pub name: String,
    pub description: String,
}

/// Canonical metadata describing an audio track across catalog, queue, and persistence layers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrackMetadata {
    pub video_id: String,
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub duration_sec: u64,
    pub thumbnail_url: String,
}

/// Provenance of a resolved audio stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StreamSource {
    YtMusic,
    Rustypipe,
    YtdlpFallback,
    LocalFile,
}

/// Resolved audio stream URL/path and loudness normalization metadata.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StreamInfo {
    pub video_id: String,
    pub url: String,
    pub format: String,
    pub perceptual_loudness_db: Option<f32>,
    pub source: StreamSource,
    pub expires_at_unix: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_agent: Option<String>,
}

/// Periodic (500ms) and transition-immediate playback synchronization event payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaybackSyncPayload {
    pub position_ms: u64,
    pub duration_ms: u64,
    pub is_playing: bool,
    pub is_buffering: bool,
    pub server_ts_ms: i64,
}

/// Persisted playback state restored on cold start.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlaybackSession {
    pub current_track: Option<TrackMetadata>,
    pub position_ms: u64,
    pub queue: Vec<TrackMetadata>,
    pub shuffle: bool,
    pub repeat_mode: String,
    pub autoplay_enabled: bool,
    pub volume: f32,
}

impl Default for PlaybackSession {
    fn default() -> Self {
        Self {
            current_track: None,
            position_ms: 0,
            queue: Vec::new(),
            shuffle: false,
            repeat_mode: "off".to_string(),
            autoplay_enabled: true,
            volume: 1.0,
        }
    }
}

/// Single word/syllable timestamp inside an Enhanced LRC line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LyricWord {
    pub start_time_ms: u64,
    pub end_time_ms: u64,
    pub text: String,
}

/// Single timed lyric line in milliseconds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LyricLine {
    pub start_time_ms: u64,
    pub end_time_ms: u64,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub words: Option<Vec<LyricWord>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voice: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bg_text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bg_words: Option<Vec<LyricWord>>,
}

fn default_playback_speed() -> f64 {
    1.0
}

fn default_eq_gains() -> Vec<f32> {
    vec![0.0; 10]
}

fn default_audio_engine() -> String {
    "native".to_string()
}

/// Persisted application settings stored in SQLite `app_settings`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PersistedSettings {
    pub audio_quality: String,
    pub normalize_volume: bool,
    pub crossfade_sec: u64,
    pub lru_cache_path: String,
    pub lru_limit_gb: f64,
    pub offline_downloads_path: String,
    pub discord_rpc_enabled: bool,
    pub prefer_ytdlp: bool,
    pub close_to_tray: bool,
    #[serde(default = "default_playback_speed")]
    pub playback_speed: f64,
    #[serde(default = "default_eq_gains")]
    pub eq_gains: Vec<f32>,
    #[serde(default = "default_audio_engine")]
    pub audio_engine: String,
}

impl Default for PersistedSettings {
    fn default() -> Self {
        Self {
            audio_quality: "auto".to_string(),
            normalize_volume: true,
            crossfade_sec: 4,
            lru_cache_path: String::new(),
            lru_limit_gb: 2.0,
            offline_downloads_path: String::new(),
            discord_rpc_enabled: true,
            prefer_ytdlp: false,
            close_to_tray: false,
            playback_speed: default_playback_speed(),
            eq_gains: default_eq_gains(),
            audio_engine: default_audio_engine(),
        }
    }
}

/// Live storage & cache telemetry returned to the Settings modal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StorageStats {
    pub cache_used_bytes: u64,
    pub cache_limit_bytes: u64,
    pub cache_file_count: usize,
    pub cache_path: String,
    pub downloads_path: String,
    pub offline_track_count: usize,
    pub offline_total_bytes: u64,
}

/// Live audio & extractor engine diagnostics returned to the Settings modal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngineDiagnostics {
    pub mpv_active: bool,
    #[serde(default)]
    pub native_engine_active: bool,
    #[serde(default)]
    pub active_audio_engine: String,
    pub ytdlp_available: bool,
    pub ytdlp_version: String,
    pub prefer_ytdlp: bool,
    pub memory_cache_entries: usize,
}

/// Discovered YouTube Music brand/personal channel under a Google session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct YtmAccountChannel {
    pub account_index: u32,
    pub account_name: String,
    pub account_photo: String,
    pub channel_handle: String,
    pub email: String,
    pub page_id: Option<String>,
    pub is_selected: bool,
}

/// Current YouTube Music authentication & sync status.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct YtmAccountStatus {
    pub connected: bool,
    pub pending_sync_count: i64,
    #[serde(default)]
    pub account_name: Option<String>,
    #[serde(default)]
    pub account_email: Option<String>,
    #[serde(default)]
    pub account_photo: Option<String>,
    #[serde(default)]
    pub active_auth_user: u32,
    #[serde(default)]
    pub channels: Vec<YtmAccountChannel>,
}

/// Synced lyrics response including source identifier and per-track timing offset.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LyricsPayload {
    pub lines: Vec<LyricLine>,
    pub source: String,
    pub offset_ms: i64,
}

/// Offline download progress event payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DownloadProgressPayload {
    pub video_id: String,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub status: String,
}

/// Snapshot of an item in the in-memory offline download queue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DownloadQueueItem {
    pub video_id: String,
    pub title: String,
    pub artist: String,
    pub thumbnail_url: String,
    pub quality: String,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub status: String,
    pub error: Option<String>,
}

/// Two-way YouTube Music synchronization status event payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncStatusPayload {
    pub state: String,
    pub message: Option<String>,
}

/// Summary card for an album in catalog search results.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlbumSummary {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub year: Option<u32>,
    pub thumbnail_url: String,
}

/// Summary card for an artist in catalog search results.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtistSummary {
    pub id: String,
    pub name: String,
    pub subscribers: Option<String>,
    pub thumbnail_url: String,
}

/// Highlighted Top Result entry returned by catalog search.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TopResultItem {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub subtitle: String,
    pub thumbnail_url: String,
    pub track: Option<TrackMetadata>,
}

/// Categorized YouTube Music catalog search results.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchResult {
    pub top_result: Option<TopResultItem>,
    pub songs: Vec<TrackMetadata>,
    pub albums: Vec<AlbumSummary>,
    pub artists: Vec<ArtistSummary>,
}

/// Application-wide error enum serializable across Tauri IPC boundaries.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("stream extraction failed: {0}")]
    Extraction(String),
    #[error("database error: {0}")]
    Database(#[from] sqlx::Error),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("network error: {0}")]
    Network(#[from] reqwest::Error),
    #[error("serialization error: {0}")]
    Serde(#[from] serde_json::Error),
    #[error("audio engine error: {0}")]
    Audio(String),
    #[error("lyrics error: {0}")]
    Lyrics(String),
    #[error("YouTube Music authentication expired")]
    AuthExpired,
    #[error("authentication error: {0}")]
    Auth(String),
    #[error("invalid input: {0}")]
    InvalidInput(String),
    #[error("not found: {0}")]
    NotFound(String),
    #[error("{0}")]
    Other(String),
}

impl Serialize for AppError {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(&self.to_string())
    }
}

impl From<AppError> for String {
    fn from(err: AppError) -> Self {
        err.to_string()
    }
}

/// Real-time playback & stream diagnostics ("Stats for Nerds").
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StreamTelemetry {
    pub video_id: String,
    pub source_tier: String,
    pub codec: String,
    pub bitrate_kbps: u32,
    pub sample_rate_hz: u32,
    pub itag: Option<u32>,
    pub content_length_bytes: Option<u64>,
    pub duration_sec: Option<f64>,
    pub stream_host: Option<String>,
    pub memory_cached: bool,
    pub disk_cached: bool,
    pub primary_circuit_open: bool,
    pub mpv_active: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DayPlayCount {
    pub day: String,
    pub play_count: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrackPlayStat {
    pub video_id: String,
    pub title: String,
    pub artist: String,
    pub thumbnail_url: String,
    pub play_count: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ArtistPlayStat {
    pub artist: String,
    pub thumbnail_url: String,
    pub play_count: i64,
}

/// Aggregated local SQLite listening activity summary.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ListeningStatsSummary {
    pub days: u32,
    pub total_plays: i64,
    pub unique_tracks: i64,
    pub unique_artists: i64,
    pub estimated_minutes: i64,
    pub daily_counts: Vec<DayPlayCount>,
    pub heatmap_days: Vec<DayPlayCount>,
    pub top_tracks: Vec<TrackPlayStat>,
    pub top_artists: Vec<ArtistPlayStat>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StreakDayActivity {
    pub day: String,
    pub played: bool,
    pub play_count: i64,
}

/// Consecutive daily listening streak derived from local `play_history` dates.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ListeningStreakSummary {
    pub current_streak: u32,
    pub longest_streak: u32,
    pub played_today: bool,
    pub at_risk: bool,
    pub total_active_days: u32,
    pub recent_7_days: Vec<StreakDayActivity>,
}

/// Dynamic smart playlist derived from local SQLite listening patterns.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SmartPlaylistSummary {
    pub id: String,
    pub name: String,
    pub description: String,
    pub tracks: Vec<TrackMetadata>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_error_serializes_as_display_message() {
        let err = AppError::Extraction("cipher 403".to_string());
        let json = serde_json::to_string(&err).unwrap();
        assert_eq!(json, "\"stream extraction failed: cipher 403\"");

        let auth = AppError::AuthExpired;
        assert_eq!(
            serde_json::to_string(&auth).unwrap(),
            "\"YouTube Music authentication expired\""
        );
    }

    #[test]
    fn playback_session_roundtrips_json() {
        let session = PlaybackSession {
            current_track: Some(TrackMetadata {
                video_id: "dQw4w9WgXcQ".to_string(),
                title: "Track One".to_string(),
                artist: "Artist One".to_string(),
                album: Some("Album One".to_string()),
                duration_sec: 210,
                thumbnail_url: "https://example.com/thumb.jpg".to_string(),
            }),
            position_ms: 42_000,
            queue: Vec::new(),
            shuffle: true,
            repeat_mode: "all".to_string(),
            autoplay_enabled: true,
            volume: 0.85,
        };
        let encoded = serde_json::to_string(&session).unwrap();
        let decoded: PlaybackSession = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded, session);
    }
}
