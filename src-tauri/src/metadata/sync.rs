use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use sqlx::{Row, SqlitePool};
use std::sync::Arc;

use crate::models::{
    AppError, SyncStatusPayload, TrackMetadata, YtmAccountChannel, YtmAccountStatus,
};

const YTM_CREDENTIAL_KEY: &str = "ytm_session_credential";
const YTM_AUTHUSER_KEY: &str = "ytm_active_authuser";

fn encode_auth_selection(account_index: u32, page_id: Option<&str>) -> String {
    match page_id.map(str::trim).filter(|p| !p.is_empty()) {
        Some(pid) => format!("{account_index}:{pid}"),
        None => account_index.to_string(),
    }
}

fn decode_auth_selection(raw: Option<&str>) -> (u32, Option<String>) {
    let Some(text) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return (0, None);
    };
    match text.split_once(':') {
        Some((idx_str, pid)) => {
            let idx = idx_str.parse::<u32>().unwrap_or(0);
            let page_id = (!pid.trim().is_empty()).then(|| pid.trim().to_string());
            (idx, page_id)
        }
        None => (text.parse::<u32>().unwrap_or(0), None),
    }
}

/// Remote YouTube Music playlist summary + tracks returned by `YtmWriteApi::fetch_playlists`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteYtmPlaylist {
    pub ytm_playlist_id: String,
    pub name: String,
    pub tracks: Vec<RemoteYtmTrack>,
}

/// Remote playlist item including Innertube `set_video_id` needed for removal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteYtmTrack {
    pub track: TrackMetadata,
    pub set_video_id: Option<String>,
}

/// Local or synced playlist summary returned to the frontend.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaylistSummary {
    pub id: i64,
    pub name: String,
    pub source: String,
    pub ytm_playlist_id: Option<String>,
    pub sync_status: String,
    pub track_count: i64,
}

/// Abstracts OS keyring credential storage so tests can use an in-memory store.
pub trait CredentialStore: Send + Sync {
    fn save_secret(&self, key: &str, value: &str) -> Result<(), AppError>;
    fn load_secret(&self, key: &str) -> Result<Option<String>, AppError>;
    fn delete_secret(&self, key: &str) -> Result<(), AppError>;
}

/// OS-native credential storage backed by `keyring` (Windows Credential Manager).
pub struct KeyringCredentialStore {
    service_name: String,
}

impl KeyringCredentialStore {
    pub fn new(service_name: impl Into<String>) -> Self {
        Self {
            service_name: service_name.into(),
        }
    }
}

impl Default for KeyringCredentialStore {
    fn default() -> Self {
        Self::new("nocturne")
    }
}

const KEYRING_CHUNK_PREFIX: &str = "__NOCTURNE_CHUNKED__:";
const KEYRING_MAX_CHARS_PER_ENTRY: usize = 900;

impl KeyringCredentialStore {
    fn split_chunks(value: &str) -> Vec<&str> {
        let mut chunks = Vec::new();
        let mut start = 0;
        let mut count = 0;
        for (idx, _) in value.char_indices() {
            if count >= KEYRING_MAX_CHARS_PER_ENTRY {
                chunks.push(&value[start..idx]);
                start = idx;
                count = 0;
            }
            count += 1;
        }
        if start < value.len() {
            chunks.push(&value[start..]);
        }
        chunks
    }
}

impl CredentialStore for KeyringCredentialStore {
    fn save_secret(&self, key: &str, value: &str) -> Result<(), AppError> {
        let chunks = Self::split_chunks(value);
        if chunks.len() <= 1 {
            let entry = keyring::Entry::new(&self.service_name, key)
                .map_err(|e| AppError::Auth(format!("keyring entry error: {e}")))?;
            entry
                .set_password(value)
                .map_err(|e| AppError::Auth(format!("keyring save error: {e}")))?;
            return Ok(());
        }

        for (idx, chunk) in chunks.iter().enumerate() {
            let chunk_key = format!("{key}__chunk_{idx}");
            let entry = keyring::Entry::new(&self.service_name, &chunk_key)
                .map_err(|e| AppError::Auth(format!("keyring chunk entry error: {e}")))?;
            entry
                .set_password(chunk)
                .map_err(|e| AppError::Auth(format!("keyring chunk save error: {e}")))?;
        }

        let manifest = format!("{KEYRING_CHUNK_PREFIX}{}", chunks.len());
        let root_entry = keyring::Entry::new(&self.service_name, key)
            .map_err(|e| AppError::Auth(format!("keyring entry error: {e}")))?;
        root_entry
            .set_password(&manifest)
            .map_err(|e| AppError::Auth(format!("keyring save error: {e}")))
    }

    fn load_secret(&self, key: &str) -> Result<Option<String>, AppError> {
        let entry = keyring::Entry::new(&self.service_name, key)
            .map_err(|e| AppError::Auth(format!("keyring entry error: {e}")))?;
        let raw = match entry.get_password() {
            Ok(secret) => secret,
            Err(keyring::Error::NoEntry) => return Ok(None),
            Err(e) => return Err(AppError::Auth(format!("keyring load error: {e}"))),
        };

        if let Some(count_str) = raw.strip_prefix(KEYRING_CHUNK_PREFIX) {
            let count: usize = count_str
                .trim()
                .parse()
                .map_err(|e| AppError::Auth(format!("invalid keyring chunk manifest: {e}")))?;
            let mut combined = String::new();
            for idx in 0..count {
                let chunk_key = format!("{key}__chunk_{idx}");
                let chunk_entry = keyring::Entry::new(&self.service_name, &chunk_key)
                    .map_err(|e| AppError::Auth(format!("keyring chunk entry error: {e}")))?;
                match chunk_entry.get_password() {
                    Ok(part) => combined.push_str(&part),
                    Err(keyring::Error::NoEntry) => return Ok(None),
                    Err(e) => return Err(AppError::Auth(format!("keyring chunk load error: {e}"))),
                }
            }
            Ok(Some(combined))
        } else {
            Ok(Some(raw))
        }
    }

    fn delete_secret(&self, key: &str) -> Result<(), AppError> {
        let entry = keyring::Entry::new(&self.service_name, key)
            .map_err(|e| AppError::Auth(format!("keyring entry error: {e}")))?;
        if let Ok(raw) = entry.get_password() {
            if let Some(count_str) = raw.strip_prefix(KEYRING_CHUNK_PREFIX) {
                if let Ok(count) = count_str.trim().parse::<usize>() {
                    for idx in 0..count {
                        let chunk_key = format!("{key}__chunk_{idx}");
                        if let Ok(chunk_entry) = keyring::Entry::new(&self.service_name, &chunk_key)
                        {
                            let _ = chunk_entry.delete_credential();
                        }
                    }
                }
            }
        }
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(AppError::Auth(format!("keyring delete error: {e}"))),
        }
    }
}

/// Abstracts authenticated YouTube Music Innertube write/read endpoints.
#[async_trait]
pub trait YtmWriteApi: Send + Sync {
    async fn push_like(
        &self,
        credential: &str,
        video_id: &str,
        liked: bool,
    ) -> Result<(), AppError>;
    async fn fetch_liked_songs(&self, credential: &str) -> Result<Vec<TrackMetadata>, AppError>;
    async fn create_playlist(&self, credential: &str, title: &str) -> Result<String, AppError>;
    async fn rename_playlist(
        &self,
        credential: &str,
        ytm_playlist_id: &str,
        new_title: &str,
    ) -> Result<(), AppError>;
    async fn delete_playlist(
        &self,
        credential: &str,
        ytm_playlist_id: &str,
    ) -> Result<(), AppError>;
    async fn add_track_to_playlist(
        &self,
        credential: &str,
        ytm_playlist_id: &str,
        video_id: &str,
    ) -> Result<Option<String>, AppError>;
    async fn remove_track_from_playlist(
        &self,
        credential: &str,
        ytm_playlist_id: &str,
        video_id: &str,
        set_video_id: Option<&str>,
    ) -> Result<(), AppError>;
    async fn fetch_playlists(&self, credential: &str) -> Result<Vec<RemoteYtmPlaylist>, AppError>;

    fn set_active_auth(&self, _auth_user: u32, _page_id: Option<&str>) {}

    async fn fetch_account_channels(
        &self,
        _credential: &str,
        _active_auth_user: u32,
        _active_page_id: Option<&str>,
    ) -> Vec<YtmAccountChannel> {
        Vec::new()
    }
}

/// Minimal RFC 3174 SHA-1 digest for YouTube Music `SAPISIDHASH` authorization headers.
fn sha1_hex(input: &[u8]) -> String {
    let mut h: [u32; 5] = [
        0x6745_2301,
        0xEFCD_AB89,
        0x98BA_DCFE,
        0x1032_5476,
        0xC3D2_E1F0,
    ];
    let bit_len = (input.len() as u64) * 8;
    let mut msg = input.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.as_chunks::<64>().0 {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = h;
        for (i, &wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5A82_7999),
                20..=39 => (b ^ c ^ d, 0x6ED9_EBA1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1B_BCDC),
                _ => (b ^ c ^ d, 0xCA62_C1D6),
            };
            let temp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
    }
    format!(
        "{:08x}{:08x}{:08x}{:08x}{:08x}",
        h[0], h[1], h[2], h[3], h[4]
    )
}

fn extract_sapisid(cookie: &str) -> Option<String> {
    for part in cookie.split(';') {
        let trimmed = part.trim();
        if let Some((k, v)) = trimmed.split_once('=') {
            let key = k.trim();
            if key == "SAPISID" || key == "__Secure-3PAPISID" || key == "__Secure-1PAPISID" {
                let val = v.trim();
                if !val.is_empty() {
                    return Some(val.to_string());
                }
            }
        }
    }
    None
}

fn build_sapisidhash(sapisid: &str, ts_secs: i64) -> String {
    let payload = format!("{ts_secs} {sapisid} https://music.youtube.com");
    let digest = sha1_hex(payload.as_bytes());
    format!("SAPISIDHASH {ts_secs}_{digest}")
}

fn parse_duration_text(text: &str) -> u64 {
    let parts: Vec<u64> = text
        .trim()
        .split(':')
        .filter_map(|p| p.trim().parse::<u64>().ok())
        .collect();
    match parts.as_slice() {
        [m, s] => m * 60 + s,
        [h, m, s] => h * 3600 + m * 60 + s,
        _ => 0,
    }
}

fn collect_renderers<'a>(
    val: &'a serde_json::Value,
    key: &str,
    out: &mut Vec<&'a serde_json::Value>,
) {
    match val {
        serde_json::Value::Object(map) => {
            if let Some(target) = map.get(key) {
                out.push(target);
            }
            for v in map.values() {
                collect_renderers(v, key, out);
            }
        }
        serde_json::Value::Array(arr) => {
            for v in arr {
                collect_renderers(v, key, out);
            }
        }
        _ => {}
    }
}

fn parse_responsive_track(item: &serde_json::Value) -> Option<TrackMetadata> {
    let video_id = item
        .pointer("/playlistItemData/videoId")
        .or_else(|| item.pointer("/overlay/musicItemThumbnailOverlayRenderer/content/musicPlayButtonRenderer/playNavigationEndpoint/watchEndpoint/videoId"))
        .and_then(|v| v.as_str())?
        .to_string();
    if video_id.is_empty() {
        return None;
    }

    let title = item
        .pointer("/flexColumns/0/musicResponsiveListItemFlexColumnRenderer/text/runs/0/text")
        .and_then(|v| v.as_str())
        .unwrap_or("Unknown Title")
        .to_string();

    let artist = item
        .pointer("/flexColumns/1/musicResponsiveListItemFlexColumnRenderer/text/runs/0/text")
        .and_then(|v| v.as_str())
        .unwrap_or("Unknown Artist")
        .to_string();

    let duration_sec = item
        .pointer("/fixedColumns/0/musicResponsiveListItemFixedColumnRenderer/text/runs/0/text")
        .and_then(|v| v.as_str())
        .map(parse_duration_text)
        .unwrap_or(0);

    let thumbnail_url = item
        .pointer("/thumbnail/musicThumbnailRenderer/thumbnail/thumbnails")
        .and_then(|v| v.as_array())
        .and_then(|arr| arr.last())
        .and_then(|t| t.get("url"))
        .and_then(|u| u.as_str())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| format!("https://i.ytimg.com/vi/{video_id}/hqdefault.jpg"));

    Some(TrackMetadata {
        video_id,
        title,
        artist,
        album: None,
        duration_sec,
        thumbnail_url,
    })
}

fn extract_ytm_text(val: &serde_json::Value) -> String {
    if let Some(s) = val.get("simpleText").and_then(|v| v.as_str()) {
        return s.trim().to_string();
    }
    if let Some(runs) = val.get("runs").and_then(|v| v.as_array()) {
        return runs
            .iter()
            .filter_map(|r| r.get("text").and_then(|t| t.as_str()))
            .collect::<Vec<_>>()
            .join("")
            .trim()
            .to_string();
    }
    String::new()
}

fn extract_thumb_url(val: &serde_json::Value) -> String {
    val.get("thumbnails")
        .and_then(|v| v.as_array())
        .and_then(|arr| arr.last())
        .and_then(|t| t.get("url"))
        .and_then(|u| u.as_str())
        .map(|s| {
            if s.starts_with("//") {
                format!("https:{s}")
            } else {
                s.to_string()
            }
        })
        .unwrap_or_default()
}

fn parse_account_channels_from_menu(
    val: &serde_json::Value,
    auth_index: u32,
) -> Vec<YtmAccountChannel> {
    let mut out = Vec::new();

    let mut headers = Vec::new();
    collect_renderers(val, "activeAccountHeaderRenderer", &mut headers);
    collect_renderers(val, "googleAccountHeaderRenderer", &mut headers);

    let mut default_email = String::new();
    for hdr in &headers {
        let email = hdr.get("email").map(extract_ytm_text).unwrap_or_default();
        if !email.is_empty() && default_email.is_empty() {
            default_email = email.clone();
        }
        let account_name = hdr
            .get("accountName")
            .or_else(|| hdr.get("name"))
            .map(extract_ytm_text)
            .unwrap_or_default();
        let account_photo = hdr
            .get("accountPhoto")
            .map(extract_thumb_url)
            .unwrap_or_default();
        let channel_handle = hdr
            .get("channelHandle")
            .map(extract_ytm_text)
            .unwrap_or_default();
        if !account_name.is_empty() || !email.is_empty() {
            out.push(YtmAccountChannel {
                account_index: auth_index,
                account_name: if account_name.is_empty() {
                    email.clone()
                } else {
                    account_name
                },
                account_photo,
                channel_handle,
                email,
                page_id: None,
                is_selected: true,
            });
        }
    }

    let mut items = Vec::new();
    collect_renderers(val, "accountItemRenderer", &mut items);
    for item in items {
        let account_name = item
            .get("accountName")
            .map(extract_ytm_text)
            .unwrap_or_default();
        if account_name.is_empty() {
            continue;
        }
        let account_photo = item
            .get("accountPhoto")
            .map(extract_thumb_url)
            .unwrap_or_default();
        let byline = item
            .get("accountByline")
            .map(extract_ytm_text)
            .unwrap_or_default();
        let channel_handle = if byline.starts_with('@') {
            byline.clone()
        } else {
            String::new()
        };
        let page_id = item
            .pointer("/serviceEndpoint/selectActiveIdentityEndpoint/supportedTokens")
            .and_then(|v| v.as_array())
            .and_then(|tokens| {
                tokens.iter().find_map(|tok| {
                    tok.pointer("/pageIdToken/pageId")
                        .and_then(|p| p.as_str())
                        .map(ToOwned::to_owned)
                })
            });
        let email = default_email.clone();
        let is_selected = item
            .get("isSelected")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);

        if let Some(existing) = out
            .iter_mut()
            .find(|c| c.account_index == auth_index && c.page_id.is_none() && page_id.is_none())
        {
            if !account_photo.is_empty() && existing.account_photo.is_empty() {
                existing.account_photo = account_photo;
            }
            continue;
        }

        out.push(YtmAccountChannel {
            account_index: auth_index,
            account_name,
            account_photo,
            channel_handle,
            email,
            page_id,
            is_selected,
        });
    }

    out
}

/// Live Innertube HTTP write API using user's stored YTM cookie/authorization header.
pub struct InnertubeYtmWriteApi {
    http: reqwest::Client,
    active_auth: std::sync::RwLock<(u32, Option<String>)>,
}

impl InnertubeYtmWriteApi {
    pub fn new() -> Self {
        Self {
            http: reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(12))
                .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/133.0.0.0 Safari/537.36")
                .build()
                .unwrap_or_else(|_| reqwest::Client::new()),
            active_auth: std::sync::RwLock::new((0, None)),
        }
    }

    async fn post_browse_or_action_with_auth(
        &self,
        endpoint: &str,
        credential: &str,
        body: serde_json::Value,
        auth_user: u32,
        page_id: Option<&str>,
    ) -> Result<serde_json::Value, AppError> {
        let url = format!("https://music.youtube.com/youtubei/v1/{endpoint}?alt=json");
        let mut req = self
            .http
            .post(url)
            .header("Cookie", credential)
            .header("Origin", "https://music.youtube.com")
            .header("X-Origin", "https://music.youtube.com")
            .header("X-Goog-AuthUser", auth_user.to_string());

        if let Some(pid) = page_id.filter(|s| !s.is_empty()) {
            req = req.header("X-Goog-PageId", pid);
        }

        if let Some(sapisid) = extract_sapisid(credential) {
            let ts = chrono::Utc::now().timestamp();
            req = req.header("Authorization", build_sapisidhash(&sapisid, ts));
        }

        let resp = req.json(&body).send().await?;

        if resp.status() == reqwest::StatusCode::UNAUTHORIZED
            || resp.status() == reqwest::StatusCode::FORBIDDEN
        {
            return Err(AppError::AuthExpired);
        }
        if !resp.status().is_success() {
            return Err(AppError::Auth(format!(
                "YTM API {endpoint} returned {}",
                resp.status()
            )));
        }
        Ok(resp.json().await.unwrap_or_else(|_| serde_json::json!({})))
    }

    async fn post_browse_or_action(
        &self,
        endpoint: &str,
        credential: &str,
        body: serde_json::Value,
    ) -> Result<serde_json::Value, AppError> {
        let (auth_user, page_id) = self
            .active_auth
            .read()
            .map(|guard| (guard.0, guard.1.clone()))
            .unwrap_or((0, None));
        self.post_browse_or_action_with_auth(
            endpoint,
            credential,
            body,
            auth_user,
            page_id.as_deref(),
        )
        .await
    }
}

impl Default for InnertubeYtmWriteApi {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl YtmWriteApi for InnertubeYtmWriteApi {
    async fn push_like(
        &self,
        credential: &str,
        video_id: &str,
        liked: bool,
    ) -> Result<(), AppError> {
        let endpoint = if liked {
            "like/like"
        } else {
            "like/removelike"
        };
        let body = serde_json::json!({
            "target": { "videoId": video_id },
            "context": { "client": { "clientName": "WEB_REMIX", "clientVersion": "1.20240101.01.00" } }
        });
        self.post_browse_or_action(endpoint, credential, body)
            .await?;
        Ok(())
    }

    async fn fetch_liked_songs(&self, credential: &str) -> Result<Vec<TrackMetadata>, AppError> {
        let body = serde_json::json!({
            "browseId": "FEmusic_liked_videos",
            "context": { "client": { "clientName": "WEB_REMIX", "clientVersion": "1.20240101.01.00" } }
        });
        let val = self
            .post_browse_or_action("browse", credential, body)
            .await?;
        let mut items = Vec::new();
        collect_renderers(&val, "musicResponsiveListItemRenderer", &mut items);
        Ok(items
            .into_iter()
            .filter_map(parse_responsive_track)
            .collect())
    }

    async fn create_playlist(&self, credential: &str, title: &str) -> Result<String, AppError> {
        let body = serde_json::json!({
            "title": title,
            "privacyStatus": "PRIVATE",
            "context": { "client": { "clientName": "WEB_REMIX", "clientVersion": "1.20240101.01.00" } }
        });
        let val = self
            .post_browse_or_action("playlist/create", credential, body)
            .await?;
        Ok(val
            .get("playlistId")
            .and_then(|v| v.as_str())
            .unwrap_or("VL_CREATED")
            .to_string())
    }

    async fn rename_playlist(
        &self,
        credential: &str,
        ytm_playlist_id: &str,
        new_title: &str,
    ) -> Result<(), AppError> {
        let body = serde_json::json!({
            "playlistId": ytm_playlist_id,
            "actions": [{ "action": "ACTION_SET_PLAYLIST_NAME", "playlistName": new_title }],
            "context": { "client": { "clientName": "WEB_REMIX", "clientVersion": "1.20240101.01.00" } }
        });
        self.post_browse_or_action("browse/edit_playlist", credential, body)
            .await?;
        Ok(())
    }

    async fn delete_playlist(
        &self,
        credential: &str,
        ytm_playlist_id: &str,
    ) -> Result<(), AppError> {
        let body = serde_json::json!({
            "playlistId": ytm_playlist_id,
            "context": { "client": { "clientName": "WEB_REMIX", "clientVersion": "1.20240101.01.00" } }
        });
        self.post_browse_or_action("playlist/delete", credential, body)
            .await?;
        Ok(())
    }

    async fn add_track_to_playlist(
        &self,
        credential: &str,
        ytm_playlist_id: &str,
        video_id: &str,
    ) -> Result<Option<String>, AppError> {
        let body = serde_json::json!({
            "playlistId": ytm_playlist_id,
            "actions": [{ "action": "ACTION_ADD_VIDEO", "addedVideoId": video_id }],
            "context": { "client": { "clientName": "WEB_REMIX", "clientVersion": "1.20240101.01.00" } }
        });
        let val = self
            .post_browse_or_action("browse/edit_playlist", credential, body)
            .await?;
        let set_id = val
            .pointer("/playlistEditResults/0/playlistEditResultData/setVideoId")
            .and_then(|v| v.as_str())
            .map(ToOwned::to_owned);
        Ok(set_id)
    }

    async fn remove_track_from_playlist(
        &self,
        credential: &str,
        ytm_playlist_id: &str,
        video_id: &str,
        set_video_id: Option<&str>,
    ) -> Result<(), AppError> {
        let body = serde_json::json!({
            "playlistId": ytm_playlist_id,
            "actions": [{
                "action": "ACTION_REMOVE_VIDEO",
                "removedVideoId": video_id,
                "setVideoId": set_video_id.unwrap_or_default()
            }],
            "context": { "client": { "clientName": "WEB_REMIX", "clientVersion": "1.20240101.01.00" } }
        });
        self.post_browse_or_action("browse/edit_playlist", credential, body)
            .await?;
        Ok(())
    }

    async fn fetch_playlists(&self, credential: &str) -> Result<Vec<RemoteYtmPlaylist>, AppError> {
        let body = serde_json::json!({
            "browseId": "FEmusic_liked_playlists",
            "context": { "client": { "clientName": "WEB_REMIX", "clientVersion": "1.20240101.01.00" } }
        });
        let val = self
            .post_browse_or_action("browse", credential, body)
            .await?;
        let mut cards = Vec::new();
        collect_renderers(&val, "musicTwoRowItemRenderer", &mut cards);

        let mut playlists = Vec::new();
        for card in cards {
            let browse_id = card
                .pointer("/navigationEndpoint/browseEndpoint/browseId")
                .and_then(|v| v.as_str())
                .unwrap_or_default();
            if browse_id.is_empty() || browse_id == "VLLM" || browse_id == "VLSE" {
                continue;
            }
            let ytm_playlist_id = browse_id
                .strip_prefix("VL")
                .unwrap_or(browse_id)
                .to_string();
            let name = card
                .pointer("/title/runs/0/text")
                .and_then(|v| v.as_str())
                .unwrap_or("YouTube Music Playlist")
                .to_string();

            // Fetch tracks inside this playlist
            let pl_body = serde_json::json!({
                "browseId": browse_id,
                "context": { "client": { "clientName": "WEB_REMIX", "clientVersion": "1.20240101.01.00" } }
            });
            let tracks = match self
                .post_browse_or_action("browse", credential, pl_body)
                .await
            {
                Ok(pl_val) => {
                    let mut rows = Vec::new();
                    collect_renderers(&pl_val, "musicResponsiveListItemRenderer", &mut rows);
                    rows.into_iter()
                        .filter_map(|row| {
                            let track = parse_responsive_track(row)?;
                            let set_video_id = row
                                .pointer("/playlistItemData/playlistSetVideoId")
                                .and_then(|v| v.as_str())
                                .map(ToOwned::to_owned);
                            Some(RemoteYtmTrack {
                                track,
                                set_video_id,
                            })
                        })
                        .collect()
                }
                Err(_) => Vec::new(),
            };

            playlists.push(RemoteYtmPlaylist {
                ytm_playlist_id,
                name,
                tracks,
            });
        }
        Ok(playlists)
    }

    fn set_active_auth(&self, auth_user: u32, page_id: Option<&str>) {
        if let Ok(mut guard) = self.active_auth.write() {
            *guard = (auth_user, page_id.map(ToOwned::to_owned));
        }
    }

    async fn fetch_account_channels(
        &self,
        credential: &str,
        active_auth_user: u32,
        active_page_id: Option<&str>,
    ) -> Vec<YtmAccountChannel> {
        let mut discovered = Vec::new();
        let mut seen = std::collections::HashSet::<(String, String, Option<String>)>::new();

        for auth_idx in 0..=3 {
            let body = serde_json::json!({
                "context": {
                    "client": {
                        "clientName": "WEB_REMIX",
                        "clientVersion": "1.20240101.01.00"
                    }
                }
            });
            let Ok(val) = self
                .post_browse_or_action_with_auth(
                    "account/account_menu",
                    credential,
                    body,
                    auth_idx,
                    None,
                )
                .await
            else {
                if auth_idx == 0 {
                    break;
                }
                continue;
            };

            let parsed = parse_account_channels_from_menu(&val, auth_idx);
            if parsed.is_empty() {
                if auth_idx > 0 {
                    break;
                }
                continue;
            }
            let mut added_any = false;
            for mut ch in parsed {
                let key = (
                    ch.email.clone(),
                    ch.account_name.clone(),
                    ch.page_id.clone(),
                );
                if seen.insert(key) {
                    ch.is_selected = ch.account_index == active_auth_user
                        && ch.page_id.as_deref() == active_page_id;
                    discovered.push(ch);
                    added_any = true;
                }
            }
            if !added_any && auth_idx > 0 {
                break;
            }
        }

        if !discovered.is_empty() && !discovered.iter().any(|c| c.is_selected) {
            discovered[0].is_selected = true;
        }
        discovered
    }
}

/// Abstracts `sync-status` event emission for Tauri & tests.
pub trait SyncEventSink: Send + Sync {
    fn emit_sync_status(&self, payload: SyncStatusPayload);
}

/// Hybrid Local + YouTube Music two-way sync engine.
pub struct SyncEngine {
    pool: SqlitePool,
    creds: Arc<dyn CredentialStore>,
    api: Arc<dyn YtmWriteApi>,
    sink: Arc<dyn SyncEventSink>,
}

impl SyncEngine {
    pub fn new(
        pool: SqlitePool,
        creds: Arc<dyn CredentialStore>,
        api: Arc<dyn YtmWriteApi>,
        sink: Arc<dyn SyncEventSink>,
    ) -> Self {
        Self {
            pool,
            creds,
            api,
            sink,
        }
    }

    fn emit(&self, state: &str, message: Option<String>) {
        self.sink.emit_sync_status(SyncStatusPayload {
            state: state.to_string(),
            message,
        });
    }

    fn handle_ytm_error(&self, err: AppError) -> Result<(), AppError> {
        match err {
            AppError::AuthExpired => {
                self.emit(
                    "warning",
                    Some("YouTube Music session expired — changes saved locally".to_string()),
                );
                Ok(())
            }
            other => Err(other),
        }
    }

    fn apply_stored_auth_context(&self) -> (u32, Option<String>) {
        let raw = self.creds.load_secret(YTM_AUTHUSER_KEY).ok().flatten();
        let (auth_user, page_id) = decode_auth_selection(raw.as_deref());
        self.api.set_active_auth(auth_user, page_id.as_deref());
        (auth_user, page_id)
    }

    /// Returns a snapshot of `(cookie_header, authuser, page_id)` currently persisted in keyring.
    pub fn stored_auth_snapshot(&self) -> (Option<String>, usize, Option<String>) {
        let cred = self.creds.load_secret(YTM_CREDENTIAL_KEY).ok().flatten();
        let raw = self.creds.load_secret(YTM_AUTHUSER_KEY).ok().flatten();
        let (auth_user, page_id) = decode_auth_selection(raw.as_deref());
        (cred, auth_user as usize, page_id)
    }

    /// Saves YTM credentials in OS keyring, merges local liked songs up to YTM,
    /// and reconciles remote liked songs/playlists without touching `source = 'local'` playlists.
    pub async fn connect_and_merge_likes(&self, credential: &str) -> Result<(), AppError> {
        self.creds.save_secret(YTM_CREDENTIAL_KEY, credential)?;
        self.apply_stored_auth_context();
        self.emit(
            "syncing",
            Some("Merging local likes with YouTube Music".to_string()),
        );
        self.reconcile_two_way().await
    }

    /// Removes stored YTM credentials while keeping all local likes/playlists intact.
    pub async fn disconnect(&self) -> Result<(), AppError> {
        self.creds.delete_secret(YTM_CREDENTIAL_KEY)?;
        let _ = self.creds.delete_secret(YTM_AUTHUSER_KEY);
        self.api.set_active_auth(0, None);
        self.emit("idle", None);
        Ok(())
    }

    /// Switches the active Google/YouTube Music brand channel or authuser slot and triggers sync.
    pub async fn select_account(
        &self,
        account_index: u32,
        page_id: Option<String>,
    ) -> Result<YtmAccountStatus, AppError> {
        let encoded = encode_auth_selection(account_index, page_id.as_deref());
        self.creds.save_secret(YTM_AUTHUSER_KEY, &encoded)?;
        self.api.set_active_auth(account_index, page_id.as_deref());
        let _ = self.reconcile_two_way().await;
        self.account_status().await
    }

    /// Returns whether a YTM credential is stored, discovered channels, and how many local changes await sync.
    pub async fn account_status(&self) -> Result<YtmAccountStatus, AppError> {
        let cred_opt = self.creds.load_secret(YTM_CREDENTIAL_KEY)?;
        let connected = cred_opt.is_some();
        let (active_auth_user, active_page_id) = self.apply_stored_auth_context();

        let pending_likes: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM liked_songs WHERE sync_status IN ('pending_push', 'pending_delete')",
        )
        .fetch_one(&self.pool)
        .await
        .unwrap_or(0);
        let pending_playlists: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM playlists WHERE sync_status IN ('pending_push', 'pending_delete')",
        )
        .fetch_one(&self.pool)
        .await
        .unwrap_or(0);

        let channels = match cred_opt.as_deref() {
            Some(cred) if extract_sapisid(cred).is_some() => {
                self.api
                    .fetch_account_channels(cred, active_auth_user, active_page_id.as_deref())
                    .await
            }
            _ => Vec::new(),
        };
        let active_channel = channels
            .iter()
            .find(|c| c.is_selected)
            .or_else(|| channels.first());

        Ok(YtmAccountStatus {
            connected,
            pending_sync_count: pending_likes + pending_playlists,
            account_name: active_channel.map(|c| c.account_name.clone()),
            account_email: active_channel
                .map(|c| c.email.clone())
                .filter(|s| !s.is_empty()),
            account_photo: active_channel
                .map(|c| c.account_photo.clone())
                .filter(|s| !s.is_empty()),
            active_auth_user,
            channels,
        })
    }

    /// Toggles liked status locally in SQLite and pushes to YTM if connected.
    /// If the YTM token is expired, marks `sync_status = 'pending_push'` and emits a
    /// non-blocking `"warning"` event.
    pub async fn toggle_like_song(
        &self,
        track: &TrackMetadata,
        liked: bool,
    ) -> Result<(), AppError> {
        if liked {
            sqlx::query(
                r#"
                INSERT INTO liked_songs (video_id, title, artist, album, duration_sec, thumbnail_url, sync_status)
                VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'local')
                ON CONFLICT(video_id) DO UPDATE SET
                    title = excluded.title,
                    artist = excluded.artist,
                    album = excluded.album,
                    duration_sec = excluded.duration_sec,
                    thumbnail_url = excluded.thumbnail_url
                "#,
            )
            .bind(&track.video_id)
            .bind(&track.title)
            .bind(&track.artist)
            .bind(&track.album)
            .bind(track.duration_sec as i64)
            .bind(&track.thumbnail_url)
            .execute(&self.pool)
            .await?;
        } else {
            sqlx::query("DELETE FROM liked_songs WHERE video_id = ?1")
                .bind(&track.video_id)
                .execute(&self.pool)
                .await?;
        }

        if let Some(cred) = self.creds.load_secret(YTM_CREDENTIAL_KEY)? {
            match self.api.push_like(&cred, &track.video_id, liked).await {
                Ok(()) => {
                    if liked {
                        sqlx::query(
                            "UPDATE liked_songs SET sync_status = 'synced' WHERE video_id = ?1",
                        )
                        .bind(&track.video_id)
                        .execute(&self.pool)
                        .await?;
                    }
                    self.emit("synced", None);
                }
                Err(AppError::AuthExpired) => {
                    if liked {
                        sqlx::query(
                            "UPDATE liked_songs SET sync_status = 'pending_push' WHERE video_id = ?1",
                        )
                        .bind(&track.video_id)
                        .execute(&self.pool)
                        .await?;
                    }
                    self.handle_ytm_error(AppError::AuthExpired)?;
                }
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }

    /// Creates either a `local` playlist or a `ytm` playlist (pushing to YTM if connected).
    pub async fn create_playlist(
        &self,
        name: &str,
        source: &str,
    ) -> Result<PlaylistSummary, AppError> {
        let mut ytm_id: Option<String> = None;
        let mut sync_status = if source == "ytm" {
            "pending_push".to_string()
        } else {
            "local".to_string()
        };

        if source == "ytm" {
            if let Some(cred) = self.creds.load_secret(YTM_CREDENTIAL_KEY)? {
                match self.api.create_playlist(&cred, name).await {
                    Ok(remote_id) => {
                        ytm_id = Some(remote_id);
                        sync_status = "synced".to_string();
                    }
                    Err(AppError::AuthExpired) => {
                        self.handle_ytm_error(AppError::AuthExpired)?;
                    }
                    Err(e) => return Err(e),
                }
            }
        }

        let res = sqlx::query(
            r#"
            INSERT INTO playlists (name, source, ytm_playlist_id, sync_status)
            VALUES (?1, ?2, ?3, ?4)
            "#,
        )
        .bind(name)
        .bind(source)
        .bind(&ytm_id)
        .bind(&sync_status)
        .execute(&self.pool)
        .await?;

        Ok(PlaylistSummary {
            id: res.last_insert_rowid(),
            name: name.to_string(),
            source: source.to_string(),
            ytm_playlist_id: ytm_id,
            sync_status,
            track_count: 0,
        })
    }

    /// Renames a local or YTM playlist.
    pub async fn rename_playlist(&self, playlist_id: i64, new_name: &str) -> Result<(), AppError> {
        let row = sqlx::query("SELECT source, ytm_playlist_id FROM playlists WHERE id = ?1")
            .bind(playlist_id)
            .fetch_optional(&self.pool)
            .await?
            .ok_or_else(|| AppError::NotFound(format!("playlist {playlist_id}")))?;

        let source: String = row.try_get("source")?;
        let ytm_id: Option<String> = row.try_get("ytm_playlist_id")?;

        let mut new_sync_status = if source == "ytm" {
            "pending_push"
        } else {
            "local"
        };
        if source == "ytm" {
            if let (Some(cred), Some(remote_id)) = (
                self.creds.load_secret(YTM_CREDENTIAL_KEY)?,
                ytm_id.as_deref(),
            ) {
                match self.api.rename_playlist(&cred, remote_id, new_name).await {
                    Ok(()) => new_sync_status = "synced",
                    Err(AppError::AuthExpired) => {
                        self.handle_ytm_error(AppError::AuthExpired)?;
                    }
                    Err(e) => return Err(e),
                }
            }
        }

        sqlx::query("UPDATE playlists SET name = ?1, sync_status = ?2 WHERE id = ?3")
            .bind(new_name)
            .bind(new_sync_status)
            .bind(playlist_id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Deletes a local or YTM playlist (pushing deletion to YTM when applicable).
    pub async fn delete_playlist(&self, playlist_id: i64) -> Result<(), AppError> {
        let row = sqlx::query("SELECT source, ytm_playlist_id FROM playlists WHERE id = ?1")
            .bind(playlist_id)
            .fetch_optional(&self.pool)
            .await?
            .ok_or_else(|| AppError::NotFound(format!("playlist {playlist_id}")))?;

        let source: String = row.try_get("source")?;
        let ytm_id: Option<String> = row.try_get("ytm_playlist_id")?;

        if source == "ytm" {
            if let (Some(cred), Some(remote_id)) = (
                self.creds.load_secret(YTM_CREDENTIAL_KEY)?,
                ytm_id.as_deref(),
            ) {
                match self.api.delete_playlist(&cred, remote_id).await {
                    Ok(()) => {}
                    Err(AppError::AuthExpired) => {
                        self.handle_ytm_error(AppError::AuthExpired)?;
                    }
                    Err(e) => return Err(e),
                }
            }
        }

        sqlx::query("DELETE FROM playlists WHERE id = ?1")
            .bind(playlist_id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Adds a track to a playlist and records `set_video_id` for YTM playlists.
    pub async fn add_track_to_playlist(
        &self,
        playlist_id: i64,
        track: &TrackMetadata,
    ) -> Result<(), AppError> {
        let row = sqlx::query("SELECT source, ytm_playlist_id FROM playlists WHERE id = ?1")
            .bind(playlist_id)
            .fetch_optional(&self.pool)
            .await?
            .ok_or_else(|| AppError::NotFound(format!("playlist {playlist_id}")))?;

        let source: String = row.try_get("source")?;
        let ytm_id: Option<String> = row.try_get("ytm_playlist_id")?;

        let next_pos: i64 = sqlx::query_scalar(
            "SELECT COALESCE(MAX(position), -1) + 1 FROM playlist_tracks WHERE playlist_id = ?1",
        )
        .bind(playlist_id)
        .fetch_one(&self.pool)
        .await?;

        let mut set_video_id: Option<String> = None;
        let mut sync_status = if source == "ytm" {
            "pending_push"
        } else {
            "local"
        };

        if source == "ytm" {
            if let (Some(cred), Some(remote_id)) = (
                self.creds.load_secret(YTM_CREDENTIAL_KEY)?,
                ytm_id.as_deref(),
            ) {
                match self
                    .api
                    .add_track_to_playlist(&cred, remote_id, &track.video_id)
                    .await
                {
                    Ok(sid) => {
                        set_video_id = sid;
                        sync_status = "synced";
                    }
                    Err(AppError::AuthExpired) => {
                        self.handle_ytm_error(AppError::AuthExpired)?;
                    }
                    Err(e) => return Err(e),
                }
            }
        }

        sqlx::query(
            r#"
            INSERT INTO playlist_tracks (
                playlist_id, video_id, title, artist, album, duration_sec,
                thumbnail_url, position, set_video_id, sync_status
            )
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
            ON CONFLICT(playlist_id, video_id) DO UPDATE SET
                set_video_id = COALESCE(excluded.set_video_id, playlist_tracks.set_video_id),
                sync_status = excluded.sync_status
            "#,
        )
        .bind(playlist_id)
        .bind(&track.video_id)
        .bind(&track.title)
        .bind(&track.artist)
        .bind(&track.album)
        .bind(track.duration_sec as i64)
        .bind(&track.thumbnail_url)
        .bind(next_pos)
        .bind(set_video_id)
        .bind(sync_status)
        .execute(&self.pool)
        .await?;

        Ok(())
    }

    /// Removes a track from a playlist, passing stored `set_video_id` to YTM when synced.
    pub async fn remove_track_from_playlist(
        &self,
        playlist_id: i64,
        video_id: &str,
    ) -> Result<(), AppError> {
        let p_row = sqlx::query("SELECT source, ytm_playlist_id FROM playlists WHERE id = ?1")
            .bind(playlist_id)
            .fetch_optional(&self.pool)
            .await?
            .ok_or_else(|| AppError::NotFound(format!("playlist {playlist_id}")))?;

        let source: String = p_row.try_get("source")?;
        let ytm_id: Option<String> = p_row.try_get("ytm_playlist_id")?;

        let set_video_id: Option<String> = sqlx::query_scalar(
            "SELECT set_video_id FROM playlist_tracks WHERE playlist_id = ?1 AND video_id = ?2",
        )
        .bind(playlist_id)
        .bind(video_id)
        .fetch_optional(&self.pool)
        .await?
        .flatten();

        if source == "ytm" {
            if let (Some(cred), Some(remote_id)) = (
                self.creds.load_secret(YTM_CREDENTIAL_KEY)?,
                ytm_id.as_deref(),
            ) {
                match self
                    .api
                    .remove_track_from_playlist(&cred, remote_id, video_id, set_video_id.as_deref())
                    .await
                {
                    Ok(()) => {}
                    Err(AppError::AuthExpired) => {
                        self.handle_ytm_error(AppError::AuthExpired)?;
                    }
                    Err(e) => return Err(e),
                }
            }
        }

        sqlx::query("DELETE FROM playlist_tracks WHERE playlist_id = ?1 AND video_id = ?2")
            .bind(playlist_id)
            .bind(video_id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Pushes all pending local likes & YTM playlist mutations first, then pulls remote YTM state.
    /// Local playlists (`source = 'local'`) are never pushed or overwritten.
    pub async fn reconcile_two_way(&self) -> Result<(), AppError> {
        self.apply_stored_auth_context();
        let Some(cred) = self.creds.load_secret(YTM_CREDENTIAL_KEY)? else {
            self.emit("idle", None);
            return Ok(());
        };

        // 1. Flush pending likes up to YTM.
        let pending_likes = sqlx::query(
            "SELECT video_id FROM liked_songs WHERE sync_status IN ('local', 'pending_push')",
        )
        .fetch_all(&self.pool)
        .await?;

        for row in pending_likes {
            let video_id: String = row.try_get("video_id")?;
            match self.api.push_like(&cred, &video_id, true).await {
                Ok(()) => {
                    sqlx::query(
                        "UPDATE liked_songs SET sync_status = 'synced' WHERE video_id = ?1",
                    )
                    .bind(&video_id)
                    .execute(&self.pool)
                    .await?;
                }
                Err(AppError::AuthExpired) => {
                    self.handle_ytm_error(AppError::AuthExpired)?;
                    return Ok(());
                }
                Err(e) => return Err(e),
            }
        }

        // 2. Flush pending YTM playlists & tracks before pulling remote state.
        let pending_playlists = sqlx::query(
            "SELECT id, name, ytm_playlist_id FROM playlists WHERE source = 'ytm' AND sync_status = 'pending_push'",
        )
        .fetch_all(&self.pool)
        .await?;

        for row in pending_playlists {
            let pid: i64 = row.try_get("id")?;
            let name: String = row.try_get("name")?;
            let ytm_id: Option<String> = row.try_get("ytm_playlist_id")?;
            let remote_id = match ytm_id {
                Some(existing) => {
                    self.api.rename_playlist(&cred, &existing, &name).await?;
                    existing
                }
                None => self.api.create_playlist(&cred, &name).await?,
            };
            sqlx::query(
                "UPDATE playlists SET ytm_playlist_id = ?1, sync_status = 'synced', last_synced_at = CURRENT_TIMESTAMP WHERE id = ?2",
            )
            .bind(&remote_id)
            .bind(pid)
            .execute(&self.pool)
            .await?;
        }

        // 3. Pull remote liked songs.
        let remote_likes = match self.api.fetch_liked_songs(&cred).await {
            Ok(list) => list,
            Err(AppError::AuthExpired) => {
                self.handle_ytm_error(AppError::AuthExpired)?;
                return Ok(());
            }
            Err(e) => return Err(e),
        };
        for track in remote_likes {
            sqlx::query(
                r#"
                INSERT INTO liked_songs (video_id, title, artist, album, duration_sec, thumbnail_url, sync_status)
                VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'synced')
                ON CONFLICT(video_id) DO UPDATE SET sync_status = 'synced'
                "#,
            )
            .bind(&track.video_id)
            .bind(&track.title)
            .bind(&track.artist)
            .bind(&track.album)
            .bind(track.duration_sec as i64)
            .bind(&track.thumbnail_url)
            .execute(&self.pool)
            .await?;
        }

        // 4. Pull remote YTM playlists (leaving `source = 'local'` untouched).
        let remote_playlists = match self.api.fetch_playlists(&cred).await {
            Ok(list) => list,
            Err(AppError::AuthExpired) => {
                self.handle_ytm_error(AppError::AuthExpired)?;
                return Ok(());
            }
            Err(e) => return Err(e),
        };
        for remote in remote_playlists {
            sqlx::query(
                r#"
                INSERT INTO playlists (name, source, ytm_playlist_id, sync_status, last_synced_at)
                VALUES (?1, 'ytm', ?2, 'synced', CURRENT_TIMESTAMP)
                ON CONFLICT(ytm_playlist_id) DO UPDATE SET
                    name = excluded.name,
                    sync_status = 'synced',
                    last_synced_at = CURRENT_TIMESTAMP
                "#,
            )
            .bind(&remote.name)
            .bind(&remote.ytm_playlist_id)
            .execute(&self.pool)
            .await?;

            if let Some(pid) =
                sqlx::query_scalar::<_, i64>("SELECT id FROM playlists WHERE ytm_playlist_id = ?1")
                    .bind(&remote.ytm_playlist_id)
                    .fetch_optional(&self.pool)
                    .await?
            {
                sqlx::query(
                    "DELETE FROM playlist_tracks WHERE playlist_id = ?1 AND sync_status = 'synced'",
                )
                .bind(pid)
                .execute(&self.pool)
                .await?;

                for (pos, rt) in remote.tracks.iter().enumerate() {
                    sqlx::query(
                        r#"
                        INSERT INTO playlist_tracks (
                            playlist_id, video_id, title, artist, album, duration_sec,
                            thumbnail_url, position, set_video_id, sync_status
                        )
                        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 'synced')
                        ON CONFLICT(playlist_id, video_id) DO UPDATE SET
                            title = excluded.title,
                            artist = excluded.artist,
                            album = excluded.album,
                            duration_sec = excluded.duration_sec,
                            thumbnail_url = excluded.thumbnail_url,
                            position = excluded.position,
                            set_video_id = COALESCE(excluded.set_video_id, playlist_tracks.set_video_id),
                            sync_status = 'synced'
                        "#,
                    )
                    .bind(pid)
                    .bind(&rt.track.video_id)
                    .bind(&rt.track.title)
                    .bind(&rt.track.artist)
                    .bind(&rt.track.album)
                    .bind(rt.track.duration_sec as i64)
                    .bind(&rt.track.thumbnail_url)
                    .bind(pos as i64)
                    .bind(&rt.set_video_id)
                    .execute(&self.pool)
                    .await?;
                }
            }
        }

        self.emit("synced", None);
        Ok(())
    }

    /// Lists tracks in a playlist ordered by `position ASC`.
    pub async fn get_playlist_tracks(
        &self,
        playlist_id: i64,
    ) -> Result<Vec<TrackMetadata>, AppError> {
        let rows = sqlx::query(
            r#"
            SELECT video_id, title, artist, album, duration_sec, thumbnail_url
            FROM playlist_tracks
            WHERE playlist_id = ?1
            ORDER BY position ASC
            "#,
        )
        .bind(playlist_id)
        .fetch_all(&self.pool)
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

    /// Lists all playlists (`local` and `ytm`) with track counts.
    pub async fn list_playlists(&self) -> Result<Vec<PlaylistSummary>, AppError> {
        let rows = sqlx::query(
            r#"
            SELECT p.id, p.name, p.source, p.ytm_playlist_id, p.sync_status,
                   COUNT(pt.video_id) AS track_count
            FROM playlists p
            LEFT JOIN playlist_tracks pt ON pt.playlist_id = p.id
            GROUP BY p.id
            ORDER BY p.source ASC, p.created_at ASC
            "#,
        )
        .fetch_all(&self.pool)
        .await?;

        let mut out = Vec::with_capacity(rows.len());
        for r in rows {
            out.push(PlaylistSummary {
                id: r.try_get("id")?,
                name: r.try_get("name")?,
                source: r.try_get("source")?,
                ytm_playlist_id: r.try_get("ytm_playlist_id")?,
                sync_status: r.try_get("sync_status")?,
                track_count: r.try_get("track_count")?,
            });
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::sqlite::init_db;
    use std::collections::HashMap;
    use std::sync::Mutex;
    use tempfile::tempdir;

    #[derive(Default)]
    struct InMemoryCreds {
        map: Mutex<HashMap<String, String>>,
    }

    impl CredentialStore for InMemoryCreds {
        fn save_secret(&self, key: &str, value: &str) -> Result<(), AppError> {
            self.map
                .lock()
                .unwrap()
                .insert(key.to_string(), value.to_string());
            Ok(())
        }
        fn load_secret(&self, key: &str) -> Result<Option<String>, AppError> {
            Ok(self.map.lock().unwrap().get(key).cloned())
        }
        fn delete_secret(&self, key: &str) -> Result<(), AppError> {
            self.map.lock().unwrap().remove(key);
            Ok(())
        }
    }

    #[derive(Default)]
    struct RecordingSink {
        events: Mutex<Vec<SyncStatusPayload>>,
    }

    impl SyncEventSink for RecordingSink {
        fn emit_sync_status(&self, payload: SyncStatusPayload) {
            self.events.lock().unwrap().push(payload);
        }
    }

    struct MockYtmApi {
        fail_auth: bool,
        pushed_likes: Mutex<Vec<String>>,
        ops: Mutex<Vec<String>>,
    }

    impl MockYtmApi {
        fn ok() -> Self {
            Self {
                fail_auth: false,
                pushed_likes: Mutex::new(Vec::new()),
                ops: Mutex::new(Vec::new()),
            }
        }

        fn expired() -> Self {
            Self {
                fail_auth: true,
                pushed_likes: Mutex::new(Vec::new()),
                ops: Mutex::new(Vec::new()),
            }
        }
    }

    #[async_trait]
    impl YtmWriteApi for MockYtmApi {
        async fn push_like(
            &self,
            _cred: &str,
            video_id: &str,
            liked: bool,
        ) -> Result<(), AppError> {
            if self.fail_auth {
                return Err(AppError::AuthExpired);
            }
            if liked {
                self.pushed_likes.lock().unwrap().push(video_id.to_string());
            }
            Ok(())
        }

        async fn fetch_liked_songs(&self, _cred: &str) -> Result<Vec<TrackMetadata>, AppError> {
            if self.fail_auth {
                return Err(AppError::AuthExpired);
            }
            Ok(vec![])
        }

        async fn create_playlist(&self, _cred: &str, title: &str) -> Result<String, AppError> {
            if self.fail_auth {
                return Err(AppError::AuthExpired);
            }
            self.ops.lock().unwrap().push(format!("create:{title}"));
            Ok("VL_MOCK_1".to_string())
        }

        async fn rename_playlist(
            &self,
            _cred: &str,
            id: &str,
            new_title: &str,
        ) -> Result<(), AppError> {
            if self.fail_auth {
                return Err(AppError::AuthExpired);
            }
            self.ops
                .lock()
                .unwrap()
                .push(format!("rename:{id}:{new_title}"));
            Ok(())
        }

        async fn delete_playlist(&self, _cred: &str, id: &str) -> Result<(), AppError> {
            if self.fail_auth {
                return Err(AppError::AuthExpired);
            }
            self.ops.lock().unwrap().push(format!("delete:{id}"));
            Ok(())
        }

        async fn add_track_to_playlist(
            &self,
            _cred: &str,
            id: &str,
            video_id: &str,
        ) -> Result<Option<String>, AppError> {
            if self.fail_auth {
                return Err(AppError::AuthExpired);
            }
            self.ops
                .lock()
                .unwrap()
                .push(format!("add:{id}:{video_id}"));
            Ok(Some(format!("SET_{video_id}")))
        }

        async fn remove_track_from_playlist(
            &self,
            _cred: &str,
            id: &str,
            video_id: &str,
            set_video_id: Option<&str>,
        ) -> Result<(), AppError> {
            if self.fail_auth {
                return Err(AppError::AuthExpired);
            }
            self.ops.lock().unwrap().push(format!(
                "remove:{id}:{video_id}:{}",
                set_video_id.unwrap_or("")
            ));
            Ok(())
        }

        async fn fetch_playlists(&self, _cred: &str) -> Result<Vec<RemoteYtmPlaylist>, AppError> {
            if self.fail_auth {
                return Err(AppError::AuthExpired);
            }
            self.ops.lock().unwrap().push("fetch_playlists".to_string());
            Ok(vec![])
        }
    }

    fn track(id: &str) -> TrackMetadata {
        TrackMetadata {
            video_id: id.to_string(),
            title: format!("Song {id}"),
            artist: "Artist".to_string(),
            album: None,
            duration_sec: 180,
            thumbnail_url: String::new(),
        }
    }

    #[tokio::test]
    async fn login_merges_existing_local_likes_to_ytm_and_keeps_local_playlists_separate() {
        let dir = tempdir().unwrap();
        let pool = init_db(&dir.path().join("sync1.db")).await.unwrap();
        let creds = Arc::new(InMemoryCreds::default());
        let api = Arc::new(MockYtmApi::ok());
        let sink = Arc::new(RecordingSink::default());
        let engine = SyncEngine::new(pool.clone(), creds, api.clone(), sink);

        engine.toggle_like_song(&track("l1"), true).await.unwrap();
        engine.toggle_like_song(&track("l2"), true).await.unwrap();
        let local_pl = engine
            .create_playlist("My Local Mix", "local")
            .await
            .unwrap();
        assert_eq!(local_pl.source, "local");

        engine.connect_and_merge_likes("COOKIE=123").await.unwrap();

        let pushed = api.pushed_likes.lock().unwrap().clone();
        assert!(pushed.contains(&"l1".to_string()));
        assert!(pushed.contains(&"l2".to_string()));

        let statuses: Vec<String> =
            sqlx::query_scalar("SELECT sync_status FROM liked_songs ORDER BY video_id")
                .fetch_all(&pool)
                .await
                .unwrap();
        assert_eq!(statuses, vec!["synced", "synced"]);

        let pl_source: String = sqlx::query_scalar("SELECT source FROM playlists WHERE id = ?1")
            .bind(local_pl.id)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(pl_source, "local");
    }

    #[tokio::test]
    async fn expired_ytm_token_keeps_pending_push_and_emits_non_blocking_warning() {
        let dir = tempdir().unwrap();
        let pool = init_db(&dir.path().join("sync2.db")).await.unwrap();
        let creds = Arc::new(InMemoryCreds::default());
        creds.save_secret(YTM_CREDENTIAL_KEY, "EXPIRED").unwrap();
        let api = Arc::new(MockYtmApi::expired());
        let sink = Arc::new(RecordingSink::default());
        let engine = SyncEngine::new(pool.clone(), creds, api, sink.clone());

        engine
            .toggle_like_song(&track("v_pending"), true)
            .await
            .unwrap();

        let status: String =
            sqlx::query_scalar("SELECT sync_status FROM liked_songs WHERE video_id = 'v_pending'")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(status, "pending_push");

        let events = sink.events.lock().unwrap().clone();
        assert!(events.iter().any(|e| e.state == "warning"));
    }

    #[tokio::test]
    async fn full_ytm_playlist_crud_flushes_pending_before_remote_pull() {
        let dir = tempdir().unwrap();
        let pool = init_db(&dir.path().join("sync3.db")).await.unwrap();
        let creds = Arc::new(InMemoryCreds::default());
        creds.save_secret(YTM_CREDENTIAL_KEY, "VALID").unwrap();
        let api = Arc::new(MockYtmApi::ok());
        let sink = Arc::new(RecordingSink::default());
        let engine = SyncEngine::new(pool.clone(), creds, api.clone(), sink);

        let pl = engine.create_playlist("Initial YTM", "ytm").await.unwrap();
        engine.rename_playlist(pl.id, "Renamed YTM").await.unwrap();
        engine
            .add_track_to_playlist(pl.id, &track("t1"))
            .await
            .unwrap();
        engine
            .remove_track_from_playlist(pl.id, "t1")
            .await
            .unwrap();
        engine.reconcile_two_way().await.unwrap();
        engine.delete_playlist(pl.id).await.unwrap();

        let ops = api.ops.lock().unwrap().clone();
        assert!(ops.contains(&"create:Initial YTM".to_string()));
        assert!(ops.contains(&"rename:VL_MOCK_1:Renamed YTM".to_string()));
        assert!(ops.contains(&"add:VL_MOCK_1:t1".to_string()));
        assert!(ops.contains(&"remove:VL_MOCK_1:t1:SET_t1".to_string()));
        assert!(ops.contains(&"fetch_playlists".to_string()));
        assert!(ops.contains(&"delete:VL_MOCK_1".to_string()));
    }

    #[test]
    fn parse_account_channels_and_selection_encoding_extracts_brand_channels() {
        let menu = serde_json::json!({
            "actions": [{
                "openPopupAction": {
                    "popup": {
                        "multiPageMenuRenderer": {
                            "header": {
                                "activeAccountHeaderRenderer": {
                                    "accountName": { "runs": [{ "text": "Naufal Personal" }] },
                                    "email": { "runs": [{ "text": "naufal@example.com" }] },
                                    "channelHandle": { "runs": [{ "text": "@naufal" }] },
                                    "accountPhoto": { "thumbnails": [{ "url": "//yt3.ggpht.com/avatar.jpg" }] }
                                }
                            },
                            "sections": [{
                                "multiPageMenuSectionRenderer": {
                                    "items": [{
                                        "accountItemRenderer": {
                                            "accountName": { "simpleText": "Nocturne Studio" },
                                            "accountByline": { "simpleText": "@nocturne" },
                                            "isSelected": false,
                                            "serviceEndpoint": {
                                                "selectActiveIdentityEndpoint": {
                                                    "supportedTokens": [{
                                                        "pageIdToken": { "pageId": "10987654321" }
                                                    }]
                                                }
                                            }
                                        }
                                    }]
                                }
                            }]
                        }
                    }
                }
            }]
        });

        let channels = parse_account_channels_from_menu(&menu, 0);
        assert_eq!(channels.len(), 2);
        assert_eq!(channels[0].account_name, "Naufal Personal");
        assert_eq!(
            channels[0].account_photo,
            "https://yt3.ggpht.com/avatar.jpg"
        );
        assert_eq!(channels[1].account_name, "Nocturne Studio");
        assert_eq!(channels[1].page_id.as_deref(), Some("10987654321"));

        let encoded = encode_auth_selection(1, Some("10987654321"));
        assert_eq!(
            decode_auth_selection(Some(&encoded)),
            (1, Some("10987654321".to_string()))
        );
        assert_eq!(decode_auth_selection(Some("2")), (2, None));
    }
}
