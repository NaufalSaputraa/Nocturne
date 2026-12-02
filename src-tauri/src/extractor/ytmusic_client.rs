use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use std::time::Duration;

use async_trait::async_trait;

use crate::diagnostics::log_line;
use crate::extractor::cache::STREAM_TTL_SECS;
use crate::extractor::stream::PrimaryStreamProvider;
use crate::models::{AppError, StreamInfo, StreamSource};

/// Thread-safe, hot-swappable handle to the shared `ytmusic::YtMusic` InnerTube client.
#[derive(Clone)]
pub struct YtMusicHandle {
    inner: Arc<RwLock<Arc<ytmusic::YtMusic>>>,
    cache_root: PathBuf,
}

impl YtMusicHandle {
    /// Creates an anonymous `YtMusicHandle` backed by on-disk player/resolution caches.
    pub fn new_anonymous(cache_root: PathBuf) -> Self {
        let client = Self::build_client(&cache_root, None, 0, None);
        Self {
            inner: Arc::new(RwLock::new(client)),
            cache_root,
        }
    }

    fn build_client(
        cache_root: &Path,
        cookie_header: Option<&str>,
        authuser: usize,
        page_id: Option<&str>,
    ) -> Arc<ytmusic::YtMusic> {
        let _ = std::fs::create_dir_all(cache_root);
        let player_dir = cache_root.join("player");
        let resolutions_dir = cache_root.join("resolutions");
        let _ = std::fs::create_dir_all(&player_dir);
        let _ = std::fs::create_dir_all(&resolutions_dir);

        let client = match cookie_header.map(str::trim).filter(|c| !c.is_empty()) {
            Some(cookies) => {
                let mut authed = ytmusic::YtMusic::with_cookies(cookies).as_user(authuser);
                if let Some(pid) = page_id.map(str::trim).filter(|s| !s.is_empty()) {
                    authed = authed.as_page(pid);
                }
                authed
            }
            None => ytmusic::YtMusic::anonymous(),
        };

        Arc::new(
            client
                .cache_player(player_dir)
                .cache_resolutions(resolutions_dir),
        )
    }

    /// Returns a cheap `Arc` clone of the active `ytmusic::YtMusic` client.
    pub fn client(&self) -> Arc<ytmusic::YtMusic> {
        let guard = self
            .inner
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        Arc::clone(&guard)
    }

    /// Rebuilds the underlying `ytmusic::YtMusic` client with updated session cookies/channel.
    pub fn apply_auth(&self, cookie_header: Option<&str>, authuser: usize, page_id: Option<&str>) {
        let next_client = Self::build_client(&self.cache_root, cookie_header, authuser, page_id);
        let mut guard = self
            .inner
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *guard = next_client;
    }
}

/// Primary stream resolver backed by `sonorahq/ytmusic-rs`.
pub struct YtMusicStreamProvider {
    handle: YtMusicHandle,
}

impl YtMusicStreamProvider {
    pub fn new(handle: YtMusicHandle) -> Self {
        Self { handle }
    }
}

#[async_trait]
impl PrimaryStreamProvider for YtMusicStreamProvider {
    async fn fetch_stream(&self, video_id: &str, _quality: &str) -> Result<StreamInfo, AppError> {
        let api = self.handle.client();
        let fmt = tokio::time::timeout(Duration::from_secs(12), api.best_audio(video_id))
            .await
            .map_err(|_| {
                AppError::Extraction(format!("ytmusic-rs best_audio timed out for {video_id}"))
            })?
            .map_err(|e| AppError::Extraction(format!("ytmusic-rs failed for {video_id}: {e}")))?;

        let format = if fmt.codec.starts_with("mp4a") {
            "m4a".to_string()
        } else if fmt.codec.contains("opus") {
            "opus".to_string()
        } else {
            "m4a".to_string()
        };

        Ok(StreamInfo {
            video_id: video_id.to_string(),
            url: fmt.url,
            format,
            perceptual_loudness_db: fmt.loudness_db,
            source: StreamSource::YtMusic,
            expires_at_unix: chrono::Utc::now().timestamp() + STREAM_TTL_SECS,
            user_agent: Some(fmt.user_agent.to_string()),
        })
    }
}

/// Primary chain trying `ytmusic-rs` first, then falling back to `rustypipe` before
/// `DualTierExtractor` escalates to out-of-process `yt-dlp`.
pub struct TripleTierPrimaryProvider {
    ytmusic: Arc<dyn PrimaryStreamProvider>,
    rustypipe_backup: Arc<dyn PrimaryStreamProvider>,
}

impl TripleTierPrimaryProvider {
    pub fn new(
        ytmusic: Arc<dyn PrimaryStreamProvider>,
        rustypipe_backup: Arc<dyn PrimaryStreamProvider>,
    ) -> Self {
        Self {
            ytmusic,
            rustypipe_backup,
        }
    }
}

#[async_trait]
impl PrimaryStreamProvider for TripleTierPrimaryProvider {
    async fn fetch_stream(&self, video_id: &str, quality: &str) -> Result<StreamInfo, AppError> {
        match self.ytmusic.fetch_stream(video_id, quality).await {
            Ok(info) => Ok(info),
            Err(ytm_err) => {
                log_line(&format!(
                    "[Nocturne] ytmusic-rs failed for {video_id} ({ytm_err}); trying rustypipe backup"
                ));
                self.rustypipe_backup
                    .fetch_stream(video_id, quality)
                    .await
                    .map_err(|rp_err| {
                        AppError::Extraction(format!(
                            "ytmusic-rs failed ({ytm_err}); rustypipe backup failed ({rp_err})"
                        ))
                    })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use crate::extractor::cache::MemoryStreamCache;
    use crate::extractor::stream::{DualTierExtractor, FallbackStreamProvider};

    struct StubPrimary {
        source: StreamSource,
        calls: AtomicUsize,
        fail: bool,
    }

    #[async_trait]
    impl PrimaryStreamProvider for StubPrimary {
        async fn fetch_stream(
            &self,
            video_id: &str,
            _quality: &str,
        ) -> Result<StreamInfo, AppError> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            if self.fail {
                return Err(AppError::Extraction(format!("{:?} refused", self.source)));
            }
            Ok(StreamInfo {
                video_id: video_id.to_string(),
                url: format!("https://stub.local/{video_id}.m4a"),
                format: "m4a".to_string(),
                perceptual_loudness_db: Some(-1.5),
                source: self.source,
                expires_at_unix: 0,
                user_agent: Some("NocturneTest/1.0".to_string()),
            })
        }
    }

    struct StubFallback {
        calls: AtomicUsize,
    }

    #[async_trait]
    impl FallbackStreamProvider for StubFallback {
        async fn fetch_stream(
            &self,
            video_id: &str,
            _quality: &str,
        ) -> Result<StreamInfo, AppError> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            Ok(StreamInfo {
                video_id: video_id.to_string(),
                url: format!("https://ytdlp.local/{video_id}.webm"),
                format: "opus".to_string(),
                perceptual_loudness_db: None,
                source: StreamSource::YtdlpFallback,
                expires_at_unix: 0,
                user_agent: None,
            })
        }
    }

    #[tokio::test]
    async fn triple_tier_primary_prefers_ytmusic_and_falls_back_to_rustypipe_then_ytdlp() {
        // (a) ytmusic succeeds -> rustypipe is not called.
        let ytm_ok = Arc::new(StubPrimary {
            source: StreamSource::YtMusic,
            calls: AtomicUsize::new(0),
            fail: false,
        });
        let rp_unused = Arc::new(StubPrimary {
            source: StreamSource::Rustypipe,
            calls: AtomicUsize::new(0),
            fail: false,
        });
        let primary_a = TripleTierPrimaryProvider::new(ytm_ok.clone(), rp_unused.clone());
        let res_a = primary_a
            .fetch_stream("trackA", "opus_160")
            .await
            .expect("ytmusic primary should succeed");
        assert_eq!(res_a.source, StreamSource::YtMusic);
        assert_eq!(ytm_ok.calls.load(Ordering::SeqCst), 1);
        assert_eq!(rp_unused.calls.load(Ordering::SeqCst), 0);

        // (b) ytmusic fails -> rustypipe backup resolves.
        let ytm_fail = Arc::new(StubPrimary {
            source: StreamSource::YtMusic,
            calls: AtomicUsize::new(0),
            fail: true,
        });
        let rp_ok = Arc::new(StubPrimary {
            source: StreamSource::Rustypipe,
            calls: AtomicUsize::new(0),
            fail: false,
        });
        let primary_b = TripleTierPrimaryProvider::new(ytm_fail.clone(), rp_ok.clone());
        let res_b = primary_b
            .fetch_stream("trackB", "opus_160")
            .await
            .expect("rustypipe backup should succeed");
        assert_eq!(res_b.source, StreamSource::Rustypipe);
        assert_eq!(ytm_fail.calls.load(Ordering::SeqCst), 1);
        assert_eq!(rp_ok.calls.load(Ordering::SeqCst), 1);

        // (c) both ytmusic & rustypipe fail -> DualTierExtractor escalates to tier-3 yt-dlp.
        let ytm_fail2 = Arc::new(StubPrimary {
            source: StreamSource::YtMusic,
            calls: AtomicUsize::new(0),
            fail: true,
        });
        let rp_fail = Arc::new(StubPrimary {
            source: StreamSource::Rustypipe,
            calls: AtomicUsize::new(0),
            fail: true,
        });
        let ytdlp_fb = Arc::new(StubFallback {
            calls: AtomicUsize::new(0),
        });
        let extractor = DualTierExtractor::new(
            Arc::new(TripleTierPrimaryProvider::new(
                ytm_fail2.clone(),
                rp_fail.clone(),
            )),
            ytdlp_fb.clone(),
            Arc::new(MemoryStreamCache::new()),
            None,
        );
        let res_c = extractor
            .resolve_stream("trackC", "opus_160")
            .await
            .expect("tier-3 yt-dlp fallback should succeed");
        assert_eq!(res_c.source, StreamSource::YtdlpFallback);
        assert_eq!(ytm_fail2.calls.load(Ordering::SeqCst), 1);
        assert_eq!(rp_fail.calls.load(Ordering::SeqCst), 1);
        assert_eq!(ytdlp_fb.calls.load(Ordering::SeqCst), 1);
    }
}
