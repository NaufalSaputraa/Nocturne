use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

use crate::models::AppError;

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct ScrobbleConfig {
    #[serde(default)]
    pub listenbrainz_enabled: bool,
    #[serde(default)]
    pub listenbrainz_url: String,
    #[serde(default)]
    pub listenbrainz_token: String,
    #[serde(default)]
    pub maloja_enabled: bool,
    #[serde(default)]
    pub maloja_url: String,
    #[serde(default)]
    pub maloja_key: String,
    #[serde(default)]
    pub lastfm_enabled: bool,
    #[serde(default)]
    pub lastfm_api_key: String,
    #[serde(default)]
    pub lastfm_api_secret: String,
    #[serde(default)]
    pub lastfm_session_key: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ScrobblePayload {
    pub title: String,
    pub artist: String,
    #[serde(default)]
    pub album: Option<String>,
    pub duration_sec: u64,
    #[serde(default)]
    pub played_at_unix: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct OutboxEntry {
    service: String,
    payload: ScrobblePayload,
}

/// Standard scrobble eligibility rule: track must be >= 30s and listened for
/// either >= 240s (4 minutes) or >= 50% of its total duration.
pub fn has_earned_scrobble(duration_sec: f64, listened_sec: f64) -> bool {
    if !duration_sec.is_finite() || !listened_sec.is_finite() || duration_sec < 30.0 {
        return false;
    }
    listened_sec >= 240.0 || listened_sec >= duration_sec * 0.5
}

/// Minimal pure-Rust RFC 1321 MD5 implementation for Last.fm / Libre.fm `api_sig` signing.
pub fn md5_hex(input: &[u8]) -> String {
    const S: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5,
        9, 14, 20, 5, 9, 14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10,
        15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    const K: [u32; 64] = [
        0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a, 0xa8304613,
        0xfd469501, 0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be, 0x6b901122, 0xfd987193,
        0xa679438e, 0x49b40821, 0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa, 0xd62f105d,
        0x02441453, 0xd8a1e681, 0xe7d3fbc8, 0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed,
        0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a, 0xfffa3942, 0x8771f681, 0x6d9d6122,
        0xfde5380c, 0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70, 0x289b7ec6, 0xeaa127fa,
        0xd4ef3085, 0x04881d05, 0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665, 0xf4292244,
        0x432aff97, 0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1,
        0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1, 0xf7537e82, 0xbd3af235, 0x2ad7d2bb,
        0xeb86d391,
    ];

    let bit_len = (input.len() as u64).wrapping_mul(8);
    let mut msg = input.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_le_bytes());

    let mut a0: u32 = 0x6745_2301;
    let mut b0: u32 = 0xefcd_ab89;
    let mut c0: u32 = 0x98ba_dcfe;
    let mut d0: u32 = 0x1032_5476;

    for chunk in msg.as_chunks::<64>().0 {
        let mut m = [0u32; 16];
        for (idx, word) in m.iter_mut().enumerate() {
            let off = idx * 4;
            *word =
                u32::from_le_bytes([chunk[off], chunk[off + 1], chunk[off + 2], chunk[off + 3]]);
        }
        let mut a = a0;
        let mut b = b0;
        let mut c = c0;
        let mut d = d0;

        for i in 0..64 {
            let (f, g) = match i {
                0..=15 => ((b & c) | ((!b) & d), i),
                16..=31 => ((d & b) | ((!d) & c), (5 * i + 1) % 16),
                32..=47 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | (!d)), (7 * i) % 16),
            };
            let temp = d;
            d = c;
            c = b;
            let sum = a.wrapping_add(f).wrapping_add(K[i]).wrapping_add(m[g]);
            b = b.wrapping_add(sum.rotate_left(S[i]));
            a = temp;
        }
        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    }

    let mut out = String::with_capacity(32);
    for word in [a0, b0, c0, d0] {
        for byte in word.to_le_bytes() {
            out.push_str(&format!("{byte:02x}"));
        }
    }
    out
}

pub fn build_lastfm_api_sig(params: &[(&str, &str)], api_secret: &str) -> String {
    let mut sorted = BTreeMap::new();
    for (k, v) in params {
        if *k != "format" {
            sorted.insert(*k, *v);
        }
    }
    let mut raw = String::new();
    for (k, v) in sorted {
        raw.push_str(k);
        raw.push_str(v);
    }
    raw.push_str(api_secret);
    md5_hex(raw.as_bytes())
}

fn outbox_path() -> PathBuf {
    std::env::temp_dir().join("nocturne_scrobble_outbox.json")
}

fn load_outbox() -> Vec<OutboxEntry> {
    let Ok(raw) = std::fs::read_to_string(outbox_path()) else {
        return Vec::new();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

fn save_outbox(entries: &[OutboxEntry]) {
    let capped = if entries.len() > 200 {
        &entries[entries.len() - 200..]
    } else {
        entries
    };
    if let Ok(json) = serde_json::to_string(capped) {
        let _ = std::fs::write(outbox_path(), json);
    }
}

fn scrobble_http() -> Result<reqwest::Client, AppError> {
    reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(8))
        .user_agent("Nocturne/1.0")
        .build()
        .map_err(|e| AppError::Other(format!("Scrobble client error: {e}")))
}

async fn send_listenbrainz(
    client: &reqwest::Client,
    config: &ScrobbleConfig,
    payload: &ScrobblePayload,
    now_playing: bool,
) -> Result<(), AppError> {
    let token = config.listenbrainz_token.trim();
    if token.is_empty() {
        return Ok(());
    }
    let base = if config.listenbrainz_url.trim().is_empty() {
        "https://api.listenbrainz.org"
    } else {
        config.listenbrainz_url.trim().trim_end_matches('/')
    };
    let mut track_meta = serde_json::json!({
        "artist_name": payload.artist,
        "track_name": payload.title,
    });
    if let Some(album) = payload.album.as_deref().filter(|a| !a.is_empty()) {
        track_meta["release_name"] = serde_json::Value::String(album.to_string());
    }
    if payload.duration_sec > 0 {
        track_meta["additional_info"] = serde_json::json!({
            "media_player": "Nocturne",
            "duration": payload.duration_sec,
        });
    }
    let entry = if now_playing {
        serde_json::json!({ "track_metadata": track_meta })
    } else {
        serde_json::json!({
            "listened_at": payload.played_at_unix.max(1),
            "track_metadata": track_meta
        })
    };
    let body = serde_json::json!({
        "listen_type": if now_playing { "playing_now" } else { "single" },
        "payload": [entry],
    });
    let resp = client
        .post(format!("{base}/1/submit-listens"))
        .header("Authorization", format!("Token {token}"))
        .json(&body)
        .send()
        .await?;
    if !resp.status().is_success() {
        return Err(AppError::Other(format!(
            "ListenBrainz error {}",
            resp.status()
        )));
    }
    Ok(())
}

async fn send_maloja(
    client: &reqwest::Client,
    config: &ScrobbleConfig,
    payload: &ScrobblePayload,
) -> Result<(), AppError> {
    let base = config.maloja_url.trim().trim_end_matches('/');
    let key = config.maloja_key.trim();
    if base.is_empty() || key.is_empty() {
        return Ok(());
    }
    let mut body = serde_json::json!({
        "key": key,
        "artist": payload.artist,
        "title": payload.title,
        "time": payload.played_at_unix.max(1),
    });
    if let Some(album) = payload.album.as_deref().filter(|a| !a.is_empty()) {
        body["album"] = serde_json::Value::String(album.to_string());
    }
    let resp = client
        .post(format!("{base}/apis/mlj_1/newscrobble"))
        .json(&body)
        .send()
        .await?;
    if !resp.status().is_success() {
        return Err(AppError::Other(format!("Maloja error {}", resp.status())));
    }
    Ok(())
}

async fn send_lastfm(
    client: &reqwest::Client,
    config: &ScrobbleConfig,
    payload: &ScrobblePayload,
    now_playing: bool,
) -> Result<(), AppError> {
    let api_key = config.lastfm_api_key.trim();
    let api_secret = config.lastfm_api_secret.trim();
    let sk = config.lastfm_session_key.trim();
    if api_key.is_empty() || api_secret.is_empty() || sk.is_empty() {
        return Ok(());
    }
    let method = if now_playing {
        "track.updateNowPlaying"
    } else {
        "track.scrobble"
    };
    let ts_str = payload.played_at_unix.max(1).to_string();
    let dur_str = payload.duration_sec.to_string();
    let mut pairs: Vec<(&str, &str)> = vec![
        ("api_key", api_key),
        ("artist", payload.artist.as_str()),
        ("method", method),
        ("sk", sk),
        ("track", payload.title.as_str()),
    ];
    if !now_playing {
        pairs.push(("timestamp", ts_str.as_str()));
    }
    if payload.duration_sec > 0 {
        pairs.push(("duration", dur_str.as_str()));
    }
    if let Some(album) = payload.album.as_deref().filter(|a| !a.is_empty()) {
        pairs.push(("album", album));
    }
    let sig = build_lastfm_api_sig(&pairs, api_secret);
    let mut form: BTreeMap<String, String> = pairs
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    form.insert("api_sig".to_string(), sig);
    form.insert("format".to_string(), "json".to_string());

    let resp = client
        .post("https://ws.audioscrobbler.com/2.0/")
        .form(&form)
        .send()
        .await?;
    if !resp.status().is_success() {
        return Err(AppError::Other(format!("Last.fm error {}", resp.status())));
    }
    Ok(())
}

pub async fn submit_now_playing(
    config: &ScrobbleConfig,
    payload: &ScrobblePayload,
) -> Result<(), AppError> {
    if !config.listenbrainz_enabled && !config.lastfm_enabled {
        return Ok(());
    }
    let client = scrobble_http()?;
    if config.listenbrainz_enabled {
        let _ = send_listenbrainz(&client, config, payload, true).await;
    }
    if config.lastfm_enabled {
        let _ = send_lastfm(&client, config, payload, true).await;
    }
    Ok(())
}

pub async fn submit_track_scrobble(
    config: &ScrobbleConfig,
    mut payload: ScrobblePayload,
) -> Result<usize, AppError> {
    if payload.played_at_unix <= 0 {
        payload.played_at_unix = chrono::Utc::now().timestamp();
    }
    let client = scrobble_http()?;
    let mut queued = load_outbox();
    let mut sent_count = 0usize;

    // 1. Flush any previously offline-queued scrobbles for active services
    let mut remaining = Vec::new();
    let mut flush_budget = 25usize;
    for entry in queued.drain(..) {
        if flush_budget == 0 {
            remaining.push(entry);
            continue;
        }
        let ok = match entry.service.as_str() {
            "listenbrainz" if config.listenbrainz_enabled => {
                send_listenbrainz(&client, config, &entry.payload, false)
                    .await
                    .is_ok()
            }
            "maloja" if config.maloja_enabled => {
                send_maloja(&client, config, &entry.payload).await.is_ok()
            }
            "lastfm" if config.lastfm_enabled => {
                send_lastfm(&client, config, &entry.payload, false)
                    .await
                    .is_ok()
            }
            _ => {
                remaining.push(entry);
                continue;
            }
        };
        if ok {
            sent_count += 1;
            flush_budget -= 1;
        } else {
            remaining.push(entry);
        }
    }

    // 2. Submit current scrobble and enqueue on failure
    if config.listenbrainz_enabled && !config.listenbrainz_token.trim().is_empty() {
        if send_listenbrainz(&client, config, &payload, false)
            .await
            .is_ok()
        {
            sent_count += 1;
        } else {
            remaining.push(OutboxEntry {
                service: "listenbrainz".to_string(),
                payload: payload.clone(),
            });
        }
    }
    if config.maloja_enabled
        && !config.maloja_url.trim().is_empty()
        && !config.maloja_key.trim().is_empty()
    {
        if send_maloja(&client, config, &payload).await.is_ok() {
            sent_count += 1;
        } else {
            remaining.push(OutboxEntry {
                service: "maloja".to_string(),
                payload: payload.clone(),
            });
        }
    }
    if config.lastfm_enabled
        && !config.lastfm_api_key.trim().is_empty()
        && !config.lastfm_api_secret.trim().is_empty()
        && !config.lastfm_session_key.trim().is_empty()
    {
        if send_lastfm(&client, config, &payload, false).await.is_ok() {
            sent_count += 1;
        } else {
            remaining.push(OutboxEntry {
                service: "lastfm".to_string(),
                payload,
            });
        }
    }

    save_outbox(&remaining);
    Ok(sent_count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn md5_hex_matches_rfc_1321_vectors() {
        assert_eq!(md5_hex(b""), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(md5_hex(b"abc"), "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(
            md5_hex(b"message digest"),
            "f96b697d7cb7938d525a2f31aaf161d0"
        );
    }

    #[test]
    fn has_earned_scrobble_enforces_30s_min_and_half_or_240s() {
        assert!(!has_earned_scrobble(25.0, 25.0));
        assert!(!has_earned_scrobble(200.0, 99.0));
        assert!(has_earned_scrobble(200.0, 100.0));
        assert!(has_earned_scrobble(600.0, 240.0));
    }
}
