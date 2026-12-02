use tauri::State;

use super::AppState;
use crate::metadata::lyrics::{
    get_synced_lyrics_auto, get_synced_lyrics_from_source, romanize_lyric_lines,
    set_lyric_offset as persist_lyric_offset, translate_lyric_lines, LyricsPlusClient,
};
use crate::metadata::sponsorblock::{fetch_skip_segments, SkipSegment};
use crate::models::{AppError, LyricsPayload};

#[tauri::command]
pub async fn get_synced_lyrics(
    state: State<'_, AppState>,
    video_id: String,
    title: String,
    artist: String,
    duration_sec: u64,
) -> Result<LyricsPayload, AppError> {
    let word_client = LyricsPlusClient::new();
    get_synced_lyrics_auto(
        &state.pool,
        &word_client,
        state.lrc_provider.as_ref(),
        state.ytm_lyrics_provider.as_ref(),
        &video_id,
        &title,
        &artist,
        duration_sec,
    )
    .await
}

#[tauri::command]
pub async fn fetch_lyrics_from_source(
    state: State<'_, AppState>,
    video_id: String,
    title: String,
    artist: String,
    duration_sec: u64,
    source: String,
) -> Result<LyricsPayload, AppError> {
    let word_client = LyricsPlusClient::new();
    get_synced_lyrics_from_source(
        &state.pool,
        &word_client,
        state.lrc_provider.as_ref(),
        state.ytm_lyrics_provider.as_ref(),
        &video_id,
        &title,
        &artist,
        duration_sec,
        &source,
    )
    .await
}

#[tauri::command]
pub async fn translate_lyrics(
    lines: Vec<String>,
    target_lang: String,
) -> Result<Vec<String>, AppError> {
    translate_lyric_lines(&lines, &target_lang).await
}

#[tauri::command]
pub async fn romanize_lyrics(lines: Vec<String>) -> Result<Vec<String>, AppError> {
    Ok(romanize_lyric_lines(&lines))
}

#[tauri::command]
pub async fn set_lyric_offset(
    state: State<'_, AppState>,
    video_id: String,
    offset_ms: i64,
) -> Result<(), AppError> {
    persist_lyric_offset(&state.pool, &video_id, offset_ms).await
}

#[tauri::command]
pub async fn get_sponsorblock_segments(video_id: String) -> Result<Vec<SkipSegment>, AppError> {
    fetch_skip_segments(&video_id).await
}

#[tauri::command]
pub async fn check_track_ai_disclosure(video_id: String) -> Result<bool, AppError> {
    crate::metadata::ai_filter::check_ai_disclosure(&video_id).await
}
