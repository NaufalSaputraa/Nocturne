use sqlx::SqlitePool;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc;

use crate::audio::worker::AudioCommand;
use crate::extractor::cache::{LruDiskCache, MemoryStreamCache};
use crate::extractor::downloader::DownloadManager;
use crate::extractor::stream::DualTierExtractor;
use crate::extractor::ytdlp::YtdlpSidecar;
use crate::extractor::ytmusic_client::YtMusicHandle;
use crate::metadata::lyrics::{ReqwestLrcProvider, RustypipeYtmLyricsProvider};
use crate::metadata::search::RustypipeCatalogProvider;
use crate::metadata::sync::SyncEngine;
use crate::os::discord_rpc::DiscordRpcBridge;

pub mod account;
pub mod catalog;
pub mod library;
pub mod metadata;
pub mod playback;
pub mod settings;
pub mod system;

pub use account::*;
pub use catalog::*;
pub use library::*;
pub use metadata::*;
pub use playback::*;
pub use settings::*;
pub use system::*;

/// Shared Tauri managed application state.
pub struct AppState {
    pub pool: SqlitePool,
    pub audio_tx: mpsc::Sender<AudioCommand>,
    pub catalog: Arc<RustypipeCatalogProvider>,
    pub lrc_provider: Arc<ReqwestLrcProvider>,
    pub ytm_lyrics_provider: Arc<RustypipeYtmLyricsProvider>,
    pub sync_engine: Arc<SyncEngine>,
    pub download_manager: Arc<DownloadManager>,
    pub extractor: Arc<DualTierExtractor>,
    pub disk_cache: Arc<LruDiskCache>,
    pub memory_cache: Arc<MemoryStreamCache>,
    pub ytdlp: Arc<YtdlpSidecar>,
    pub ytmusic: YtMusicHandle,
    pub discord_rpc: Arc<Mutex<DiscordRpcBridge>>,
    pub mpv_active: bool,
    pub native_engine_active: bool,
    pub active_audio_engine: Arc<std::sync::RwLock<String>>,
    pub close_to_tray: Arc<AtomicBool>,
}
