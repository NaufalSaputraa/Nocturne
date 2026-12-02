use async_trait::async_trait;
use rustypipe::client::{ClientType, RustyPipe};
use rustypipe::model::{AudioCodec, VideoPlayer};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicUsize, Ordering};
use std::sync::Arc;
use tokio::sync::{Mutex, Notify};
use tokio::task::JoinSet;

use crate::extractor::cache::{LruDiskCache, MemoryStreamCache, STREAM_TTL_SECS};
use crate::models::{AppError, StreamInfo, StreamSource};

const PRIMARY_FAILURE_THRESHOLD: usize = 3;
const PRIMARY_COOLDOWN_SECS: i64 = 300;

/// Safari User-Agent matching YouTube's `VISIONOS` Innertube client.
pub const VISIONOS_USER_AGENT: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15";

struct AudioCandidate {
    url: String,
    codec: AudioCodec,
    bitrate: u32,
    loudness_db: Option<f32>,
}

/// Normalizes UI or legacy quality labels into canonical extractor tier keys.
pub fn normalize_quality_key(quality: &str) -> &'static str {
    let q = quality.trim().to_ascii_lowercase();
    if q == "auto" || q.contains("auto") {
        "auto"
    } else if q.contains("256") || q == "aac_256" {
        "aac_256"
    } else if q.contains("aac") || q == "medium" || q == "aac_128" {
        "aac_128"
    } else if q.contains("128") || q == "opus_128" || q == "low" || q.contains("saver") {
        "opus_128"
    } else {
        "opus_160"
    }
}

/// Primary in-process stream resolver (implemented by `RustypipeStreamProvider`).
#[async_trait]
pub trait PrimaryStreamProvider: Send + Sync {
    async fn fetch_stream(&self, video_id: &str, quality: &str) -> Result<StreamInfo, AppError>;
}

/// Secondary out-of-process fallback resolver (implemented by `YtdlpSidecar`).
#[async_trait]
pub trait FallbackStreamProvider: Send + Sync {
    async fn fetch_stream(&self, video_id: &str, quality: &str) -> Result<StreamInfo, AppError>;
}

/// Primary stream extractor backed by `rustypipe` in pure Rust.
#[derive(Clone)]
pub struct RustypipeStreamProvider {
    client: RustyPipe,
    probe_client: reqwest::Client,
    botguard_active: bool,
    last_visitor_refresh: Arc<AtomicI64>,
}

impl RustypipeStreamProvider {
    fn build_probe_client() -> reqwest::Client {
        reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(4))
            .pool_max_idle_per_host(8)
            .build()
            .unwrap_or_else(|_| reqwest::Client::new())
    }

    /// Returns `(User-Agent, Referer, Origin)` matching the `ClientType` used for extraction.
    pub fn client_headers(client: ClientType) -> (&'static str, &'static str, &'static str) {
        match client {
            ClientType::Ios => (
                "com.google.ios.youtube/19.29.1 (iPhone16,2; U; CPU iOS 17_5_1 like Mac OS X;)",
                "",
                "",
            ),
            ClientType::Android => (
                "com.google.android.youtube/19.29.37 (Linux; U; Android 14) gzip",
                "",
                "",
            ),
            ClientType::Tv => (
                "Mozilla/5.0 (ChromiumStylePlatform) Cobalt/Version",
                "https://www.youtube.com/tv",
                "https://www.youtube.com",
            ),
            _ => (
                "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36",
                "https://www.youtube.com/",
                "https://www.youtube.com",
            ),
        }
    }

    /// Creates a new `rustypipe` stream provider.
    pub fn new() -> Self {
        Self {
            client: RustyPipe::new(),
            probe_client: Self::build_probe_client(),
            botguard_active: false,
            last_visitor_refresh: Arc::new(AtomicI64::new(0)),
        }
    }

    /// Creates a provider sharing an existing `RustyPipe` client instance.
    pub fn with_client(client: RustyPipe) -> Self {
        Self::with_client_and_botguard(client, false)
    }

    /// Creates a provider sharing an existing `RustyPipe` client instance and Botguard status.
    pub fn with_client_and_botguard(client: RustyPipe, botguard_active: bool) -> Self {
        Self {
            client,
            probe_client: Self::build_probe_client(),
            botguard_active,
            last_visitor_refresh: Arc::new(AtomicI64::new(0)),
        }
    }

    /// Fetches player data preferring mobile clients (`Ios`, `Android`) that return direct
    /// stream URLs without `base.js` signature deobfuscation, falling back to `Desktop`/`Tv`.
    async fn fetch_player_resilient(
        &self,
        video_id: &str,
    ) -> Result<(VideoPlayer, ClientType), AppError> {
        let client_order: &[ClientType] = if self.botguard_active {
            &[
                ClientType::Ios,
                ClientType::Android,
                ClientType::Desktop,
                ClientType::Tv,
            ]
        } else {
            &[ClientType::Ios, ClientType::Android, ClientType::Tv]
        };

        let mut last_err = String::new();
        for &client_type in client_order {
            match self
                .client
                .query()
                .player_from_client(video_id, client_type)
                .await
            {
                Ok(player) if !player.audio_streams.is_empty() => {
                    return Ok((player, client_type));
                }
                Ok(_) => {
                    last_err = format!("{client_type:?} returned no audio streams");
                }
                Err(e) => {
                    last_err = format!("{client_type:?}: {e}");
                }
            }
        }

        // Cooldown-protected visitor_data refresh (max 1x per 30s) before final Tv retry.
        let now = chrono::Utc::now().timestamp();
        let prev = self.last_visitor_refresh.load(Ordering::SeqCst);
        if now - prev >= 30
            && self
                .last_visitor_refresh
                .compare_exchange(prev, now, Ordering::SeqCst, Ordering::SeqCst)
                .is_ok()
        {
            if let Ok(fresh_visitor) = self.client.query().get_visitor_data(true).await {
                if let Ok(player) = self
                    .client
                    .query()
                    .visitor_data(fresh_visitor)
                    .player_from_client(video_id, ClientType::Tv)
                    .await
                {
                    if !player.audio_streams.is_empty() {
                        return Ok((player, ClientType::Tv));
                    }
                }
            }
        }

        Err(AppError::Extraction(format!(
            "rustypipe player error for {video_id}: {last_err}"
        )))
    }

    fn extract_visionos_candidates(json: &serde_json::Value) -> Vec<AudioCandidate> {
        let player_loudness = json
            .pointer("/playerConfig/audioConfig/loudnessDb")
            .and_then(|v| v.as_f64())
            .map(|v| v as f32);

        let Some(formats) = json
            .pointer("/streamingData/adaptiveFormats")
            .and_then(|v| v.as_array())
        else {
            return Vec::new();
        };

        let mut candidates = Vec::new();
        for item in formats {
            if item.get("isDrc").and_then(|v| v.as_bool()) == Some(true) {
                continue;
            }
            if item
                .pointer("/audioTrack/audioIsDefault")
                .and_then(|v| v.as_bool())
                == Some(false)
            {
                continue;
            }
            let mime = item.get("mimeType").and_then(|v| v.as_str()).unwrap_or("");
            if !mime.starts_with("audio/") {
                continue;
            }
            let url = item.get("url").and_then(|v| v.as_str()).unwrap_or("");
            if url.is_empty() {
                continue;
            }

            let codec = if mime.contains("opus") {
                AudioCodec::Opus
            } else if mime.contains("mp4a") || mime.contains("aac") {
                AudioCodec::Mp4a
            } else if mime.contains("ec-3") {
                AudioCodec::Ec3
            } else if mime.contains("ac-3") {
                AudioCodec::Ac3
            } else {
                AudioCodec::Unknown
            };
            let bitrate = item.get("bitrate").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
            let loudness_db = item
                .get("loudnessDb")
                .and_then(|v| v.as_f64())
                .map(|v| v as f32)
                .or(player_loudness);

            candidates.push(AudioCandidate {
                url: url.to_string(),
                codec,
                bitrate,
                loudness_db,
            });
        }
        candidates
    }

    async fn post_visionos_player(
        &self,
        video_id: &str,
        visitor_id: Option<&str>,
    ) -> Result<serde_json::Value, AppError> {
        let mut req = self
            .probe_client
            .post("https://www.youtube.com/youtubei/v1/player?prettyPrint=false")
            .header(reqwest::header::USER_AGENT, VISIONOS_USER_AGENT)
            .header("X-YouTube-Client-Name", "101")
            .header("X-YouTube-Client-Version", "1.02")
            .header(reqwest::header::ORIGIN, "https://www.youtube.com")
            .header(reqwest::header::REFERER, "https://www.youtube.com/");

        if let Some(vd) = visitor_id.filter(|s| !s.is_empty()) {
            req = req.header("X-Goog-Visitor-Id", vd);
        }

        let body = serde_json::json!({
            "context": {
                "client": {
                    "clientName": "VISIONOS",
                    "clientVersion": "1.02",
                    "deviceMake": "Apple",
                    "deviceModel": "RealityDevice14,1",
                    "osName": "visionOS",
                    "osVersion": "2.1.22N581",
                    "hl": "en",
                    "timeZone": "UTC",
                    "utcOffsetMinutes": 0
                }
            },
            "videoId": video_id,
            "contentCheckOk": true,
            "racyCheckOk": true
        });

        let resp =
            req.json(&body).send().await.map_err(|e| {
                AppError::Extraction(format!("VISIONOS player request failed: {e}"))
            })?;

        if !resp.status().is_success() {
            return Err(AppError::Extraction(format!(
                "VISIONOS player HTTP {} for {video_id}",
                resp.status()
            )));
        }

        resp.json::<serde_json::Value>()
            .await
            .map_err(|e| AppError::Extraction(format!("VISIONOS player invalid JSON: {e}")))
    }

    async fn fetch_visionos_stream(
        &self,
        video_id: &str,
        quality: &str,
    ) -> Result<StreamInfo, AppError> {
        let visitor_id = self.client.query().get_visitor_data(false).await.ok();
        let mut json = self
            .post_visionos_player(video_id, visitor_id.as_deref())
            .await?;

        let mut status = json
            .pointer("/playabilityStatus/status")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let mut candidates = Self::extract_visionos_candidates(&json);

        if status == "LOGIN_REQUIRED" || candidates.is_empty() {
            let now = chrono::Utc::now().timestamp();
            let prev = self.last_visitor_refresh.load(Ordering::SeqCst);
            if now - prev >= 30
                && self
                    .last_visitor_refresh
                    .compare_exchange(prev, now, Ordering::SeqCst, Ordering::SeqCst)
                    .is_ok()
            {
                if let Ok(fresh_visitor) = self.client.query().get_visitor_data(true).await {
                    json = self
                        .post_visionos_player(video_id, Some(&fresh_visitor))
                        .await?;
                    status = json
                        .pointer("/playabilityStatus/status")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    candidates = Self::extract_visionos_candidates(&json);
                }
            }
        }

        if candidates.is_empty() {
            let reason = json
                .pointer("/playabilityStatus/reason")
                .and_then(|v| v.as_str())
                .unwrap_or("no adaptive audio formats");
            return Err(AppError::Extraction(format!(
                "VISIONOS returned no audio streams for {video_id} ({status}: {reason})"
            )));
        }

        Self::sort_candidates(&mut candidates, quality);
        let candidate = &candidates[0];
        let now = chrono::Utc::now().timestamp();
        Ok(StreamInfo {
            video_id: video_id.to_string(),
            url: candidate.url.clone(),
            format: Self::codec_label(&candidate.codec),
            perceptual_loudness_db: candidate.loudness_db,
            source: StreamSource::Rustypipe,
            expires_at_unix: now + STREAM_TTL_SECS,
            user_agent: None,
        })
    }

    fn codec_label(codec: &AudioCodec) -> String {
        match codec {
            AudioCodec::Opus => "opus".to_string(),
            AudioCodec::Mp4a => "m4a".to_string(),
            AudioCodec::Ac3 => "ac3".to_string(),
            AudioCodec::Ec3 => "ec3".to_string(),
            AudioCodec::Unknown | _ => "audio".to_string(),
        }
    }

    fn sort_candidates(candidates: &mut [AudioCandidate], quality: &str) {
        let norm_quality = normalize_quality_key(quality);
        let prefer_aac = norm_quality == "aac_256" || norm_quality == "aac_128";
        let cap_low_bw = norm_quality == "opus_128";

        // Rank candidates from highest priority to lowest so we can fall back down
        // the quality ladder if the top stream URL returns 403/timeout.
        candidates.sort_by_key(|s| {
            let codec_score: u64 = match s.codec {
                AudioCodec::Opus if !prefer_aac => 2,
                AudioCodec::Mp4a if prefer_aac => 2,
                AudioCodec::Opus | AudioCodec::Mp4a => 1,
                _ => 0,
            };
            let bitrate_score: u64 = if cap_low_bw {
                if s.bitrate <= 135_000 {
                    1_000_000 + s.bitrate as u64
                } else {
                    s.bitrate as u64
                }
            } else {
                s.bitrate as u64
            };
            std::cmp::Reverse((codec_score, bitrate_score))
        });
    }

    async fn probe_and_pick_stream(
        &self,
        video_id: &str,
        quality: &str,
        mut candidates: Vec<AudioCandidate>,
        ua: &'static str,
        referer: &'static str,
        origin: &'static str,
    ) -> Result<StreamInfo, AppError> {
        if candidates.is_empty() {
            return Err(AppError::Extraction(format!(
                "No audio streams found for {video_id}"
            )));
        }

        Self::sort_candidates(&mut candidates, quality);

        // Probe top candidates past the 1 MB unauthenticated burst boundary with matching headers.
        let top_n = candidates.len().min(5);
        let mut join_set = JoinSet::new();
        for (idx, candidate) in candidates.iter().take(top_n).enumerate() {
            let client = self.probe_client.clone();
            let url = candidate.url.clone();
            let bitrate = candidate.bitrate;
            join_set.spawn(async move {
                let mut req = client
                    .get(&url)
                    .header(reqwest::header::USER_AGENT, ua)
                    .header(reqwest::header::RANGE, "bytes=1048576-1049600");
                if !referer.is_empty() {
                    req = req.header(reqwest::header::REFERER, referer);
                }
                if !origin.is_empty() {
                    req = req.header(reqwest::header::ORIGIN, origin);
                }
                let probe = req.send().await;
                let res = match probe {
                    Ok(resp)
                        if resp.status().is_success()
                            || resp.status() == reqwest::StatusCode::PARTIAL_CONTENT
                            || resp.status() == reqwest::StatusCode::RANGE_NOT_SATISFIABLE =>
                    {
                        Ok(())
                    }
                    Ok(resp) => Err(format!("HTTP {} ({bitrate}bps)", resp.status())),
                    Err(e) => Err(format!("probe failed ({bitrate}bps): {e}")),
                };
                (idx, res)
            });
        }

        let mut results: Vec<Option<Result<(), String>>> = vec![None; top_n];
        while let Some(joined) = join_set.join_next().await {
            if let Ok((idx, res)) = joined {
                let is_top_ok = idx == 0 && res.is_ok();
                results[idx] = Some(res);
                if is_top_ok {
                    join_set.abort_all();
                    break;
                }
            }
        }

        let mut last_err = String::new();
        for (idx, res_opt) in results.into_iter().enumerate() {
            match res_opt {
                Some(Ok(())) => {
                    let candidate = &candidates[idx];
                    let now = chrono::Utc::now().timestamp();
                    return Ok(StreamInfo {
                        video_id: video_id.to_string(),
                        url: candidate.url.clone(),
                        format: Self::codec_label(&candidate.codec),
                        perceptual_loudness_db: candidate.loudness_db,
                        source: StreamSource::Rustypipe,
                        expires_at_unix: now + STREAM_TTL_SECS,
                        user_agent: None,
                    });
                }
                Some(Err(e)) => last_err = e,
                None => {}
            }
        }

        Err(AppError::Extraction(format!(
            "All audio streams failed probe for {video_id}: {last_err}"
        )))
    }
}

impl Default for RustypipeStreamProvider {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl PrimaryStreamProvider for RustypipeStreamProvider {
    async fn fetch_stream(&self, video_id: &str, quality: &str) -> Result<StreamInfo, AppError> {
        let visionos_err = match self.fetch_visionos_stream(video_id, quality).await {
            Ok(stream) => return Ok(stream),
            Err(e) => e,
        };

        let (player, client_type) = self
            .fetch_player_resilient(video_id)
            .await
            .map_err(|rp_err| AppError::Extraction(format!("{visionos_err}; {rp_err}")))?;
        let (ua, referer, origin) = Self::client_headers(client_type);
        let candidates = player
            .audio_streams
            .into_iter()
            .map(|s| AudioCandidate {
                url: s.url,
                codec: s.codec,
                bitrate: s.bitrate,
                loudness_db: s.loudness_db,
            })
            .collect();

        self.probe_and_pick_stream(video_id, quality, candidates, ua, referer, origin)
            .await
    }
}

/// Orchestrates `LruDiskCache` -> `MemoryStreamCache` -> `PrimaryStreamProvider` -> `FallbackStreamProvider`
/// with in-flight request coalescing (singleflight) and an adaptive circuit breaker for `primary`.
pub struct DualTierExtractor {
    primary: Arc<dyn PrimaryStreamProvider>,
    fallback: Arc<dyn FallbackStreamProvider>,
    memory_cache: Arc<MemoryStreamCache>,
    disk_cache: Option<Arc<LruDiskCache>>,
    downloads_dir: std::sync::RwLock<Option<std::path::PathBuf>>,
    clock_fn: Arc<dyn Fn() -> i64 + Send + Sync>,
    prefer_fallback: AtomicBool,
    primary_failures: AtomicUsize,
    primary_unhealthy_until: AtomicI64,
    inflight: Mutex<HashMap<String, Arc<Notify>>>,
}

impl DualTierExtractor {
    /// Creates a new `DualTierExtractor` with real wall-clock timestamps.
    pub fn new(
        primary: Arc<dyn PrimaryStreamProvider>,
        fallback: Arc<dyn FallbackStreamProvider>,
        memory_cache: Arc<MemoryStreamCache>,
        disk_cache: Option<Arc<LruDiskCache>>,
    ) -> Self {
        Self {
            primary,
            fallback,
            memory_cache,
            disk_cache,
            downloads_dir: std::sync::RwLock::new(None),
            clock_fn: Arc::new(|| chrono::Utc::now().timestamp()),
            prefer_fallback: AtomicBool::new(false),
            primary_failures: AtomicUsize::new(0),
            primary_unhealthy_until: AtomicI64::new(0),
            inflight: Mutex::new(HashMap::new()),
        }
    }

    /// Sets the explicit offline downloads directory checked before LRU cache or network.
    pub fn set_downloads_dir(&self, dir: std::path::PathBuf) {
        if let Ok(mut guard) = self.downloads_dir.write() {
            *guard = Some(dir);
        }
    }

    /// Returns a reference to the underlying LRU disk cache, if configured.
    pub fn disk_cache(&self) -> Option<&Arc<LruDiskCache>> {
        self.disk_cache.as_ref()
    }

    /// Evicts any cached disk file and in-memory stream URL for `video_id`
    /// (for example after a truncated cache / premature EOF recovery).
    pub async fn evict_disk_cache(&self, video_id: &str) {
        if let Some(disk) = &self.disk_cache {
            disk.remove(video_id);
        }
        self.memory_cache.remove_video(video_id).await;
    }

    fn find_offline_download(&self, video_id: &str) -> Option<std::path::PathBuf> {
        let dir = self.downloads_dir.read().ok()?.clone()?;
        for ext in ["opus", "webm", "m4a", "mp4", "ogg"] {
            let candidate = dir.join(format!("{video_id}.{ext}"));
            if candidate.is_file() {
                return Some(candidate);
            }
        }
        let entries = std::fs::read_dir(&dir).ok()?;
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            if path.extension().and_then(|s| s.to_str()) == Some("part") {
                continue;
            }
            if path.file_stem().and_then(|s| s.to_str()) == Some(video_id) {
                return Some(path);
            }
        }
        None
    }

    /// Configures this extractor to try `fallback` (yt-dlp) first and fall back to `primary`.
    pub fn with_fallback_first(self) -> Self {
        self.prefer_fallback.store(true, Ordering::SeqCst);
        self
    }

    /// Dynamically updates whether `yt-dlp` fallback should be tried before `rustypipe`.
    pub fn set_prefer_fallback(&self, prefer: bool) {
        self.prefer_fallback.store(prefer, Ordering::SeqCst);
    }

    /// Returns whether `yt-dlp` is currently preferred over `rustypipe`.
    pub fn prefer_fallback(&self) -> bool {
        self.prefer_fallback.load(Ordering::SeqCst)
    }

    /// Returns whether the primary provider circuit breaker is currently open (unhealthy).
    pub fn is_primary_circuit_open(&self) -> bool {
        let now = (self.clock_fn)();
        now < self.primary_unhealthy_until.load(Ordering::SeqCst)
    }

    /// Records a downstream playback failure (e.g. `libmpv` HTTP 403) against the primary provider
    /// and immediately opens the circuit breaker so subsequent tracks route directly to fallback.
    pub fn report_primary_playback_failure(&self) {
        let now = (self.clock_fn)();
        self.primary_failures
            .store(PRIMARY_FAILURE_THRESHOLD, Ordering::SeqCst);
        self.primary_unhealthy_until
            .store(now + PRIMARY_COOLDOWN_SECS, Ordering::SeqCst);
    }

    /// Creates a `DualTierExtractor` with a deterministic clock for testing.
    pub fn with_clock(
        primary: Arc<dyn PrimaryStreamProvider>,
        fallback: Arc<dyn FallbackStreamProvider>,
        memory_cache: Arc<MemoryStreamCache>,
        disk_cache: Option<Arc<LruDiskCache>>,
        clock_fn: Arc<dyn Fn() -> i64 + Send + Sync>,
    ) -> Self {
        Self {
            primary,
            fallback,
            memory_cache,
            disk_cache,
            downloads_dir: std::sync::RwLock::new(None),
            clock_fn,
            prefer_fallback: AtomicBool::new(false),
            primary_failures: AtomicUsize::new(0),
            primary_unhealthy_until: AtomicI64::new(0),
            inflight: Mutex::new(HashMap::new()),
        }
    }

    fn record_primary_success(&self) {
        self.primary_failures.store(0, Ordering::SeqCst);
        self.primary_unhealthy_until.store(0, Ordering::SeqCst);
    }

    fn record_primary_failure(&self, now: i64) {
        let prev = self.primary_failures.fetch_add(1, Ordering::SeqCst);
        if prev + 1 >= PRIMARY_FAILURE_THRESHOLD {
            self.primary_unhealthy_until
                .store(now + PRIMARY_COOLDOWN_SECS, Ordering::SeqCst);
        }
    }

    /// Resolves a playable stream URL or local cached file path for `video_id` at `quality`.
    pub async fn resolve_stream(
        &self,
        video_id: &str,
        quality: &str,
    ) -> Result<StreamInfo, AppError> {
        // 0. Check explicit offline downloads first for guaranteed offline playback.
        if let Some(path) = self.find_offline_download(video_id) {
            let ext = path
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("webm")
                .to_string();
            return Ok(StreamInfo {
                video_id: video_id.to_string(),
                url: path.to_string_lossy().to_string(),
                format: ext,
                perceptual_loudness_db: None,
                source: StreamSource::LocalFile,
                expires_at_unix: i64::MAX,
                user_agent: None,
            });
        }

        // 1. Check LRU disk cache next for instant offline/zero-network playback.
        if let Some(disk) = &self.disk_cache {
            if let Some(path) = disk.get_path(video_id) {
                let ext = path
                    .extension()
                    .and_then(|s| s.to_str())
                    .unwrap_or("webm")
                    .to_string();
                return Ok(StreamInfo {
                    video_id: video_id.to_string(),
                    url: path.to_string_lossy().to_string(),
                    format: ext,
                    perceptual_loudness_db: None,
                    source: StreamSource::LocalFile,
                    expires_at_unix: i64::MAX,
                    user_agent: None,
                });
            }
        }

        // 2. Check 5.5h in-memory URL cache (with a 120s safety margin against mid-play expiry).
        let norm_quality = normalize_quality_key(quality);
        let now = (self.clock_fn)();
        let cache_key = MemoryStreamCache::cache_key(video_id, norm_quality);
        if let Some(cached) = self.memory_cache.get(&cache_key, now + 120).await {
            return Ok(cached);
        }

        // 2.5. Singleflight: if another task is already resolving this exact key, wait for it.
        loop {
            let existing = {
                let mut map = self.inflight.lock().await;
                if let Some(n) = map.get(&cache_key) {
                    Some(Arc::clone(n))
                } else {
                    let n = Arc::new(Notify::new());
                    map.insert(cache_key.clone(), n);
                    None
                }
            };

            if let Some(waiter) = existing {
                waiter.notified().await;
                let fresh_now = (self.clock_fn)();
                if let Some(cached) = self.memory_cache.get(&cache_key, fresh_now).await {
                    return Ok(cached);
                }
                // Leader failed; retry acquiring leadership.
                continue;
            } else {
                break;
            }
        }

        struct InflightGuard<'a> {
            map: &'a Mutex<HashMap<String, Arc<Notify>>>,
            key: String,
        }
        impl Drop for InflightGuard<'_> {
            fn drop(&mut self) {
                if let Ok(mut map) = self.map.try_lock() {
                    if let Some(n) = map.remove(&self.key) {
                        n.notify_waiters();
                    }
                }
            }
        }

        let _guard = InflightGuard {
            map: &self.inflight,
            key: cache_key.clone(),
        };

        // 3. Extract stream URL using adaptive provider health + user preference.
        let circuit_open = now < self.primary_unhealthy_until.load(Ordering::SeqCst);
        let use_fallback_first = self.prefer_fallback.load(Ordering::SeqCst) || circuit_open;

        let mut info = if use_fallback_first {
            match self.fallback.fetch_stream(video_id, norm_quality).await {
                Ok(info) => info,
                Err(fallback_err) => {
                    match self.primary.fetch_stream(video_id, norm_quality).await {
                        Ok(info) => {
                            self.record_primary_success();
                            info
                        }
                        Err(primary_err) => {
                            self.record_primary_failure(now);
                            return Err(AppError::Extraction(format!(
                                "yt-dlp failed ({fallback_err}); rustypipe failed ({primary_err})"
                            )));
                        }
                    }
                }
            }
        } else {
            match self.primary.fetch_stream(video_id, norm_quality).await {
                Ok(info) => {
                    self.record_primary_success();
                    info
                }
                Err(primary_err) => {
                    self.record_primary_failure(now);
                    self.fallback
                        .fetch_stream(video_id, norm_quality)
                        .await
                        .map_err(|fallback_err| {
                            AppError::Extraction(format!(
                                "Primary failed ({primary_err}); fallback failed ({fallback_err})"
                            ))
                        })?
                }
            }
        };

        // Ensure TTL is normalized to `now + 19_800` (5.5h).
        info.expires_at_unix = now + STREAM_TTL_SECS;
        self.memory_cache
            .insert(cache_key.clone(), info.clone())
            .await;

        // Explicitly release inflight slot and wake any coalesced waiters before guard drop.
        {
            let mut map = self.inflight.lock().await;
            if let Some(n) = map.remove(&cache_key) {
                n.notify_waiters();
            }
        }
        Ok(info)
    }

    /// Bypasses `rustypipe` and `memory_cache` to fetch directly from `yt-dlp` fallback,
    /// overwriting the cached URL (used when `libmpv` hits HTTP 403 on a `rustypipe` URL).
    pub async fn resolve_with_fallback_only(
        &self,
        video_id: &str,
        quality: &str,
    ) -> Result<StreamInfo, AppError> {
        let norm_quality = normalize_quality_key(quality);
        let now = (self.clock_fn)();
        let cache_key = MemoryStreamCache::cache_key(video_id, norm_quality);
        let mut info = self.fallback.fetch_stream(video_id, norm_quality).await?;
        info.expires_at_unix = now + STREAM_TTL_SECS;
        self.memory_cache.insert(cache_key, info.clone()).await;
        Ok(info)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct FailingPrimary;

    #[async_trait]
    impl PrimaryStreamProvider for FailingPrimary {
        async fn fetch_stream(
            &self,
            _video_id: &str,
            _quality: &str,
        ) -> Result<StreamInfo, AppError> {
            Err(AppError::Extraction("cipher 403".to_string()))
        }
    }

    struct CountingFallback {
        calls: AtomicUsize,
    }

    #[async_trait]
    impl FallbackStreamProvider for CountingFallback {
        async fn fetch_stream(
            &self,
            video_id: &str,
            _quality: &str,
        ) -> Result<StreamInfo, AppError> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            Ok(StreamInfo {
                video_id: video_id.to_string(),
                url: format!("https://fallback.local/{video_id}.webm"),
                format: "opus".to_string(),
                perceptual_loudness_db: Some(-3.5),
                source: StreamSource::YtdlpFallback,
                expires_at_unix: 0,
                user_agent: None,
            })
        }
    }

    #[tokio::test]
    async fn primary_failure_triggers_ytdlp_fallback_and_caches_with_5_5h_ttl() {
        let now = 1_700_000_000i64;
        let primary = Arc::new(FailingPrimary);
        let fallback = Arc::new(CountingFallback {
            calls: AtomicUsize::new(0),
        });
        let memory_cache = Arc::new(MemoryStreamCache::new());

        let extractor = DualTierExtractor::with_clock(
            primary,
            fallback.clone(),
            memory_cache,
            None,
            Arc::new(move || now),
        );

        let first = extractor
            .resolve_stream("dQw4w9WgXcQ", "opus_160")
            .await
            .expect("fallback should succeed");
        assert_eq!(first.source, StreamSource::YtdlpFallback);
        assert_eq!(first.url, "https://fallback.local/dQw4w9WgXcQ.webm");
        assert_eq!(first.expires_at_unix, now + 19_800);
        assert_eq!(fallback.calls.load(Ordering::SeqCst), 1);

        let second = extractor
            .resolve_stream("dQw4w9WgXcQ", "opus_160")
            .await
            .expect("second call should hit memory cache");
        assert_eq!(second.url, first.url);
        assert_eq!(fallback.calls.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn circuit_breaker_opens_after_three_primary_failures() {
        struct CountingFailingPrimary {
            calls: AtomicUsize,
        }
        #[async_trait]
        impl PrimaryStreamProvider for CountingFailingPrimary {
            async fn fetch_stream(
                &self,
                _video_id: &str,
                _quality: &str,
            ) -> Result<StreamInfo, AppError> {
                self.calls.fetch_add(1, Ordering::SeqCst);
                Err(AppError::Extraction("403 forbidden".to_string()))
            }
        }

        let now = 1_700_000_000i64;
        let primary = Arc::new(CountingFailingPrimary {
            calls: AtomicUsize::new(0),
        });
        let fallback = Arc::new(CountingFallback {
            calls: AtomicUsize::new(0),
        });
        let memory_cache = Arc::new(MemoryStreamCache::new());

        let extractor = DualTierExtractor::with_clock(
            primary.clone(),
            fallback.clone(),
            memory_cache,
            None,
            Arc::new(move || now),
        );

        for vid in ["v1", "v2", "v3"] {
            extractor
                .resolve_stream(vid, "opus_160")
                .await
                .expect("fallback succeeds");
        }
        assert_eq!(primary.calls.load(Ordering::SeqCst), 3);
        assert!(extractor.is_primary_circuit_open());

        // 4th distinct track should bypass primary completely while circuit is open.
        extractor
            .resolve_stream("v4", "opus_160")
            .await
            .expect("fallback succeeds directly");
        assert_eq!(primary.calls.load(Ordering::SeqCst), 3);
        assert_eq!(fallback.calls.load(Ordering::SeqCst), 4);
    }

    #[tokio::test]
    async fn singleflight_coalesces_concurrent_requests_for_same_track() {
        struct SlowPrimary {
            calls: AtomicUsize,
        }
        #[async_trait]
        impl PrimaryStreamProvider for SlowPrimary {
            async fn fetch_stream(
                &self,
                video_id: &str,
                _quality: &str,
            ) -> Result<StreamInfo, AppError> {
                self.calls.fetch_add(1, Ordering::SeqCst);
                tokio::time::sleep(std::time::Duration::from_millis(40)).await;
                Ok(StreamInfo {
                    video_id: video_id.to_string(),
                    url: format!("https://primary.local/{video_id}.webm"),
                    format: "opus".to_string(),
                    perceptual_loudness_db: None,
                    source: StreamSource::Rustypipe,
                    expires_at_unix: 0,
                    user_agent: None,
                })
            }
        }

        let now = 1_700_000_000i64;
        let primary = Arc::new(SlowPrimary {
            calls: AtomicUsize::new(0),
        });
        let fallback = Arc::new(CountingFallback {
            calls: AtomicUsize::new(0),
        });
        let memory_cache = Arc::new(MemoryStreamCache::new());

        let extractor = Arc::new(DualTierExtractor::with_clock(
            primary.clone(),
            fallback,
            memory_cache,
            None,
            Arc::new(move || now),
        ));

        let (r1, r2, r3) = tokio::join!(
            extractor.resolve_stream("same_vid", "opus_160"),
            extractor.resolve_stream("same_vid", "opus_160"),
            extractor.resolve_stream("same_vid", "opus_160"),
        );

        assert_eq!(r1.unwrap().url, "https://primary.local/same_vid.webm");
        assert_eq!(r2.unwrap().url, "https://primary.local/same_vid.webm");
        assert_eq!(r3.unwrap().url, "https://primary.local/same_vid.webm");
        assert_eq!(primary.calls.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn resolve_stream_prefers_explicit_offline_download_before_network() {
        let dir = tempfile::tempdir().unwrap();
        let offline_file = dir.path().join("offlineVid1.m4a");
        std::fs::write(&offline_file, b"OFFLINE_AUDIO").unwrap();

        let extractor = DualTierExtractor::new(
            Arc::new(FailingPrimary),
            Arc::new(CountingFallback {
                calls: AtomicUsize::new(0),
            }),
            Arc::new(MemoryStreamCache::new()),
            None,
        );
        extractor.set_downloads_dir(dir.path().to_path_buf());

        let resolved = extractor
            .resolve_stream("offlineVid1", "opus_160")
            .await
            .expect("offline download should resolve locally");
        assert_eq!(resolved.source, StreamSource::LocalFile);
        assert_eq!(resolved.format, "m4a");
        assert_eq!(resolved.url, offline_file.to_string_lossy());
    }
}
