use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{mpsc, oneshot};

use crate::audio::engine::{compute_preamp_volume_scale, AudioBackend};
use crate::db::session::SessionPersistence;
use crate::diagnostics::log_line;
use crate::extractor::proxy::StreamProxy;
use crate::extractor::stream::{normalize_quality_key, DualTierExtractor};
use crate::metadata::search::{deduplicate_radio_tracks, CatalogProvider, RadioPage};
use crate::models::{
    AppError, AudioDeviceInfo, PlaybackSession, PlaybackSyncPayload, StreamInfo, StreamSource,
    TrackMetadata,
};

const SKIP_BURST_WINDOW: Duration = Duration::from_millis(350);
const SKIP_BURST_DEBOUNCE: Duration = Duration::from_millis(200);
const RADIO_LOOKAHEAD_THRESHOLD: usize = 3;

enum InternalEvent {
    TrackResolved {
        epoch: u64,
        track: TrackMetadata,
        start_position_ms: Option<u64>,
        result: Result<StreamInfo, AppError>,
    },
    NextTrackPreloaded {
        queue_gen: u64,
        next_index: usize,
        track: TrackMetadata,
        stream: StreamInfo,
    },
    NextTrackPreloadFailed {
        queue_gen: u64,
        next_index: usize,
    },
    RadioTracksFetched {
        seed_video_id: String,
        used_continuation: Option<String>,
        page: RadioPage,
    },
    RadioFetchFailed,
}

/// Commands sent from Tauri IPC / SMTC / Tray to the dedicated audio worker actor.
#[derive(Debug)]
pub enum AudioCommand {
    PlayTrack(TrackMetadata),
    TogglePlayback,
    SeekTo(u64),
    SetVolume(f32),
    SetQueue(Vec<TrackMetadata>, usize),
    Next,
    Prev,
    SetShuffle(bool),
    SetRepeat(String),
    SetAutoplay(bool),
    SetNormalization(bool),
    SetCrossfadeMs(u64),
    SetQuality(String),
    SetSpeed(f64),
    SetEqualizer(Vec<f32>),
    ListDevices(oneshot::Sender<Vec<AudioDeviceInfo>>),
    SetAudioDevice(String),
    SetAudioEngine(String),
    AppendRadioTracks(Vec<TrackMetadata>),
    RestoreSession(PlaybackSession),
    GetSnapshot(oneshot::Sender<WorkerSnapshot>),
    Shutdown,
}

/// Thread-safe snapshot of worker state for session restore or diagnostics.
#[derive(Debug, Clone)]
pub struct WorkerSnapshot {
    pub current_track: Option<TrackMetadata>,
    pub queue: Vec<TrackMetadata>,
    pub current_index: usize,
    pub position_ms: u64,
    pub volume: f32,
    pub shuffle: bool,
    pub repeat_mode: String,
    pub autoplay_enabled: bool,
    pub is_playing: bool,
}

/// Abstracts event emission (`playback-sync`, `track-changed`, `queue-updated`) for Tauri & tests.
pub trait PlaybackEventSink: Send + Sync {
    fn emit_playback_sync(&self, payload: PlaybackSyncPayload);
    fn emit_track_changed(&self, track: Option<TrackMetadata>);
    fn emit_queue_updated(&self, queue: Vec<TrackMetadata>, current_index: usize);
}

struct WorkerState {
    backend: Box<dyn AudioBackend>,
    extractor: Arc<DualTierExtractor>,
    sink: Arc<dyn PlaybackEventSink>,
    quality: String,
    queue: Vec<TrackMetadata>,
    current_index: usize,
    current_track: Option<TrackMetadata>,
    volume: f32,
    preamp_scale: f64,
    normalize_enabled: bool,
    shuffle: bool,
    repeat_mode: String,
    autoplay_enabled: bool,
    crossfade_ms: u64,
    prefetched_for_index: Option<usize>,
    last_buffering: bool,
    session_persistence: Option<SessionPersistence>,
    catalog: Option<Arc<dyn CatalogProvider>>,
    auto_radio_in_flight: bool,
    played_ids: HashSet<String>,
    retried_fallback_for_track: Option<String>,
    stream_proxy: Option<StreamProxy>,
    pending_restore_pos_ms: Option<u64>,
    pending_seek_after_load_ms: Option<u64>,
    last_known_position_ms: u64,
    fade_in_started_ms: Option<i64>,
    load_epoch: u64,
    inflight_load: Option<tokio::task::JoinHandle<()>>,
    queue_gen: u64,
    inflight_preload: Option<tokio::task::JoinHandle<()>>,
    gapless_queued: Option<(usize, TrackMetadata, StreamInfo, Option<String>)>,
    shuffled_next_index: Option<usize>,
    last_skip_at: Option<tokio::time::Instant>,
    pending_burst: Option<(u64, TrackMetadata, tokio::time::Instant)>,
    radio_seed_id: Option<String>,
    radio_continuation: Option<String>,
    advance_when_radio_arrives: bool,
}

impl WorkerState {
    fn eff_preamp(&self) -> f64 {
        if self.normalize_enabled {
            self.preamp_scale
        } else {
            1.0
        }
    }

    fn spawn_background_disk_cache(&self, video_id: &str, format: &str, fetch_url: &str) {
        let Some(disk_cache) = self.extractor.disk_cache().cloned() else {
            return;
        };
        if !fetch_url.starts_with("http://") && !fetch_url.starts_with("https://") {
            return;
        }
        if disk_cache.get_path(video_id).is_some() {
            return;
        }
        let vid = video_id.to_string();
        let fmt = if format.is_empty() {
            "webm".to_string()
        } else {
            format.to_string()
        };
        let url = fetch_url.to_string();
        tokio::spawn(async move {
            use tokio::io::AsyncWriteExt;

            const MAX_CACHE_FILE_BYTES: u64 = 50 * 1024 * 1024;
            let Ok(client) = reqwest::Client::builder()
                .connect_timeout(Duration::from_secs(15))
                .read_timeout(Duration::from_secs(20))
                .build()
            else {
                return;
            };
            let Ok(mut resp) = client.get(&url).send().await else {
                return;
            };
            if !resp.status().is_success() {
                return;
            }
            let expected_len = resp.content_length();
            if let Some(cl) = expected_len {
                if cl == 0 || cl > MAX_CACHE_FILE_BYTES {
                    return;
                }
            }

            let tmp_path = disk_cache.temp_path_for(&vid, &fmt);
            let Ok(mut file) = tokio::fs::File::create(&tmp_path).await else {
                return;
            };
            let mut written: u64 = 0;
            let mut failed = false;
            loop {
                match resp.chunk().await {
                    Ok(Some(chunk)) => {
                        let next_written = written.saturating_add(chunk.len() as u64);
                        if next_written > MAX_CACHE_FILE_BYTES
                            || file.write_all(&chunk).await.is_err()
                        {
                            failed = true;
                            break;
                        }
                        written = next_written;
                    }
                    Ok(None) => break,
                    Err(_) => {
                        failed = true;
                        break;
                    }
                }
            }

            if failed
                || written == 0
                || expected_len.is_some_and(|expected| written < expected)
                || file.flush().await.is_err()
            {
                drop(file);
                let _ = tokio::fs::remove_file(&tmp_path).await;
                return;
            }
            drop(file);

            let _ = tokio::task::spawn_blocking(move || {
                if disk_cache.get_path(&vid).is_none() {
                    let _ = disk_cache.commit_temp_file(&vid, &fmt, &tmp_path);
                } else {
                    let _ = std::fs::remove_file(&tmp_path);
                }
            })
            .await;
        });
    }
    fn current_ts_ms() -> i64 {
        chrono::Utc::now().timestamp_millis()
    }

    async fn prepare_playback_url(
        stream_proxy: Option<&StreamProxy>,
        stream: &StreamInfo,
    ) -> String {
        if let Some(proxy) = stream_proxy {
            match stream.source {
                StreamSource::YtMusic => {
                    return proxy
                        .register_with_headers(
                            &stream.url,
                            stream.user_agent.as_deref(),
                            Some("https://music.youtube.com/"),
                            Some("https://music.youtube.com"),
                        )
                        .await;
                }
                StreamSource::Rustypipe => {
                    let (ua, referer, origin) = if stream.url.contains("c=VISIONOS") {
                        (
                            crate::extractor::stream::VISIONOS_USER_AGENT,
                            "https://www.youtube.com/",
                            "https://www.youtube.com",
                        )
                    } else if stream.url.contains("c=TV") {
                        crate::extractor::stream::RustypipeStreamProvider::client_headers(
                            rustypipe::client::ClientType::Tv,
                        )
                    } else if stream.url.contains("c=IOS") {
                        crate::extractor::stream::RustypipeStreamProvider::client_headers(
                            rustypipe::client::ClientType::Ios,
                        )
                    } else if stream.url.contains("c=ANDROID") {
                        crate::extractor::stream::RustypipeStreamProvider::client_headers(
                            rustypipe::client::ClientType::Android,
                        )
                    } else {
                        crate::extractor::stream::RustypipeStreamProvider::client_headers(
                            rustypipe::client::ClientType::Desktop,
                        )
                    };
                    return proxy
                        .register_with_headers(
                            &stream.url,
                            Some(ua),
                            (!referer.is_empty()).then_some(referer),
                            (!origin.is_empty()).then_some(origin),
                        )
                        .await;
                }
                StreamSource::YtdlpFallback | StreamSource::LocalFile => {}
            }
        }
        stream.url.clone()
    }

    fn snapshot_session(&mut self) -> PlaybackSession {
        let st = self.backend.poll_state();
        let position_ms = if !st.is_playing && st.duration_ms == 0 {
            self.pending_restore_pos_ms.unwrap_or(st.position_ms)
        } else {
            st.position_ms
        };
        PlaybackSession {
            current_track: self.current_track.clone(),
            position_ms,
            queue: self.queue.clone(),
            shuffle: self.shuffle,
            repeat_mode: self.repeat_mode.clone(),
            autoplay_enabled: self.autoplay_enabled,
            volume: self.volume,
        }
    }

    async fn maybe_save_session_tick(&mut self) {
        let session = self.snapshot_session();
        if let Some(persistence) = &mut self.session_persistence {
            let _ = persistence
                .maybe_save_tick(&session, Self::current_ts_ms())
                .await;
        }
    }

    async fn flush_session_now(&mut self) {
        let session = self.snapshot_session();
        if let Some(persistence) = &mut self.session_persistence {
            let _ = persistence.flush_now(&session, Self::current_ts_ms()).await;
        }
    }

    fn emit_sync_now(&mut self) {
        let st = self.backend.poll_state();
        let fallback_dur = self
            .current_track
            .as_ref()
            .map(|t| t.duration_sec.saturating_mul(1000))
            .unwrap_or(0);
        let duration_ms = if st.duration_ms > 0 {
            st.duration_ms
        } else {
            fallback_dur
        };
        self.last_buffering = st.is_buffering;
        self.sink.emit_playback_sync(PlaybackSyncPayload {
            position_ms: st.position_ms,
            duration_ms,
            is_playing: st.is_playing,
            is_buffering: st.is_buffering,
            server_ts_ms: Self::current_ts_ms(),
        });
    }

    fn seek_or_defer(&mut self, pos_ms: u64) {
        let post = self.backend.poll_state();
        if post.duration_ms > 0 {
            let _ = self.backend.seek_ms(pos_ms);
        } else {
            self.pending_seek_after_load_ms = Some(pos_ms);
        }
    }

    fn record_played_track(&mut self, track: &TrackMetadata) {
        self.current_track = Some(track.clone());
        if self.played_ids.len() >= 250 {
            self.played_ids.clear();
        }
        self.played_ids.insert(track.video_id.clone());
        self.retried_fallback_for_track = None;
        self.pending_restore_pos_ms = None;
        self.pending_seek_after_load_ms = None;
        self.last_known_position_ms = 0;
    }

    fn invalidate_next_preload(&mut self) {
        self.queue_gen = self.queue_gen.wrapping_add(1);
        if let Some(handle) = self.inflight_preload.take() {
            handle.abort();
        }
        self.prefetched_for_index = None;
        self.gapless_queued = None;
        self.shuffled_next_index = None;
        let _ = self.backend.clear_queued_next();
    }

    fn peek_next_index(&mut self) -> Option<usize> {
        if self.queue.is_empty() {
            return None;
        }
        if self.repeat_mode == "one" {
            return Some(self.current_index.min(self.queue.len() - 1));
        }
        if self.shuffle && self.queue.len() > 1 {
            if let Some(idx) = self.shuffled_next_index {
                if idx < self.queue.len() && idx != self.current_index {
                    return Some(idx);
                }
            }
            let nanos = chrono::Utc::now().timestamp_subsec_nanos() as usize;
            let offset = (nanos % (self.queue.len() - 1)) + 1;
            let chosen = (self.current_index + offset) % self.queue.len();
            self.shuffled_next_index = Some(chosen);
            return Some(chosen);
        }
        if self.current_index + 1 < self.queue.len() {
            Some(self.current_index + 1)
        } else if self.repeat_mode == "all" {
            Some(0)
        } else {
            None
        }
    }

    fn spawn_track_resolution(
        &mut self,
        epoch: u64,
        track: TrackMetadata,
        start_position_ms: Option<u64>,
        internal_tx: &mpsc::Sender<InternalEvent>,
    ) {
        if let Some(handle) = self.inflight_load.take() {
            handle.abort();
        }
        let extractor = Arc::clone(&self.extractor);
        let quality = self.quality.clone();
        let tx = internal_tx.clone();
        let handle = tokio::spawn(async move {
            let result = match extractor.resolve_stream(&track.video_id, &quality).await {
                Ok(stream) => Ok(stream),
                Err(primary_err) if normalize_quality_key(&quality) != "opus_128" => {
                    eprintln!(
                        "[Nocturne] Stream extraction failed at {} ({primary_err}); falling back to opus_128",
                        quality
                    );
                    extractor.resolve_stream(&track.video_id, "opus_128").await
                }
                Err(err) => Err(err),
            };
            let _ = tx
                .send(InternalEvent::TrackResolved {
                    epoch,
                    track,
                    start_position_ms,
                    result,
                })
                .await;
        });
        self.inflight_load = Some(handle);
    }

    async fn begin_track_load(
        &mut self,
        track: TrackMetadata,
        start_position_ms: Option<u64>,
        preloaded_stream: Option<StreamInfo>,
        is_burst_skip: bool,
        internal_tx: &mpsc::Sender<InternalEvent>,
    ) {
        self.load_epoch = self.load_epoch.wrapping_add(1);
        let epoch = self.load_epoch;
        if let Some(handle) = self.inflight_load.take() {
            handle.abort();
        }
        self.pending_burst = None;
        self.advance_when_radio_arrives = false;
        self.invalidate_next_preload();
        self.record_played_track(&track);

        self.sink.emit_track_changed(Some(track.clone()));
        self.last_buffering = true;
        self.sink.emit_playback_sync(PlaybackSyncPayload {
            position_ms: start_position_ms.unwrap_or(0),
            duration_ms: track.duration_sec.saturating_mul(1000),
            is_playing: false,
            is_buffering: true,
            server_ts_ms: Self::current_ts_ms(),
        });

        if let Some(stream) = preloaded_stream {
            self.commit_resolved_track(track, start_position_ms, Ok(stream), internal_tx)
                .await;
            return;
        }

        if is_burst_skip {
            self.pending_burst = Some((
                epoch,
                track,
                tokio::time::Instant::now() + SKIP_BURST_DEBOUNCE,
            ));
            return;
        }

        self.spawn_track_resolution(epoch, track, start_position_ms, internal_tx);
    }

    async fn commit_resolved_track(
        &mut self,
        track: TrackMetadata,
        start_position_ms: Option<u64>,
        resolved: Result<StreamInfo, AppError>,
        internal_tx: &mpsc::Sender<InternalEvent>,
    ) {
        match resolved {
            Ok(stream) => {
                log_line(&format!(
                    "[Nocturne] Playing {} via {:?} ({})",
                    track.video_id, stream.source, stream.format
                ));
                self.preamp_scale =
                    compute_preamp_volume_scale(stream.perceptual_loudness_db, true);
                let play_url =
                    Self::prepare_playback_url(self.stream_proxy.as_ref(), &stream).await;
                let initial_vol = if self.crossfade_ms > 0 {
                    self.volume * 0.35
                } else {
                    self.volume
                };
                let mut loaded_url: Option<(String, String)> = None;
                match self.backend.load_track_stream(
                    &track.video_id,
                    &self.quality,
                    &play_url,
                    stream.source,
                    stream.user_agent.as_deref(),
                    self.eff_preamp(),
                    initial_vol,
                ) {
                    Ok(()) => {
                        self.fade_in_started_ms =
                            (self.crossfade_ms > 0).then_some(Self::current_ts_ms());
                        if stream.source != StreamSource::LocalFile
                            && self.backend.active_engine_name() != "native"
                        {
                            loaded_url = Some((stream.format.clone(), play_url));
                        }
                    }
                    Err(err) => {
                        log_line(&format!(
                            "[Nocturne] load_and_play error for {}: {err}",
                            track.video_id
                        ));
                        if normalize_quality_key(&self.quality) != "opus_128" {
                            if let Ok(fallback_stream) = self
                                .extractor
                                .resolve_stream(&track.video_id, "opus_128")
                                .await
                            {
                                let fb_url = Self::prepare_playback_url(
                                    self.stream_proxy.as_ref(),
                                    &fallback_stream,
                                )
                                .await;
                                if self
                                    .backend
                                    .load_track_stream(
                                        &track.video_id,
                                        "opus_128",
                                        &fb_url,
                                        fallback_stream.source,
                                        fallback_stream.user_agent.as_deref(),
                                        self.eff_preamp(),
                                        initial_vol,
                                    )
                                    .is_ok()
                                {
                                    self.fade_in_started_ms =
                                        (self.crossfade_ms > 0).then_some(Self::current_ts_ms());
                                    if fallback_stream.source != StreamSource::LocalFile
                                        && self.backend.active_engine_name() != "native"
                                    {
                                        loaded_url = Some((fallback_stream.format.clone(), fb_url));
                                    }
                                }
                            }
                        }
                    }
                }
                if let Some(pos) = start_position_ms {
                    self.seek_or_defer(pos);
                }
                if let Some((fmt, cache_url)) = loaded_url {
                    self.spawn_background_disk_cache(&track.video_id, &fmt, &cache_url);
                }
                self.emit_sync_now();
                self.flush_session_now().await;
                self.preload_next_track_for_gapless(internal_tx);
                self.maybe_trigger_auto_radio(internal_tx);
            }
            Err(err) => {
                log_line(&format!(
                    "[Nocturne] resolve_stream failed for {}: {err}",
                    track.video_id
                ));
                let _ = self.backend.stop();
                self.emit_sync_now();
                self.flush_session_now().await;
                self.preload_next_track_for_gapless(internal_tx);
                self.maybe_trigger_auto_radio(internal_tx);
            }
        }
    }

    fn preload_next_track_for_gapless(&mut self, internal_tx: &mpsc::Sender<InternalEvent>) {
        if self.inflight_load.is_some() || self.pending_burst.is_some() {
            return;
        }
        let Some(next_idx) = self.peek_next_index() else {
            return;
        };
        if self.prefetched_for_index == Some(next_idx)
            || self
                .gapless_queued
                .as_ref()
                .is_some_and(|(idx, _, _, _)| *idx == next_idx)
        {
            return;
        }
        let Some(next_track) = self.queue.get(next_idx).cloned() else {
            return;
        };

        self.prefetched_for_index = Some(next_idx);
        if let Some(handle) = self.inflight_preload.take() {
            handle.abort();
        }
        let queue_gen = self.queue_gen;
        let extractor = Arc::clone(&self.extractor);
        let quality = self.quality.clone();
        let tx = internal_tx.clone();
        let handle = tokio::spawn(async move {
            match extractor
                .resolve_stream(&next_track.video_id, &quality)
                .await
            {
                Ok(stream) => {
                    let _ = tx
                        .send(InternalEvent::NextTrackPreloaded {
                            queue_gen,
                            next_index: next_idx,
                            track: next_track,
                            stream,
                        })
                        .await;
                }
                Err(_) => {
                    let _ = tx
                        .send(InternalEvent::NextTrackPreloadFailed {
                            queue_gen,
                            next_index: next_idx,
                        })
                        .await;
                }
            }
        });
        self.inflight_preload = Some(handle);
    }

    fn maybe_spawn_prefetch(&mut self, internal_tx: &mpsc::Sender<InternalEvent>) {
        let st = self.backend.poll_state();
        if !st.is_playing || st.duration_ms == 0 {
            return;
        }
        let remaining = st.duration_ms.saturating_sub(st.position_ms);
        if remaining > 15_000 {
            return;
        }
        self.preload_next_track_for_gapless(internal_tx);
    }

    fn maybe_trigger_auto_radio(&mut self, internal_tx: &mpsc::Sender<InternalEvent>) {
        if !self.autoplay_enabled || self.auto_radio_in_flight {
            return;
        }
        let remaining_ahead = self.queue.len().saturating_sub(self.current_index + 1);
        if remaining_ahead >= RADIO_LOOKAHEAD_THRESHOLD {
            return;
        }
        let Some(catalog) = self.catalog.as_ref().map(Arc::clone) else {
            return;
        };

        let current_vid = self
            .current_track
            .as_ref()
            .or_else(|| self.queue.last())
            .map(|t| t.video_id.clone());
        let seed = match (
            &self.radio_seed_id,
            &self.radio_continuation,
            current_vid.as_ref(),
        ) {
            (Some(existing_seed), Some(_), _) => existing_seed.clone(),
            (Some(_), None, Some(cur)) => {
                self.radio_seed_id = Some(cur.clone());
                cur.clone()
            }
            (Some(existing_seed), None, None) => existing_seed.clone(),
            (None, _, Some(cur)) => {
                self.radio_seed_id = Some(cur.clone());
                self.radio_continuation = None;
                cur.clone()
            }
            (None, _, None) => return,
        };
        let continuation = self.radio_continuation.clone();

        let mut exclude = self.played_ids.clone();
        for t in &self.queue {
            exclude.insert(t.video_id.clone());
        }
        self.auto_radio_in_flight = true;
        let tx = internal_tx.clone();
        tokio::spawn(async move {
            match catalog
                .get_auto_radio_page(&seed, continuation.as_deref(), &exclude)
                .await
            {
                Ok(page) => {
                    let _ = tx
                        .send(InternalEvent::RadioTracksFetched {
                            seed_video_id: seed,
                            used_continuation: continuation,
                            page,
                        })
                        .await;
                }
                Err(_) => {
                    let _ = tx.send(InternalEvent::RadioFetchFailed).await;
                }
            }
        });
    }

    fn mark_skip_and_check_burst(&mut self) -> bool {
        let now = tokio::time::Instant::now();
        let is_burst = self
            .last_skip_at
            .is_some_and(|prev| now.duration_since(prev) <= SKIP_BURST_WINDOW);
        self.last_skip_at = Some(now);
        is_burst
    }

    async fn advance_next(&mut self, from_eof: bool, internal_tx: &mpsc::Sender<InternalEvent>) {
        if self.queue.is_empty() {
            return;
        }
        if from_eof && self.repeat_mode == "one" {
            if let Some(track) = self.current_track.clone() {
                let preloaded = self.gapless_queued.take().and_then(|(idx, t, stream, _)| {
                    (idx == self.current_index && t.video_id == track.video_id).then_some(stream)
                });
                self.begin_track_load(track, None, preloaded, false, internal_tx)
                    .await;
            }
            return;
        }

        let is_burst = if from_eof {
            false
        } else {
            self.mark_skip_and_check_burst()
        };

        let Some(next_index) = self.peek_next_index() else {
            if self.autoplay_enabled && self.catalog.is_some() {
                self.advance_when_radio_arrives = true;
                self.maybe_trigger_auto_radio(internal_tx);
            } else {
                let _ = self.backend.stop();
                self.emit_sync_now();
            }
            return;
        };

        self.current_index = next_index;
        let track = self.queue[next_index].clone();
        let preloaded = if is_burst {
            None
        } else {
            self.gapless_queued.take().and_then(|(idx, t, stream, _)| {
                (idx == next_index && t.video_id == track.video_id).then_some(stream)
            })
        };
        self.sink
            .emit_queue_updated(self.queue.clone(), self.current_index);
        self.begin_track_load(track, None, preloaded, is_burst, internal_tx)
            .await;
        self.maybe_trigger_auto_radio(internal_tx);
    }

    async fn step_prev(&mut self, internal_tx: &mpsc::Sender<InternalEvent>) {
        let st = self.backend.poll_state();
        if st.position_ms > 3_000 {
            let _ = self.backend.seek_ms(0);
            self.emit_sync_now();
            return;
        }
        if self.queue.is_empty() {
            return;
        }
        let is_burst = self.mark_skip_and_check_burst();
        self.current_index = self.current_index.saturating_sub(1);
        let track = self.queue[self.current_index].clone();
        self.sink
            .emit_queue_updated(self.queue.clone(), self.current_index);
        self.begin_track_load(track, None, None, is_burst, internal_tx)
            .await;
    }

    fn extend_queue_from_radio(
        &mut self,
        tracks: Vec<TrackMetadata>,
        internal_tx: &mpsc::Sender<InternalEvent>,
    ) -> usize {
        let mut existing: HashSet<String> = self.queue.iter().map(|t| t.video_id.clone()).collect();
        for id in &self.played_ids {
            existing.insert(id.clone());
        }
        let unique = deduplicate_radio_tracks(tracks, &existing);
        let added = unique.len();
        if added > 0 {
            self.queue.extend(unique);
            self.sink
                .emit_queue_updated(self.queue.clone(), self.current_index);
            self.preload_next_track_for_gapless(internal_tx);
        }
        added
    }
}

/// Spawns the dedicated 500ms audio worker actor without SQLite persistence.
pub fn spawn_audio_worker(
    backend: Box<dyn AudioBackend>,
    extractor: Arc<DualTierExtractor>,
    sink: Arc<dyn PlaybackEventSink>,
    quality: String,
    initial_volume: f32,
) -> mpsc::Sender<AudioCommand> {
    spawn_audio_worker_with_session(backend, extractor, sink, quality, initial_volume, None)
}

/// Spawns the dedicated 500ms audio worker actor with optional 5s debounced
/// `SessionPersistence` and immediate event flushes.
pub fn spawn_audio_worker_with_session(
    backend: Box<dyn AudioBackend>,
    extractor: Arc<DualTierExtractor>,
    sink: Arc<dyn PlaybackEventSink>,
    quality: String,
    initial_volume: f32,
    session_persistence: Option<SessionPersistence>,
) -> mpsc::Sender<AudioCommand> {
    spawn_audio_worker_with_deps(
        backend,
        extractor,
        sink,
        quality,
        initial_volume,
        session_persistence,
        None,
    )
}

/// Spawns the dedicated 500ms audio worker actor with SQLite persistence and Auto-Radio catalog.
pub fn spawn_audio_worker_with_deps(
    backend: Box<dyn AudioBackend>,
    extractor: Arc<DualTierExtractor>,
    sink: Arc<dyn PlaybackEventSink>,
    quality: String,
    initial_volume: f32,
    session_persistence: Option<SessionPersistence>,
    catalog: Option<Arc<dyn CatalogProvider>>,
) -> mpsc::Sender<AudioCommand> {
    let (tx, mut rx) = mpsc::channel::<AudioCommand>(64);
    let (internal_tx, mut internal_rx) = mpsc::channel::<InternalEvent>(64);

    tokio::spawn(async move {
        let stream_proxy = StreamProxy::start().await.ok();
        let mut state = WorkerState {
            backend,
            extractor,
            sink,
            quality,
            queue: Vec::new(),
            current_index: 0,
            current_track: None,
            volume: initial_volume.clamp(0.0, 1.0),
            preamp_scale: 1.0,
            normalize_enabled: true,
            shuffle: false,
            repeat_mode: "off".to_string(),
            autoplay_enabled: true,
            crossfade_ms: 0,
            prefetched_for_index: None,
            last_buffering: false,
            session_persistence,
            catalog,
            auto_radio_in_flight: false,
            played_ids: HashSet::new(),
            retried_fallback_for_track: None,
            stream_proxy,
            pending_restore_pos_ms: None,
            pending_seek_after_load_ms: None,
            last_known_position_ms: 0,
            fade_in_started_ms: None,
            load_epoch: 0,
            inflight_load: None,
            queue_gen: 0,
            inflight_preload: None,
            gapless_queued: None,
            shuffled_next_index: None,
            last_skip_at: None,
            pending_burst: None,
            radio_seed_id: None,
            radio_continuation: None,
            advance_when_radio_arrives: false,
        };

        let mut ticker = tokio::time::interval(Duration::from_millis(250));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

        loop {
            let burst_sleep = async {
                match state.pending_burst.as_ref() {
                    Some((_, _, deadline)) => tokio::time::sleep_until(*deadline).await,
                    None => std::future::pending::<()>().await,
                }
            };

            tokio::select! {
                _ = ticker.tick() => {
                    let st = state.backend.poll_state();
                    if st.gapless_advanced {
                        if let Some((next_index, track, stream, cached_play_url)) = state.gapless_queued.take() {
                            log_line(&format!(
                                "[Nocturne] Gapless transition to {} ({})",
                                track.video_id, stream.format
                            ));
                            state.current_index = next_index;
                            state.record_played_track(&track);
                            state.preamp_scale =
                                compute_preamp_volume_scale(stream.perceptual_loudness_db, true);
                            let _ = state.backend.set_volume(state.volume, state.eff_preamp());
                            state.shuffled_next_index = None;
                            state.queue_gen = state.queue_gen.wrapping_add(1);
                            if let Some(handle) = state.inflight_preload.take() {
                                handle.abort();
                            }
                            state.prefetched_for_index = None;
                            state.sink.emit_queue_updated(state.queue.clone(), state.current_index);
                            state.sink.emit_track_changed(Some(track.clone()));
                            state.emit_sync_now();
                            state.flush_session_now().await;
                            if stream.source != StreamSource::LocalFile
                                && state.backend.active_engine_name() != "native"
                            {
                                let cache_url = match cached_play_url {
                                    Some(url) => url,
                                    None => {
                                        WorkerState::prepare_playback_url(state.stream_proxy.as_ref(), &stream).await
                                    }
                                };
                                state.spawn_background_disk_cache(&track.video_id, &stream.format, &cache_url);
                            }
                            state.preload_next_track_for_gapless(&internal_tx);
                            state.maybe_trigger_auto_radio(&internal_tx);
                            continue;
                        }
                    }
                    if st.is_playing && st.position_ms > 0 {
                        state.last_known_position_ms = st.position_ms;
                    }
                    if st.duration_ms > 0 && !st.is_buffering {
                        if let Some(pos) = state.pending_seek_after_load_ms.take() {
                            let _ = state.backend.seek_ms(pos);
                            state.emit_sync_now();
                            continue;
                        }
                    }
                    if st.playback_failed {
                        if let Some(track) = state.current_track.clone() {
                            let resume_pos_ms = if st.position_ms > 0 {
                                st.position_ms
                            } else {
                                state.last_known_position_ms
                            };
                            let track_dur_ms = track.duration_sec.saturating_mul(1000);
                            if track_dur_ms > 3_000
                                && resume_pos_ms.saturating_add(3_000) >= track_dur_ms
                            {
                                log_line(&format!(
                                    "[Nocturne] Track {} reached natural end ({}ms / {}ms); advancing queue",
                                    track.video_id, resume_pos_ms, track_dur_ms
                                ));
                                state.advance_next(true, &internal_tx).await;
                                state.maybe_trigger_auto_radio(&internal_tx);
                                continue;
                            }
                            if state.retried_fallback_for_track.as_deref() != Some(&track.video_id) {
                                state.retried_fallback_for_track = Some(track.video_id.clone());
                                state.extractor.report_primary_playback_failure();
                                log_line(&format!(
                                    "[Nocturne] Playback failed in mpv for {} at {}ms (likely HTTP 403); retrying via yt-dlp fallback",
                                    track.video_id, resume_pos_ms
                                ));
                                match state
                                    .extractor
                                    .resolve_with_fallback_only(&track.video_id, &state.quality)
                                    .await
                                {
                                    Ok(stream) => {
                                        log_line(&format!(
                                            "[Nocturne] Playing {} via {:?} ({}) (fallback)",
                                            track.video_id, stream.source, stream.format
                                        ));
                                        state.preamp_scale = compute_preamp_volume_scale(
                                            stream.perceptual_loudness_db,
                                            true,
                                        );
                                        let play_url = WorkerState::prepare_playback_url(
                                            state.stream_proxy.as_ref(),
                                            &stream,
                                        )
                                        .await;
                                        if let Err(err) = state.backend.load_and_play(
                                            &play_url,
                                            state.eff_preamp(),
                                            state.volume,
                                        ) {
                                            log_line(&format!(
                                                "[Nocturne] Fallback load_and_play error for {}: {err}",
                                                track.video_id
                                            ));
                                        } else {
                                            if resume_pos_ms > 1_500 {
                                                state.pending_seek_after_load_ms =
                                                    Some(resume_pos_ms);
                                            }
                                            state.emit_sync_now();
                                        }
                                        continue;
                                    }
                                    Err(err) => {
                                        log_line(&format!(
                                            "[Nocturne] yt-dlp fallback failed for {}: {err}",
                                            track.video_id
                                        ));
                                        state.emit_sync_now();
                                    }
                                }
                            }
                        }
                    }
                    if st.eof_reached
                        && state.inflight_load.is_none()
                        && state.pending_burst.is_none()
                    {
                        if let Some(track) = state.current_track.clone() {
                            let known_dur_ms = if st.duration_ms > 0 {
                                st.duration_ms
                            } else {
                                track.duration_sec.saturating_mul(1000)
                            };
                            let resume_pos_ms = if st.position_ms > 0 {
                                st.position_ms
                            } else {
                                state.last_known_position_ms
                            };
                            let is_premature = known_dur_ms > 10_000
                                && resume_pos_ms > 0
                                && resume_pos_ms.saturating_add(8_000) < known_dur_ms;

                            if is_premature
                                && state.retried_fallback_for_track.as_deref()
                                    != Some(&track.video_id)
                            {
                                state.retried_fallback_for_track = Some(track.video_id.clone());
                                state.extractor.evict_disk_cache(&track.video_id).await;
                                log_line(&format!(
                                    "[Nocturne] Premature EOF for {} at {}ms / {}ms; recovering stream",
                                    track.video_id, resume_pos_ms, known_dur_ms
                                ));
                                if let Ok(stream) = state
                                    .extractor
                                    .resolve_with_fallback_only(&track.video_id, &state.quality)
                                    .await
                                {
                                    state.preamp_scale = compute_preamp_volume_scale(
                                        stream.perceptual_loudness_db,
                                        true,
                                    );
                                    let play_url = WorkerState::prepare_playback_url(
                                        state.stream_proxy.as_ref(),
                                        &stream,
                                    )
                                    .await;
                                    if state
                                        .backend
                                        .load_and_play(&play_url, state.eff_preamp(), state.volume)
                                        .is_ok()
                                    {
                                        if resume_pos_ms > 1_500 {
                                            state.pending_seek_after_load_ms =
                                                Some(resume_pos_ms);
                                        }
                                        state.emit_sync_now();
                                        continue;
                                    }
                                }
                            }
                        }
                        state.advance_next(true, &internal_tx).await;
                        state.maybe_trigger_auto_radio(&internal_tx);
                        continue;
                    }
                    if st.is_playing {
                        if state.crossfade_ms > 0 && st.duration_ms > 4_000 {
                            let fade_window_ms = (state.crossfade_ms / 2).clamp(500, 6_000);
                            let remaining = st.duration_ms.saturating_sub(st.position_ms);
                            if remaining <= fade_window_ms {
                                let atten =
                                    (remaining as f32 / fade_window_ms as f32).clamp(0.15, 1.0);
                                let _ = state
                                    .backend
                                    .set_volume(state.volume * atten, state.eff_preamp());
                                state.fade_in_started_ms = None;
                            } else if let Some(started) = state.fade_in_started_ms {
                                let elapsed = (WorkerState::current_ts_ms() - started).max(0) as u64;
                                if elapsed >= fade_window_ms {
                                    let _ = state
                                        .backend
                                        .set_volume(state.volume, state.eff_preamp());
                                    state.fade_in_started_ms = None;
                                } else {
                                    let frac =
                                        (elapsed as f32 / fade_window_ms as f32).clamp(0.0, 1.0);
                                    let ramp = 0.35 + 0.65 * frac;
                                    let _ = state
                                        .backend
                                        .set_volume(state.volume * ramp, state.eff_preamp());
                                }
                            }
                        } else if state.fade_in_started_ms.take().is_some() {
                            let _ = state.backend.set_volume(state.volume, state.eff_preamp());
                        }
                    }
                    if st.is_playing || st.is_buffering != state.last_buffering {
                        state.emit_sync_now();
                    }
                    if st.is_playing {
                        state.maybe_save_session_tick().await;
                    }
                    state.maybe_spawn_prefetch(&internal_tx);
                }
                _ = burst_sleep => {
                    if let Some((epoch, track, _)) = state.pending_burst.take() {
                        if epoch == state.load_epoch {
                            state.spawn_track_resolution(epoch, track, None, &internal_tx);
                        }
                    }
                }
                maybe_ev = internal_rx.recv() => {
                    let Some(ev) = maybe_ev else {
                        continue;
                    };
                    match ev {
                        InternalEvent::TrackResolved {
                            epoch,
                            track,
                            start_position_ms,
                            result,
                        } => {
                            if epoch != state.load_epoch {
                                continue;
                            }
                            state.inflight_load = None;
                            state
                                .commit_resolved_track(track, start_position_ms, result, &internal_tx)
                                .await;
                        }
                        InternalEvent::NextTrackPreloaded {
                            queue_gen,
                            next_index,
                            track,
                            stream,
                        } => {
                            if queue_gen != state.queue_gen {
                                continue;
                            }
                            state.inflight_preload = None;
                            let play_url = WorkerState::prepare_playback_url(
                                state.stream_proxy.as_ref(),
                                &stream,
                            )
                            .await;
                            let next_preamp = if state.normalize_enabled {
                                compute_preamp_volume_scale(stream.perceptual_loudness_db, true)
                            } else {
                                1.0
                            };
                            let cached_url = if state.crossfade_ms == 0 {
                                let _ = state.backend.append_next_stream(
                                    &track.video_id,
                                    &state.quality,
                                    &play_url,
                                    stream.source,
                                    stream.user_agent.as_deref(),
                                    next_preamp,
                                );
                                Some(play_url)
                            } else {
                                None
                            };
                            state.gapless_queued = Some((next_index, track, stream, cached_url));
                        }
                        InternalEvent::NextTrackPreloadFailed {
                            queue_gen,
                            next_index,
                        } => {
                            if queue_gen == state.queue_gen {
                                state.inflight_preload = None;
                                if state.prefetched_for_index == Some(next_index) {
                                    state.prefetched_for_index = None;
                                }
                            }
                        }
                        InternalEvent::RadioTracksFetched {
                            seed_video_id,
                            used_continuation,
                            page,
                        } => {
                            state.auto_radio_in_flight = false;
                            if state.radio_seed_id.as_deref() == Some(seed_video_id.as_str())
                                && state.radio_continuation == used_continuation
                            {
                                state.radio_continuation = page.continuation;
                            }
                            let added = state.extend_queue_from_radio(page.tracks, &internal_tx);
                            if state.advance_when_radio_arrives {
                                state.advance_when_radio_arrives = false;
                                if added > 0 {
                                    state.advance_next(true, &internal_tx).await;
                                } else {
                                    let _ = state.backend.stop();
                                    state.emit_sync_now();
                                }
                            }
                        }
                        InternalEvent::RadioFetchFailed => {
                            state.auto_radio_in_flight = false;
                            if state.advance_when_radio_arrives {
                                state.advance_when_radio_arrives = false;
                                let _ = state.backend.stop();
                                state.emit_sync_now();
                            }
                        }
                    }
                }
                maybe_cmd = rx.recv() => {
                    let Some(cmd) = maybe_cmd else {
                        break;
                    };
                    match cmd {
                        AudioCommand::PlayTrack(track) => {
                            if let Some(pos) = state.queue.iter().position(|t| t.video_id == track.video_id) {
                                state.current_index = pos;
                            } else {
                                state.queue.insert(0, track.clone());
                                state.current_index = 0;
                                state.radio_seed_id = None;
                                state.radio_continuation = None;
                            }
                            state.sink.emit_queue_updated(state.queue.clone(), state.current_index);
                            state
                                .begin_track_load(track, None, None, false, &internal_tx)
                                .await;
                            state.maybe_trigger_auto_radio(&internal_tx);
                        }
                        AudioCommand::TogglePlayback => {
                            let st = state.backend.poll_state();
                            if !st.is_playing
                                && st.duration_ms == 0
                                && state.inflight_load.is_none()
                                && state.pending_burst.is_none()
                            {
                                if let Some(track) = state.current_track.clone() {
                                    let restore_pos = state.pending_restore_pos_ms.take();
                                    state
                                        .begin_track_load(track, restore_pos, None, false, &internal_tx)
                                        .await;
                                    continue;
                                }
                            }
                            let _ = state.backend.set_paused(st.is_playing);
                            state.emit_sync_now();
                            state.flush_session_now().await;
                        }
                        AudioCommand::SeekTo(pos_ms) => {
                            let st = state.backend.poll_state();
                            if !st.is_playing && st.duration_ms == 0 && state.current_track.is_some() {
                                state.pending_restore_pos_ms = Some(pos_ms);
                                state.sink.emit_playback_sync(PlaybackSyncPayload {
                                    position_ms: pos_ms,
                                    duration_ms: state.current_track.as_ref().map(|t| t.duration_sec.saturating_mul(1000)).unwrap_or(0),
                                    is_playing: false,
                                    is_buffering: false,
                                    server_ts_ms: WorkerState::current_ts_ms(),
                                });
                            } else {
                                let _ = state.backend.seek_ms(pos_ms);
                                state.emit_sync_now();
                            }
                            state.flush_session_now().await;
                        }
                        AudioCommand::SetVolume(vol) => {
                            state.volume = vol.clamp(0.0, 1.0);
                            let _ = state.backend.set_volume(state.volume, state.eff_preamp());
                        }
                        AudioCommand::SetQueue(queue, index) => {
                            state.queue = queue;
                            state.current_index = index.min(state.queue.len().saturating_sub(1));
                            state.radio_seed_id = None;
                            state.radio_continuation = None;
                            state.invalidate_next_preload();
                            state.sink.emit_queue_updated(state.queue.clone(), state.current_index);
                            state.flush_session_now().await;
                            state.preload_next_track_for_gapless(&internal_tx);
                            state.maybe_trigger_auto_radio(&internal_tx);
                        }
                        AudioCommand::Next => {
                            state.advance_next(false, &internal_tx).await;
                            state.maybe_trigger_auto_radio(&internal_tx);
                        }
                        AudioCommand::Prev => {
                            state.step_prev(&internal_tx).await;
                        }
                        AudioCommand::SetShuffle(enabled) => {
                            state.shuffle = enabled;
                            state.invalidate_next_preload();
                            if state.current_track.is_some() {
                                state.preload_next_track_for_gapless(&internal_tx);
                            }
                        }
                        AudioCommand::SetRepeat(mode) => {
                            state.repeat_mode = mode;
                            state.invalidate_next_preload();
                            if state.current_track.is_some() {
                                state.preload_next_track_for_gapless(&internal_tx);
                            }
                        }
                        AudioCommand::SetAutoplay(enabled) => {
                            state.autoplay_enabled = enabled;
                            if enabled {
                                state.maybe_trigger_auto_radio(&internal_tx);
                            }
                        }
                        AudioCommand::SetNormalization(enabled) => {
                            state.normalize_enabled = enabled;
                            let _ = state.backend.set_volume(state.volume, state.eff_preamp());
                        }
                        AudioCommand::SetCrossfadeMs(ms) => {
                            let prev = state.crossfade_ms;
                            state.crossfade_ms = ms;
                            if ms == 0 {
                                state.fade_in_started_ms = None;
                                let _ = state.backend.set_volume(state.volume, state.eff_preamp());
                                if prev > 0 && state.current_track.is_some() {
                                    state.invalidate_next_preload();
                                    state.preload_next_track_for_gapless(&internal_tx);
                                }
                            } else if prev == 0 {
                                state.invalidate_next_preload();
                                if state.current_track.is_some() {
                                    state.preload_next_track_for_gapless(&internal_tx);
                                }
                            }
                        }
                        AudioCommand::SetQuality(q) => {
                            state.quality = normalize_quality_key(&q).to_string();
                            state.invalidate_next_preload();
                            if state.current_track.is_some() {
                                state.preload_next_track_for_gapless(&internal_tx);
                            }
                        }
                        AudioCommand::SetSpeed(speed) => {
                            let _ = state.backend.set_speed(speed);
                        }
                        AudioCommand::SetEqualizer(gains_db) => {
                            let _ = state.backend.set_equalizer(&gains_db);
                        }
                        AudioCommand::ListDevices(reply) => {
                            let _ = reply.send(state.backend.list_audio_devices());
                        }
                        AudioCommand::SetAudioDevice(device_name) => {
                            if let Err(err) = state.backend.set_audio_device(&device_name) {
                                log_line(&format!("[Nocturne] set_audio_device error: {err}"));
                            }
                        }
                        AudioCommand::SetAudioEngine(mode) => {
                            if let Err(err) = state.backend.set_engine_mode(&mode) {
                                log_line(&format!("[Nocturne] set_audio_engine error: {err}"));
                            }
                            state.invalidate_next_preload();
                            if state.current_track.is_some() {
                                state.preload_next_track_for_gapless(&internal_tx);
                            }
                        }
                        AudioCommand::AppendRadioTracks(tracks) => {
                            state.auto_radio_in_flight = false;
                            let added = state.extend_queue_from_radio(tracks, &internal_tx);
                            if state.advance_when_radio_arrives {
                                state.advance_when_radio_arrives = false;
                                if added > 0 {
                                    state.advance_next(true, &internal_tx).await;
                                }
                            }
                        }
                        AudioCommand::RestoreSession(session) => {
                            state.queue = session.queue;
                            state.current_track = session.current_track;
                            state.current_index = state
                                .current_track
                                .as_ref()
                                .and_then(|cur| state.queue.iter().position(|t| t.video_id == cur.video_id))
                                .unwrap_or(0)
                                .min(state.queue.len().saturating_sub(1));
                            state.shuffle = session.shuffle;
                            state.repeat_mode = session.repeat_mode;
                            state.autoplay_enabled = session.autoplay_enabled;
                            state.volume = session.volume.clamp(0.0, 1.0);
                            state.pending_restore_pos_ms =
                                (session.position_ms > 0).then_some(session.position_ms);
                            state.invalidate_next_preload();
                            let _ = state.backend.set_volume(state.volume, state.eff_preamp());
                            if !state.queue.is_empty() {
                                state.sink.emit_queue_updated(state.queue.clone(), state.current_index);
                            }
                        }
                        AudioCommand::GetSnapshot(reply) => {
                            let st = state.backend.poll_state();
                            let position_ms = if !st.is_playing && st.duration_ms == 0 {
                                state.pending_restore_pos_ms.unwrap_or(st.position_ms)
                            } else {
                                st.position_ms
                            };
                            let _ = reply.send(WorkerSnapshot {
                                current_track: state.current_track.clone(),
                                queue: state.queue.clone(),
                                current_index: state.current_index,
                                position_ms,
                                volume: state.volume,
                                shuffle: state.shuffle,
                                repeat_mode: state.repeat_mode.clone(),
                                autoplay_enabled: state.autoplay_enabled,
                                is_playing: st.is_playing,
                            });
                        }
                        AudioCommand::Shutdown => {
                            if let Some(handle) = state.inflight_load.take() {
                                handle.abort();
                            }
                            if let Some(handle) = state.inflight_preload.take() {
                                handle.abort();
                            }
                            state.flush_session_now().await;
                            let _ = state.backend.stop();
                            break;
                        }
                    }
                }
            }
        }
    });

    tx
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::engine::BackendState;
    use async_trait::async_trait;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Mutex;

    use crate::extractor::cache::MemoryStreamCache;
    use crate::extractor::stream::{FallbackStreamProvider, PrimaryStreamProvider};
    use crate::models::{AppError, StreamInfo, StreamSource};

    struct MockPrimary {
        calls: Arc<Mutex<Vec<String>>>,
    }

    #[async_trait]
    impl PrimaryStreamProvider for MockPrimary {
        async fn fetch_stream(
            &self,
            video_id: &str,
            _quality: &str,
        ) -> Result<StreamInfo, AppError> {
            self.calls.lock().unwrap().push(video_id.to_string());
            Ok(StreamInfo {
                video_id: video_id.to_string(),
                url: format!("https://stream.local/{video_id}.webm"),
                format: "opus".to_string(),
                perceptual_loudness_db: Some(-2.0),
                source: StreamSource::Rustypipe,
                expires_at_unix: 0,
                user_agent: None,
            })
        }
    }

    struct UnusedFallback;

    #[async_trait]
    impl FallbackStreamProvider for UnusedFallback {
        async fn fetch_stream(
            &self,
            _video_id: &str,
            _quality: &str,
        ) -> Result<StreamInfo, AppError> {
            Err(AppError::Extraction("unused".to_string()))
        }
    }

    struct MockBackend {
        state: Arc<Mutex<BackendState>>,
    }

    impl AudioBackend for MockBackend {
        fn load_and_play(&mut self, _url: &str, _preamp: f64, _vol: f32) -> Result<(), AppError> {
            let mut st = self.state.lock().unwrap();
            st.is_playing = true;
            st.duration_ms = 30_000;
            st.position_ms = 0;
            Ok(())
        }

        fn set_paused(&mut self, paused: bool) -> Result<(), AppError> {
            self.state.lock().unwrap().is_playing = !paused;
            Ok(())
        }

        fn seek_ms(&mut self, position_ms: u64) -> Result<(), AppError> {
            self.state.lock().unwrap().position_ms = position_ms;
            Ok(())
        }

        fn set_volume(&mut self, _volume: f32, _preamp_scale: f64) -> Result<(), AppError> {
            Ok(())
        }

        fn stop(&mut self) -> Result<(), AppError> {
            self.state.lock().unwrap().is_playing = false;
            Ok(())
        }

        fn poll_state(&mut self) -> BackendState {
            self.state.lock().unwrap().clone()
        }
    }

    struct MockSink {
        syncs: Arc<Mutex<Vec<PlaybackSyncPayload>>>,
        sync_count: AtomicUsize,
    }

    impl PlaybackEventSink for MockSink {
        fn emit_playback_sync(&self, payload: PlaybackSyncPayload) {
            self.sync_count.fetch_add(1, Ordering::SeqCst);
            self.syncs.lock().unwrap().push(payload);
        }

        fn emit_track_changed(&self, _track: Option<TrackMetadata>) {}
        fn emit_queue_updated(&self, _queue: Vec<TrackMetadata>, _current_index: usize) {}
    }

    fn sample_track(id: &str) -> TrackMetadata {
        TrackMetadata {
            video_id: id.to_string(),
            title: format!("Track {id}"),
            artist: "Artist".to_string(),
            album: None,
            duration_sec: 30,
            thumbnail_url: String::new(),
        }
    }

    #[tokio::test]
    async fn worker_emits_500ms_sync_immediate_transitions_and_triggers_15s_prefetch() {
        let fetched_ids = Arc::new(Mutex::new(Vec::new()));
        let extractor = Arc::new(DualTierExtractor::new(
            Arc::new(MockPrimary {
                calls: Arc::clone(&fetched_ids),
            }),
            Arc::new(UnusedFallback),
            Arc::new(MemoryStreamCache::new()),
            None,
        ));

        let backend_state = Arc::new(Mutex::new(BackendState::default()));
        let backend = Box::new(MockBackend {
            state: Arc::clone(&backend_state),
        });

        let syncs = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::new(MockSink {
            syncs: Arc::clone(&syncs),
            sync_count: AtomicUsize::new(0),
        });

        let tx = spawn_audio_worker(
            backend,
            extractor,
            sink.clone(),
            "opus_160".to_string(),
            0.8,
        );

        let t1 = sample_track("vid1");
        let t2 = sample_track("vid2");
        tx.send(AudioCommand::SetQueue(vec![t1.clone(), t2], 0))
            .await
            .unwrap();
        tx.send(AudioCommand::PlayTrack(t1)).await.unwrap();
        tokio::time::sleep(Duration::from_millis(40)).await;

        let initial_syncs = syncs.lock().unwrap().len();
        assert!(initial_syncs >= 1, "PlayTrack should emit immediate sync");

        // Seek to 16s (14s remaining <= 15s threshold) -> immediate sync + pre-fetch vid2.
        tx.send(AudioCommand::SeekTo(16_000)).await.unwrap();
        tokio::time::sleep(Duration::from_millis(40)).await;
        assert!(
            syncs.lock().unwrap().len() > initial_syncs,
            "SeekTo should emit immediate sync"
        );
        assert_eq!(syncs.lock().unwrap().last().unwrap().position_ms, 16_000);

        // Wait ~600ms for at least one 500ms tick to fire & spawn pre-fetch.
        tokio::time::sleep(Duration::from_millis(600)).await;
        let ids = fetched_ids.lock().unwrap().clone();
        assert!(ids.contains(&"vid1".to_string()));
        assert!(
            ids.contains(&"vid2".to_string()),
            "vid2 should be pre-fetched within 15s of end"
        );

        // Ensure cadence is ~500ms (not 33ms spam).
        let total_syncs = sink.sync_count.load(Ordering::SeqCst);
        assert!(
            total_syncs <= 6,
            "Expected ~500ms cadence, got {total_syncs} syncs"
        );

        tx.send(AudioCommand::Shutdown).await.unwrap();
    }

    #[tokio::test]
    async fn toggle_playback_after_restore_session_loads_track_and_seeks_to_saved_position() {
        let fetched_ids = Arc::new(Mutex::new(Vec::new()));
        let extractor = Arc::new(DualTierExtractor::new(
            Arc::new(MockPrimary {
                calls: Arc::clone(&fetched_ids),
            }),
            Arc::new(UnusedFallback),
            Arc::new(MemoryStreamCache::new()),
            None,
        ));
        let backend_state = Arc::new(Mutex::new(BackendState::default()));
        let backend = Box::new(MockBackend {
            state: Arc::clone(&backend_state),
        });
        let syncs = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::new(MockSink {
            syncs: Arc::clone(&syncs),
            sync_count: AtomicUsize::new(0),
        });

        let tx = spawn_audio_worker(backend, extractor, sink, "opus_160".to_string(), 0.7);
        let t1 = sample_track("restored_1");
        let session = PlaybackSession {
            current_track: Some(t1.clone()),
            position_ms: 14_500,
            queue: vec![t1],
            shuffle: true,
            repeat_mode: "all".to_string(),
            autoplay_enabled: true,
            volume: 0.6,
        };
        tx.send(AudioCommand::RestoreSession(session))
            .await
            .unwrap();
        tokio::time::sleep(Duration::from_millis(30)).await;
        assert!(
            fetched_ids.lock().unwrap().is_empty(),
            "RestoreSession alone must not auto-start audio"
        );

        tx.send(AudioCommand::TogglePlayback).await.unwrap();
        tokio::time::sleep(Duration::from_millis(50)).await;

        let st = backend_state.lock().unwrap().clone();
        assert!(st.is_playing);
        assert_eq!(st.position_ms, 14_500);
        assert!(fetched_ids
            .lock()
            .unwrap()
            .contains(&"restored_1".to_string()));
        tx.send(AudioCommand::Shutdown).await.unwrap();
    }

    #[tokio::test]
    async fn play_track_populates_lru_disk_cache_in_background() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let payload = b"BACKGROUND_CACHED_OPUS_BYTES".to_vec();
        let payload_len = payload.len();

        tokio::spawn(async move {
            if let Ok((mut sock, _)) = listener.accept().await {
                let mut req = [0u8; 512];
                let _ = sock.read(&mut req).await;
                let hdr = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {payload_len}\r\nConnection: close\r\n\r\n"
                );
                let _ = sock.write_all(hdr.as_bytes()).await;
                let _ = sock.write_all(&payload).await;
                let _ = sock.flush().await;
            }
        });

        struct LocalUrlPrimary {
            url: String,
        }
        #[async_trait]
        impl PrimaryStreamProvider for LocalUrlPrimary {
            async fn fetch_stream(&self, video_id: &str, _q: &str) -> Result<StreamInfo, AppError> {
                Ok(StreamInfo {
                    video_id: video_id.to_string(),
                    url: self.url.clone(),
                    format: "opus".to_string(),
                    perceptual_loudness_db: None,
                    source: StreamSource::Rustypipe,
                    expires_at_unix: 0,
                    user_agent: None,
                })
            }
        }

        let dir = tempfile::tempdir().unwrap();
        let disk_cache = Arc::new(
            crate::extractor::cache::LruDiskCache::new(dir.path().to_path_buf(), 10 * 1024 * 1024)
                .unwrap(),
        );
        let extractor = Arc::new(DualTierExtractor::new(
            Arc::new(LocalUrlPrimary {
                url: format!("http://{addr}/track.opus"),
            }),
            Arc::new(UnusedFallback),
            Arc::new(MemoryStreamCache::new()),
            Some(Arc::clone(&disk_cache)),
        ));
        let backend_state = Arc::new(Mutex::new(BackendState::default()));
        let backend = Box::new(MockBackend {
            state: Arc::clone(&backend_state),
        });
        let sink = Arc::new(MockSink {
            syncs: Arc::new(Mutex::new(Vec::new())),
            sync_count: AtomicUsize::new(0),
        });

        let tx = spawn_audio_worker(backend, extractor, sink, "opus_160".to_string(), 0.8);
        tx.send(AudioCommand::PlayTrack(sample_track("bg_cache_1")))
            .await
            .unwrap();

        let mut cached_path = None;
        for _ in 0..20 {
            tokio::time::sleep(Duration::from_millis(50)).await;
            if let Some(p) = disk_cache.get_path("bg_cache_1") {
                cached_path = Some(p);
                break;
            }
        }
        assert!(
            cached_path.is_some(),
            "play_track should cache remote stream into LruDiskCache"
        );
        tx.send(AudioCommand::Shutdown).await.unwrap();
    }

    #[tokio::test]
    async fn sequential_fade_attenuates_volume_near_track_end() {
        struct RecordingBackend {
            state: Arc<Mutex<BackendState>>,
            volumes: Arc<Mutex<Vec<f32>>>,
        }
        impl AudioBackend for RecordingBackend {
            fn load_and_play(
                &mut self,
                _url: &str,
                _preamp: f64,
                vol: f32,
            ) -> Result<(), AppError> {
                self.volumes.lock().unwrap().push(vol);
                let mut st = self.state.lock().unwrap();
                st.is_playing = true;
                st.duration_ms = 30_000;
                st.position_ms = 0;
                Ok(())
            }
            fn set_paused(&mut self, paused: bool) -> Result<(), AppError> {
                self.state.lock().unwrap().is_playing = !paused;
                Ok(())
            }
            fn seek_ms(&mut self, position_ms: u64) -> Result<(), AppError> {
                self.state.lock().unwrap().position_ms = position_ms;
                Ok(())
            }
            fn set_volume(&mut self, volume: f32, _preamp_scale: f64) -> Result<(), AppError> {
                self.volumes.lock().unwrap().push(volume);
                Ok(())
            }
            fn stop(&mut self) -> Result<(), AppError> {
                self.state.lock().unwrap().is_playing = false;
                Ok(())
            }
            fn poll_state(&mut self) -> BackendState {
                self.state.lock().unwrap().clone()
            }
        }

        let extractor = Arc::new(DualTierExtractor::new(
            Arc::new(MockPrimary {
                calls: Arc::new(Mutex::new(Vec::new())),
            }),
            Arc::new(UnusedFallback),
            Arc::new(MemoryStreamCache::new()),
            None,
        ));
        let backend_state = Arc::new(Mutex::new(BackendState::default()));
        let volumes = Arc::new(Mutex::new(Vec::new()));
        let backend = Box::new(RecordingBackend {
            state: Arc::clone(&backend_state),
            volumes: Arc::clone(&volumes),
        });
        let sink = Arc::new(MockSink {
            syncs: Arc::new(Mutex::new(Vec::new())),
            sync_count: AtomicUsize::new(0),
        });

        let tx = spawn_audio_worker(backend, extractor, sink, "opus_160".to_string(), 1.0);
        tx.send(AudioCommand::SetCrossfadeMs(4_000)).await.unwrap();
        tx.send(AudioCommand::PlayTrack(sample_track("fade_1")))
            .await
            .unwrap();
        tokio::time::sleep(Duration::from_millis(40)).await;

        // Seek to 29_000ms (1_000ms remaining <= 2_000ms fade_window_ms -> 0.5x attenuation)
        tx.send(AudioCommand::SeekTo(29_000)).await.unwrap();
        tokio::time::sleep(Duration::from_millis(320)).await;

        let recorded = volumes.lock().unwrap().clone();
        assert!(
            recorded.iter().any(|&v| v < 0.8),
            "expected sequential fade volume attenuation, got {recorded:?}"
        );
        tx.send(AudioCommand::Shutdown).await.unwrap();
    }

    #[tokio::test]
    async fn gapless_preload_arms_backend_and_advances_seamlessly_on_gapless_transition() {
        struct GaplessMockBackend {
            state: Arc<Mutex<BackendState>>,
            loads: Arc<Mutex<Vec<String>>>,
            appends: Arc<Mutex<Vec<String>>>,
        }
        impl AudioBackend for GaplessMockBackend {
            fn load_and_play(
                &mut self,
                url: &str,
                _preamp: f64,
                _vol: f32,
            ) -> Result<(), AppError> {
                self.loads.lock().unwrap().push(url.to_string());
                let mut st = self.state.lock().unwrap();
                st.is_playing = true;
                st.duration_ms = 30_000;
                st.position_ms = 0;
                Ok(())
            }
            fn append_next(&mut self, url: &str) -> Result<(), AppError> {
                self.appends.lock().unwrap().push(url.to_string());
                Ok(())
            }
            fn set_paused(&mut self, paused: bool) -> Result<(), AppError> {
                self.state.lock().unwrap().is_playing = !paused;
                Ok(())
            }
            fn seek_ms(&mut self, position_ms: u64) -> Result<(), AppError> {
                self.state.lock().unwrap().position_ms = position_ms;
                Ok(())
            }
            fn set_volume(&mut self, _volume: f32, _preamp_scale: f64) -> Result<(), AppError> {
                Ok(())
            }
            fn stop(&mut self) -> Result<(), AppError> {
                self.state.lock().unwrap().is_playing = false;
                Ok(())
            }
            fn poll_state(&mut self) -> BackendState {
                let mut guard = self.state.lock().unwrap();
                let mut snap = guard.clone();
                if guard.gapless_advanced {
                    guard.gapless_advanced = false;
                    snap.gapless_advanced = true;
                }
                snap
            }
        }

        struct EventRecordingSink {
            tracks: Arc<Mutex<Vec<String>>>,
            queue_indices: Arc<Mutex<Vec<usize>>>,
        }
        impl PlaybackEventSink for EventRecordingSink {
            fn emit_playback_sync(&self, _payload: PlaybackSyncPayload) {}
            fn emit_track_changed(&self, track: Option<TrackMetadata>) {
                if let Some(t) = track {
                    self.tracks.lock().unwrap().push(t.video_id);
                }
            }
            fn emit_queue_updated(&self, _queue: Vec<TrackMetadata>, current_index: usize) {
                self.queue_indices.lock().unwrap().push(current_index);
            }
        }

        let fetched_ids = Arc::new(Mutex::new(Vec::new()));
        let extractor = Arc::new(DualTierExtractor::new(
            Arc::new(MockPrimary {
                calls: Arc::clone(&fetched_ids),
            }),
            Arc::new(UnusedFallback),
            Arc::new(MemoryStreamCache::new()),
            None,
        ));
        let backend_state = Arc::new(Mutex::new(BackendState::default()));
        let loads = Arc::new(Mutex::new(Vec::new()));
        let appends = Arc::new(Mutex::new(Vec::new()));
        let backend = Box::new(GaplessMockBackend {
            state: Arc::clone(&backend_state),
            loads: Arc::clone(&loads),
            appends: Arc::clone(&appends),
        });
        let tracks_emitted = Arc::new(Mutex::new(Vec::new()));
        let queue_indices = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::new(EventRecordingSink {
            tracks: Arc::clone(&tracks_emitted),
            queue_indices: Arc::clone(&queue_indices),
        });

        let tx = spawn_audio_worker(backend, extractor, sink, "opus_160".to_string(), 0.8);
        let t1 = sample_track("g1");
        let t2 = sample_track("g2");
        tx.send(AudioCommand::SetQueue(vec![t1.clone(), t2], 0))
            .await
            .unwrap();
        tx.send(AudioCommand::PlayTrack(t1)).await.unwrap();

        for _ in 0..20 {
            tokio::time::sleep(Duration::from_millis(25)).await;
            if !appends.lock().unwrap().is_empty() {
                break;
            }
        }
        assert_eq!(loads.lock().unwrap().len(), 1);
        assert_eq!(appends.lock().unwrap().len(), 1);

        // Simulate mpv transitioning seamlessly to playlist item 1.
        backend_state.lock().unwrap().gapless_advanced = true;
        for _ in 0..20 {
            tokio::time::sleep(Duration::from_millis(40)).await;
            if tracks_emitted.lock().unwrap().last().map(String::as_str) == Some("g2") {
                break;
            }
        }

        assert_eq!(
            loads.lock().unwrap().len(),
            1,
            "gapless transition must not issue a second load_and_play"
        );
        assert_eq!(
            tracks_emitted.lock().unwrap().last().map(String::as_str),
            Some("g2")
        );
        assert_eq!(queue_indices.lock().unwrap().last().copied(), Some(1));
        tx.send(AudioCommand::Shutdown).await.unwrap();
    }

    #[tokio::test]
    async fn rapid_skip_burst_cancels_stale_inflight_load_and_commits_final_track() {
        struct SlowPrimary {
            fetched: Arc<Mutex<Vec<String>>>,
        }
        #[async_trait]
        impl PrimaryStreamProvider for SlowPrimary {
            async fn fetch_stream(
                &self,
                video_id: &str,
                _quality: &str,
            ) -> Result<StreamInfo, AppError> {
                self.fetched.lock().unwrap().push(video_id.to_string());
                let delay_ms = if video_id == "s1" { 10 } else { 120 };
                tokio::time::sleep(Duration::from_millis(delay_ms)).await;
                Ok(StreamInfo {
                    video_id: video_id.to_string(),
                    url: format!("local://{video_id}"),
                    format: "opus".to_string(),
                    perceptual_loudness_db: None,
                    source: StreamSource::LocalFile,
                    expires_at_unix: 0,
                    user_agent: None,
                })
            }
        }

        struct LoadRecordingBackend {
            state: Arc<Mutex<BackendState>>,
            loaded: Arc<Mutex<Vec<String>>>,
        }
        impl AudioBackend for LoadRecordingBackend {
            fn load_and_play(
                &mut self,
                url: &str,
                _preamp: f64,
                _vol: f32,
            ) -> Result<(), AppError> {
                self.loaded.lock().unwrap().push(url.to_string());
                let mut st = self.state.lock().unwrap();
                st.is_playing = true;
                st.duration_ms = 30_000;
                st.position_ms = 0;
                Ok(())
            }
            fn set_paused(&mut self, paused: bool) -> Result<(), AppError> {
                self.state.lock().unwrap().is_playing = !paused;
                Ok(())
            }
            fn seek_ms(&mut self, position_ms: u64) -> Result<(), AppError> {
                self.state.lock().unwrap().position_ms = position_ms;
                Ok(())
            }
            fn set_volume(&mut self, _volume: f32, _preamp_scale: f64) -> Result<(), AppError> {
                Ok(())
            }
            fn stop(&mut self) -> Result<(), AppError> {
                self.state.lock().unwrap().is_playing = false;
                Ok(())
            }
            fn poll_state(&mut self) -> BackendState {
                self.state.lock().unwrap().clone()
            }
        }

        let fetched = Arc::new(Mutex::new(Vec::new()));
        let extractor = Arc::new(DualTierExtractor::new(
            Arc::new(SlowPrimary {
                fetched: Arc::clone(&fetched),
            }),
            Arc::new(UnusedFallback),
            Arc::new(MemoryStreamCache::new()),
            None,
        ));
        let loaded = Arc::new(Mutex::new(Vec::new()));
        let backend = Box::new(LoadRecordingBackend {
            state: Arc::new(Mutex::new(BackendState::default())),
            loaded: Arc::clone(&loaded),
        });
        let sink = Arc::new(MockSink {
            syncs: Arc::new(Mutex::new(Vec::new())),
            sync_count: AtomicUsize::new(0),
        });

        let tx = spawn_audio_worker(backend, extractor, sink, "opus_160".to_string(), 0.8);
        let queue = vec![
            sample_track("s1"),
            sample_track("s2"),
            sample_track("s3"),
            sample_track("s4"),
        ];
        tx.send(AudioCommand::SetQueue(queue.clone(), 0))
            .await
            .unwrap();
        tx.send(AudioCommand::PlayTrack(queue[0].clone()))
            .await
            .unwrap();
        for _ in 0..50 {
            if loaded.lock().unwrap().iter().any(|u| u == "local://s1") {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }

        // Rapid burst skip across s2 -> s3 -> s4 within 20ms.
        tx.send(AudioCommand::Next).await.unwrap();
        tokio::time::sleep(Duration::from_millis(10)).await;
        tx.send(AudioCommand::Next).await.unwrap();
        tokio::time::sleep(Duration::from_millis(10)).await;
        tx.send(AudioCommand::Next).await.unwrap();

        for _ in 0..60 {
            if loaded.lock().unwrap().iter().any(|u| u == "local://s4") {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;

        let committed = loaded.lock().unwrap().clone();
        assert!(committed.iter().any(|u| u == "local://s1"));
        assert!(
            committed.iter().any(|u| u == "local://s4"),
            "final burst target s4 should be loaded, got {committed:?}"
        );
        assert!(
            !committed
                .iter()
                .any(|u| u == "local://s2" || u == "local://s3"),
            "intermediate skipped tracks must not be loaded into backend: {committed:?}"
        );

        let (snap_tx, snap_rx) = oneshot::channel();
        tx.send(AudioCommand::GetSnapshot(snap_tx)).await.unwrap();
        let snap = snap_rx.await.unwrap();
        assert_eq!(snap.current_index, 3);
        assert_eq!(
            snap.current_track.map(|t| t.video_id),
            Some("s4".to_string())
        );
        tx.send(AudioCommand::Shutdown).await.unwrap();
    }

    #[tokio::test]
    async fn autoplay_triggers_proactively_with_continuation_and_preloads_appended_track() {
        type RadioCallLog = Arc<Mutex<Vec<(String, Option<String>)>>>;

        struct MockRadioCatalog {
            calls: RadioCallLog,
        }
        #[async_trait]
        impl CatalogProvider for MockRadioCatalog {
            async fn search_catalog(
                &self,
                _query: &str,
            ) -> Result<crate::models::SearchResult, AppError> {
                unreachable!()
            }
            async fn get_home_feed(&self) -> Result<Vec<TrackMetadata>, AppError> {
                unreachable!()
            }
            async fn get_artist_tracks(
                &self,
                _artist_id: &str,
            ) -> Result<Vec<TrackMetadata>, AppError> {
                unreachable!()
            }
            async fn get_auto_radio(
                &self,
                _seed_video_id: &str,
                _exclude_ids: &HashSet<String>,
            ) -> Result<Vec<TrackMetadata>, AppError> {
                Ok(Vec::new())
            }
            async fn get_auto_radio_page(
                &self,
                seed_video_id: &str,
                continuation: Option<&str>,
                _exclude_ids: &HashSet<String>,
            ) -> Result<RadioPage, AppError> {
                self.calls
                    .lock()
                    .unwrap()
                    .push((seed_video_id.to_string(), continuation.map(str::to_string)));
                match continuation {
                    None => Ok(RadioPage {
                        tracks: vec![sample_track("r1"), sample_track("r2")],
                        continuation: Some("tok_page_2".to_string()),
                    }),
                    Some("tok_page_2") => Ok(RadioPage {
                        tracks: vec![sample_track("r3"), sample_track("r4")],
                        continuation: None,
                    }),
                    Some(_) => Ok(RadioPage::default()),
                }
            }
        }

        let fetched_ids = Arc::new(Mutex::new(Vec::new()));
        let extractor = Arc::new(DualTierExtractor::new(
            Arc::new(MockPrimary {
                calls: Arc::clone(&fetched_ids),
            }),
            Arc::new(UnusedFallback),
            Arc::new(MemoryStreamCache::new()),
            None,
        ));
        let backend = Box::new(MockBackend {
            state: Arc::new(Mutex::new(BackendState::default())),
        });
        let sink = Arc::new(MockSink {
            syncs: Arc::new(Mutex::new(Vec::new())),
            sync_count: AtomicUsize::new(0),
        });
        let radio_calls = Arc::new(Mutex::new(Vec::new()));
        let catalog = Arc::new(MockRadioCatalog {
            calls: Arc::clone(&radio_calls),
        });

        let tx = spawn_audio_worker_with_deps(
            backend,
            extractor,
            sink,
            "opus_160".to_string(),
            0.8,
            None,
            Some(catalog),
        );

        let a1 = sample_track("a1");
        tx.send(AudioCommand::PlayTrack(a1)).await.unwrap();

        for _ in 0..20 {
            tokio::time::sleep(Duration::from_millis(25)).await;
            if fetched_ids.lock().unwrap().contains(&"r1".to_string()) {
                break;
            }
        }
        assert_eq!(
            radio_calls.lock().unwrap().clone(),
            vec![("a1".to_string(), None)],
            "page 1 radio should fire immediately when queue has < 3 upcoming tracks"
        );
        assert!(
            fetched_ids.lock().unwrap().contains(&"r1".to_string()),
            "newly appended track r1 should be preloaded immediately"
        );

        // Advance to r1 (remaining ahead == 1 < 3) -> fetches page 2 using tok_page_2.
        tx.send(AudioCommand::Next).await.unwrap();
        for _ in 0..20 {
            tokio::time::sleep(Duration::from_millis(25)).await;
            if radio_calls.lock().unwrap().len() >= 2 {
                break;
            }
        }
        assert_eq!(
            radio_calls.lock().unwrap().clone(),
            vec![
                ("a1".to_string(), None),
                ("a1".to_string(), Some("tok_page_2".to_string())),
            ]
        );

        let (snap_tx, snap_rx) = oneshot::channel();
        tx.send(AudioCommand::GetSnapshot(snap_tx)).await.unwrap();
        let snap = snap_rx.await.unwrap();
        let queue_ids: Vec<String> = snap.queue.into_iter().map(|t| t.video_id).collect();
        assert_eq!(queue_ids, vec!["a1", "r1", "r2", "r3", "r4"]);

        tx.send(AudioCommand::Shutdown).await.unwrap();
    }

    #[tokio::test]
    async fn premature_eof_evicts_corrupt_disk_cache_and_resumes_at_position() {
        use crate::extractor::cache::{LruDiskCache, MemoryStreamCache};
        use crate::extractor::stream::{
            DualTierExtractor, FallbackStreamProvider, PrimaryStreamProvider,
        };

        struct UnusedPrimary;
        #[async_trait]
        impl PrimaryStreamProvider for UnusedPrimary {
            async fn fetch_stream(
                &self,
                _video_id: &str,
                _quality: &str,
            ) -> Result<StreamInfo, AppError> {
                Err(AppError::Extraction("unused".to_string()))
            }
        }

        struct RecoveryFallback;
        #[async_trait]
        impl FallbackStreamProvider for RecoveryFallback {
            async fn fetch_stream(
                &self,
                video_id: &str,
                _quality: &str,
            ) -> Result<StreamInfo, AppError> {
                Ok(StreamInfo {
                    video_id: video_id.to_string(),
                    url: format!("https://recovered.local/{video_id}.m4a"),
                    format: "m4a".to_string(),
                    perceptual_loudness_db: None,
                    source: StreamSource::YtdlpFallback,
                    expires_at_unix: i64::MAX,
                    user_agent: None,
                })
            }
        }

        #[derive(Default)]
        struct PrematureEofState {
            loaded: Vec<String>,
            seeks: Vec<u64>,
            load_count: usize,
            poll_count: usize,
        }

        struct PrematureEofBackend {
            st: Arc<Mutex<PrematureEofState>>,
        }

        impl AudioBackend for PrematureEofBackend {
            fn load_and_play(
                &mut self,
                url: &str,
                _preamp_scale: f64,
                _initial_volume: f32,
            ) -> Result<(), AppError> {
                let mut g = self.st.lock().unwrap();
                g.loaded.push(url.to_string());
                g.load_count += 1;
                g.poll_count = 0;
                Ok(())
            }
            fn set_paused(&mut self, _paused: bool) -> Result<(), AppError> {
                Ok(())
            }
            fn seek_ms(&mut self, position_ms: u64) -> Result<(), AppError> {
                self.st.lock().unwrap().seeks.push(position_ms);
                Ok(())
            }
            fn set_volume(&mut self, _volume: f32, _preamp_scale: f64) -> Result<(), AppError> {
                Ok(())
            }
            fn stop(&mut self) -> Result<(), AppError> {
                Ok(())
            }
            fn poll_state(&mut self) -> BackendState {
                let mut g = self.st.lock().unwrap();
                g.poll_count += 1;
                if g.load_count == 1 {
                    // First load: truncated cache hits premature EOF at 86,400ms / 240,000ms.
                    BackendState {
                        position_ms: 86_400,
                        duration_ms: 240_000,
                        is_playing: false,
                        is_buffering: false,
                        eof_reached: true,
                        playback_failed: false,
                        gapless_advanced: false,
                    }
                } else {
                    // Second load: initially buffering (dur=0), then ready (dur=240s) so deferred seek fires.
                    let ready = g.poll_count >= 2;
                    BackendState {
                        position_ms: if ready { 86_400 } else { 0 },
                        duration_ms: if ready { 240_000 } else { 0 },
                        is_playing: ready,
                        is_buffering: !ready,
                        eof_reached: false,
                        playback_failed: false,
                        gapless_advanced: false,
                    }
                }
            }
        }

        let dir = tempfile::tempdir().unwrap();
        let disk_cache =
            Arc::new(LruDiskCache::new(dir.path().to_path_buf(), 1024 * 1024).unwrap());
        let corrupt_path = disk_cache
            .put_bytes("eof_track_1", "opus", &[0x55u8; 2048])
            .unwrap();
        assert!(corrupt_path.exists());

        let extractor = Arc::new(DualTierExtractor::new(
            Arc::new(UnusedPrimary),
            Arc::new(RecoveryFallback),
            Arc::new(MemoryStreamCache::new()),
            Some(Arc::clone(&disk_cache)),
        ));
        let backend_state = Arc::new(Mutex::new(PrematureEofState::default()));
        let backend = Box::new(PrematureEofBackend {
            st: Arc::clone(&backend_state),
        });
        let sink = Arc::new(MockSink {
            syncs: Arc::new(Mutex::new(Vec::new())),
            sync_count: AtomicUsize::new(0),
        });

        let tx = spawn_audio_worker(backend, extractor, sink, "opus_160".to_string(), 0.8);
        let track = sample_track("eof_track_1");
        tx.send(AudioCommand::PlayTrack(track)).await.unwrap();

        for _ in 0..30 {
            tokio::time::sleep(Duration::from_millis(50)).await;
            let g = backend_state.lock().unwrap();
            if g.load_count >= 2 && !g.seeks.is_empty() {
                break;
            }
        }

        assert!(
            !corrupt_path.exists(),
            "corrupt cached file should be evicted on premature EOF"
        );
        assert_eq!(disk_cache.get_path("eof_track_1"), None);
        {
            let g = backend_state.lock().unwrap();
            assert_eq!(g.load_count, 2);
            assert_eq!(g.loaded[1], "https://recovered.local/eof_track_1.m4a");
            assert_eq!(g.seeks, vec![86_400]);
        }
        tx.send(AudioCommand::Shutdown).await.unwrap();
    }

    #[tokio::test]
    async fn eof_with_crossfade_advances_once_without_skipping_during_slow_resolve() {
        use crate::extractor::stream::PrimaryStreamProvider;
        use async_trait::async_trait;

        struct DelayedPrimary {
            delay_for_id: &'static str,
        }

        #[async_trait]
        impl PrimaryStreamProvider for DelayedPrimary {
            async fn fetch_stream(
                &self,
                video_id: &str,
                _quality: &str,
            ) -> Result<StreamInfo, AppError> {
                if video_id == self.delay_for_id {
                    tokio::time::sleep(Duration::from_millis(400)).await;
                }
                Ok(StreamInfo {
                    video_id: video_id.to_string(),
                    url: format!("https://cdn.local/{video_id}.m4a"),
                    format: "m4a".to_string(),
                    expires_at_unix: i64::MAX,
                    perceptual_loudness_db: None,
                    source: StreamSource::YtMusic,
                    user_agent: None,
                })
            }
        }

        struct StickyEofBackend {
            st: Arc<Mutex<BackendState>>,
            loaded: Arc<Mutex<Vec<String>>>,
        }

        impl AudioBackend for StickyEofBackend {
            fn load_and_play(
                &mut self,
                _url: &str,
                _preamp_scale: f64,
                _initial_volume: f32,
            ) -> Result<(), AppError> {
                let mut g = self.st.lock().unwrap();
                g.is_playing = true;
                g.duration_ms = 180_000;
                g.position_ms = 0;
                g.eof_reached = false;
                Ok(())
            }
            fn load_track_stream(
                &mut self,
                video_id: &str,
                _quality: &str,
                url: &str,
                _source: StreamSource,
                _user_agent: Option<&str>,
                preamp_scale: f64,
                initial_volume: f32,
            ) -> Result<(), AppError> {
                self.loaded.lock().unwrap().push(video_id.to_string());
                self.load_and_play(url, preamp_scale, initial_volume)
            }
            fn set_paused(&mut self, paused: bool) -> Result<(), AppError> {
                self.st.lock().unwrap().is_playing = !paused;
                Ok(())
            }
            fn seek_ms(&mut self, position_ms: u64) -> Result<(), AppError> {
                self.st.lock().unwrap().position_ms = position_ms;
                Ok(())
            }
            fn set_volume(&mut self, _volume: f32, _preamp_scale: f64) -> Result<(), AppError> {
                Ok(())
            }
            fn stop(&mut self) -> Result<(), AppError> {
                self.st.lock().unwrap().is_playing = false;
                Ok(())
            }
            fn poll_state(&mut self) -> BackendState {
                self.st.lock().unwrap().clone()
            }
        }

        let extractor = Arc::new(DualTierExtractor::new(
            Arc::new(DelayedPrimary { delay_for_id: "t2" }),
            Arc::new(UnusedFallback),
            Arc::new(MemoryStreamCache::new()),
            None,
        ));
        let backend_state = Arc::new(Mutex::new(BackendState::default()));
        let loaded = Arc::new(Mutex::new(Vec::new()));
        let backend = Box::new(StickyEofBackend {
            st: Arc::clone(&backend_state),
            loaded: Arc::clone(&loaded),
        });
        let sink = Arc::new(MockSink {
            syncs: Arc::new(Mutex::new(Vec::new())),
            sync_count: AtomicUsize::new(0),
        });

        let tx = spawn_audio_worker(backend, extractor, sink, "auto".to_string(), 0.8);
        let t1 = TrackMetadata {
            duration_sec: 180,
            ..sample_track("t1")
        };
        let t2 = TrackMetadata {
            duration_sec: 180,
            ..sample_track("t2")
        };
        let t3 = TrackMetadata {
            duration_sec: 180,
            ..sample_track("t3")
        };

        tx.send(AudioCommand::SetCrossfadeMs(4000)).await.unwrap();
        tx.send(AudioCommand::SetQueue(vec![t1.clone(), t2, t3], 0))
            .await
            .unwrap();
        tx.send(AudioCommand::PlayTrack(t1)).await.unwrap();
        tokio::time::sleep(Duration::from_millis(80)).await;

        {
            let mut g = backend_state.lock().unwrap();
            g.position_ms = 180_000;
            g.duration_ms = 180_000;
            g.is_playing = false;
            g.eof_reached = true;
        }

        for _ in 0..30 {
            tokio::time::sleep(Duration::from_millis(50)).await;
            if loaded.lock().unwrap().len() >= 2 {
                break;
            }
        }
        tokio::time::sleep(Duration::from_millis(300)).await;

        let ids = loaded.lock().unwrap().clone();
        assert_eq!(
            ids,
            vec!["t1".to_string(), "t2".to_string()],
            "EOF with crossfade must advance once to t2 without skipping to t3"
        );
        tx.send(AudioCommand::Shutdown).await.unwrap();
    }
}
