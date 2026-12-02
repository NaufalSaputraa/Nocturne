use serde::{Deserialize, Serialize};

use crate::models::AppError;

/// A track entry extracted from a public Spotify playlist/album URL without API keys.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SpotifyImportTrack {
    pub title: String,
    pub artist: String,
    pub duration_ms: u64,
}

/// Result of parsing a public Spotify playlist or album embed page.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SpotifyImportResult {
    pub name: String,
    pub tracks: Vec<SpotifyImportTrack>,
}

/// Extracts `(kind, id)` from a `https://open.spotify.com/(playlist|album)/<22-char-id>` URL.
pub fn parse_spotify_url(raw_url: &str) -> Option<(&'static str, String)> {
    let trimmed = raw_url.trim();
    for kind in ["playlist", "album"] {
        let needle = format!("/{kind}/");
        if let Some(idx) = trimmed.find(&needle) {
            let rest = &trimmed[idx + needle.len()..];
            let id: String = rest
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric())
                .collect();
            if id.len() >= 10 {
                return Some((kind, id));
            }
        }
    }
    None
}

/// Extracts playlist name and tracks from Spotify embed HTML (`__NEXT_DATA__` JSON).
pub fn parse_spotify_embed_html(html: &str) -> Result<SpotifyImportResult, AppError> {
    let marker = r#"<script id="__NEXT_DATA__" type="application/json">"#;
    let start = html.find(marker).ok_or_else(|| {
        AppError::Extraction("Spotify embed page did not contain __NEXT_DATA__".to_string())
    })? + marker.len();
    let end = html[start..].find("</script>").ok_or_else(|| {
        AppError::Extraction("Malformed Spotify __NEXT_DATA__ script".to_string())
    })?;

    let json: serde_json::Value = serde_json::from_str(&html[start..start + end])?;
    let entity = json
        .pointer("/props/pageProps/state/data/entity")
        .ok_or_else(|| AppError::Extraction("Spotify entity data missing in embed".to_string()))?;

    let name = entity
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("Imported Spotify Playlist")
        .to_string();

    let mut tracks = Vec::new();
    if let Some(list) = entity.get("trackList").and_then(|v| v.as_array()) {
        for item in list {
            let title = item
                .get("title")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            let artist = item
                .get("subtitle")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            let duration_ms = item.get("duration").and_then(|v| v.as_u64()).unwrap_or(0);
            if !title.is_empty() {
                tracks.push(SpotifyImportTrack {
                    title,
                    artist,
                    duration_ms,
                });
            }
        }
    }

    Ok(SpotifyImportResult { name, tracks })
}

/// Fetches a public Spotify playlist/album via its `/embed/` page (no API key required).
pub async fn fetch_spotify_embed_tracks(url: &str) -> Result<SpotifyImportResult, AppError> {
    let (kind, id) = parse_spotify_url(url)
        .ok_or_else(|| AppError::Extraction("Invalid Spotify playlist or album URL".to_string()))?;
    let embed_url = format!("https://open.spotify.com/embed/{kind}/{id}");
    let client = reqwest::Client::builder()
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36")
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .unwrap_or_else(|_| reqwest::Client::new());

    let resp = client.get(&embed_url).send().await?;
    if !resp.status().is_success() {
        return Err(AppError::Extraction(format!(
            "Spotify embed returned HTTP {}",
            resp.status()
        )));
    }
    let html = resp.text().await?;
    parse_spotify_embed_html(&html)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_spotify_url_and_embed_html_extracts_tracks() {
        let parsed =
            parse_spotify_url("https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M?si=abc")
                .expect("should parse playlist URL");
        assert_eq!(parsed.0, "playlist");
        assert_eq!(parsed.1, "37i9dQZF1DXcBWIGoYBM5M");

        let html = r#"<html><script id="__NEXT_DATA__" type="application/json">{"props":{"pageProps":{"state":{"data":{"entity":{"name":"Late Night Vibes","trackList":[{"title":"Nightcall","subtitle":"Kavinsky","duration":258000}]}}}}}}</script></html>"#;
        let res = parse_spotify_embed_html(html).expect("should parse embed HTML");
        assert_eq!(res.name, "Late Night Vibes");
        assert_eq!(res.tracks.len(), 1);
        assert_eq!(res.tracks[0].title, "Nightcall");
        assert_eq!(res.tracks[0].artist, "Kavinsky");
    }
}
