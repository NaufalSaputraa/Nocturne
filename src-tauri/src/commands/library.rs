use sqlx::Row;
use tauri::State;

use super::AppState;
use crate::extractor::downloader::OfflineTrackEntry;
use crate::metadata::spotify_import::{fetch_spotify_embed_tracks, SpotifyImportResult};
use crate::metadata::sync::PlaylistSummary;
use crate::models::{AppError, DownloadQueueItem, TrackMetadata};

#[tauri::command]
pub async fn import_spotify_playlist(url: String) -> Result<SpotifyImportResult, AppError> {
    fetch_spotify_embed_tracks(&url).await
}

#[tauri::command]
pub async fn download_track(
    state: State<'_, AppState>,
    track: TrackMetadata,
    quality: String,
) -> Result<OfflineTrackEntry, AppError> {
    state
        .download_manager
        .download_track(&track, &quality)
        .await
}

#[tauri::command]
pub async fn download_playlist(
    state: State<'_, AppState>,
    tracks: Vec<TrackMetadata>,
    quality: String,
) -> Result<Vec<OfflineTrackEntry>, AppError> {
    state
        .download_manager
        .download_playlist(&tracks, &quality)
        .await
}

#[tauri::command]
pub async fn list_offline_tracks(
    state: State<'_, AppState>,
) -> Result<Vec<OfflineTrackEntry>, AppError> {
    state.download_manager.list_offline_tracks().await
}

#[tauri::command]
pub async fn remove_offline_track(
    state: State<'_, AppState>,
    video_id: String,
) -> Result<(), AppError> {
    state.download_manager.remove_offline_track(&video_id).await
}

#[tauri::command]
pub fn pause_download(state: State<'_, AppState>, video_id: String) -> Result<(), AppError> {
    state.download_manager.pause_download(&video_id)
}

#[tauri::command]
pub async fn resume_download(
    state: State<'_, AppState>,
    video_id: String,
) -> Result<OfflineTrackEntry, AppError> {
    state.download_manager.resume_download(&video_id).await
}

#[tauri::command]
pub fn cancel_download(state: State<'_, AppState>, video_id: String) -> Result<(), AppError> {
    state.download_manager.cancel_download(&video_id)
}

#[tauri::command]
pub async fn retry_download(
    state: State<'_, AppState>,
    video_id: String,
) -> Result<OfflineTrackEntry, AppError> {
    state.download_manager.retry_download(&video_id).await
}

#[tauri::command]
pub fn list_download_queue(state: State<'_, AppState>) -> Vec<DownloadQueueItem> {
    state.download_manager.list_download_queue()
}

#[tauri::command]
pub fn clear_finished_downloads(state: State<'_, AppState>) {
    state.download_manager.clear_finished_downloads();
}

#[tauri::command]
pub async fn toggle_like_song(
    state: State<'_, AppState>,
    track: TrackMetadata,
    liked: bool,
) -> Result<(), AppError> {
    state.sync_engine.toggle_like_song(&track, liked).await
}

#[tauri::command]
pub async fn list_liked_songs(state: State<'_, AppState>) -> Result<Vec<TrackMetadata>, AppError> {
    let rows = sqlx::query(
        "SELECT video_id, title, artist, album, duration_sec, thumbnail_url FROM liked_songs ORDER BY liked_at DESC",
    )
    .fetch_all(&state.pool)
    .await?;
    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        out.push(TrackMetadata {
            video_id: r.try_get("video_id")?,
            title: r.try_get("title")?,
            artist: r.try_get("artist")?,
            album: r.try_get("album")?,
            duration_sec: r.try_get::<i64, _>("duration_sec")?.max(0) as u64,
            thumbnail_url: r.try_get("thumbnail_url")?,
        });
    }
    Ok(out)
}

#[tauri::command]
pub async fn list_playlists(state: State<'_, AppState>) -> Result<Vec<PlaylistSummary>, AppError> {
    state.sync_engine.list_playlists().await
}

#[tauri::command]
pub async fn create_playlist(
    state: State<'_, AppState>,
    name: String,
    source: String,
) -> Result<PlaylistSummary, AppError> {
    state.sync_engine.create_playlist(&name, &source).await
}

#[tauri::command]
pub async fn rename_playlist(
    state: State<'_, AppState>,
    playlist_id: i64,
    new_name: String,
) -> Result<(), AppError> {
    state
        .sync_engine
        .rename_playlist(playlist_id, &new_name)
        .await
}

#[tauri::command]
pub async fn delete_playlist(state: State<'_, AppState>, playlist_id: i64) -> Result<(), AppError> {
    state.sync_engine.delete_playlist(playlist_id).await
}

#[tauri::command]
pub async fn add_track_to_playlist(
    state: State<'_, AppState>,
    playlist_id: i64,
    track: TrackMetadata,
) -> Result<(), AppError> {
    state
        .sync_engine
        .add_track_to_playlist(playlist_id, &track)
        .await
}

#[tauri::command]
pub async fn remove_track_from_playlist(
    state: State<'_, AppState>,
    playlist_id: i64,
    video_id: String,
) -> Result<(), AppError> {
    state
        .sync_engine
        .remove_track_from_playlist(playlist_id, &video_id)
        .await
}

#[tauri::command]
pub async fn get_playlist_tracks(
    state: State<'_, AppState>,
    playlist_id: i64,
) -> Result<Vec<TrackMetadata>, AppError> {
    state.sync_engine.get_playlist_tracks(playlist_id).await
}

#[tauri::command]
pub async fn list_play_history(state: State<'_, AppState>) -> Result<Vec<TrackMetadata>, AppError> {
    let rows = sqlx::query(
        r#"
        SELECT video_id, title, artist, thumbnail_url
        FROM play_history
        WHERE id IN (SELECT MAX(id) FROM play_history GROUP BY video_id)
        ORDER BY id DESC
        LIMIT 100
        "#,
    )
    .fetch_all(&state.pool)
    .await?;

    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        out.push(TrackMetadata {
            video_id: r.try_get("video_id")?,
            title: r.try_get("title")?,
            artist: r.try_get("artist")?,
            album: None,
            duration_sec: 0,
            thumbnail_url: r.try_get("thumbnail_url")?,
        });
    }
    Ok(out)
}

async fn query_listening_stats_inner(
    pool: &sqlx::SqlitePool,
    days: u32,
) -> Result<crate::models::ListeningStatsSummary, AppError> {
    use sqlx::Row;

    let window_days = days.clamp(1, 365);
    let modifier = format!("-{window_days} days");

    let agg_row = sqlx::query(
        r#"
        SELECT
            COUNT(*) AS total_plays,
            COUNT(DISTINCT ph.video_id) AS unique_tracks,
            COUNT(DISTINCT ph.artist) AS unique_artists,
            COALESCE(SUM(COALESCE(ls.duration_sec, 200)), 0) / 60 AS estimated_minutes
        FROM play_history ph
        LEFT JOIN liked_songs ls ON ls.video_id = ph.video_id
        WHERE ph.played_at >= datetime('now', ?1)
        "#,
    )
    .bind(&modifier)
    .fetch_one(pool)
    .await?;

    let total_plays: i64 = agg_row.try_get("total_plays").unwrap_or(0);
    let unique_tracks: i64 = agg_row.try_get("unique_tracks").unwrap_or(0);
    let unique_artists: i64 = agg_row.try_get("unique_artists").unwrap_or(0);
    let estimated_minutes: i64 = agg_row.try_get("estimated_minutes").unwrap_or(0);

    let daily_rows = sqlx::query(
        r#"
        SELECT strftime('%Y-%m-%d', played_at) AS day, COUNT(*) AS play_count
        FROM play_history
        WHERE played_at >= datetime('now', ?1)
        GROUP BY day
        ORDER BY day ASC
        "#,
    )
    .bind(&modifier)
    .fetch_all(pool)
    .await?;

    let daily_counts = daily_rows
        .into_iter()
        .filter_map(|r| {
            let day: Option<String> = r.try_get("day").ok();
            let play_count: i64 = r.try_get("play_count").unwrap_or(0);
            day.map(|d| crate::models::DayPlayCount { day: d, play_count })
        })
        .collect();

    let top_track_rows = sqlx::query(
        r#"
        SELECT
            video_id,
            MAX(title) AS title,
            MAX(artist) AS artist,
            MAX(thumbnail_url) AS thumbnail_url,
            COUNT(*) AS play_count
        FROM play_history
        WHERE played_at >= datetime('now', ?1)
        GROUP BY video_id
        ORDER BY play_count DESC, MAX(played_at) DESC
        LIMIT 10
        "#,
    )
    .bind(&modifier)
    .fetch_all(pool)
    .await?;

    let top_tracks = top_track_rows
        .into_iter()
        .map(|r| crate::models::TrackPlayStat {
            video_id: r.try_get("video_id").unwrap_or_default(),
            title: r.try_get("title").unwrap_or_default(),
            artist: r.try_get("artist").unwrap_or_default(),
            thumbnail_url: r.try_get("thumbnail_url").unwrap_or_default(),
            play_count: r.try_get("play_count").unwrap_or(0),
        })
        .collect();

    let top_artist_rows = sqlx::query(
        r#"
        SELECT
            artist,
            MAX(thumbnail_url) AS thumbnail_url,
            COUNT(*) AS play_count
        FROM play_history
        WHERE played_at >= datetime('now', ?1)
        GROUP BY artist
        ORDER BY play_count DESC, MAX(played_at) DESC
        LIMIT 10
        "#,
    )
    .bind(&modifier)
    .fetch_all(pool)
    .await?;

    let top_artists = top_artist_rows
        .into_iter()
        .map(|r| crate::models::ArtistPlayStat {
            artist: r.try_get("artist").unwrap_or_default(),
            thumbnail_url: r.try_get("thumbnail_url").unwrap_or_default(),
            play_count: r.try_get("play_count").unwrap_or(0),
        })
        .collect();

    let heatmap_rows = sqlx::query(
        r#"
        SELECT date(played_at, 'localtime') AS day, COUNT(*) AS play_count
        FROM play_history
        WHERE date(played_at, 'localtime') >= date('now', 'localtime', '-90 days')
        GROUP BY day
        ORDER BY day ASC
        "#,
    )
    .fetch_all(pool)
    .await?;

    let heatmap_days = heatmap_rows
        .into_iter()
        .filter_map(|r| {
            let day: Option<String> = r.try_get("day").ok();
            let play_count: i64 = r.try_get("play_count").unwrap_or(0);
            day.map(|d| crate::models::DayPlayCount { day: d, play_count })
        })
        .collect();

    Ok(crate::models::ListeningStatsSummary {
        days: window_days,
        total_plays,
        unique_tracks,
        unique_artists,
        estimated_minutes,
        daily_counts,
        heatmap_days,
        top_tracks,
        top_artists,
    })
}

pub fn compute_streak_from_days(
    day_counts: &[(String, i64)],
    today: chrono::NaiveDate,
) -> crate::models::ListeningStreakSummary {
    use std::collections::BTreeMap;

    let mut active_days: BTreeMap<chrono::NaiveDate, i64> = BTreeMap::new();
    for (day_str, count) in day_counts {
        if *count <= 0 {
            continue;
        }
        if let Ok(date) = chrono::NaiveDate::parse_from_str(day_str.trim(), "%Y-%m-%d") {
            *active_days.entry(date).or_insert(0) += *count;
        }
    }

    let played_today = active_days.contains_key(&today);
    let yesterday = today - chrono::Duration::days(1);

    let mut current_streak: u32 = 0;
    let start_anchor = if played_today {
        Some(today)
    } else if active_days.contains_key(&yesterday) {
        Some(yesterday)
    } else {
        None
    };

    if let Some(mut cursor) = start_anchor {
        while active_days.contains_key(&cursor) {
            current_streak += 1;
            cursor -= chrono::Duration::days(1);
        }
    }

    let mut longest_streak: u32 = 0;
    let mut run: u32 = 0;
    let mut prev_date: Option<chrono::NaiveDate> = None;
    for &date in active_days.keys() {
        if let Some(prev) = prev_date {
            if date == prev + chrono::Duration::days(1) {
                run += 1;
            } else {
                run = 1;
            }
        } else {
            run = 1;
        }
        if run > longest_streak {
            longest_streak = run;
        }
        prev_date = Some(date);
    }

    let mut recent_7_days = Vec::with_capacity(7);
    for offset in (0..7).rev() {
        let d = today - chrono::Duration::days(offset);
        let play_count = active_days.get(&d).copied().unwrap_or(0);
        recent_7_days.push(crate::models::StreakDayActivity {
            day: d.format("%Y-%m-%d").to_string(),
            played: play_count > 0,
            play_count,
        });
    }

    crate::models::ListeningStreakSummary {
        current_streak,
        longest_streak,
        played_today,
        at_risk: !played_today && current_streak > 0,
        total_active_days: active_days.len() as u32,
        recent_7_days,
    }
}

#[tauri::command]
pub async fn get_listening_streak(
    state: State<'_, AppState>,
) -> Result<crate::models::ListeningStreakSummary, AppError> {
    let rows = sqlx::query(
        r#"
        SELECT date(played_at, 'localtime') AS day, COUNT(*) AS play_count
        FROM play_history
        GROUP BY day
        ORDER BY day ASC
        "#,
    )
    .fetch_all(&state.pool)
    .await?;

    let mut pairs = Vec::with_capacity(rows.len());
    for r in rows {
        let day: Option<String> = r.try_get("day").ok();
        let play_count: i64 = r.try_get("play_count").unwrap_or(0);
        if let Some(d) = day {
            pairs.push((d, play_count));
        }
    }

    Ok(compute_streak_from_days(
        &pairs,
        chrono::Local::now().date_naive(),
    ))
}

async fn map_smart_playlist_rows(rows: Vec<sqlx::sqlite::SqliteRow>) -> Vec<TrackMetadata> {
    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        out.push(TrackMetadata {
            video_id: r.try_get("video_id").unwrap_or_default(),
            title: r.try_get("title").unwrap_or_default(),
            artist: r.try_get("artist").unwrap_or_default(),
            album: r.try_get("album").ok().flatten(),
            duration_sec: r.try_get::<i64, _>("duration_sec").unwrap_or(0).max(0) as u64,
            thumbnail_url: r.try_get("thumbnail_url").unwrap_or_default(),
        });
    }
    out
}

pub async fn query_smart_playlists_inner(
    pool: &sqlx::SqlitePool,
) -> Result<Vec<crate::models::SmartPlaylistSummary>, AppError> {
    let on_repeat_rows = sqlx::query(
        r#"
        SELECT
            ph.video_id AS video_id,
            MAX(ph.title) AS title,
            MAX(ph.artist) AS artist,
            MAX(ls.album) AS album,
            COALESCE(MAX(ls.duration_sec), 0) AS duration_sec,
            MAX(ph.thumbnail_url) AS thumbnail_url
        FROM play_history ph
        LEFT JOIN liked_songs ls ON ls.video_id = ph.video_id
        WHERE ph.played_at >= datetime('now', '-14 days')
        GROUP BY ph.video_id
        ORDER BY COUNT(*) DESC, MAX(ph.played_at) DESC
        LIMIT 25
        "#,
    )
    .fetch_all(pool)
    .await?;

    let forgotten_rows = sqlx::query(
        r#"
        SELECT
            ph.video_id AS video_id,
            MAX(ph.title) AS title,
            MAX(ph.artist) AS artist,
            MAX(ls.album) AS album,
            COALESCE(MAX(ls.duration_sec), 0) AS duration_sec,
            MAX(ph.thumbnail_url) AS thumbnail_url
        FROM play_history ph
        LEFT JOIN liked_songs ls ON ls.video_id = ph.video_id
        GROUP BY ph.video_id
        HAVING COUNT(*) >= 2 AND MAX(ph.played_at) < datetime('now', '-14 days')
        ORDER BY COUNT(*) DESC, MAX(ph.played_at) ASC
        LIMIT 25
        "#,
    )
    .fetch_all(pool)
    .await?;

    let late_night_rows = sqlx::query(
        r#"
        SELECT
            ph.video_id AS video_id,
            MAX(ph.title) AS title,
            MAX(ph.artist) AS artist,
            MAX(ls.album) AS album,
            COALESCE(MAX(ls.duration_sec), 0) AS duration_sec,
            MAX(ph.thumbnail_url) AS thumbnail_url
        FROM play_history ph
        LEFT JOIN liked_songs ls ON ls.video_id = ph.video_id
        WHERE CAST(strftime('%H', ph.played_at, 'localtime') AS INTEGER) >= 22
           OR CAST(strftime('%H', ph.played_at, 'localtime') AS INTEGER) < 4
        GROUP BY ph.video_id
        ORDER BY COUNT(*) DESC, MAX(ph.played_at) DESC
        LIMIT 25
        "#,
    )
    .fetch_all(pool)
    .await?;

    Ok(vec![
        crate::models::SmartPlaylistSummary {
            id: "smart:on-repeat".to_string(),
            name: "On Repeat".to_string(),
            description: "Most replayed tracks from the past 14 days".to_string(),
            tracks: map_smart_playlist_rows(on_repeat_rows).await,
        },
        crate::models::SmartPlaylistSummary {
            id: "smart:forgotten-favorites".to_string(),
            name: "Forgotten Favorites".to_string(),
            description: "Past favorites you haven't spun in over 2 weeks".to_string(),
            tracks: map_smart_playlist_rows(forgotten_rows).await,
        },
        crate::models::SmartPlaylistSummary {
            id: "smart:late-night".to_string(),
            name: "Late Night Mix".to_string(),
            description: "Your go-to tracks between 10 PM and 4 AM".to_string(),
            tracks: map_smart_playlist_rows(late_night_rows).await,
        },
    ])
}

#[tauri::command]
pub async fn get_smart_playlists(
    state: State<'_, AppState>,
) -> Result<Vec<crate::models::SmartPlaylistSummary>, AppError> {
    query_smart_playlists_inner(&state.pool).await
}

#[tauri::command]
pub async fn get_listening_stats(
    days: u32,
    state: State<'_, AppState>,
) -> Result<crate::models::ListeningStatsSummary, AppError> {
    query_listening_stats_inner(&state.pool, days).await
}

#[tauri::command]
pub async fn clear_play_history(state: State<'_, AppState>) -> Result<(), AppError> {
    sqlx::query("DELETE FROM play_history")
        .execute(&state.pool)
        .await?;
    Ok(())
}

#[cfg(test)]
mod stats_tests {
    use super::{
        compute_streak_from_days, query_listening_stats_inner, query_smart_playlists_inner,
    };
    use crate::db::sqlite::init_db;
    use chrono::NaiveDate;
    use tempfile::tempdir;

    #[tokio::test]
    async fn query_listening_stats_aggregates_play_history() {
        let dir = tempdir().unwrap();
        let pool = init_db(&dir.path().join("stats.db")).await.unwrap();

        sqlx::query(
            "INSERT INTO play_history (video_id, title, artist, thumbnail_url) VALUES ('v1', 'Song A', 'Artist 1', 't1'), ('v1', 'Song A', 'Artist 1', 't1'), ('v2', 'Song B', 'Artist 2', 't2')",
        )
        .execute(&pool)
        .await
        .unwrap();

        let summary = query_listening_stats_inner(&pool, 7).await.unwrap();
        assert_eq!(summary.total_plays, 3);
        assert_eq!(summary.unique_tracks, 2);
        assert_eq!(summary.unique_artists, 2);
        assert_eq!(summary.top_tracks[0].video_id, "v1");
        assert_eq!(summary.top_tracks[0].play_count, 2);
        assert!(!summary.heatmap_days.is_empty());
    }

    #[test]
    fn compute_streak_handles_active_at_risk_broken_and_longest() {
        let today = NaiveDate::from_ymd_opt(2026, 11, 21).unwrap();

        // Active streak ending today (3 days), plus older 5-day longest streak
        let active = vec![
            ("2026-11-01".to_string(), 2),
            ("2026-11-02".to_string(), 1),
            ("2026-11-03".to_string(), 3),
            ("2026-11-04".to_string(), 1),
            ("2026-11-05".to_string(), 4),
            ("2026-11-19".to_string(), 2),
            ("2026-11-20".to_string(), 1),
            ("2026-11-21".to_string(), 3),
        ];
        let s1 = compute_streak_from_days(&active, today);
        assert_eq!(s1.current_streak, 3);
        assert_eq!(s1.longest_streak, 5);
        assert!(s1.played_today);
        assert!(!s1.at_risk);
        assert_eq!(s1.recent_7_days.len(), 7);
        assert!(s1.recent_7_days[6].played);

        // At-risk streak: yesterday active, today missing
        let at_risk = vec![("2026-11-19".to_string(), 2), ("2026-11-20".to_string(), 1)];
        let s2 = compute_streak_from_days(&at_risk, today);
        assert_eq!(s2.current_streak, 2);
        assert!(!s2.played_today);
        assert!(s2.at_risk);

        // Broken streak: last play 2 days ago
        let broken = vec![("2026-11-19".to_string(), 2)];
        let s3 = compute_streak_from_days(&broken, today);
        assert_eq!(s3.current_streak, 0);
        assert_eq!(s3.longest_streak, 1);
        assert!(!s3.at_risk);
    }

    #[tokio::test]
    async fn query_smart_playlists_categorizes_repeat_forgotten_and_late_night() {
        let dir = tempdir().unwrap();
        let pool = init_db(&dir.path().join("smart.db")).await.unwrap();

        sqlx::query(
            "INSERT INTO play_history (video_id, title, artist, thumbnail_url, played_at) VALUES \
             ('v_repeat', 'Repeat Song', 'Artist A', 't1', datetime('now', '-1 day')), \
             ('v_repeat', 'Repeat Song', 'Artist A', 't1', datetime('now', '-2 days')), \
             ('v_old', 'Old Favorite', 'Artist B', 't2', datetime('now', '-25 days')), \
             ('v_old', 'Old Favorite', 'Artist B', 't2', datetime('now', '-26 days')), \
             ('v_night', 'Midnight Vibe', 'Artist C', 't3', datetime(date('now', '-1 day') || ' 23:30:00', 'utc'))",
        )
        .execute(&pool)
        .await
        .unwrap();

        let lists = query_smart_playlists_inner(&pool).await.unwrap();
        assert_eq!(lists.len(), 3);
        assert!(lists[0].tracks.iter().any(|t| t.video_id == "v_repeat"));
        assert!(lists[1].tracks.iter().any(|t| t.video_id == "v_old"));
        assert!(!lists[1].tracks.iter().any(|t| t.video_id == "v_repeat"));
    }
}
