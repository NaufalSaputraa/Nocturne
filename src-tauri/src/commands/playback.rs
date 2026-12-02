use sqlx::SqlitePool;
use tauri::State;
use tokio::sync::mpsc;

use super::AppState;
use crate::audio::worker::{AudioCommand, WorkerSnapshot};
use crate::db::session::SessionPersistence;
use crate::models::{AppError, AudioDeviceInfo, PlaybackSession, TrackMetadata};

fn is_demo_track_id(video_id: &str) -> bool {
    matches!(
        video_id,
        "coffee-breath-elijah"
            | "snowfall-oneheart"
            | "daylight-kushner"
            | "after-dark-mrkitty"
            | "space-song-beach-house"
            | "midnight-city-m83"
            | "resonance-home"
            | "nightcall-kavinsky"
            | "sweater-weather-nbhd"
            | "chamber-of-reflection"
    ) || video_id.len() != 11
}

#[tauri::command]
pub async fn play_track(state: State<'_, AppState>, track: TrackMetadata) -> Result<(), AppError> {
    let _ = sqlx::query(
        "INSERT INTO play_history (video_id, title, artist, thumbnail_url) VALUES (?1, ?2, ?3, ?4)",
    )
    .bind(&track.video_id)
    .bind(&track.title)
    .bind(&track.artist)
    .bind(&track.thumbnail_url)
    .execute(&state.pool)
    .await;

    if let Ok(mut rpc) = state.discord_rpc.lock() {
        rpc.update_activity(&track);
    }

    state
        .audio_tx
        .send(AudioCommand::PlayTrack(track))
        .await
        .map_err(|e| AppError::Audio(e.to_string()))
}

#[tauri::command]
pub async fn toggle_playback(state: State<'_, AppState>) -> Result<(), AppError> {
    state
        .audio_tx
        .send(AudioCommand::TogglePlayback)
        .await
        .map_err(|e| AppError::Audio(e.to_string()))
}

#[tauri::command]
pub async fn seek_to(state: State<'_, AppState>, position_ms: u64) -> Result<(), AppError> {
    state
        .audio_tx
        .send(AudioCommand::SeekTo(position_ms))
        .await
        .map_err(|e| AppError::Audio(e.to_string()))
}

#[tauri::command]
pub async fn set_volume(state: State<'_, AppState>, volume: f32) -> Result<(), AppError> {
    state
        .audio_tx
        .send(AudioCommand::SetVolume(volume))
        .await
        .map_err(|e| AppError::Audio(e.to_string()))
}

#[tauri::command]
pub async fn set_queue(
    state: State<'_, AppState>,
    queue: Vec<TrackMetadata>,
    current_index: usize,
) -> Result<(), AppError> {
    state
        .audio_tx
        .send(AudioCommand::SetQueue(queue, current_index))
        .await
        .map_err(|e| AppError::Audio(e.to_string()))
}

#[tauri::command]
pub async fn next_track(state: State<'_, AppState>) -> Result<(), AppError> {
    state
        .audio_tx
        .send(AudioCommand::Next)
        .await
        .map_err(|e| AppError::Audio(e.to_string()))
}

#[tauri::command]
pub async fn prev_track(state: State<'_, AppState>) -> Result<(), AppError> {
    state
        .audio_tx
        .send(AudioCommand::Prev)
        .await
        .map_err(|e| AppError::Audio(e.to_string()))
}

#[tauri::command]
pub async fn set_shuffle(state: State<'_, AppState>, enabled: bool) -> Result<(), AppError> {
    state
        .audio_tx
        .send(AudioCommand::SetShuffle(enabled))
        .await
        .map_err(|e| AppError::Audio(e.to_string()))
}

#[tauri::command]
pub async fn set_repeat_mode(state: State<'_, AppState>, mode: String) -> Result<(), AppError> {
    state
        .audio_tx
        .send(AudioCommand::SetRepeat(mode))
        .await
        .map_err(|e| AppError::Audio(e.to_string()))
}

#[tauri::command]
pub async fn set_autoplay(state: State<'_, AppState>, enabled: bool) -> Result<(), AppError> {
    state
        .audio_tx
        .send(AudioCommand::SetAutoplay(enabled))
        .await
        .map_err(|e| AppError::Audio(e.to_string()))
}

#[tauri::command]
pub async fn set_normalization(state: State<'_, AppState>, enabled: bool) -> Result<(), AppError> {
    state
        .audio_tx
        .send(AudioCommand::SetNormalization(enabled))
        .await
        .map_err(|e| AppError::Audio(e.to_string()))
}

#[tauri::command]
pub async fn set_crossfade_ms(
    state: State<'_, AppState>,
    crossfade_ms: u64,
) -> Result<(), AppError> {
    state
        .audio_tx
        .send(AudioCommand::SetCrossfadeMs(crossfade_ms))
        .await
        .map_err(|e| AppError::Audio(e.to_string()))
}

#[tauri::command]
pub async fn set_audio_quality(
    state: State<'_, AppState>,
    quality: String,
) -> Result<(), AppError> {
    state
        .audio_tx
        .send(AudioCommand::SetQuality(quality))
        .await
        .map_err(|e| AppError::Audio(e.to_string()))
}

#[tauri::command]
pub async fn set_playback_speed(state: State<'_, AppState>, speed: f64) -> Result<(), AppError> {
    state
        .audio_tx
        .send(AudioCommand::SetSpeed(speed))
        .await
        .map_err(|e| AppError::Audio(e.to_string()))
}

#[tauri::command]
pub async fn set_equalizer(state: State<'_, AppState>, gains_db: Vec<f32>) -> Result<(), AppError> {
    state
        .audio_tx
        .send(AudioCommand::SetEqualizer(gains_db))
        .await
        .map_err(|e| AppError::Audio(e.to_string()))
}

#[tauri::command]
pub async fn list_audio_devices(
    state: State<'_, AppState>,
) -> Result<Vec<AudioDeviceInfo>, AppError> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    state
        .audio_tx
        .send(AudioCommand::ListDevices(tx))
        .await
        .map_err(|e| AppError::Audio(e.to_string()))?;
    rx.await.map_err(|e| AppError::Audio(e.to_string()))
}

#[tauri::command]
pub async fn set_audio_device(
    state: State<'_, AppState>,
    device_name: String,
) -> Result<(), AppError> {
    state
        .audio_tx
        .send(AudioCommand::SetAudioDevice(device_name))
        .await
        .map_err(|e| AppError::Audio(e.to_string()))
}

#[tauri::command]
pub async fn restore_session(state: State<'_, AppState>) -> Result<PlaybackSession, AppError> {
    let mut session = SessionPersistence::load_session(&state.pool)
        .await?
        .unwrap_or_default();
    session.queue.retain(|t| !is_demo_track_id(&t.video_id));
    if session
        .current_track
        .as_ref()
        .is_some_and(|t| is_demo_track_id(&t.video_id))
    {
        session.current_track = None;
        session.position_ms = 0;
    }
    let _ = state
        .audio_tx
        .send(AudioCommand::RestoreSession(session.clone()))
        .await;
    Ok(session)
}

/// Helper used on `CloseRequested` / Tray `Quit` to flush the active session immediately.
pub async fn flush_worker_session_blocking(
    pool: &SqlitePool,
    audio_tx: &mpsc::Sender<AudioCommand>,
) {
    let (tx, rx) = tokio::sync::oneshot::channel::<WorkerSnapshot>();
    if audio_tx.send(AudioCommand::GetSnapshot(tx)).await.is_ok() {
        if let Ok(snap) = rx.await {
            let mut persistence = SessionPersistence::new(pool.clone());
            let session = PlaybackSession {
                current_track: snap.current_track,
                position_ms: snap.position_ms,
                queue: snap.queue,
                shuffle: snap.shuffle,
                repeat_mode: snap.repeat_mode,
                autoplay_enabled: snap.autoplay_enabled,
                volume: snap.volume,
            };
            let _ = persistence
                .flush_now(&session, chrono::Utc::now().timestamp_millis())
                .await;
        }
    }
    let _ = audio_tx.send(AudioCommand::Shutdown).await;
}
