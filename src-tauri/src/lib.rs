pub mod audio;
pub mod commands;
pub mod db;
pub mod diagnostics;
pub mod extractor;
pub mod metadata;
pub mod models;
pub mod os;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{Emitter, Manager, WindowEvent};

use crate::audio::engine::{AudioBackend, BackendState, MpvAudioEngine};
use crate::audio::hybrid::HybridAudioBackend;
use crate::audio::native_engine::NativeAudioEngine;
use crate::audio::spectrum::SharedSpectrumTap;
use crate::audio::worker::{spawn_audio_worker_with_deps, AudioCommand, PlaybackEventSink};
use crate::commands::{flush_worker_session_blocking, load_persisted_settings, AppState};
use crate::db::session::SessionPersistence;
use crate::db::sqlite::init_db;
use crate::extractor::cache::{LruDiskCache, MemoryStreamCache};
use crate::extractor::downloader::{DownloadEventSink, DownloadManager};
use crate::extractor::stream::{DualTierExtractor, RustypipeStreamProvider};
use crate::extractor::ytdlp::YtdlpSidecar;
use crate::extractor::ytmusic_client::{
    TripleTierPrimaryProvider, YtMusicHandle, YtMusicStreamProvider,
};
use crate::metadata::lyrics::{ReqwestLrcProvider, RustypipeYtmLyricsProvider};
use crate::metadata::search::RustypipeCatalogProvider;
use crate::metadata::sync::{
    InnertubeYtmWriteApi, KeyringCredentialStore, SyncEngine, SyncEventSink,
};
use crate::models::{
    AppError, DownloadProgressPayload, PlaybackSyncPayload, SyncStatusPayload, TrackMetadata,
};
use crate::os::discord_rpc::{DiscordIpcClient, DiscordRpcBridge};
use crate::os::media_controls::MediaControlsBridge;

#[derive(Default)]
struct NoopAudioBackend {
    state: BackendState,
}

impl AudioBackend for NoopAudioBackend {
    fn load_and_play(&mut self, _url: &str, _preamp: f64, _vol: f32) -> Result<(), AppError> {
        self.state.is_playing = true;
        Ok(())
    }
    fn set_paused(&mut self, paused: bool) -> Result<(), AppError> {
        self.state.is_playing = !paused;
        Ok(())
    }
    fn seek_ms(&mut self, position_ms: u64) -> Result<(), AppError> {
        self.state.position_ms = position_ms;
        Ok(())
    }
    fn set_volume(&mut self, _volume: f32, _preamp_scale: f64) -> Result<(), AppError> {
        Ok(())
    }
    fn stop(&mut self) -> Result<(), AppError> {
        self.state.is_playing = false;
        Ok(())
    }
    fn poll_state(&mut self) -> BackendState {
        self.state.clone()
    }
}

struct TauriEventSink {
    app: tauri::AppHandle,
    smtc: Arc<Mutex<MediaControlsBridge>>,
}

impl PlaybackEventSink for TauriEventSink {
    fn emit_playback_sync(&self, payload: PlaybackSyncPayload) {
        if let Ok(mut bridge) = self.smtc.lock() {
            bridge.update_playback_state(payload.is_playing, payload.position_ms);
        }
        let _ = self.app.emit("playback-sync", payload);
    }

    fn emit_track_changed(&self, track: Option<TrackMetadata>) {
        if let (Some(t), Ok(mut bridge)) = (track.as_ref(), self.smtc.lock()) {
            bridge.update_metadata(t);
        }
        let _ = self.app.emit("track-changed", track);
    }

    fn emit_queue_updated(&self, queue: Vec<TrackMetadata>, current_index: usize) {
        let _ = self.app.emit(
            "queue-updated",
            serde_json::json!({ "queue": queue, "current_index": current_index }),
        );
    }
}

impl DownloadEventSink for TauriEventSink {
    fn emit_download_progress(&self, payload: DownloadProgressPayload) {
        let _ = self.app.emit("download-progress", payload);
    }
}

impl SyncEventSink for TauriEventSink {
    fn emit_sync_status(&self, payload: SyncStatusPayload) {
        let _ = self.app.emit("sync-status", payload);
    }
}

fn resolve_botguard_binary(resource_dir: Option<&std::path::Path>) -> Option<std::path::PathBuf> {
    let exe_name = if cfg!(windows) {
        "rustypipe-botguard.exe"
    } else {
        "rustypipe-botguard"
    };
    let triple_name = if cfg!(windows) {
        "rustypipe-botguard-x86_64-pc-windows-msvc.exe"
    } else {
        "rustypipe-botguard"
    };
    let mut search_dirs: Vec<std::path::PathBuf> = Vec::new();
    if let Some(dir) = resource_dir {
        search_dirs.push(dir.join("binaries"));
        search_dirs.push(dir.to_path_buf());
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            search_dirs.push(parent.to_path_buf());
        }
    }
    for dir in search_dirs {
        for name in [exe_name, triple_name] {
            let candidate = dir.join(name);
            if candidate.exists() {
                return Some(candidate);
            }
        }
    }
    None
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            let app_handle = app.handle().clone();
            let data_dir = app
                .path()
                .app_data_dir()
                .unwrap_or_else(|_| std::env::temp_dir().join("nocturne"));
            diagnostics::init_file_logger(data_dir.join("logs"));
            let resource_dir = app.path().resource_dir().ok();

            let db_path = data_dir.join("nocturne.db");
            let pool = tauri::async_runtime::block_on(init_db(&db_path))
                .expect("failed to initialize Nocturne SQLite database");

            let default_cache_dir = data_dir.join("cache");
            let default_downloads_dir = data_dir.join("downloads");
            let persisted_settings = tauri::async_runtime::block_on(load_persisted_settings(
                &pool,
                &default_cache_dir.to_string_lossy(),
                &default_downloads_dir.to_string_lossy(),
            ));

            let cache_limit_bytes =
                (persisted_settings.lru_limit_gb.max(0.5) * 1024.0 * 1024.0 * 1024.0) as u64;
            let disk_cache = Arc::new(
                LruDiskCache::new(
                    std::path::PathBuf::from(&persisted_settings.lru_cache_path),
                    cache_limit_bytes,
                )
                .or_else(|_| LruDiskCache::new(default_cache_dir, cache_limit_bytes))
                .expect("failed to initialize LRU disk cache"),
            );
            let memory_cache = Arc::new(MemoryStreamCache::new());
            let rp_storage_dir = data_dir.join("rustypipe");
            let _ = std::fs::create_dir_all(&rp_storage_dir);
            let snapshot_path = rp_storage_dir.join("bg_snapshot.bin");
            let botguard_path = resolve_botguard_binary(resource_dir.as_deref());
            let botguard_active = botguard_path.is_some();
            let mut rp_builder = rustypipe::client::RustyPipe::builder()
                .storage_dir(&rp_storage_dir)
                .botguard_snapshot_file(&snapshot_path)
                .po_token_cache();
            if let Some(bg) = &botguard_path {
                diagnostics::log_line(&format!(
                    "[Nocturne] RustyPipe Botguard enabled: {}",
                    bg.display()
                ));
                rp_builder = rp_builder.botguard_bin(bg);
            }
            let shared_rp = rp_builder
                .build()
                .unwrap_or_else(|_| rustypipe::client::RustyPipe::new());

            if botguard_active {
                let rp_warmup = shared_rp.clone();
                tauri::async_runtime::spawn(async move {
                    let warmup = tokio::time::timeout(
                        std::time::Duration::from_secs(12),
                        rp_warmup.query().get_po_token("nocturne_warmup"),
                    )
                    .await;
                    match warmup {
                        Ok(Ok(_)) => {
                            diagnostics::log_line("[Nocturne] Botguard PO Token warm-up succeeded")
                        }
                        Ok(Err(e)) => diagnostics::log_line(&format!(
                            "[Nocturne] Botguard PO Token warm-up failed: {e}"
                        )),
                        Err(_) => diagnostics::log_line(
                            "[Nocturne] Botguard PO Token warm-up timed out (>12s)",
                        ),
                    }
                });
            }

            let smtc_holder: Arc<Mutex<MediaControlsBridge>> =
                Arc::new(Mutex::new(MediaControlsBridge::disabled()));

            let sink = Arc::new(TauriEventSink {
                app: app_handle.clone(),
                smtc: Arc::clone(&smtc_holder),
            });

            let sync_engine = Arc::new(SyncEngine::new(
                pool.clone(),
                Arc::new(KeyringCredentialStore::default()),
                Arc::new(InnertubeYtmWriteApi::new()),
                sink.clone(),
            ));

            let ytmusic_handle = YtMusicHandle::new_anonymous(data_dir.join("ytmusic"));
            let (ytm_cookie, ytm_authuser, ytm_page_id) = sync_engine.stored_auth_snapshot();
            ytmusic_handle.apply_auth(ytm_cookie.as_deref(), ytm_authuser, ytm_page_id.as_deref());

            let ytdlp = Arc::new(YtdlpSidecar::resolve_default(resource_dir.as_deref()));
            let primary_provider = Arc::new(TripleTierPrimaryProvider::new(
                Arc::new(YtMusicStreamProvider::new(ytmusic_handle.clone())),
                Arc::new(RustypipeStreamProvider::with_client_and_botguard(
                    shared_rp.clone(),
                    botguard_active,
                )),
            ));
            let extractor = Arc::new(DualTierExtractor::new(
                primary_provider,
                ytdlp.clone(),
                Arc::clone(&memory_cache),
                Some(Arc::clone(&disk_cache)),
            ));
            extractor.set_prefer_fallback(persisted_settings.prefer_ytdlp);

            let catalog = Arc::new(
                RustypipeCatalogProvider::with_client(shared_rp.clone())
                    .with_ytmusic(ytmusic_handle.clone()),
            );
            let tokio_rt = tauri::async_runtime::block_on(async {
                tokio::runtime::Handle::current()
            });
            let mut spectrum_tap_opt: Option<SharedSpectrumTap> = None;
            let native_opt: Option<Box<dyn AudioBackend>> = match NativeAudioEngine::new(
                tokio_rt,
                ytmusic_handle.clone(),
                Some(Arc::clone(&disk_cache)),
                data_dir.join("spool"),
                None,
            ) {
                Ok(native) => {
                    eprintln!("[Nocturne] NativeAudioEngine (rodio + cpal) initialized");
                    spectrum_tap_opt = Some(native.spectrum_tap());
                    Some(Box::new(native))
                }
                Err(err) => {
                    eprintln!("[Nocturne] NativeAudioEngine unavailable ({err}); fallback to libmpv");
                    None
                }
            };
            let native_engine_active = native_opt.is_some();

            if let Some(tap) = spectrum_tap_opt {
                let spectrum_app = app_handle.clone();
                tauri::async_runtime::spawn(async move {
                    let mut interval = tokio::time::interval(std::time::Duration::from_millis(33));
                    let mut last_pos = tap.write_pos();
                    let mut was_active = false;
                    let mut smoothed = [0.0f32; crate::audio::spectrum::SPECTRUM_BANDS];
                    loop {
                        interval.tick().await;
                        let pos = tap.write_pos();
                        if pos != last_pos {
                            last_pos = pos;
                            let bands = tap.compute_bands(&mut smoothed);
                            let _ = spectrum_app.emit("audio-spectrum", bands);
                            was_active = true;
                        } else if was_active {
                            let (bands, still_active) = SharedSpectrumTap::decay_bands(&mut smoothed);
                            let _ = spectrum_app.emit("audio-spectrum", bands);
                            was_active = still_active;
                        }
                    }
                });
            }

            let (mpv_opt, mpv_active): (Option<Box<dyn AudioBackend>>, bool) =
                match MpvAudioEngine::new(resource_dir.as_deref()) {
                    Ok(mpv) => {
                        eprintln!("[Nocturne] MpvAudioEngine initialized");
                        (Some(Box::new(mpv)), true)
                    }
                    Err(err) => {
                        eprintln!(
                            "[Nocturne] libmpv-2.dll unavailable ({err}); using native/fallback backend"
                        );
                        (None, false)
                    }
                };

            let (backend, active_audio_engine): (
                Box<dyn AudioBackend>,
                Arc<std::sync::RwLock<String>>,
            ) = if native_opt.is_some() || mpv_opt.is_some() {
                let hybrid = HybridAudioBackend::new(
                    native_opt,
                    mpv_opt,
                    &persisted_settings.audio_engine,
                );
                let label = hybrid.active_label_handle();
                (Box::new(hybrid), label)
            } else {
                (
                    Box::new(NoopAudioBackend::default()),
                    Arc::new(std::sync::RwLock::new("noop".to_string())),
                )
            };

            let audio_tx = tauri::async_runtime::block_on(async {
                spawn_audio_worker_with_deps(
                    backend,
                    Arc::clone(&extractor),
                    sink.clone(),
                    persisted_settings.audio_quality.clone(),
                    0.8,
                    Some(SessionPersistence::new(pool.clone())),
                    Some(catalog.clone()),
                )
            });
            eprintln!("[Nocturne] 1: audio worker spawned");
            let _ = audio_tx.try_send(AudioCommand::SetAudioEngine(
                persisted_settings.audio_engine.clone(),
            ));
            let _ = audio_tx.try_send(AudioCommand::SetNormalization(
                persisted_settings.normalize_volume,
            ));
            let _ = audio_tx.try_send(AudioCommand::SetCrossfadeMs(
                persisted_settings.crossfade_sec * 1000,
            ));
            let _ = audio_tx.try_send(AudioCommand::SetSpeed(persisted_settings.playback_speed));
            let _ = audio_tx.try_send(AudioCommand::SetEqualizer(
                persisted_settings.eq_gains.clone(),
            ));

            // Re-bind SMTC bridge with live `audio_tx` and main window HWND on Windows.
            #[cfg(target_os = "windows")]
            let hwnd = app
                .get_webview_window("main")
                .and_then(|win| win.hwnd().ok())
                .map(|h| h.0);
            #[cfg(not(target_os = "windows"))]
            let hwnd: Option<*mut std::ffi::c_void> = None;

            if let Ok(mut guard) = smtc_holder.lock() {
                *guard = MediaControlsBridge::new_optional(hwnd, audio_tx.clone());
            }
            eprintln!("[Nocturne] 2: SMTC bound (hwnd={})", hwnd.is_some());

            let download_manager = Arc::new(
                DownloadManager::new(
                    pool.clone(),
                    Arc::clone(&extractor),
                    sink,
                    std::path::PathBuf::from(&persisted_settings.offline_downloads_path),
                )
                .or_else(|_| {
                    DownloadManager::new(
                        pool.clone(),
                        Arc::clone(&extractor),
                        Arc::new(TauriEventSink {
                            app: app_handle.clone(),
                            smtc: Arc::clone(&smtc_holder),
                        }),
                        data_dir.join("downloads"),
                    )
                })
                .expect("failed to initialize DownloadManager"),
            );
            extractor.set_downloads_dir(download_manager.download_dir().clone());

            let discord_rpc = Arc::new(Mutex::new(DiscordRpcBridge::new(
                Box::new(DiscordIpcClient::new("1234567890123456789")),
                persisted_settings.discord_rpc_enabled,
            )));

            let close_to_tray = Arc::new(AtomicBool::new(persisted_settings.close_to_tray));

            app.manage(AppState {
                pool: pool.clone(),
                audio_tx: audio_tx.clone(),
                catalog,
                lrc_provider: Arc::new(ReqwestLrcProvider::new()),
                ytm_lyrics_provider: Arc::new(RustypipeYtmLyricsProvider::with_client(shared_rp)),
                sync_engine,
                download_manager,
                extractor,
                disk_cache,
                memory_cache,
                ytdlp,
                ytmusic: ytmusic_handle,
                discord_rpc,
                mpv_active,
                native_engine_active,
                active_audio_engine,
                close_to_tray,
            });

            // System Tray setup: Show/Hide, Play/Pause, Next, Quit
            let show_item =
                MenuItem::with_id(app, "tray_show", "Show / Hide Nocturne", true, None::<&str>)?;
            let toggle_item =
                MenuItem::with_id(app, "tray_toggle", "Play / Pause", true, None::<&str>)?;
            let next_item = MenuItem::with_id(app, "tray_next", "Next Track", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "tray_quit", "Quit", true, None::<&str>)?;
            let tray_menu =
                Menu::with_items(app, &[&show_item, &toggle_item, &next_item, &quit_item])?;

            let mut tray_builder = TrayIconBuilder::new().menu(&tray_menu);
            if let Some(icon) = app.default_window_icon().cloned() {
                tray_builder = tray_builder.icon(icon);
            }
            let tray = tray_builder
                .on_menu_event(move |app_handle, event| match event.id().as_ref() {
                    "tray_show" => {
                        if let Some(win) = app_handle.get_webview_window("main") {
                            let visible = win.is_visible().unwrap_or(true);
                            if visible {
                                let _ = win.hide();
                            } else {
                                let _ = win.show();
                                let _ = win.set_focus();
                            }
                        }
                    }
                    "tray_toggle" => {
                        let st = app_handle.state::<AppState>();
                        let _ = st.audio_tx.try_send(AudioCommand::TogglePlayback);
                    }
                    "tray_next" => {
                        let st = app_handle.state::<AppState>();
                        let _ = st.audio_tx.try_send(AudioCommand::Next);
                    }
                    "tray_quit" => {
                        let st = app_handle.state::<AppState>();
                        tauri::async_runtime::block_on(flush_worker_session_blocking(
                            &st.pool,
                            &st.audio_tx,
                        ));
                        app_handle.exit(0);
                    }
                    _ => {}
                })
                .build(app)?;
            app.manage(tray);

            if let Some(win) = app.get_webview_window("main") {
                let _ = win.set_skip_taskbar(false);
                let _ = win.set_size(tauri::LogicalSize::new(1280.0, 800.0));
                let _ = win.center();
                let _ = win.show();
                let _ = win.unminimize();
                let _ = win.set_focus();
                diagnostics::log_line("[Nocturne] Setup complete, main window shown");
            } else {
                diagnostics::log_line("[Nocturne] WARNING: main webview window not found in setup");
            }

            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                if window.label() != "main" {
                    return;
                }
                let st = window.state::<AppState>();
                if st.close_to_tray.load(Ordering::SeqCst) {
                    api.prevent_close();
                    let _ = window.hide();
                } else {
                    tauri::async_runtime::block_on(flush_worker_session_blocking(
                        &st.pool,
                        &st.audio_tx,
                    ));
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::ping,
            commands::search_catalog,
            commands::get_home_feed,
            commands::get_trending_feed,
            commands::get_explore_feed,
            commands::get_artist_tracks,
            commands::get_album_tracks,
            commands::prefetch_track,
            commands::play_track,
            commands::toggle_playback,
            commands::seek_to,
            commands::set_volume,
            commands::set_queue,
            commands::next_track,
            commands::prev_track,
            commands::set_shuffle,
            commands::set_repeat_mode,
            commands::set_autoplay,
            commands::set_normalization,
            commands::set_crossfade_ms,
            commands::set_audio_quality,
            commands::get_settings,
            commands::save_settings,
            commands::get_storage_stats,
            commands::get_engine_diagnostics,
            commands::get_ytm_account_status,
            commands::restore_session,
            commands::get_synced_lyrics,
            commands::fetch_lyrics_from_source,
            commands::translate_lyrics,
            commands::set_lyric_offset,
            commands::set_playback_speed,
            commands::set_equalizer,
            commands::get_sponsorblock_segments,
            commands::import_spotify_playlist,
            commands::set_keep_awake_enabled,
            commands::download_track,
            commands::download_playlist,
            commands::list_offline_tracks,
            commands::remove_offline_track,
            commands::pause_download,
            commands::resume_download,
            commands::cancel_download,
            commands::retry_download,
            commands::list_download_queue,
            commands::clear_finished_downloads,
            commands::clear_lru_cache,
            commands::update_ytdlp_binary,
            commands::set_discord_rpc_enabled,
            commands::connect_ytm_account,
            commands::login_ytm_webview,
            commands::login_ytm_system_browser,
            commands::select_ytm_account,
            commands::disconnect_ytm_account,
            commands::toggle_like_song,
            commands::list_liked_songs,
            commands::list_playlists,
            commands::create_playlist,
            commands::rename_playlist,
            commands::delete_playlist,
            commands::add_track_to_playlist,
            commands::remove_track_from_playlist,
            commands::get_playlist_tracks,
            commands::list_play_history,
            commands::reconcile_ytm_sync,
            commands::romanize_lyrics,
            commands::get_recent_logs,
            commands::diagnose_error_message,
            commands::open_mini_player,
            commands::close_mini_player,
            commands::export_local_backup,
            commands::import_local_backup,
            commands::list_audio_devices,
            commands::set_audio_device,
            commands::get_stream_telemetry,
            commands::get_listening_stats,
            commands::get_listening_streak,
            commands::get_smart_playlists,
            commands::clear_play_history,
            commands::check_track_ai_disclosure,
            commands::scrobble_now_playing,
            commands::scrobble_track,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Nocturne");
}

#[cfg(test)]
mod live_e2e_tests {
    use std::path::Path;
    use std::sync::Arc;

    use crate::audio::engine::{AudioBackend, MpvAudioEngine};
    use crate::extractor::cache::MemoryStreamCache;
    use crate::extractor::stream::{DualTierExtractor, RustypipeStreamProvider};
    use crate::extractor::ytdlp::YtdlpSidecar;
    use crate::metadata::lyrics::{
        translate_lyric_lines, LrcProvider, LyricsPlusClient, ReqwestLrcProvider,
        WordSyncedProvider,
    };
    use crate::metadata::search::{CatalogProvider, RustypipeCatalogProvider};
    use crate::metadata::sponsorblock::fetch_skip_segments;
    use crate::metadata::spotify_import::fetch_spotify_embed_tracks;

    #[tokio::test]
    #[ignore = "live network and libmpv e2e smoke test"]
    async fn live_e2e_smoke_test() {
        let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));

        // 1. Live Dual-Source Catalog Search
        let catalog = RustypipeCatalogProvider::new();
        let search = catalog
            .search_catalog("Daft Punk Instant Crush")
            .await
            .expect("live search_catalog should succeed");
        assert!(!search.songs.is_empty(), "search should return songs");
        let first_track = &search.songs[0];
        println!(
            "[LIVE E2E] Search OK: {} - {} ({})",
            first_track.title, first_track.artist, first_track.video_id
        );

        // 2. Live Stream Extraction (RustyPipe -> yt-dlp fallback)
        let primary = Arc::new(RustypipeStreamProvider::new());
        let fallback = Arc::new(YtdlpSidecar::resolve_default(Some(manifest_dir)));
        let extractor =
            DualTierExtractor::new(primary, fallback, Arc::new(MemoryStreamCache::new()), None);
        let stream = extractor
            .resolve_stream(&first_track.video_id, "auto")
            .await
            .expect("live resolve_stream should succeed");
        println!(
            "[LIVE E2E] Stream OK: {:?} ({}) url_len={}",
            stream.source,
            stream.format,
            stream.url.len()
        );

        // 3. Live libmpv Playback + Speed + 10-Band EQ (with real 403 -> yt-dlp fallback)
        let mut mpv = MpvAudioEngine::new(Some(manifest_dir)).expect("MpvAudioEngine::new");
        mpv.load_and_play(&stream.url, 1.0, 0.15)
            .expect("mpv load_and_play");
        mpv.set_speed(1.25).expect("mpv set_speed");
        mpv.set_equalizer(&[3.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.5])
            .expect("mpv set_equalizer");

        let mut observed_playing = false;
        let mut retried_ytdlp = false;
        for _ in 0..30 {
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
            let st = mpv.poll_state();
            if st.playback_failed && !retried_ytdlp {
                retried_ytdlp = true;
                println!("[LIVE E2E] Primary URL hit 403 in libmpv; testing yt-dlp fallback...");
                extractor.report_primary_playback_failure();
                let fb = extractor
                    .resolve_with_fallback_only(&first_track.video_id, "auto")
                    .await
                    .expect("yt-dlp fallback should resolve stream");
                mpv.load_and_play(&fb.url, 1.0, 0.15)
                    .expect("mpv load_and_play fallback");
                continue;
            }
            if st.is_playing || st.duration_ms > 0 {
                observed_playing = true;
                println!(
                    "[LIVE E2E] libmpv OK: playing={} pos={}ms dur={}ms (via_fallback={})",
                    st.is_playing, st.position_ms, st.duration_ms, retried_ytdlp
                );
                break;
            }
        }
        assert!(
            observed_playing,
            "libmpv should load and start playing stream"
        );
        let _ = mpv.stop();

        // 4. Live Lyrics (LyricsPlus -> LRCLIB) + Translation
        let word_client = LyricsPlusClient::new();
        let word_lyrics = word_client
            .fetch_word_synced(
                &first_track.title,
                &first_track.artist,
                first_track.duration_sec,
            )
            .await
            .ok()
            .flatten();
        let lrc_client = ReqwestLrcProvider::new();
        let lrc = lrc_client
            .fetch_lrc(
                &first_track.title,
                &first_track.artist,
                first_track.duration_sec,
            )
            .await
            .ok()
            .flatten();
        println!(
            "[LIVE E2E] Lyrics OK: lyricsplus_lines={} lrclib_hit={}",
            word_lyrics.as_ref().map(|v| v.len()).unwrap_or(0),
            lrc.is_some()
        );

        let translated = translate_lyric_lines(&["Hello world".to_string()], "id")
            .await
            .expect("live translate_lyric_lines");
        println!("[LIVE E2E] Translate OK: {:?}", translated);
        assert!(!translated.is_empty());

        // 5. Live SponsorBlock API
        let sb = fetch_skip_segments(&first_track.video_id)
            .await
            .expect("fetch_skip_segments");
        println!("[LIVE E2E] SponsorBlock OK: {} segments", sb.len());

        // 6. Live Spotify Embed Import (public playlist)
        let sp =
            fetch_spotify_embed_tracks("https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M")
                .await
                .expect("fetch_spotify_embed_tracks");
        println!(
            "[LIVE E2E] Spotify Import OK: '{}' ({} tracks)",
            sp.name,
            sp.tracks.len()
        );
        assert!(!sp.tracks.is_empty());
    }
}
