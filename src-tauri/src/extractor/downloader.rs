use serde::{Deserialize, Serialize};
use sqlx::{Row, SqlitePool};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tokio::io::AsyncWriteExt;

use crate::extractor::stream::DualTierExtractor;
use crate::models::{AppError, DownloadProgressPayload, DownloadQueueItem, TrackMetadata};

/// Indexed offline downloaded track row returned from SQLite `offline_downloads`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OfflineTrackEntry {
    pub video_id: String,
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub duration_sec: u64,
    pub thumbnail_url: String,
    pub file_path: String,
    pub file_size_bytes: u64,
    pub quality: String,
}

/// Abstracts `download-progress` event emission for Tauri & tests.
pub trait DownloadEventSink: Send + Sync {
    fn emit_download_progress(&self, payload: DownloadProgressPayload);
}

#[derive(Debug, Clone)]
struct ActiveDownloadJob {
    track: TrackMetadata,
    quality: String,
    downloaded_bytes: u64,
    total_bytes: Option<u64>,
    status: String,
    error: Option<String>,
    pause_flag: Arc<AtomicBool>,
    cancel_flag: Arc<AtomicBool>,
    notify: Arc<tokio::sync::Notify>,
    ext: String,
}

impl ActiveDownloadJob {
    fn to_queue_item(&self) -> DownloadQueueItem {
        DownloadQueueItem {
            video_id: self.track.video_id.clone(),
            title: self.track.title.clone(),
            artist: self.track.artist.clone(),
            thumbnail_url: self.track.thumbnail_url.clone(),
            quality: self.quality.clone(),
            downloaded_bytes: self.downloaded_bytes,
            total_bytes: self.total_bytes,
            status: self.status.clone(),
            error: self.error.clone(),
        }
    }
}

/// Manages explicit user-initiated offline audio downloads and SQLite indexing.
pub struct DownloadManager {
    pool: SqlitePool,
    extractor: Arc<DualTierExtractor>,
    http: reqwest::Client,
    sink: Arc<dyn DownloadEventSink>,
    download_dir: PathBuf,
    jobs: Arc<Mutex<HashMap<String, ActiveDownloadJob>>>,
}

impl DownloadManager {
    pub fn new(
        pool: SqlitePool,
        extractor: Arc<DualTierExtractor>,
        sink: Arc<dyn DownloadEventSink>,
        download_dir: PathBuf,
    ) -> Result<Self, AppError> {
        std::fs::create_dir_all(&download_dir)?;
        let http = reqwest::Client::builder()
            .user_agent("Nocturne/0.1.0")
            .connect_timeout(std::time::Duration::from_secs(10))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Ok(Self {
            pool,
            extractor,
            http,
            sink,
            download_dir,
            jobs: Arc::new(Mutex::new(HashMap::new())),
        })
    }

    fn update_job(&self, video_id: &str, f: impl FnOnce(&mut ActiveDownloadJob)) {
        if let Ok(mut guard) = self.jobs.lock() {
            if let Some(job) = guard.get_mut(video_id) {
                f(job);
            }
        }
    }

    /// Verifies that `download_dir` exists and is writable before starting a download.
    pub fn preflight_check(&self) -> Result<(), AppError> {
        std::fs::create_dir_all(&self.download_dir)?;
        let probe = self.download_dir.join(".nocturne_write_probe");
        std::fs::write(&probe, b"ok")?;
        let _ = std::fs::remove_file(&probe);
        Ok(())
    }

    /// Returns the configured offline downloads directory path.
    pub fn download_dir(&self) -> &PathBuf {
        &self.download_dir
    }

    /// Downloads `track` into `download_dir`, emits `download-progress` events,
    /// and indexes it in SQLite `offline_downloads`.
    pub async fn download_track(
        &self,
        track: &TrackMetadata,
        quality: &str,
    ) -> Result<OfflineTrackEntry, AppError> {
        self.preflight_check()?;

        let pause_flag = Arc::new(AtomicBool::new(false));
        let cancel_flag = Arc::new(AtomicBool::new(false));
        let notify = Arc::new(tokio::sync::Notify::new());
        if let Ok(mut guard) = self.jobs.lock() {
            guard.insert(
                track.video_id.clone(),
                ActiveDownloadJob {
                    track: track.clone(),
                    quality: quality.to_string(),
                    downloaded_bytes: 0,
                    total_bytes: None,
                    status: "downloading".to_string(),
                    error: None,
                    pause_flag: Arc::clone(&pause_flag),
                    cancel_flag: Arc::clone(&cancel_flag),
                    notify: Arc::clone(&notify),
                    ext: "webm".to_string(),
                },
            );
        }

        let stream = match self
            .extractor
            .resolve_stream(&track.video_id, quality)
            .await
        {
            Ok(s) => s,
            Err(err) => {
                let msg = err.to_string();
                self.update_job(&track.video_id, |job| {
                    job.status = "failed".to_string();
                    job.error = Some(msg.clone());
                });
                self.sink.emit_download_progress(DownloadProgressPayload {
                    video_id: track.video_id.clone(),
                    downloaded_bytes: 0,
                    total_bytes: None,
                    status: "failed".to_string(),
                });
                return Err(err);
            }
        };

        let ext = if stream.format.is_empty() {
            "webm".to_string()
        } else {
            stream.format.clone()
        };
        self.update_job(&track.video_id, |job| {
            job.ext = ext.clone();
        });

        let target_path = self
            .download_dir
            .join(format!("{}.{}", track.video_id, ext));
        let part_path = self
            .download_dir
            .join(format!("{}.{}.part", track.video_id, ext));

        if cancel_flag.load(Ordering::SeqCst) {
            let _ = tokio::fs::remove_file(&part_path).await;
            self.update_job(&track.video_id, |job| {
                job.status = "cancelled".to_string();
                job.error = None;
            });
            self.sink.emit_download_progress(DownloadProgressPayload {
                video_id: track.video_id.clone(),
                downloaded_bytes: 0,
                total_bytes: None,
                status: "cancelled".to_string(),
            });
            return Err(AppError::Extraction("Download cancelled".to_string()));
        }

        let file_size_bytes = if PathBuf::from(&stream.url).exists() {
            std::fs::copy(&stream.url, &part_path)?;
            std::fs::rename(&part_path, &target_path)?;
            std::fs::metadata(&target_path)?.len()
        } else {
            let existing_len = tokio::fs::metadata(&part_path)
                .await
                .map(|m| m.len())
                .unwrap_or(0);
            let mut req = self.http.get(&stream.url);
            if existing_len > 0 {
                req = req.header(reqwest::header::RANGE, format!("bytes={existing_len}-"));
            }
            let mut resp = match req.send().await {
                Ok(r) => r,
                Err(err) => {
                    let msg = err.to_string();
                    self.update_job(&track.video_id, |job| {
                        job.status = "failed".to_string();
                        job.error = Some(msg);
                    });
                    self.sink.emit_download_progress(DownloadProgressPayload {
                        video_id: track.video_id.clone(),
                        downloaded_bytes: existing_len,
                        total_bytes: None,
                        status: "failed".to_string(),
                    });
                    return Err(err.into());
                }
            };

            if !resp.status().is_success() {
                let err_msg = format!(
                    "Download HTTP error {} for {}",
                    resp.status(),
                    track.video_id
                );
                self.update_job(&track.video_id, |job| {
                    job.status = "failed".to_string();
                    job.error = Some(err_msg.clone());
                });
                self.sink.emit_download_progress(DownloadProgressPayload {
                    video_id: track.video_id.clone(),
                    downloaded_bytes: existing_len,
                    total_bytes: None,
                    status: "failed".to_string(),
                });
                return Err(AppError::Extraction(err_msg));
            }

            let is_partial =
                resp.status() == reqwest::StatusCode::PARTIAL_CONTENT && existing_len > 0;
            let total_bytes = if is_partial {
                resp.content_length()
                    .map(|rem| rem.saturating_add(existing_len))
            } else {
                resp.content_length()
            };
            let mut downloaded = if is_partial { existing_len } else { 0 };
            let mut file = if is_partial {
                tokio::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(&part_path)
                    .await?
            } else {
                tokio::fs::File::create(&part_path).await?
            };

            self.update_job(&track.video_id, |job| {
                job.downloaded_bytes = downloaded;
                job.total_bytes = total_bytes;
            });

            enum InterruptKind {
                Paused,
                Cancelled,
            }

            let mut interrupted: Option<InterruptKind> = None;
            let write_res: Result<(), AppError> = async {
                loop {
                    if cancel_flag.load(Ordering::SeqCst) {
                        interrupted = Some(InterruptKind::Cancelled);
                        break;
                    }
                    if pause_flag.load(Ordering::SeqCst) {
                        interrupted = Some(InterruptKind::Paused);
                        break;
                    }
                    let chunk_opt = tokio::select! {
                        biased;
                        _ = notify.notified() => {
                            if cancel_flag.load(Ordering::SeqCst) {
                                interrupted = Some(InterruptKind::Cancelled);
                                break;
                            }
                            if pause_flag.load(Ordering::SeqCst) {
                                interrupted = Some(InterruptKind::Paused);
                                break;
                            }
                            continue;
                        }
                        res = resp.chunk() => res?,
                    };
                    let Some(chunk) = chunk_opt else {
                        break;
                    };
                    if cancel_flag.load(Ordering::SeqCst) {
                        interrupted = Some(InterruptKind::Cancelled);
                        break;
                    }
                    file.write_all(&chunk).await?;
                    downloaded = downloaded.saturating_add(chunk.len() as u64);
                    self.update_job(&track.video_id, |job| {
                        job.downloaded_bytes = downloaded;
                        job.total_bytes = total_bytes;
                    });
                    self.sink.emit_download_progress(DownloadProgressPayload {
                        video_id: track.video_id.clone(),
                        downloaded_bytes: downloaded,
                        total_bytes,
                        status: "downloading".to_string(),
                    });
                    if pause_flag.load(Ordering::SeqCst) {
                        interrupted = Some(InterruptKind::Paused);
                        break;
                    }
                }
                file.flush().await?;
                Ok(())
            }
            .await;

            if let Some(kind) = interrupted {
                drop(file);
                match kind {
                    InterruptKind::Cancelled => {
                        let _ = tokio::fs::remove_file(&part_path).await;
                        self.update_job(&track.video_id, |job| {
                            job.status = "cancelled".to_string();
                            job.error = None;
                        });
                        self.sink.emit_download_progress(DownloadProgressPayload {
                            video_id: track.video_id.clone(),
                            downloaded_bytes: downloaded,
                            total_bytes,
                            status: "cancelled".to_string(),
                        });
                        return Err(AppError::Extraction("Download cancelled".to_string()));
                    }
                    InterruptKind::Paused => {
                        self.update_job(&track.video_id, |job| {
                            job.status = "paused".to_string();
                            job.downloaded_bytes = downloaded;
                            job.total_bytes = total_bytes;
                            job.error = None;
                        });
                        self.sink.emit_download_progress(DownloadProgressPayload {
                            video_id: track.video_id.clone(),
                            downloaded_bytes: downloaded,
                            total_bytes,
                            status: "paused".to_string(),
                        });
                        return Err(AppError::Extraction("Download paused".to_string()));
                    }
                }
            }

            if let Err(err) = write_res {
                drop(file);
                let _ = tokio::fs::remove_file(&part_path).await;
                let msg = err.to_string();
                self.update_job(&track.video_id, |job| {
                    job.status = "failed".to_string();
                    job.error = Some(msg);
                });
                self.sink.emit_download_progress(DownloadProgressPayload {
                    video_id: track.video_id.clone(),
                    downloaded_bytes: downloaded,
                    total_bytes,
                    status: "failed".to_string(),
                });
                return Err(err);
            }
            drop(file);
            tokio::fs::rename(&part_path, &target_path).await?;
            downloaded
        };

        let path_str = target_path.to_string_lossy().to_string();
        sqlx::query(
            r#"
            INSERT INTO offline_downloads (
                video_id, title, artist, album, duration_sec, thumbnail_url,
                file_path, file_size_bytes, format
            )
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
            ON CONFLICT(video_id) DO UPDATE SET
                file_path = excluded.file_path,
                file_size_bytes = excluded.file_size_bytes,
                format = excluded.format
            "#,
        )
        .bind(&track.video_id)
        .bind(&track.title)
        .bind(&track.artist)
        .bind(&track.album)
        .bind(track.duration_sec as i64)
        .bind(&track.thumbnail_url)
        .bind(&path_str)
        .bind(file_size_bytes as i64)
        .bind(&ext)
        .execute(&self.pool)
        .await?;

        self.update_job(&track.video_id, |job| {
            job.status = "completed".to_string();
            job.downloaded_bytes = file_size_bytes;
            job.total_bytes = Some(file_size_bytes);
            job.error = None;
        });

        self.sink.emit_download_progress(DownloadProgressPayload {
            video_id: track.video_id.clone(),
            downloaded_bytes: file_size_bytes,
            total_bytes: Some(file_size_bytes),
            status: "completed".to_string(),
        });

        Ok(OfflineTrackEntry {
            video_id: track.video_id.clone(),
            title: track.title.clone(),
            artist: track.artist.clone(),
            album: track.album.clone(),
            duration_sec: track.duration_sec,
            thumbnail_url: track.thumbnail_url.clone(),
            file_path: path_str,
            file_size_bytes,
            quality: quality.to_string(),
        })
    }

    /// Downloads every track in `tracks` sequentially and returns completed entries.
    pub async fn download_playlist(
        &self,
        tracks: &[TrackMetadata],
        quality: &str,
    ) -> Result<Vec<OfflineTrackEntry>, AppError> {
        if let Ok(mut guard) = self.jobs.lock() {
            for track in tracks {
                guard
                    .entry(track.video_id.clone())
                    .or_insert_with(|| ActiveDownloadJob {
                        track: track.clone(),
                        quality: quality.to_string(),
                        downloaded_bytes: 0,
                        total_bytes: None,
                        status: "queued".to_string(),
                        error: None,
                        pause_flag: Arc::new(AtomicBool::new(false)),
                        cancel_flag: Arc::new(AtomicBool::new(false)),
                        notify: Arc::new(tokio::sync::Notify::new()),
                        ext: "webm".to_string(),
                    });
            }
        }
        let mut results = Vec::with_capacity(tracks.len());
        for track in tracks {
            match self.download_track(track, quality).await {
                Ok(entry) => results.push(entry),
                Err(err) => {
                    let msg = err.to_string();
                    if msg.contains("Download cancelled") || msg.contains("Download paused") {
                        return Err(err);
                    }
                    return Err(err);
                }
            }
        }
        Ok(results)
    }

    /// Signals an active download to pause, preserving its `.part` file for HTTP Range resume.
    pub fn pause_download(&self, video_id: &str) -> Result<(), AppError> {
        let guard = self
            .jobs
            .lock()
            .map_err(|e| AppError::Extraction(format!("Download queue lock poisoned: {e}")))?;
        if let Some(job) = guard.get(video_id) {
            job.pause_flag.store(true, Ordering::SeqCst);
            job.notify.notify_waiters();
        }
        Ok(())
    }

    /// Signals an active download to cancel, or removes `.part` immediately if paused/failed.
    pub fn cancel_download(&self, video_id: &str) -> Result<(), AppError> {
        let mut part_to_remove: Option<PathBuf> = None;
        let mut emit_cancelled = None;
        {
            let mut guard = self
                .jobs
                .lock()
                .map_err(|e| AppError::Extraction(format!("Download queue lock poisoned: {e}")))?;
            if let Some(job) = guard.get_mut(video_id) {
                job.cancel_flag.store(true, Ordering::SeqCst);
                job.notify.notify_waiters();
                if job.status != "downloading" {
                    part_to_remove = Some(
                        self.download_dir
                            .join(format!("{}.{}.part", video_id, job.ext)),
                    );
                    job.status = "cancelled".to_string();
                    job.error = None;
                    emit_cancelled = Some(DownloadProgressPayload {
                        video_id: video_id.to_string(),
                        downloaded_bytes: job.downloaded_bytes,
                        total_bytes: job.total_bytes,
                        status: "cancelled".to_string(),
                    });
                }
            }
        }
        if let Some(path) = part_to_remove {
            let _ = std::fs::remove_file(path);
        }
        if let Some(payload) = emit_cancelled {
            self.sink.emit_download_progress(payload);
        }
        Ok(())
    }

    /// Resumes a paused download from its `.part` file using HTTP Range requests.
    pub async fn resume_download(&self, video_id: &str) -> Result<OfflineTrackEntry, AppError> {
        let (track, quality) = {
            let guard = self
                .jobs
                .lock()
                .map_err(|e| AppError::Extraction(format!("Download queue lock poisoned: {e}")))?;
            let job = guard.get(video_id).ok_or_else(|| {
                AppError::Extraction(format!("No download job found for {video_id}"))
            })?;
            (job.track.clone(), job.quality.clone())
        };
        self.download_track(&track, &quality).await
    }

    /// Retries a failed or cancelled download job.
    pub async fn retry_download(&self, video_id: &str) -> Result<OfflineTrackEntry, AppError> {
        self.resume_download(video_id).await
    }

    /// Returns a snapshot of all tracked download queue items.
    pub fn list_download_queue(&self) -> Vec<DownloadQueueItem> {
        let Ok(guard) = self.jobs.lock() else {
            return Vec::new();
        };
        let mut items: Vec<DownloadQueueItem> = guard
            .values()
            .map(ActiveDownloadJob::to_queue_item)
            .collect();
        items.sort_by(|a, b| a.title.cmp(&b.title).then(a.video_id.cmp(&b.video_id)));
        items
    }

    /// Removes completed and cancelled jobs from the in-memory download queue.
    pub fn clear_finished_downloads(&self) {
        if let Ok(mut guard) = self.jobs.lock() {
            guard.retain(|_, job| job.status != "completed" && job.status != "cancelled");
        }
    }

    /// Lists all downloaded offline tracks from SQLite.
    pub async fn list_offline_tracks(&self) -> Result<Vec<OfflineTrackEntry>, AppError> {
        let rows = sqlx::query(
            r#"
            SELECT video_id, title, artist, album, duration_sec, thumbnail_url,
                   file_path, file_size_bytes, format
            FROM offline_downloads
            ORDER BY downloaded_at DESC
            "#,
        )
        .fetch_all(&self.pool)
        .await?;

        let mut out = Vec::with_capacity(rows.len());
        for r in rows {
            out.push(OfflineTrackEntry {
                video_id: r.try_get("video_id")?,
                title: r.try_get("title")?,
                artist: r.try_get("artist")?,
                album: r.try_get("album")?,
                duration_sec: r.try_get::<i64, _>("duration_sec")?.max(0) as u64,
                thumbnail_url: r.try_get("thumbnail_url")?,
                file_path: r.try_get("file_path")?,
                file_size_bytes: r.try_get::<i64, _>("file_size_bytes")?.max(0) as u64,
                quality: r.try_get("format")?,
            });
        }
        Ok(out)
    }

    /// Removes an offline download from disk and SQLite.
    pub async fn remove_offline_track(&self, video_id: &str) -> Result<(), AppError> {
        let path: Option<String> =
            sqlx::query_scalar("SELECT file_path FROM offline_downloads WHERE video_id = ?1")
                .bind(video_id)
                .fetch_optional(&self.pool)
                .await?;
        if let Some(p) = path {
            let _ = std::fs::remove_file(p);
        }
        sqlx::query("DELETE FROM offline_downloads WHERE video_id = ?1")
            .bind(video_id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::sqlite::init_db;
    use crate::extractor::cache::MemoryStreamCache;
    use crate::extractor::stream::{FallbackStreamProvider, PrimaryStreamProvider};
    use crate::models::{StreamInfo, StreamSource};
    use async_trait::async_trait;
    use std::sync::Mutex;
    use tempfile::tempdir;
    use tokio::io::AsyncWriteExt;
    use tokio::net::TcpListener;

    struct LocalHttpPrimary {
        url: String,
    }

    #[async_trait]
    impl PrimaryStreamProvider for LocalHttpPrimary {
        async fn fetch_stream(
            &self,
            video_id: &str,
            _quality: &str,
        ) -> Result<StreamInfo, AppError> {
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

    #[derive(Default)]
    struct RecordingDownloadSink {
        events: Mutex<Vec<DownloadProgressPayload>>,
    }

    impl DownloadEventSink for RecordingDownloadSink {
        fn emit_download_progress(&self, payload: DownloadProgressPayload) {
            self.events.lock().unwrap().push(payload);
        }
    }

    #[tokio::test]
    async fn download_track_saves_file_emits_progress_and_indexes_sqlite() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let payload_bytes = b"NOCTURNE_MOCK_OPUS_AUDIO_BYTES".to_vec();
        let payload_len = payload_bytes.len();

        tokio::spawn(async move {
            use tokio::io::AsyncReadExt;
            if let Ok((mut sock, _)) = listener.accept().await {
                let mut req_buf = [0u8; 1024];
                let _ = sock.read(&mut req_buf).await;
                let header = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {payload_len}\r\nConnection: close\r\n\r\n"
                );
                let _ = sock.write_all(header.as_bytes()).await;
                let _ = sock.write_all(&payload_bytes).await;
                let _ = sock.flush().await;
                let _ = sock.shutdown().await;
            }
        });

        let dir = tempdir().unwrap();
        let pool = init_db(&dir.path().join("dl.db")).await.unwrap();
        let extractor = Arc::new(DualTierExtractor::new(
            Arc::new(LocalHttpPrimary {
                url: format!("http://{addr}/audio.opus"),
            }),
            Arc::new(UnusedFallback),
            Arc::new(MemoryStreamCache::new()),
            None,
        ));
        let sink = Arc::new(RecordingDownloadSink::default());
        let manager =
            DownloadManager::new(pool, extractor, sink.clone(), dir.path().join("offline"))
                .unwrap();

        let track = TrackMetadata {
            video_id: "dl_vid_1".to_string(),
            title: "Offline Song".to_string(),
            artist: "Nocturne".to_string(),
            album: None,
            duration_sec: 120,
            thumbnail_url: String::new(),
        };

        let entry = manager.download_track(&track, "opus_160").await.unwrap();
        assert!(PathBuf::from(&entry.file_path).exists());
        assert_eq!(entry.file_size_bytes as usize, payload_len);

        let list = manager.list_offline_tracks().await.unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].video_id, "dl_vid_1");

        let events = sink.events.lock().unwrap().clone();
        assert_eq!(events.last().map(|e| e.status.as_str()), Some("completed"));
    }

    #[tokio::test]
    async fn pause_and_resume_download_uses_http_range_206() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let part1 = b"NOCTURNE_PART_ONE_".to_vec();
        let part2 = b"NOCTURNE_PART_TWO".to_vec();
        let mut full_payload = part1.clone();
        full_payload.extend_from_slice(&part2);
        let total_len = full_payload.len();
        let range_seen = Arc::new(Mutex::new(Option::<String>::None));
        let range_seen_srv = Arc::clone(&range_seen);

        let p1_srv = part1.clone();
        let full_srv = full_payload.clone();
        tokio::spawn(async move {
            use tokio::io::AsyncReadExt;
            for req_idx in 0..2 {
                if let Ok((mut sock, _)) = listener.accept().await {
                    let mut req_buf = [0u8; 2048];
                    let n = sock.read(&mut req_buf).await.unwrap_or(0);
                    let req_text = String::from_utf8_lossy(&req_buf[..n]).to_string();
                    if req_idx == 0 {
                        let header = format!(
                            "HTTP/1.1 200 OK\r\nContent-Length: {total_len}\r\nConnection: close\r\n\r\n"
                        );
                        let _ = sock.write_all(header.as_bytes()).await;
                        let _ = sock.write_all(&p1_srv).await;
                        let _ = sock.flush().await;
                        // Keep socket open briefly so pause_download can fire between chunks.
                        tokio::time::sleep(std::time::Duration::from_millis(400)).await;
                        let _ = sock.shutdown().await;
                    } else {
                        let range_line = req_text
                            .lines()
                            .find(|l| l.to_ascii_lowercase().starts_with("range:"))
                            .map(|l| l.trim().to_string());
                        *range_seen_srv.lock().unwrap() = range_line.clone();
                        let offset = range_line
                            .as_deref()
                            .and_then(|l| l.split("bytes=").nth(1))
                            .and_then(|r| r.split('-').next())
                            .and_then(|s| s.parse::<usize>().ok())
                            .unwrap_or(0);
                        let rem = &full_srv[offset..];
                        let header = format!(
                            "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {}-{}/{}\r\nConnection: close\r\n\r\n",
                            rem.len(),
                            offset,
                            total_len - 1,
                            total_len
                        );
                        let _ = sock.write_all(header.as_bytes()).await;
                        let _ = sock.write_all(rem).await;
                        let _ = sock.flush().await;
                        let _ = sock.shutdown().await;
                    }
                }
            }
        });

        let dir = tempdir().unwrap();
        let pool = init_db(&dir.path().join("dl_pause.db")).await.unwrap();
        let extractor = Arc::new(DualTierExtractor::new(
            Arc::new(LocalHttpPrimary {
                url: format!("http://{addr}/audio.opus"),
            }),
            Arc::new(UnusedFallback),
            Arc::new(MemoryStreamCache::new()),
            None,
        ));
        let sink = Arc::new(RecordingDownloadSink::default());
        let manager = Arc::new(
            DownloadManager::new(pool, extractor, sink.clone(), dir.path().join("offline"))
                .unwrap(),
        );
        let track = TrackMetadata {
            video_id: "dl_pause_1".to_string(),
            title: "Paused Song".to_string(),
            artist: "Nocturne".to_string(),
            album: None,
            duration_sec: 90,
            thumbnail_url: String::new(),
        };

        let mgr_pause = Arc::clone(&manager);
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(80)).await;
            let _ = mgr_pause.pause_download("dl_pause_1");
        });

        let first_res = manager.download_track(&track, "opus_160").await;
        assert!(first_res.is_err());

        let part_file = dir.path().join("offline").join("dl_pause_1.opus.part");
        assert!(part_file.exists(), ".part file should remain after pause");
        let queue_paused = manager.list_download_queue();
        assert_eq!(queue_paused.len(), 1);
        assert_eq!(queue_paused[0].status, "paused");

        let resumed = manager.resume_download("dl_pause_1").await.unwrap();
        assert_eq!(resumed.file_size_bytes as usize, total_len);
        assert_eq!(std::fs::read(&resumed.file_path).unwrap(), full_payload);
        let expected_range = format!("bytes={}-", part1.len());
        assert!(
            range_seen
                .lock()
                .unwrap()
                .as_deref()
                .is_some_and(|h| h.contains(&expected_range)),
            "expected Range header {expected_range}"
        );
    }

    #[tokio::test]
    async fn cancel_download_removes_part_file_and_emits_cancelled() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            use tokio::io::AsyncReadExt;
            if let Ok((mut sock, _)) = listener.accept().await {
                let mut req_buf = [0u8; 1024];
                let _ = sock.read(&mut req_buf).await;
                let header = "HTTP/1.1 200 OK\r\nContent-Length: 1024\r\nConnection: close\r\n\r\n";
                let _ = sock.write_all(header.as_bytes()).await;
                let _ = sock.write_all(b"PARTIAL").await;
                let _ = sock.flush().await;
                tokio::time::sleep(std::time::Duration::from_millis(400)).await;
                let _ = sock.shutdown().await;
            }
        });

        let dir = tempdir().unwrap();
        let pool = init_db(&dir.path().join("dl_cancel.db")).await.unwrap();
        let extractor = Arc::new(DualTierExtractor::new(
            Arc::new(LocalHttpPrimary {
                url: format!("http://{addr}/audio.opus"),
            }),
            Arc::new(UnusedFallback),
            Arc::new(MemoryStreamCache::new()),
            None,
        ));
        let sink = Arc::new(RecordingDownloadSink::default());
        let manager = Arc::new(
            DownloadManager::new(pool, extractor, sink.clone(), dir.path().join("offline"))
                .unwrap(),
        );
        let track = TrackMetadata {
            video_id: "dl_cancel_1".to_string(),
            title: "Cancel Song".to_string(),
            artist: "Nocturne".to_string(),
            album: None,
            duration_sec: 90,
            thumbnail_url: String::new(),
        };

        let mgr_cancel = Arc::clone(&manager);
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(80)).await;
            let _ = mgr_cancel.cancel_download("dl_cancel_1");
        });

        let res = manager.download_track(&track, "opus_160").await;
        assert!(res.is_err());

        let part_file = dir.path().join("offline").join("dl_cancel_1.opus.part");
        assert!(
            !part_file.exists(),
            ".part file should be removed on cancel"
        );
        let events = sink.events.lock().unwrap().clone();
        assert_eq!(events.last().map(|e| e.status.as_str()), Some("cancelled"));
    }

    #[tokio::test]
    async fn retry_failed_download_succeeds_on_second_attempt() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let payload_bytes = b"RETRY_OK_AUDIO_BYTES".to_vec();
        let payload_srv = payload_bytes.clone();

        tokio::spawn(async move {
            use tokio::io::AsyncReadExt;
            for req_idx in 0..2 {
                if let Ok((mut sock, _)) = listener.accept().await {
                    let mut req_buf = [0u8; 1024];
                    let _ = sock.read(&mut req_buf).await;
                    if req_idx == 0 {
                        let _ = sock
                            .write_all(
                                b"HTTP/1.1 500 Internal Server Error\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                            )
                            .await;
                    } else {
                        let header = format!(
                            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            payload_srv.len()
                        );
                        let _ = sock.write_all(header.as_bytes()).await;
                        let _ = sock.write_all(&payload_srv).await;
                    }
                    let _ = sock.flush().await;
                    let _ = sock.shutdown().await;
                }
            }
        });

        let dir = tempdir().unwrap();
        let pool = init_db(&dir.path().join("dl_retry.db")).await.unwrap();
        let extractor = Arc::new(DualTierExtractor::new(
            Arc::new(LocalHttpPrimary {
                url: format!("http://{addr}/audio.opus"),
            }),
            Arc::new(UnusedFallback),
            Arc::new(MemoryStreamCache::new()),
            None,
        ));
        let sink = Arc::new(RecordingDownloadSink::default());
        let manager =
            DownloadManager::new(pool, extractor, sink.clone(), dir.path().join("offline"))
                .unwrap();
        let track = TrackMetadata {
            video_id: "dl_retry_1".to_string(),
            title: "Retry Song".to_string(),
            artist: "Nocturne".to_string(),
            album: None,
            duration_sec: 120,
            thumbnail_url: String::new(),
        };

        assert!(manager.download_track(&track, "opus_160").await.is_err());
        let queue_failed = manager.list_download_queue();
        assert_eq!(queue_failed[0].status, "failed");

        let entry = manager.retry_download("dl_retry_1").await.unwrap();
        assert_eq!(entry.file_size_bytes as usize, payload_bytes.len());
        assert_eq!(manager.list_download_queue()[0].status, "completed");
    }
}
