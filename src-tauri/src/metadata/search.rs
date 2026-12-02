use async_trait::async_trait;
use rustypipe::client::RustyPipe;
use rustypipe::model::{AlbumItem, ArtistItem, MusicItem, TrackItem};
use std::collections::HashSet;
use std::time::Duration;
use ytmusic::nav::Nav as _;

use crate::diagnostics::log_line;
use crate::extractor::ytmusic_client::YtMusicHandle;
use crate::models::{
    AlbumSummary, AppError, ArtistSummary, SearchResult, TopResultItem, TrackMetadata,
};

/// Page of Auto-Radio recommendations paired with an optional InnerTube continuation token.
#[derive(Debug, Clone, Default)]
pub struct RadioPage {
    pub tracks: Vec<TrackMetadata>,
    pub continuation: Option<String>,
}

/// Abstraction over YouTube Music catalog search, charts, artist tracks, and Auto-Radio.
#[async_trait]
pub trait CatalogProvider: Send + Sync {
    async fn search_catalog(&self, query: &str) -> Result<SearchResult, AppError>;
    async fn get_home_feed(&self) -> Result<Vec<TrackMetadata>, AppError>;
    async fn get_trending_feed(&self) -> Result<Vec<TrackMetadata>, AppError> {
        self.get_home_feed().await
    }
    async fn get_explore_feed(&self) -> Result<Vec<TrackMetadata>, AppError> {
        self.get_home_feed().await
    }
    async fn get_artist_tracks(&self, artist_id: &str) -> Result<Vec<TrackMetadata>, AppError>;
    async fn get_album_tracks(&self, _album_id: &str) -> Result<Vec<TrackMetadata>, AppError> {
        Ok(Vec::new())
    }
    async fn get_auto_radio(
        &self,
        seed_video_id: &str,
        exclude_ids: &HashSet<String>,
    ) -> Result<Vec<TrackMetadata>, AppError>;
    async fn get_auto_radio_page(
        &self,
        seed_video_id: &str,
        _continuation: Option<&str>,
        exclude_ids: &HashSet<String>,
    ) -> Result<RadioPage, AppError> {
        let tracks = self.get_auto_radio(seed_video_id, exclude_ids).await?;
        Ok(RadioPage {
            tracks,
            continuation: None,
        })
    }
}

/// Filters out tracks whose `video_id` is already queued, played, or duplicated in `candidates`.
pub fn deduplicate_radio_tracks(
    candidates: Vec<TrackMetadata>,
    exclude_ids: &HashSet<String>,
) -> Vec<TrackMetadata> {
    let mut seen = exclude_ids.clone();
    let mut unique = Vec::new();
    for track in candidates {
        if seen.insert(track.video_id.clone()) {
            unique.push(track);
        }
    }
    unique
}

fn best_thumb(thumbs: &[rustypipe::model::Thumbnail]) -> String {
    thumbs
        .iter()
        .max_by_key(|t| t.width)
        .map(|t| t.url.clone())
        .unwrap_or_default()
}

fn is_generic_type_label(name: &str, has_id: bool) -> bool {
    if has_id {
        return false;
    }
    matches!(
        name.trim().to_ascii_lowercase().as_str(),
        "song" | "video" | "track" | "episode" | "single" | "album" | "ep" | "playlist"
    )
}

fn format_artists(artists: &[rustypipe::model::ArtistId]) -> String {
    artists
        .iter()
        .filter(|a| !a.name.trim().is_empty() && !is_generic_type_label(&a.name, a.id.is_some()))
        .map(|a| a.name.trim())
        .collect::<Vec<_>>()
        .join(", ")
}

fn map_track(item: &TrackItem) -> TrackMetadata {
    let artist = format_artists(&item.artists);
    let mut thumb = best_thumb(&item.cover);
    if thumb.is_empty() && !item.id.is_empty() {
        thumb = format!("https://i.ytimg.com/vi/{}/hqdefault.jpg", item.id);
    }
    TrackMetadata {
        video_id: item.id.clone(),
        title: item.name.clone(),
        artist: if artist.is_empty() {
            "Unknown Artist".to_string()
        } else {
            artist
        },
        album: item.album.as_ref().map(|a| a.name.clone()),
        duration_sec: item.duration.unwrap_or(0) as u64,
        thumbnail_url: thumb,
    }
}

fn map_album(item: &AlbumItem) -> AlbumSummary {
    let artist = format_artists(&item.artists);
    AlbumSummary {
        id: item.id.clone(),
        title: item.name.clone(),
        artist,
        year: item.year.map(|y| y as u32),
        thumbnail_url: best_thumb(&item.cover),
    }
}

fn map_artist(item: &ArtistItem) -> ArtistSummary {
    ArtistSummary {
        id: item.id.clone(),
        name: item.name.clone(),
        subscribers: item.subscriber_count.map(|c| format!("{c}")),
        thumbnail_url: best_thumb(&item.avatar),
    }
}

/// Pure-Rust YouTube Music catalog provider powered by `rustypipe` and optional `ytmusic-rs` Automix.
#[derive(Clone)]
pub struct RustypipeCatalogProvider {
    client: RustyPipe,
    ytmusic: Option<YtMusicHandle>,
}

impl RustypipeCatalogProvider {
    pub fn new() -> Self {
        Self {
            client: RustyPipe::new(),
            ytmusic: None,
        }
    }

    pub fn with_client(client: RustyPipe) -> Self {
        Self {
            client,
            ytmusic: None,
        }
    }

    /// Attaches a shared `YtMusicHandle` for Automix `next` continuation radio pages.
    pub fn with_ytmusic(mut self, ytmusic: YtMusicHandle) -> Self {
        self.ytmusic = Some(ytmusic);
        self
    }
}

/// Parses an InnerTube `next` Automix response into tracks + next radio continuation token.
pub(crate) fn parse_automix_panel(
    response: &serde_json::Value,
    is_continuation: bool,
) -> RadioPage {
    let key = if is_continuation {
        "playlistPanelContinuation"
    } else {
        "playlistPanelRenderer"
    };
    let Some(panel) = ytmusic::parse::find_renderers(response, key)
        .into_iter()
        .next()
    else {
        return RadioPage::default();
    };

    let tracks = panel
        .items(&["contents"])
        .iter()
        .filter_map(ytmusic::parse::panel_track)
        .filter_map(|track| {
            let video_id = track.video_id.filter(|id| !id.trim().is_empty())?;
            let artist = if track.artists.is_empty() {
                "Unknown Artist".to_string()
            } else {
                track
                    .artists
                    .iter()
                    .map(|a| a.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            let album = track.album.map(|a| a.name);
            let duration_sec = track.duration.map(|d| d.as_secs()).unwrap_or(0);
            let thumbnail_url = ytmusic::best_thumbnail(&track.thumbnails)
                .map(|t| t.url.clone())
                .unwrap_or_default();

            Some(TrackMetadata {
                video_id,
                title: track.title,
                artist,
                album,
                duration_sec,
                thumbnail_url,
            })
        })
        .collect();

    let continuation = panel
        .items(&["continuations"])
        .iter()
        .find_map(|item| item.str_at(&["nextRadioContinuationData", "continuation"]))
        .map(str::to_string);

    RadioPage {
        tracks,
        continuation,
    }
}

impl Default for RustypipeCatalogProvider {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl CatalogProvider for RustypipeCatalogProvider {
    async fn search_catalog(&self, query: &str) -> Result<SearchResult, AppError> {
        let q1 = self.client.query();
        let q2 = self.client.query();
        let q3 = self.client.query();
        let (main_res, tracks_res, videos_res) = tokio::join!(
            q1.music_search_main(query),
            q2.music_search_tracks(query),
            q3.music_search_videos(query),
        );
        let res =
            main_res.map_err(|e| AppError::Extraction(format!("music_search_main failed: {e}")))?;

        let mut out = SearchResult::default();
        let mut seen_song_ids = HashSet::new();
        if let Ok(tracks_page) = tracks_res {
            for t in tracks_page.items.items {
                if seen_song_ids.insert(t.id.clone()) {
                    out.songs.push(map_track(&t));
                }
            }
        }
        // Dual-source merge: append YouTube Music video matches that aren't already in songs
        // (inspired by Sunder's multi-source search & deduplication).
        if let Ok(videos_page) = videos_res {
            for v in videos_page.items.items {
                if seen_song_ids.insert(v.id.clone()) {
                    out.songs.push(map_track(&v));
                }
            }
        }

        for item in res.items.items {
            match item {
                MusicItem::Track(t) => {
                    let mapped = map_track(&t);
                    let enriched = out
                        .songs
                        .iter()
                        .find(|s| s.video_id == mapped.video_id)
                        .cloned()
                        .unwrap_or_else(|| {
                            out.songs.push(mapped.clone());
                            mapped
                        });
                    if out.top_result.is_none() {
                        out.top_result = Some(TopResultItem {
                            id: enriched.video_id.clone(),
                            kind: "song".to_string(),
                            title: enriched.title.clone(),
                            subtitle: enriched.artist.clone(),
                            thumbnail_url: enriched.thumbnail_url.clone(),
                            track: Some(enriched),
                        });
                    }
                }
                MusicItem::Album(a) => {
                    let mapped = map_album(&a);
                    if out.top_result.is_none() {
                        out.top_result = Some(TopResultItem {
                            id: mapped.id.clone(),
                            kind: "album".to_string(),
                            title: mapped.title.clone(),
                            subtitle: mapped.artist.clone(),
                            thumbnail_url: mapped.thumbnail_url.clone(),
                            track: None,
                        });
                    }
                    out.albums.push(mapped);
                }
                MusicItem::Artist(ar) => {
                    let mapped = map_artist(&ar);
                    if out.top_result.is_none() {
                        out.top_result = Some(TopResultItem {
                            id: mapped.id.clone(),
                            kind: "artist".to_string(),
                            title: mapped.name.clone(),
                            subtitle: mapped
                                .subscribers
                                .clone()
                                .unwrap_or_else(|| "Artist".to_string()),
                            thumbnail_url: mapped.thumbnail_url.clone(),
                            track: None,
                        });
                    }
                    out.artists.push(mapped);
                }
                _ => {}
            }
        }
        Ok(out)
    }

    async fn get_home_feed(&self) -> Result<Vec<TrackMetadata>, AppError> {
        let mut tracks: Vec<TrackMetadata> = Vec::new();
        for region in [Some(rustypipe::param::Country::Id), None] {
            if let Ok(charts) = self.client.query().music_charts(region).await {
                for t in charts
                    .top_tracks
                    .iter()
                    .chain(charts.trending_tracks.iter())
                {
                    if !tracks.iter().any(|existing| existing.video_id == t.id) {
                        tracks.push(map_track(t));
                    }
                }
                if !tracks.is_empty() {
                    break;
                }
            }
        }

        if tracks.is_empty() {
            let search = self
                .client
                .query()
                .music_search_tracks("lagu indonesia hits")
                .await
                .map_err(|e| AppError::Extraction(format!("get_home_feed fallback failed: {e}")))?;
            tracks = search.items.items.iter().map(map_track).collect();
        }

        Ok(tracks)
    }

    async fn get_trending_feed(&self) -> Result<Vec<TrackMetadata>, AppError> {
        let mut tracks: Vec<TrackMetadata> = Vec::new();
        let mut top_fallback: Vec<TrackMetadata> = Vec::new();
        for region in [Some(rustypipe::param::Country::Id), None] {
            if let Ok(charts) = self.client.query().music_charts(region).await {
                for t in &charts.trending_tracks {
                    if !tracks.iter().any(|existing| existing.video_id == t.id) {
                        tracks.push(map_track(t));
                    }
                }
                for t in &charts.top_tracks {
                    if !top_fallback
                        .iter()
                        .any(|existing| existing.video_id == t.id)
                    {
                        top_fallback.push(map_track(t));
                    }
                }
            }
        }
        if tracks.len() < 12 {
            if let Ok(search) = self
                .client
                .query()
                .music_search_tracks("trending viral songs")
                .await
            {
                for t in &search.items.items {
                    let mapped = map_track(t);
                    if !tracks
                        .iter()
                        .any(|existing| existing.video_id == mapped.video_id)
                    {
                        tracks.push(mapped);
                    }
                }
            }
        }
        if tracks.is_empty() {
            tracks = top_fallback;
        }
        Ok(tracks)
    }

    async fn get_explore_feed(&self) -> Result<Vec<TrackMetadata>, AppError> {
        let mut tracks: Vec<TrackMetadata> = Vec::new();
        if let Ok(charts) = self.client.query().music_charts(None).await {
            for t in charts
                .top_tracks
                .iter()
                .chain(charts.trending_tracks.iter())
            {
                if !tracks.iter().any(|existing| existing.video_id == t.id) {
                    tracks.push(map_track(t));
                }
            }
        }
        if tracks.is_empty() {
            if let Ok(search) = self
                .client
                .query()
                .music_search_tracks("chill pop indie")
                .await
            {
                tracks = search.items.items.iter().map(map_track).collect();
            }
        }
        Ok(tracks)
    }

    async fn get_artist_tracks(&self, artist_id: &str) -> Result<Vec<TrackMetadata>, AppError> {
        let artist = self
            .client
            .query()
            .music_artist(artist_id, false)
            .await
            .map_err(|e| AppError::Extraction(format!("music_artist failed: {e}")))?;
        Ok(artist.tracks.iter().map(map_track).collect())
    }

    async fn get_album_tracks(&self, album_id: &str) -> Result<Vec<TrackMetadata>, AppError> {
        let album = self
            .client
            .query()
            .music_album(album_id)
            .await
            .map_err(|e| AppError::Extraction(format!("music_album failed: {e}")))?;
        let album_cover = best_thumb(&album.cover);
        let mut tracks = Vec::with_capacity(album.tracks.len());
        for t in &album.tracks {
            let mut mapped = map_track(t);
            if mapped.album.is_none() {
                mapped.album = Some(album.name.clone());
            }
            if mapped.thumbnail_url.is_empty() && !album_cover.is_empty() {
                mapped.thumbnail_url = album_cover.clone();
            }
            tracks.push(mapped);
        }
        Ok(tracks)
    }

    async fn get_auto_radio(
        &self,
        seed_video_id: &str,
        exclude_ids: &HashSet<String>,
    ) -> Result<Vec<TrackMetadata>, AppError> {
        let radio = self
            .client
            .query()
            .music_radio_track(seed_video_id)
            .await
            .map_err(|e| AppError::Extraction(format!("music_radio_track failed: {e}")))?;
        let mapped: Vec<TrackMetadata> = radio.items.iter().map(map_track).collect();
        Ok(deduplicate_radio_tracks(mapped, exclude_ids))
    }

    async fn get_auto_radio_page(
        &self,
        seed_video_id: &str,
        continuation: Option<&str>,
        exclude_ids: &HashSet<String>,
    ) -> Result<RadioPage, AppError> {
        if let Some(handle) = &self.ytmusic {
            let mut body = serde_json::json!({
                "videoId": seed_video_id,
                "playlistId": format!("RDAMVM{seed_video_id}"),
                "enablePersistentPlaylistPanel": true,
                "tunerSettingValue": "AUTOMIX_SETTING_NORMAL",
            });
            if let Some(token) = continuation {
                body["continuation"] = serde_json::json!(token);
            }

            let api = handle.client();
            match tokio::time::timeout(
                Duration::from_secs(10),
                api.execute("next", ytmusic::Client::Music, body),
            )
            .await
            {
                Ok(Ok(response)) => {
                    let page = parse_automix_panel(&response, continuation.is_some());
                    let deduped = deduplicate_radio_tracks(page.tracks, exclude_ids);
                    if !deduped.is_empty() {
                        return Ok(RadioPage {
                            tracks: deduped,
                            continuation: page.continuation,
                        });
                    }
                    log_line(&format!(
                        "[Nocturne] ytmusic automix returned 0 new tracks for {seed_video_id}; falling back to rustypipe radio"
                    ));
                }
                Ok(Err(err)) => {
                    log_line(&format!(
                        "[Nocturne] ytmusic automix failed for {seed_video_id} ({err}); falling back to rustypipe radio"
                    ));
                }
                Err(_) => {
                    log_line(&format!(
                        "[Nocturne] ytmusic automix timed out for {seed_video_id}; falling back to rustypipe radio"
                    ));
                }
            }
        }

        let tracks = self.get_auto_radio(seed_video_id, exclude_ids).await?;
        Ok(RadioPage {
            tracks,
            continuation: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(id: &str) -> TrackMetadata {
        TrackMetadata {
            video_id: id.to_string(),
            title: format!("Title {id}"),
            artist: "Artist".to_string(),
            album: None,
            duration_sec: 180,
            thumbnail_url: String::new(),
        }
    }

    #[test]
    fn auto_radio_excludes_already_queued_or_played_video_ids() {
        let existing: HashSet<String> = ["v1", "v2"].iter().map(|s| s.to_string()).collect();
        let candidates = vec![
            track("v1"),
            track("v3"),
            track("v2"),
            track("v3"),
            track("v4"),
        ];

        let filtered = deduplicate_radio_tracks(candidates, &existing);
        let ids: Vec<&str> = filtered.iter().map(|t| t.video_id.as_str()).collect();
        assert_eq!(ids, vec!["v3", "v4"]);
    }

    #[test]
    fn is_generic_type_label_filters_only_unlinked_media_labels() {
        assert!(is_generic_type_label("Song", false));
        assert!(is_generic_type_label(" video ", false));
        assert!(!is_generic_type_label("Song", true));
        assert!(!is_generic_type_label("NIKI", false));
    }

    #[test]
    fn parse_automix_panel_extracts_tracks_and_continuation_token() {
        let initial_response = serde_json::json!({
            "contents": {
                "singleColumnMusicWatchNextResultsRenderer": {
                    "tabbedRenderer": {
                        "watchNextTabbedResultsRenderer": {
                            "tabs": [{
                                "tabRenderer": {
                                    "content": {
                                        "musicQueueRenderer": {
                                            "content": {
                                                "playlistPanelRenderer": {
                                                    "contents": [{
                                                        "playlistPanelVideoRenderer": {
                                                            "videoId": "vid_auto_1",
                                                            "title": { "runs": [{ "text": "Midnight Drift" }] },
                                                            "longBylineText": {
                                                                "runs": [
                                                                    {
                                                                        "text": "The Midnight",
                                                                        "navigationEndpoint": {
                                                                            "browseEndpoint": { "browseId": "UC_ARTIST_1" }
                                                                        }
                                                                    },
                                                                    { "text": " • " },
                                                                    {
                                                                        "text": "Days of Thunder",
                                                                        "navigationEndpoint": {
                                                                            "browseEndpoint": { "browseId": "MPREb_ALBUM_1" }
                                                                        }
                                                                    }
                                                                ]
                                                            },
                                                            "lengthText": { "runs": [{ "text": "4:35" }] },
                                                            "thumbnail": {
                                                                "thumbnails": [
                                                                    { "url": "https://img.local/small.jpg", "width": 120, "height": 120 },
                                                                    { "url": "https://img.local/large.jpg", "width": 544, "height": 544 }
                                                                ]
                                                            }
                                                        }
                                                    }],
                                                    "continuations": [{
                                                        "nextRadioContinuationData": {
                                                            "continuation": "RADIO_CONT_TOKEN_1"
                                                        }
                                                    }]
                                                }
                                            }
                                        }
                                    }
                                }
                            }]
                        }
                    }
                }
            }
        });

        let first_page = parse_automix_panel(&initial_response, false);
        assert_eq!(first_page.tracks.len(), 1);
        assert_eq!(first_page.tracks[0].video_id, "vid_auto_1");
        assert_eq!(first_page.tracks[0].title, "Midnight Drift");
        assert_eq!(first_page.tracks[0].artist, "The Midnight");
        assert_eq!(
            first_page.tracks[0].album.as_deref(),
            Some("Days of Thunder")
        );
        assert_eq!(first_page.tracks[0].duration_sec, 275);
        assert_eq!(
            first_page.tracks[0].thumbnail_url,
            "https://img.local/large.jpg"
        );
        assert_eq!(
            first_page.continuation.as_deref(),
            Some("RADIO_CONT_TOKEN_1")
        );

        let continuation_response = serde_json::json!({
            "continuationContents": {
                "playlistPanelContinuation": {
                    "contents": [{
                        "playlistPanelVideoRenderer": {
                            "videoId": "vid_auto_2",
                            "title": { "runs": [{ "text": "Los Angeles" }] },
                            "longBylineText": { "runs": [{ "text": "The Midnight" }] },
                            "lengthText": { "runs": [{ "text": "6:30" }] },
                            "thumbnail": { "thumbnails": [] }
                        }
                    }],
                    "continuations": [{
                        "nextRadioContinuationData": {
                            "continuation": "RADIO_CONT_TOKEN_2"
                        }
                    }]
                }
            }
        });

        let next_page = parse_automix_panel(&continuation_response, true);
        assert_eq!(next_page.tracks.len(), 1);
        assert_eq!(next_page.tracks[0].video_id, "vid_auto_2");
        assert_eq!(next_page.tracks[0].duration_sec, 390);
        assert_eq!(
            next_page.continuation.as_deref(),
            Some("RADIO_CONT_TOKEN_2")
        );
    }
}
