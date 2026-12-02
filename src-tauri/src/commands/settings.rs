use sqlx::{Row, SqlitePool};
use std::sync::atomic::Ordering;
use tauri::State;

use super::AppState;
use crate::audio::worker::AudioCommand;
use crate::db::sqlite::{
    export_local_backup as db_export_backup, import_local_backup as db_import_backup,
    LocalBackupPayload,
};
use crate::models::{AppError, PersistedSettings, StorageStats};
use crate::os::power::set_keep_awake;

pub async fn load_persisted_settings(
    pool: &SqlitePool,
    default_cache_path: &str,
    default_downloads_path: &str,
) -> PersistedSettings {
    let row = sqlx::query("SELECT settings_json FROM app_settings WHERE id = 1")
        .fetch_optional(pool)
        .await
        .ok()
        .flatten();
    let mut settings = row
        .and_then(|r| r.try_get::<String, _>("settings_json").ok())
        .and_then(|json| serde_json::from_str::<PersistedSettings>(&json).ok())
        .unwrap_or_default();
    if settings.lru_cache_path.is_empty() {
        settings.lru_cache_path = default_cache_path.to_string();
    }
    if settings.offline_downloads_path.is_empty() {
        settings.offline_downloads_path = default_downloads_path.to_string();
    }
    settings
}

#[tauri::command]
pub async fn get_settings(state: State<'_, AppState>) -> Result<PersistedSettings, AppError> {
    let cache_dir = state.disk_cache.dir().to_string_lossy().to_string();
    let downloads_dir = state
        .download_manager
        .download_dir()
        .to_string_lossy()
        .to_string();
    Ok(load_persisted_settings(&state.pool, &cache_dir, &downloads_dir).await)
}

#[tauri::command]
pub async fn save_settings(
    state: State<'_, AppState>,
    settings: PersistedSettings,
) -> Result<(), AppError> {
    let json = serde_json::to_string(&settings)?;
    sqlx::query(
        r#"
        INSERT INTO app_settings (id, settings_json, updated_at)
        VALUES (1, ?1, CURRENT_TIMESTAMP)
        ON CONFLICT(id) DO UPDATE SET
            settings_json = excluded.settings_json,
            updated_at = CURRENT_TIMESTAMP
        "#,
    )
    .bind(&json)
    .execute(&state.pool)
    .await?;

    let _ = state
        .audio_tx
        .send(AudioCommand::SetQuality(settings.audio_quality.clone()))
        .await;
    let _ = state
        .audio_tx
        .send(AudioCommand::SetNormalization(settings.normalize_volume))
        .await;
    let _ = state
        .audio_tx
        .send(AudioCommand::SetCrossfadeMs(settings.crossfade_sec * 1000))
        .await;
    let _ = state
        .audio_tx
        .send(AudioCommand::SetSpeed(settings.playback_speed))
        .await;
    let _ = state
        .audio_tx
        .send(AudioCommand::SetEqualizer(settings.eq_gains.clone()))
        .await;
    let _ = state
        .audio_tx
        .send(AudioCommand::SetAudioEngine(settings.audio_engine.clone()))
        .await;

    let limit_bytes = (settings.lru_limit_gb.max(0.5) * 1024.0 * 1024.0 * 1024.0) as u64;
    let _ = state.disk_cache.set_max_bytes(limit_bytes);
    if !settings.offline_downloads_path.trim().is_empty() {
        state
            .extractor
            .set_downloads_dir(std::path::PathBuf::from(&settings.offline_downloads_path));
    }
    state.extractor.set_prefer_fallback(settings.prefer_ytdlp);
    state
        .close_to_tray
        .store(settings.close_to_tray, Ordering::SeqCst);

    if let Ok(mut rpc) = state.discord_rpc.lock() {
        rpc.set_enabled(settings.discord_rpc_enabled);
    }

    Ok(())
}

#[tauri::command]
pub async fn get_storage_stats(state: State<'_, AppState>) -> Result<StorageStats, AppError> {
    let offline = state.download_manager.list_offline_tracks().await?;
    let offline_total_bytes = offline.iter().map(|t| t.file_size_bytes).sum();
    Ok(StorageStats {
        cache_used_bytes: state.disk_cache.total_bytes(),
        cache_limit_bytes: state.disk_cache.max_bytes(),
        cache_file_count: state.disk_cache.file_count(),
        cache_path: state.disk_cache.dir().to_string_lossy().to_string(),
        downloads_path: state
            .download_manager
            .download_dir()
            .to_string_lossy()
            .to_string(),
        offline_track_count: offline.len(),
        offline_total_bytes,
    })
}

#[tauri::command]
pub async fn clear_lru_cache(state: State<'_, AppState>) -> Result<u64, AppError> {
    state.memory_cache.clear().await;
    state.disk_cache.clear()
}

#[tauri::command]
pub async fn update_ytdlp_binary(state: State<'_, AppState>) -> Result<String, AppError> {
    state.ytdlp.update_ytdlp_binary().await
}

#[tauri::command]
pub async fn set_discord_rpc_enabled(
    state: State<'_, AppState>,
    enabled: bool,
) -> Result<(), AppError> {
    if let Ok(mut rpc) = state.discord_rpc.lock() {
        rpc.set_enabled(enabled);
    }
    Ok(())
}

#[tauri::command]
pub fn set_keep_awake_enabled(enabled: bool) {
    set_keep_awake(enabled);
}

#[tauri::command]
pub async fn export_local_backup(
    state: State<'_, AppState>,
) -> Result<LocalBackupPayload, AppError> {
    Ok(db_export_backup(&state.pool).await?)
}

#[tauri::command]
pub async fn import_local_backup(
    state: State<'_, AppState>,
    payload: LocalBackupPayload,
) -> Result<usize, AppError> {
    Ok(db_import_backup(&state.pool, &payload).await?)
}
