use sqlx::{Row, SqlitePool};
use std::collections::HashSet;
use std::sync::Arc;
use tauri::State;

use super::AppState;
use crate::extractor::stream::DualTierExtractor;
use crate::metadata::search::CatalogProvider;
use crate::models::{AppError, SearchResult, TrackMetadata};

static PREFETCH_SEMAPHORE: std::sync::LazyLock<Arc<tokio::sync::Semaphore>> =
    std::sync::LazyLock::new(|| Arc::new(tokio::sync::Semaphore::new(2)));

fn spawn_background_prefetch(extractor: Arc<DualTierExtractor>, video_ids: Vec<String>) {
    for vid in video_ids {
        if vid.trim().is_empty() {
            continue;
        }
        let ext = Arc::clone(&extractor);
        let sem = Arc::clone(&PREFETCH_SEMAPHORE);
        tokio::spawn(async move {
            let Ok(_permit) = sem.acquire_owned().await else {
                return;
            };
            let _ = ext.resolve_stream(&vid, "auto").await;
        });
    }
}

#[tauri::command]
pub fn ping() -> &'static str {
    "pong"
}

#[tauri::command]
pub async fn search_catalog(
    state: State<'_, AppState>,
    query: String,
) -> Result<SearchResult, AppError> {
    let result = state.catalog.search_catalog(&query).await?;
    let top_ids: Vec<String> = result
        .songs
        .iter()
        .take(2)
        .map(|t| t.video_id.clone())
        .collect();
    spawn_background_prefetch(Arc::clone(&state.extractor), top_ids);
    Ok(result)
}

#[tauri::command]
pub async fn get_home_feed(state: State<'_, AppState>) -> Result<Vec<TrackMetadata>, AppError> {
    let feed = state.catalog.get_home_feed().await?;
    let top_ids: Vec<String> = feed.iter().take(2).map(|t| t.video_id.clone()).collect();
    spawn_background_prefetch(Arc::clone(&state.extractor), top_ids);
    Ok(feed)
}

#[tauri::command]
pub async fn get_trending_feed(state: State<'_, AppState>) -> Result<Vec<TrackMetadata>, AppError> {
    let feed = state.catalog.get_trending_feed().await?;
    let top_ids: Vec<String> = feed.iter().take(2).map(|t| t.video_id.clone()).collect();
    spawn_background_prefetch(Arc::clone(&state.extractor), top_ids);
    Ok(feed)
}

/// Builds a personalized Explore feed seeded by the user's listening history and liked songs,
/// excluding tracks already heard/liked so Explore surfaces fresh discoveries matching their taste.
pub async fn build_personalized_explore_feed(
    db: &SqlitePool,
    catalog: &dyn CatalogProvider,
) -> Result<Vec<TrackMetadata>, AppError> {
    let mut exclude_ids: HashSet<String> = HashSet::new();
    let mut seed_ids: Vec<String> = Vec::new();
    let mut seed_artists: Vec<String> = Vec::new();

    if let Ok(rows) = sqlx::query(
        "SELECT video_id, artist, COUNT(*) as plays, MAX(played_at) as last_played
         FROM play_history
         GROUP BY video_id
         ORDER BY plays DESC, last_played DESC
         LIMIT 60",
    )
    .fetch_all(db)
    .await
    {
        for r in rows {
            let vid: String = r.get("video_id");
            let artist: String = r.get("artist");
            exclude_ids.insert(vid.clone());
            if seed_ids.len() < 2
                && !seed_artists
                    .iter()
                    .any(|a| a.eq_ignore_ascii_case(artist.trim()))
            {
                seed_ids.push(vid);
            }
            let trimmed_artist = artist.trim();
            if !trimmed_artist.is_empty()
                && !seed_artists
                    .iter()
                    .any(|a| a.eq_ignore_ascii_case(trimmed_artist))
            {
                seed_artists.push(trimmed_artist.to_string());
            }
        }
    }

    if let Ok(rows) =
        sqlx::query("SELECT video_id, artist FROM liked_songs ORDER BY added_at DESC LIMIT 60")
            .fetch_all(db)
            .await
    {
        for r in rows {
            let vid: String = r.get("video_id");
            let artist: String = r.get("artist");
            exclude_ids.insert(vid.clone());
            if seed_ids.len() < 2
                && !seed_ids.contains(&vid)
                && !seed_artists
                    .iter()
                    .any(|a| a.eq_ignore_ascii_case(artist.trim()))
            {
                seed_ids.push(vid);
            }
            let trimmed_artist = artist.trim();
            if !trimmed_artist.is_empty()
                && !seed_artists
                    .iter()
                    .any(|a| a.eq_ignore_ascii_case(trimmed_artist))
            {
                seed_artists.push(trimmed_artist.to_string());
            }
        }
    }

    let mut feed: Vec<TrackMetadata> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    for seed in seed_ids.iter().take(2) {
        if let Ok(tracks) = catalog.get_auto_radio(seed, &exclude_ids).await {
            for t in tracks {
                if !exclude_ids.contains(&t.video_id) && seen.insert(t.video_id.clone()) {
                    feed.push(t);
                }
            }
        }
    }

    if feed.len() < 12 {
        for artist in seed_artists.iter().take(2) {
            if feed.len() >= 20 {
                break;
            }
            if let Ok(res) = catalog.search_catalog(&format!("{artist} songs")).await {
                for t in res.songs {
                    if !exclude_ids.contains(&t.video_id) && seen.insert(t.video_id.clone()) {
                        feed.push(t);
                    }
                    if feed.len() >= 20 {
                        break;
                    }
                }
            }
        }
    }

    if feed.is_empty() {
        return catalog.get_explore_feed().await;
    }

    Ok(feed)
}

#[tauri::command]
pub async fn get_explore_feed(state: State<'_, AppState>) -> Result<Vec<TrackMetadata>, AppError> {
    let feed = build_personalized_explore_feed(&state.pool, state.catalog.as_ref()).await?;
    let top_ids: Vec<String> = feed.iter().take(2).map(|t| t.video_id.clone()).collect();
    spawn_background_prefetch(Arc::clone(&state.extractor), top_ids);
    Ok(feed)
}

#[tauri::command]
pub async fn prefetch_track(state: State<'_, AppState>, video_id: String) -> Result<(), AppError> {
    spawn_background_prefetch(Arc::clone(&state.extractor), vec![video_id]);
    Ok(())
}

#[tauri::command]
pub async fn get_artist_tracks(
    state: State<'_, AppState>,
    artist_id: String,
) -> Result<Vec<TrackMetadata>, AppError> {
    state.catalog.get_artist_tracks(&artist_id).await
}

#[tauri::command]
pub async fn get_album_tracks(
    state: State<'_, AppState>,
    album_id: String,
) -> Result<Vec<TrackMetadata>, AppError> {
    state.catalog.get_album_tracks(&album_id).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::sqlite::init_db;
    use async_trait::async_trait;
    use std::sync::Mutex;

    struct MockExploreCatalog {
        radio_seeds: Mutex<Vec<String>>,
    }

    #[async_trait]
    impl CatalogProvider for MockExploreCatalog {
        async fn search_catalog(&self, _query: &str) -> Result<SearchResult, AppError> {
            Ok(SearchResult {
                top_result: None,
                songs: Vec::new(),
                albums: Vec::new(),
                artists: Vec::new(),
            })
        }

        async fn get_home_feed(&self) -> Result<Vec<TrackMetadata>, AppError> {
            Ok(Vec::new())
        }

        async fn get_artist_tracks(
            &self,
            _artist_id: &str,
        ) -> Result<Vec<TrackMetadata>, AppError> {
            Ok(Vec::new())
        }

        async fn get_auto_radio(
            &self,
            seed_video_id: &str,
            exclude_video_ids: &HashSet<String>,
        ) -> Result<Vec<TrackMetadata>, AppError> {
            self.radio_seeds
                .lock()
                .unwrap()
                .push(seed_video_id.to_string());
            let candidates = vec![
                TrackMetadata {
                    video_id: seed_video_id.to_string(),
                    title: "Already Played".to_string(),
                    artist: "Seed Artist".to_string(),
                    album: None,
                    duration_sec: 180,
                    thumbnail_url: String::new(),
                },
                TrackMetadata {
                    video_id: format!("rec_for_{seed_video_id}"),
                    title: "Fresh Discovery".to_string(),
                    artist: "Similar Artist".to_string(),
                    album: None,
                    duration_sec: 200,
                    thumbnail_url: String::new(),
                },
            ];
            Ok(candidates
                .into_iter()
                .filter(|t| !exclude_video_ids.contains(&t.video_id))
                .collect())
        }
    }

    #[tokio::test]
    async fn explore_feed_seeds_from_play_history_and_excludes_played_tracks() {
        let dir = tempfile::tempdir().unwrap();
        let db = init_db(&dir.path().join("explore.db")).await.unwrap();
        sqlx::query(
            "INSERT INTO play_history (video_id, title, artist, thumbnail_url) VALUES (?, ?, ?, ?)",
        )
        .bind("seed_yoasobi")
        .bind("Idol")
        .bind("YOASOBI")
        .bind("")
        .execute(&db)
        .await
        .unwrap();

        let catalog = MockExploreCatalog {
            radio_seeds: Mutex::new(Vec::new()),
        };

        let feed = build_personalized_explore_feed(&db, &catalog)
            .await
            .unwrap();
        assert_eq!(
            catalog.radio_seeds.lock().unwrap().clone(),
            vec!["seed_yoasobi".to_string()]
        );
        assert_eq!(feed.len(), 1);
        assert_eq!(feed[0].video_id, "rec_for_seed_yoasobi");
    }
}
