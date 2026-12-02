use serde::{Deserialize, Serialize};
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions};
use sqlx::{Row, SqlitePool};
use std::path::Path;

static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("./migrations");

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BackupTrack {
    pub video_id: String,
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub duration_sec: i64,
    pub thumbnail_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BackupPlaylistTrack {
    pub video_id: String,
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub duration_sec: i64,
    pub thumbnail_url: String,
    pub position: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BackupPlaylist {
    pub name: String,
    pub description: Option<String>,
    pub cover_url: Option<String>,
    pub source: String,
    pub ytm_playlist_id: Option<String>,
    pub tracks: Vec<BackupPlaylistTrack>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BackupLyricOffset {
    pub video_id: String,
    pub offset_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LocalBackupPayload {
    pub version: u32,
    pub exported_at: String,
    pub liked_songs: Vec<BackupTrack>,
    pub playlists: Vec<BackupPlaylist>,
    pub lyric_offsets: Vec<BackupLyricOffset>,
    pub settings_json: Option<String>,
}

/// Initializes the local SQLite database at `db_path` with WAL mode, foreign keys,
/// and versioned `sqlx` migrations.
pub async fn init_db(db_path: &Path) -> Result<SqlitePool, sqlx::Error> {
    if let Some(parent) = db_path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(sqlx::Error::Io)?;
        }
    }

    let options = SqliteConnectOptions::new()
        .filename(db_path)
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .foreign_keys(true);

    let pool = SqlitePoolOptions::new()
        .max_connections(5)
        .connect_with(options)
        .await?;

    sqlx::query("PRAGMA journal_mode=WAL;")
        .execute(&pool)
        .await?;
    sqlx::query("PRAGMA foreign_keys=ON;")
        .execute(&pool)
        .await?;

    MIGRATOR.run(&pool).await?;

    Ok(pool)
}

/// Exports liked songs, playlists, lyric offsets, and settings into a portable backup payload.
pub async fn export_local_backup(pool: &SqlitePool) -> Result<LocalBackupPayload, sqlx::Error> {
    let liked_rows = sqlx::query(
        "SELECT video_id, title, artist, album, duration_sec, thumbnail_url FROM liked_songs ORDER BY added_at DESC",
    )
    .fetch_all(pool)
    .await?;

    let liked_songs = liked_rows
        .into_iter()
        .map(|r| BackupTrack {
            video_id: r.get("video_id"),
            title: r.get("title"),
            artist: r.get("artist"),
            album: r.get("album"),
            duration_sec: r.get("duration_sec"),
            thumbnail_url: r.get("thumbnail_url"),
        })
        .collect();

    let playlist_rows = sqlx::query(
        "SELECT id, name, description, cover_url, source, ytm_playlist_id FROM playlists ORDER BY id ASC",
    )
    .fetch_all(pool)
    .await?;

    let mut playlists = Vec::with_capacity(playlist_rows.len());
    for pr in playlist_rows {
        let pid: i64 = pr.get("id");
        let track_rows = sqlx::query(
            "SELECT video_id, title, artist, album, duration_sec, thumbnail_url, position FROM playlist_tracks WHERE playlist_id = ? ORDER BY position ASC",
        )
        .bind(pid)
        .fetch_all(pool)
        .await?;

        let tracks = track_rows
            .into_iter()
            .map(|tr| BackupPlaylistTrack {
                video_id: tr.get("video_id"),
                title: tr.get("title"),
                artist: tr.get("artist"),
                album: tr.get("album"),
                duration_sec: tr.get("duration_sec"),
                thumbnail_url: tr.get("thumbnail_url"),
                position: tr.get("position"),
            })
            .collect();

        playlists.push(BackupPlaylist {
            name: pr.get("name"),
            description: pr.get("description"),
            cover_url: pr.get("cover_url"),
            source: pr.get("source"),
            ytm_playlist_id: pr.get("ytm_playlist_id"),
            tracks,
        });
    }

    let offset_rows = sqlx::query("SELECT video_id, offset_ms FROM lyric_offsets")
        .fetch_all(pool)
        .await?;
    let lyric_offsets = offset_rows
        .into_iter()
        .map(|r| BackupLyricOffset {
            video_id: r.get("video_id"),
            offset_ms: r.get("offset_ms"),
        })
        .collect();

    let settings_json: Option<String> =
        sqlx::query_scalar("SELECT settings_json FROM app_settings WHERE id = 1")
            .fetch_optional(pool)
            .await?;

    Ok(LocalBackupPayload {
        version: 1,
        exported_at: chrono::Utc::now().to_rfc3339(),
        liked_songs,
        playlists,
        lyric_offsets,
        settings_json,
    })
}

/// Atomically imports a `LocalBackupPayload` inside a SQLite transaction, merging liked songs,
/// lyric offsets, settings, and non-duplicate playlists.
pub async fn import_local_backup(
    pool: &SqlitePool,
    payload: &LocalBackupPayload,
) -> Result<usize, sqlx::Error> {
    let mut tx = pool.begin().await?;
    let mut imported_count = 0usize;

    for song in &payload.liked_songs {
        sqlx::query(
            "INSERT INTO liked_songs (video_id, title, artist, album, duration_sec, thumbnail_url)
             VALUES (?, ?, ?, ?, ?, ?)
             ON CONFLICT(video_id) DO UPDATE SET
               title = excluded.title,
               artist = excluded.artist,
               album = excluded.album,
               duration_sec = excluded.duration_sec,
               thumbnail_url = excluded.thumbnail_url",
        )
        .bind(&song.video_id)
        .bind(&song.title)
        .bind(&song.artist)
        .bind(&song.album)
        .bind(song.duration_sec)
        .bind(&song.thumbnail_url)
        .execute(&mut *tx)
        .await?;
        imported_count += 1;
    }

    for pl in &payload.playlists {
        let existing_id: Option<i64> = if let Some(ref ytm_id) = pl.ytm_playlist_id {
            sqlx::query_scalar("SELECT id FROM playlists WHERE ytm_playlist_id = ?")
                .bind(ytm_id)
                .fetch_optional(&mut *tx)
                .await?
        } else {
            sqlx::query_scalar("SELECT id FROM playlists WHERE name = ? AND source = ?")
                .bind(&pl.name)
                .bind(&pl.source)
                .fetch_optional(&mut *tx)
                .await?
        };

        let playlist_id = if let Some(id) = existing_id {
            id
        } else {
            let res = sqlx::query(
                "INSERT INTO playlists (name, description, cover_url, source, ytm_playlist_id)
                 VALUES (?, ?, ?, ?, ?)",
            )
            .bind(&pl.name)
            .bind(&pl.description)
            .bind(&pl.cover_url)
            .bind(&pl.source)
            .bind(&pl.ytm_playlist_id)
            .execute(&mut *tx)
            .await?;
            res.last_insert_rowid()
        };

        for tr in &pl.tracks {
            sqlx::query(
                "INSERT INTO playlist_tracks (playlist_id, video_id, title, artist, album, duration_sec, thumbnail_url, position)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?)
                 ON CONFLICT(playlist_id, video_id) DO UPDATE SET position = excluded.position",
            )
            .bind(playlist_id)
            .bind(&tr.video_id)
            .bind(&tr.title)
            .bind(&tr.artist)
            .bind(&tr.album)
            .bind(tr.duration_sec)
            .bind(&tr.thumbnail_url)
            .bind(tr.position)
            .execute(&mut *tx)
            .await?;
        }
        imported_count += 1;
    }

    for off in &payload.lyric_offsets {
        sqlx::query(
            "INSERT INTO lyric_offsets (video_id, offset_ms)
             VALUES (?, ?)
             ON CONFLICT(video_id) DO UPDATE SET offset_ms = excluded.offset_ms, updated_at = CURRENT_TIMESTAMP",
        )
        .bind(&off.video_id)
        .bind(off.offset_ms)
        .execute(&mut *tx)
        .await?;
    }

    if let Some(ref settings_json) = payload.settings_json {
        sqlx::query(
            "INSERT INTO app_settings (id, settings_json)
             VALUES (1, ?)
             ON CONFLICT(id) DO UPDATE SET settings_json = excluded.settings_json, updated_at = CURRENT_TIMESTAMP",
        )
        .bind(settings_json)
        .execute(&mut *tx)
        .await?;
    }

    tx.commit().await?;
    Ok(imported_count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::Row;

    async fn table_columns(pool: &SqlitePool, table: &str) -> Vec<String> {
        let query = format!("PRAGMA table_info({table})");
        sqlx::query(&query)
            .fetch_all(pool)
            .await
            .unwrap()
            .into_iter()
            .map(|r| r.get::<String, _>("name"))
            .collect()
    }

    #[tokio::test]
    async fn init_db_creates_all_seven_nocturne_tables_and_columns() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("nocturne_test.db");
        let pool = init_db(&db_path).await.expect("db init should succeed");

        let rows = sqlx::query("SELECT name FROM sqlite_master WHERE type='table'")
            .fetch_all(&pool)
            .await
            .unwrap();
        let names: Vec<String> = rows
            .into_iter()
            .map(|r| r.get::<String, _>("name"))
            .collect();
        for expected in [
            "liked_songs",
            "playlists",
            "playlist_tracks",
            "play_history",
            "offline_downloads",
            "lyric_offsets",
            "playback_session",
            "app_settings",
            "lyrics_cache",
        ] {
            assert!(
                names.contains(&expected.to_string()),
                "missing table {expected}"
            );
        }

        let journal_mode: String = sqlx::query_scalar("PRAGMA journal_mode;")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(journal_mode.to_lowercase(), "wal");

        let foreign_keys: i64 = sqlx::query_scalar("PRAGMA foreign_keys;")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(foreign_keys, 1);

        assert_eq!(
            table_columns(&pool, "liked_songs").await,
            vec![
                "video_id",
                "title",
                "artist",
                "album",
                "duration_sec",
                "thumbnail_url",
                "sync_status",
                "added_at",
            ]
        );
        assert_eq!(
            table_columns(&pool, "playlists").await,
            vec![
                "id",
                "name",
                "description",
                "cover_url",
                "source",
                "ytm_playlist_id",
                "sync_status",
                "last_synced_at",
                "created_at",
            ]
        );
        assert_eq!(
            table_columns(&pool, "playlist_tracks").await,
            vec![
                "playlist_id",
                "video_id",
                "title",
                "artist",
                "album",
                "duration_sec",
                "thumbnail_url",
                "position",
                "set_video_id",
                "sync_status",
                "added_at",
            ]
        );
        assert_eq!(
            table_columns(&pool, "play_history").await,
            vec![
                "id",
                "video_id",
                "title",
                "artist",
                "thumbnail_url",
                "played_at"
            ]
        );
        assert_eq!(
            table_columns(&pool, "offline_downloads").await,
            vec![
                "video_id",
                "title",
                "artist",
                "album",
                "duration_sec",
                "thumbnail_url",
                "file_path",
                "file_size_bytes",
                "format",
                "downloaded_at",
            ]
        );
        assert_eq!(
            table_columns(&pool, "lyric_offsets").await,
            vec!["video_id", "offset_ms", "updated_at"]
        );
        assert_eq!(
            table_columns(&pool, "playback_session").await,
            vec![
                "id",
                "current_track_json",
                "position_ms",
                "queue_json",
                "shuffle",
                "repeat_mode",
                "autoplay_enabled",
                "volume",
                "updated_at",
            ]
        );
    }

    #[tokio::test]
    async fn init_db_is_idempotent_and_enforces_foreign_keys_and_session_singleton() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("nested").join("nocturne_test.db");

        let pool = init_db(&db_path).await.expect("first init succeeds");

        sqlx::query("INSERT INTO playlists (id, name) VALUES (1, 'Focus')")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO playlist_tracks (playlist_id, video_id, title, artist, duration_sec, thumbnail_url, position)
             VALUES (1, 'vid1', 'Song', 'Artist', 180, 'https://img', 0)",
        )
        .execute(&pool)
        .await
        .unwrap();

        // Re-initializing existing database keeps data intact
        pool.close().await;
        let pool = init_db(&db_path).await.expect("second init succeeds");

        // Deleting parent playlist cascades to playlist_tracks
        sqlx::query("DELETE FROM playlists WHERE id = 1")
            .execute(&pool)
            .await
            .unwrap();
        let track_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM playlist_tracks")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(track_count, 0);

        // playback_session enforces id = 1 singleton check constraint
        let invalid_session = sqlx::query("INSERT INTO playback_session (id) VALUES (2)")
            .execute(&pool)
            .await;
        assert!(invalid_session.is_err());
    }

    #[tokio::test]
    async fn export_and_import_local_backup_roundtrips_library_and_settings() {
        let dir = tempfile::tempdir().unwrap();
        let src_db = dir.path().join("src.db");
        let dst_db = dir.path().join("dst.db");

        let src_pool = init_db(&src_db).await.unwrap();
        sqlx::query(
            "INSERT INTO liked_songs (video_id, title, artist, album, duration_sec, thumbnail_url)
             VALUES ('v1', 'Midnight City', 'M83', 'Hurry Up', 243, 'https://i.ytimg.com/vi/v1/hqdefault.jpg')",
        )
        .execute(&src_pool)
        .await
        .unwrap();

        sqlx::query("INSERT INTO playlists (id, name, source) VALUES (1, 'Late Night', 'local')")
            .execute(&src_pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO playlist_tracks (playlist_id, video_id, title, artist, duration_sec, thumbnail_url, position)
             VALUES (1, 'v1', 'Midnight City', 'M83', 243, 'https://i.ytimg.com/vi/v1/hqdefault.jpg', 0)",
        )
        .execute(&src_pool)
        .await
        .unwrap();

        sqlx::query("INSERT INTO lyric_offsets (video_id, offset_ms) VALUES ('v1', -250)")
            .execute(&src_pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO app_settings (id, settings_json) VALUES (1, '{\"volume\":0.8}')")
            .execute(&src_pool)
            .await
            .unwrap();

        let backup = export_local_backup(&src_pool).await.unwrap();
        assert_eq!(backup.liked_songs.len(), 1);
        assert_eq!(backup.playlists.len(), 1);
        assert_eq!(backup.playlists[0].tracks.len(), 1);
        assert_eq!(backup.lyric_offsets[0].offset_ms, -250);

        let dst_pool = init_db(&dst_db).await.unwrap();
        let imported = import_local_backup(&dst_pool, &backup).await.unwrap();
        assert_eq!(imported, 2);

        let re_exported = export_local_backup(&dst_pool).await.unwrap();
        assert_eq!(re_exported.liked_songs, backup.liked_songs);
        assert_eq!(re_exported.playlists, backup.playlists);
        assert_eq!(re_exported.lyric_offsets, backup.lyric_offsets);
        assert_eq!(re_exported.settings_json, backup.settings_json);
    }
}
