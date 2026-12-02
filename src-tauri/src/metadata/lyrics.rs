use async_trait::async_trait;
use roxmltree::{Document, Node};
use rustypipe::client::RustyPipe;
use serde::Deserialize;
use sqlx::{Row, SqlitePool};

use crate::models::{AppError, LyricLine, LyricWord, LyricsPayload};

/// Abstraction over synced LRC lyrics provider (LRCLIB).
#[async_trait]
pub trait LrcProvider: Send + Sync {
    async fn fetch_lrc(
        &self,
        title: &str,
        artist: &str,
        duration_sec: u64,
    ) -> Result<Option<String>, AppError>;
}

/// Abstraction over plain/synced YouTube Music fallback lyrics provider.
#[async_trait]
pub trait YtmLyricsProvider: Send + Sync {
    async fn fetch_ytm_lyrics(&self, video_id: &str) -> Result<Option<Vec<LyricLine>>, AppError>;
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LrclibResponse {
    synced_lyrics: Option<String>,
    plain_lyrics: Option<String>,
    #[serde(default)]
    duration: Option<f64>,
}

const TITLE_NOISE_PHRASES: &[&str] = &[
    "m/v",
    "official video",
    "official audio",
    "lyric video",
    "lyrics video",
    "music video",
    "full album",
    "sped up",
    "8d audio",
    "bass boosted",
];

const TITLE_NOISE_TOKENS: &[&str] = &[
    "official",
    "lyric",
    "lyrics",
    "audio",
    "video",
    "mv",
    "visualizer",
    "hd",
    "4k",
    "hq",
    "remastered",
    "remaster",
    "karaoke",
    "instrumental",
];

fn contains_noise_keyword(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    if TITLE_NOISE_PHRASES.iter().any(|p| lower.contains(p)) {
        return true;
    }
    lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .any(|tok| TITLE_NOISE_TOKENS.contains(&tok))
}

/// Strips noisy YouTube suffixes such as `(Official Video)`, `[Lyrics]`, or `- Official Audio`
/// so LRCLIB and LyricsPlus queries match studio track names reliably.
pub fn clean_track_title(title: &str) -> String {
    let mut cleaned = title.trim().to_string();
    for (open, close) in [('(', ')'), ('[', ']')] {
        while let Some(start) = cleaned.rfind(open) {
            let Some(rel_end) = cleaned[start..].find(close) else {
                break;
            };
            let end = start + rel_end;
            let inner = &cleaned[start + 1..end];
            if contains_noise_keyword(inner) {
                cleaned.replace_range(start..=end, "");
                cleaned = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
            } else {
                break;
            }
        }
    }
    for sep in [" - ", " | ", " – "] {
        if let Some((head, tail)) = cleaned.rsplit_once(sep) {
            if contains_noise_keyword(tail) && !head.trim().is_empty() {
                cleaned = head.trim().to_string();
            }
        }
    }
    cleaned.trim().to_string()
}

/// Strips a redundant leading `"Artist - "` prefix from track titles commonly found on YouTube uploads.
pub fn strip_artist_prefix(title: &str, clean_artist: &str) -> String {
    let trimmed = title.trim();
    if clean_artist.trim().is_empty() {
        return trimmed.to_string();
    }
    for sep in [" - ", " – ", " — "] {
        if let Some((left, right)) = trimmed.split_once(sep) {
            if left.trim().eq_ignore_ascii_case(clean_artist.trim()) && !right.trim().is_empty() {
                return right.trim().to_string();
            }
        }
    }
    trimmed.to_string()
}

/// Normalizes YouTube Music artist strings (e.g. `"NIKI - Topic"`, `"A, B feat. C"`)
/// to the primary artist name for much higher LRCLIB match rates.
pub fn clean_artist_name(artist: &str) -> String {
    let mut s = artist.trim().to_string();
    if let Some(stripped) = s.strip_suffix(" - Topic") {
        s = stripped.trim().to_string();
    }
    for sep in [",", " feat.", " feat ", " ft.", " ft ", " & ", " x "] {
        if let Some(idx) = s.to_ascii_lowercase().find(sep) {
            let head = s[..idx].trim();
            if !head.is_empty() {
                s = head.to_string();
            }
        }
    }
    s
}

/// Live LRCLIB HTTP client (`https://lrclib.net/api/get`).
pub struct ReqwestLrcProvider {
    http: reqwest::Client,
}

impl ReqwestLrcProvider {
    pub fn new() -> Self {
        Self {
            http: reqwest::Client::builder()
                .user_agent("Nocturne/0.1.0 (https://github.com/nocturne)")
                .build()
                .unwrap_or_else(|_| reqwest::Client::new()),
        }
    }
}

impl Default for ReqwestLrcProvider {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl LrcProvider for ReqwestLrcProvider {
    async fn fetch_lrc(
        &self,
        title: &str,
        artist: &str,
        duration_sec: u64,
    ) -> Result<Option<String>, AppError> {
        let clean_artist = clean_artist_name(artist);
        let query_artist = if clean_artist.is_empty() {
            artist
        } else {
            clean_artist.as_str()
        };
        let stripped_title = strip_artist_prefix(title, query_artist);
        let clean_title = clean_track_title(&stripped_title);
        let query_title = if clean_title.is_empty() {
            title
        } else {
            clean_title.as_str()
        };

        let resp = self
            .http
            .get("https://lrclib.net/api/get")
            .query(&[
                ("track_name", query_title),
                ("artist_name", query_artist),
                ("duration", &duration_sec.to_string()),
            ])
            .send()
            .await?;

        if resp.status().is_success() {
            if let Ok(body) = resp.json::<LrclibResponse>().await {
                let duration_ok = match (duration_sec, body.duration) {
                    (d, Some(bd)) if d > 0 => (bd - d as f64).abs() <= 8.0,
                    _ => true,
                };
                if duration_ok {
                    if let Some(synced) = body.synced_lyrics.filter(|s| !s.trim().is_empty()) {
                        return Ok(Some(synced));
                    }
                }
                let _ = body.plain_lyrics;
            }
        }

        // Fallback 1: LRCLIB /api/search with track_name + primary artist.
        // Fallback 2: broad /api/search?q=<title> <artist> if artist metadata differs.
        for params in [
            vec![("track_name", query_title), ("artist_name", query_artist)],
            vec![("q", &format!("{query_title} {query_artist}"))],
        ] {
            let search_resp = self
                .http
                .get("https://lrclib.net/api/search")
                .query(&params)
                .send()
                .await?;
            if !search_resp.status().is_success() {
                continue;
            }
            let candidates: Vec<LrclibResponse> = search_resp.json().await.unwrap_or_default();
            let best = candidates
                .into_iter()
                .filter_map(|c| {
                    let synced = c.synced_lyrics.filter(|s| !s.trim().is_empty())?;
                    let dur = c.duration.unwrap_or(duration_sec as f64);
                    let diff = if duration_sec > 0 {
                        (dur - duration_sec as f64).abs()
                    } else {
                        0.0
                    };
                    if duration_sec > 0 && diff > 15.0 {
                        return None;
                    }
                    let tier = if diff <= 8.0 { 0u8 } else { 1u8 };
                    Some(((tier, (diff * 10.0) as u64), synced))
                })
                .min_by_key(|(rank, _)| *rank)
                .map(|(_, synced)| synced);
            if best.is_some() {
                return Ok(best);
            }
        }

        Ok(None)
    }
}

/// Live YouTube Music fallback lyrics provider backed by `rustypipe`.
pub struct RustypipeYtmLyricsProvider {
    client: RustyPipe,
}

impl RustypipeYtmLyricsProvider {
    pub fn new() -> Self {
        Self {
            client: RustyPipe::new(),
        }
    }

    pub fn with_client(client: RustyPipe) -> Self {
        Self { client }
    }
}

impl Default for RustypipeYtmLyricsProvider {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl YtmLyricsProvider for RustypipeYtmLyricsProvider {
    async fn fetch_ytm_lyrics(&self, video_id: &str) -> Result<Option<Vec<LyricLine>>, AppError> {
        let details = self
            .client
            .query()
            .music_details(video_id)
            .await
            .map_err(|e| AppError::Lyrics(format!("music_details failed: {e}")))?;

        let Some(lyrics_id) = details.lyrics_id else {
            return Ok(None);
        };
        let lyrics = self
            .client
            .query()
            .music_lyrics(lyrics_id)
            .await
            .map_err(|e| AppError::Lyrics(format!("music_lyrics failed: {e}")))?;

        let raw_lines: Vec<String> = lyrics
            .body
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(ToOwned::to_owned)
            .collect();
        if raw_lines.is_empty() {
            return Ok(None);
        }

        let dur_ms = (details.track.duration.unwrap_or(180) as u64).saturating_mul(1000);
        let step = (dur_ms / raw_lines.len() as u64).max(1);
        let lines = raw_lines
            .into_iter()
            .enumerate()
            .map(|(i, text)| {
                let start = (i as u64) * step;
                let end = ((i as u64 + 1) * step).min(dur_ms.max(start + step));
                LyricLine {
                    start_time_ms: start,
                    end_time_ms: end,
                    text,
                    words: None,
                    voice: None,
                    bg_text: None,
                    bg_words: None,
                }
            })
            .collect();

        Ok(Some(lines))
    }
}

fn parse_lrc_timestamp(tag: &str) -> Option<u64> {
    let mut parts = tag.split(':');
    let mins: u64 = parts.next()?.trim().parse().ok()?;
    let sec_part = parts.next()?.trim();
    let (secs, frac_ms) = if let Some((s, frac)) = sec_part.split_once('.') {
        let s: u64 = s.parse().ok()?;
        let frac_ms: u64 = match frac.len() {
            0 => 0,
            1 => frac.parse::<u64>().ok()? * 100,
            2 => frac.parse::<u64>().ok()? * 10,
            _ => frac[..3].parse::<u64>().ok()?,
        };
        (s, frac_ms)
    } else {
        (sec_part.parse::<u64>().ok()?, 0)
    };
    Some(mins * 60_000 + secs * 1_000 + frac_ms)
}

/// Parses Enhanced LRC inline `<mm:ss.xx>` word timestamps if present, returning
/// `(clean_text, Some(words))` or `(raw_text, None)`.
fn parse_enhanced_words(
    raw: &str,
    line_start_ms: u64,
    line_end_ms: u64,
) -> (String, Option<Vec<LyricWord>>) {
    if !raw.contains('<') {
        return (raw.to_string(), None);
    }

    let mut clean = String::with_capacity(raw.len());
    let mut segments: Vec<(u64, String)> = Vec::new();
    let mut current_ts = line_start_ms;
    let mut rest = raw;

    while let Some(open) = rest.find('<') {
        let before = &rest[..open];
        if !before.is_empty() {
            clean.push_str(before);
            segments.push((current_ts, before.to_string()));
        }
        let after_open = &rest[open + 1..];
        if let Some(close) = after_open.find('>') {
            let tag = &after_open[..close];
            if let Some(ts) = parse_lrc_timestamp(tag) {
                current_ts = ts;
                rest = &after_open[close + 1..];
                continue;
            }
        }
        clean.push('<');
        rest = after_open;
    }
    if !rest.is_empty() {
        clean.push_str(rest);
        segments.push((current_ts, rest.to_string()));
    }

    let trimmed_clean = clean.trim().to_string();
    if segments.is_empty() {
        return (trimmed_clean, None);
    }

    let mut words = Vec::with_capacity(segments.len());
    for i in 0..segments.len() {
        let (start, txt) = &segments[i];
        let end = if i + 1 < segments.len() {
            segments[i + 1].0.max(*start + 1)
        } else {
            line_end_ms.max(*start + 1)
        };
        words.push(LyricWord {
            start_time_ms: *start,
            end_time_ms: end,
            text: txt.clone(),
        });
    }
    (trimmed_clean, Some(words))
}

/// Parses an LRC string into `LyricLine` entries, computing `end_time_ms` from the
/// subsequent line's timestamp (or `duration_sec * 1000` for the final line).
pub fn parse_lrc(lrc: &str, duration_sec: u64) -> Vec<LyricLine> {
    let mut parsed: Vec<(u64, String)> = Vec::new();
    for raw_line in lrc.lines() {
        let mut rest = raw_line.trim();
        let mut timestamps = Vec::new();
        while rest.starts_with('[') {
            let Some(close_idx) = rest.find(']') else {
                break;
            };
            let tag = &rest[1..close_idx];
            if let Some(ms) = parse_lrc_timestamp(tag) {
                timestamps.push(ms);
                rest = rest[close_idx + 1..].trim_start();
            } else {
                break;
            }
        }
        let text = rest.trim().to_string();
        if !timestamps.is_empty() && !text.is_empty() {
            for ts in timestamps {
                parsed.push((ts, text.clone()));
            }
        }
    }

    parsed.sort_by_key(|(ts, _)| *ts);
    let total_ms = duration_sec.saturating_mul(1000);
    let mut out = Vec::with_capacity(parsed.len());
    for i in 0..parsed.len() {
        let (start_time_ms, raw_text) = parsed[i].clone();
        let end_time_ms = if i + 1 < parsed.len() {
            parsed[i + 1].0.max(start_time_ms)
        } else {
            total_ms.max(start_time_ms)
        };
        let (text, words) = parse_enhanced_words(&raw_text, start_time_ms, end_time_ms);
        out.push(LyricLine {
            start_time_ms,
            end_time_ms,
            text,
            words,
            voice: None,
            bg_text: None,
            bg_words: None,
        });
    }
    out
}

/// Persists a per-track manual lyric timing offset (`± ms`) into SQLite `lyric_offsets`.
pub async fn set_lyric_offset(
    pool: &SqlitePool,
    video_id: &str,
    offset_ms: i64,
) -> Result<(), AppError> {
    sqlx::query(
        r#"
        INSERT INTO lyric_offsets (video_id, offset_ms, updated_at)
        VALUES (?1, ?2, CURRENT_TIMESTAMP)
        ON CONFLICT(video_id) DO UPDATE SET
            offset_ms = excluded.offset_ms,
            updated_at = CURRENT_TIMESTAMP
        "#,
    )
    .bind(video_id)
    .bind(offset_ms)
    .execute(pool)
    .await?;
    Ok(())
}

async fn load_lyric_offset(pool: &SqlitePool, video_id: &str) -> Result<i64, AppError> {
    let row = sqlx::query("SELECT offset_ms FROM lyric_offsets WHERE video_id = ?1")
        .bind(video_id)
        .fetch_optional(pool)
        .await?;
    Ok(match row {
        Some(r) => r.try_get::<i64, _>("offset_ms")?,
        None => 0,
    })
}

/// Abstraction over word-by-word / syllable-synced lyrics providers (e.g. LyricsPlus).
#[async_trait]
pub trait WordSyncedProvider: Send + Sync {
    async fn fetch_word_synced(
        &self,
        title: &str,
        artist: &str,
        duration_sec: u64,
    ) -> Result<Option<Vec<LyricLine>>, AppError>;
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LyricsPlusSyllabus {
    time: u64,
    duration: Option<u64>,
    text: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LyricsPlusLine {
    time: u64,
    duration: Option<u64>,
    text: String,
    #[serde(default)]
    syllabus: Vec<LyricsPlusSyllabus>,
}

#[derive(Debug, Deserialize)]
struct LyricsPlusResponse {
    #[serde(default)]
    lyrics: Vec<LyricsPlusLine>,
}

/// Parses a LyricsPlus v2 JSON payload into `LyricLine` entries with `LyricWord` timings.
pub fn parse_lyricsplus_json(body: &str, duration_sec: u64) -> Option<Vec<LyricLine>> {
    let parsed: LyricsPlusResponse = serde_json::from_str(body).ok()?;
    let mut items: Vec<&LyricsPlusLine> = parsed
        .lyrics
        .iter()
        .filter(|item| !item.text.trim().is_empty())
        .collect();
    if items.is_empty() {
        return None;
    }
    items.sort_by_key(|item| item.time);

    let total_ms = duration_sec.saturating_mul(1000);
    let mut out = Vec::with_capacity(items.len());
    for (i, item) in items.iter().enumerate() {
        let text = item.text.trim().to_string();
        let start_time_ms = item.time;
        let next_start = items.get(i + 1).map(|next| next.time);
        let mut end_time_ms = item
            .duration
            .filter(|&d| d > 0)
            .map(|d| start_time_ms.saturating_add(d))
            .or(next_start)
            .unwrap_or_else(|| total_ms.max(start_time_ms + 2_500));

        if let Some(ns) = next_start {
            if ns >= start_time_ms
                && (end_time_ms > ns || (ns > end_time_ms && ns - end_time_ms <= 4_000))
            {
                end_time_ms = ns;
            }
        }
        if end_time_ms <= start_time_ms {
            end_time_ms = match next_start {
                Some(ns) if ns > start_time_ms => ns,
                _ => start_time_ms + 2_500,
            };
        }

        let words = if item.syllabus.is_empty() {
            None
        } else {
            let syllabus_is_relative = start_time_ms > 1_000
                && item
                    .syllabus
                    .first()
                    .map(|s| s.time < start_time_ms)
                    .unwrap_or(false);
            let abs_starts: Vec<u64> = item
                .syllabus
                .iter()
                .map(|s| {
                    if syllabus_is_relative {
                        start_time_ms.saturating_add(s.time)
                    } else {
                        s.time
                    }
                })
                .collect();

            let mut wvec = Vec::with_capacity(item.syllabus.len());
            for (wi, syl) in item.syllabus.iter().enumerate() {
                let w_start = abs_starts[wi];
                let next_w_start = abs_starts.get(wi + 1).copied();
                let mut w_end = syl
                    .duration
                    .filter(|&d| d > 0)
                    .map(|d| w_start.saturating_add(d))
                    .or(next_w_start)
                    .unwrap_or(end_time_ms);
                if let Some(nws) = next_w_start {
                    if nws > w_start && w_end > nws {
                        w_end = nws;
                    }
                }
                if end_time_ms > w_start && w_end > end_time_ms {
                    w_end = end_time_ms;
                }
                if w_end <= w_start {
                    w_end = w_start + 1;
                }
                wvec.push(LyricWord {
                    start_time_ms: w_start,
                    end_time_ms: w_end,
                    text: syl.text.clone(),
                });
            }
            Some(wvec)
        };

        out.push(LyricLine {
            start_time_ms,
            end_time_ms,
            text,
            words,
            voice: None,
            bg_text: None,
            bg_words: None,
        });
    }
    Some(out)
}

/// Multi-mirror LyricsPlus client (`lyricsplus.binimum.org` -> `atomix.one` -> `prjktla.my.id`).
pub struct LyricsPlusClient {
    http: reqwest::Client,
}

impl LyricsPlusClient {
    pub fn new() -> Self {
        Self {
            http: reqwest::Client::builder()
                .user_agent("Nocturne/0.1.0")
                .timeout(std::time::Duration::from_secs(4))
                .build()
                .unwrap_or_else(|_| reqwest::Client::new()),
        }
    }
}

impl Default for LyricsPlusClient {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl WordSyncedProvider for LyricsPlusClient {
    async fn fetch_word_synced(
        &self,
        title: &str,
        artist: &str,
        duration_sec: u64,
    ) -> Result<Option<Vec<LyricLine>>, AppError> {
        const MIRRORS: [&str; 3] = [
            "https://lyricsplus.binimum.org/v2/lyrics/get",
            "https://lyricsplus.atomix.one/v2/lyrics/get",
            "https://lyricsplus.prjktla.my.id/v2/lyrics/get",
        ];
        let clean_artist = clean_artist_name(artist);
        let query_artist = if clean_artist.is_empty() {
            artist
        } else {
            clean_artist.as_str()
        };
        let stripped_title = strip_artist_prefix(title, query_artist);
        let clean_title = clean_track_title(&stripped_title);
        let query_title = if clean_title.is_empty() {
            title
        } else {
            clean_title.as_str()
        };

        for base in MIRRORS {
            let Ok(resp) = self
                .http
                .get(base)
                .query(&[
                    ("title", query_title),
                    ("artist", query_artist),
                    ("duration", &duration_sec.to_string()),
                    ("source", "apple,lyricsplus,musixmatch,spotify"),
                ])
                .send()
                .await
            else {
                continue;
            };
            if !resp.status().is_success() {
                continue;
            }
            if let Ok(text) = resp.text().await {
                if let Some(lines) = parse_lyricsplus_json(&text, duration_sec) {
                    if duration_sec > 0 && lines.len() >= 2 {
                        let last_sec = lines.last().map(|l| l.end_time_ms / 1000).unwrap_or(0);
                        if last_sec > duration_sec + 15
                            || last_sec < duration_sec.saturating_sub(25)
                        {
                            continue;
                        }
                    }
                    return Ok(Some(lines));
                }
            }
        }
        Ok(None)
    }
}

/// Translates lyric lines via Google Translate public GTX endpoint.
pub async fn translate_lyric_lines(
    lines: &[String],
    target_lang: &str,
) -> Result<Vec<String>, AppError> {
    if lines.is_empty() {
        return Ok(Vec::new());
    }
    let joined = lines.join("\n");
    let client = reqwest::Client::builder()
        .user_agent("Nocturne/0.1.0")
        .timeout(std::time::Duration::from_secs(6))
        .build()
        .unwrap_or_else(|_| reqwest::Client::new());

    let mut resp = None;
    for attempt in 0..2 {
        let r = client
            .get("https://translate.googleapis.com/translate_a/single")
            .query(&[
                ("client", "gtx"),
                ("sl", "auto"),
                ("tl", target_lang),
                ("dt", "t"),
                ("q", &joined),
            ])
            .send()
            .await?;
        if r.status() == reqwest::StatusCode::TOO_MANY_REQUESTS && attempt == 0 {
            tokio::time::sleep(std::time::Duration::from_millis(800)).await;
            continue;
        }
        resp = Some(r);
        break;
    }
    let resp = resp.ok_or_else(|| AppError::Lyrics("Translation request failed".to_string()))?;

    if !resp.status().is_success() {
        return Err(AppError::Lyrics(format!(
            "Translation failed with HTTP {}",
            resp.status()
        )));
    }

    let json: serde_json::Value = resp.json().await?;
    let mut translated_full = String::new();
    if let Some(sentences) = json.get(0).and_then(|v| v.as_array()) {
        for seg in sentences {
            if let Some(part) = seg.get(0).and_then(|v| v.as_str()) {
                translated_full.push_str(part);
            }
        }
    }
    let out: Vec<String> = translated_full
        .split('\n')
        .map(|s| s.trim().to_string())
        .collect();
    Ok(out)
}

/// Offline Kanji + Hiragana/Katakana + Hangul romanizer.
/// Uses `kakasi` to convert Japanese Kanji to phonetic Hiragana before applying Hepburn rules.
pub fn romanize_text(input: &str) -> String {
    const INITIALS: [&str; 19] = [
        "g", "kk", "n", "d", "tt", "r", "m", "b", "pp", "s", "ss", "", "j", "jj", "ch", "k", "t",
        "p", "h",
    ];
    const MEDIALS: [&str; 21] = [
        "a", "ae", "ya", "yae", "eo", "e", "yeo", "ye", "o", "wa", "wae", "oe", "yo", "u", "wo",
        "we", "wi", "yu", "eu", "ui", "i",
    ];
    const FINALS: [&str; 28] = [
        "", "k", "k", "ks", "n", "nj", "nh", "t", "l", "lk", "lm", "lb", "ls", "lt", "lp", "lh",
        "m", "p", "ps", "t", "t", "ng", "t", "t", "k", "t", "p", "t",
    ];

    let has_kanji = input.chars().any(|c| {
        matches!(
            c as u32,
            0x3005 | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF
        )
    });

    let normalized_source = if has_kanji {
        // Pre-normalize common lyric pronoun/noun + particle phrases that unsegmented
        // single-Kanji lookup otherwise reads with on-yomi (e.g. 君 -> kun, 名 -> mei).
        let pre = input
            .replace("君の名は", "きみのなは")
            .replace("の名は", "のなは")
            .replace("君の", "きみの")
            .replace("君は", "きみは")
            .replace("君が", "きみが")
            .replace("君を", "きみを")
            .replace("君に", "きみに")
            .replace("君と", "きみと")
            .replace("君も", "きみも")
            .replace("僕の", "ぼくの")
            .replace("僕は", "ぼくは")
            .replace("僕が", "ぼくが")
            .replace("僕を", "ぼくを")
            .replace("私の", "わたしの")
            .replace("私は", "わたしは")
            .replace("私が", "わたしが")
            .replace("愛してる", "あいしてる")
            .replace("愛して", "あいして");
        kakasi::convert(&pre).hiragana
    } else {
        input.to_string()
    };

    let mut out = String::with_capacity(normalized_source.len() * 2);
    let chars: Vec<char> = normalized_source.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        let code = ch as u32;
        if (0xAC00..=0xD7A3).contains(&code) {
            let s_idx = (code - 0xAC00) as usize;
            let l = s_idx / (21 * 28);
            let v = (s_idx % (21 * 28)) / 28;
            let t = s_idx % 28;
            out.push_str(INITIALS[l]);
            out.push_str(MEDIALS[v]);
            out.push_str(FINALS[t]);
            i += 1;
            continue;
        }
        // Normalize Katakana (0x30A1..=0x30F6) to Hiragana (0x3041..=0x3096)
        let hira = if (0x30A1..=0x30F6).contains(&code) {
            char::from_u32(code - 0x60).unwrap_or(ch)
        } else {
            ch
        };
        if let Some(next_raw) = chars.get(i + 1).copied() {
            let next_hira = if (0x30A1..=0x30F6).contains(&(next_raw as u32)) {
                char::from_u32((next_raw as u32) - 0x60).unwrap_or(next_raw)
            } else {
                next_raw
            };
            if let Some(digraph) = kana_digraph_to_romaji(hira, next_hira) {
                out.push_str(digraph);
                i += 2;
                continue;
            }
        }
        if hira == 'ん' {
            out.push('n');
            if let Some(next_raw) = chars.get(i + 1).copied() {
                let next_hira = if (0x30A1..=0x30F6).contains(&(next_raw as u32)) {
                    char::from_u32((next_raw as u32) - 0x60).unwrap_or(next_raw)
                } else {
                    next_raw
                };
                if let Some(next_rom) = kana_to_romaji(next_hira, None) {
                    if matches!(
                        next_rom.as_bytes().first(),
                        Some(b'a' | b'i' | b'u' | b'e' | b'o' | b'y')
                    ) {
                        out.push('\'');
                    }
                }
            }
            i += 1;
            continue;
        }
        if let Some(rom) = kana_to_romaji(hira, chars.get(i + 1).copied()) {
            out.push_str(rom);
        } else {
            out.push(ch);
        }
        i += 1;
    }
    out
}

fn kana_digraph_to_romaji(first: char, second: char) -> Option<&'static str> {
    match (first, second) {
        ('き', 'ゃ') => Some("kya"),
        ('き', 'ゅ') => Some("kyu"),
        ('き', 'ょ') => Some("kyo"),
        ('ぎ', 'ゃ') => Some("gya"),
        ('ぎ', 'ゅ') => Some("gyu"),
        ('ぎ', 'ょ') => Some("gyo"),
        ('し', 'ゃ') => Some("sha"),
        ('し', 'ゅ') => Some("shu"),
        ('し', 'ょ') => Some("sho"),
        ('じ', 'ゃ') | ('ぢ', 'ゃ') => Some("ja"),
        ('じ', 'ゅ') | ('ぢ', 'ゅ') => Some("ju"),
        ('じ', 'ょ') | ('ぢ', 'ょ') => Some("jo"),
        ('ち', 'ゃ') => Some("cha"),
        ('ち', 'ゅ') => Some("chu"),
        ('ち', 'ょ') => Some("cho"),
        ('に', 'ゃ') => Some("nya"),
        ('に', 'ゅ') => Some("nyu"),
        ('に', 'ょ') => Some("nyo"),
        ('ひ', 'ゃ') => Some("hya"),
        ('ひ', 'ゅ') => Some("hyu"),
        ('ひ', 'ょ') => Some("hyo"),
        ('び', 'ゃ') => Some("bya"),
        ('び', 'ゅ') => Some("byu"),
        ('び', 'ょ') => Some("byo"),
        ('ぴ', 'ゃ') => Some("pya"),
        ('ぴ', 'ゅ') => Some("pyu"),
        ('ぴ', 'ょ') => Some("pyo"),
        ('み', 'ゃ') => Some("mya"),
        ('み', 'ゅ') => Some("myu"),
        ('み', 'ょ') => Some("myo"),
        ('り', 'ゃ') => Some("rya"),
        ('り', 'ゅ') => Some("ryu"),
        ('り', 'ょ') => Some("ryo"),
        ('ふ', 'ぁ') => Some("fa"),
        ('ふ', 'ぃ') => Some("fi"),
        ('ふ', 'ぇ') => Some("fe"),
        ('ふ', 'ぉ') => Some("fo"),
        _ => None,
    }
}

/// Romanizes a slice of lyric lines offline.
pub fn romanize_lyric_lines(lines: &[String]) -> Vec<String> {
    lines.iter().map(|l| romanize_text(l)).collect()
}

fn kana_to_romaji(ch: char, next: Option<char>) -> Option<&'static str> {
    if ch == 'っ' {
        if let Some(n) = next {
            let n_hira = if (0x30A1..=0x30F6).contains(&(n as u32)) {
                char::from_u32((n as u32) - 0x60).unwrap_or(n)
            } else {
                n
            };
            if let Some(next_rom) = kana_to_romaji(n_hira, None) {
                return match next_rom.as_bytes().first() {
                    Some(b'k') => Some("k"),
                    Some(b's') => Some("s"),
                    Some(b't') => Some("t"),
                    Some(b'p') => Some("p"),
                    Some(b'c') => Some("t"),
                    _ => Some(""),
                };
            }
        }
        return Some("");
    }
    match ch {
        'あ' | 'ぁ' => Some("a"),
        'い' | 'ぃ' => Some("i"),
        'う' | 'ぅ' => Some("u"),
        'え' | 'ぇ' => Some("e"),
        'お' | 'ぉ' => Some("o"),
        'か' => Some("ka"),
        'き' => Some("ki"),
        'く' => Some("ku"),
        'け' => Some("ke"),
        'こ' => Some("ko"),
        'が' => Some("ga"),
        'ぎ' => Some("gi"),
        'ぐ' => Some("gu"),
        'げ' => Some("ge"),
        'ご' => Some("go"),
        'さ' => Some("sa"),
        'し' => Some("shi"),
        'す' => Some("su"),
        'せ' => Some("se"),
        'そ' => Some("so"),
        'ざ' => Some("za"),
        'じ' => Some("ji"),
        'ず' => Some("zu"),
        'ぜ' => Some("ze"),
        'ぞ' => Some("zo"),
        'た' => Some("ta"),
        'ち' => Some("chi"),
        'つ' => Some("tsu"),
        'て' => Some("te"),
        'と' => Some("to"),
        'だ' => Some("da"),
        'ぢ' => Some("ji"),
        'づ' => Some("zu"),
        'で' => Some("de"),
        'ど' => Some("do"),
        'な' => Some("na"),
        'に' => Some("ni"),
        'ぬ' => Some("nu"),
        'ね' => Some("ne"),
        'の' => Some("no"),
        'は' => Some("ha"),
        'ひ' => Some("hi"),
        'ふ' => Some("fu"),
        'へ' => Some("he"),
        'ほ' => Some("ho"),
        'ば' => Some("ba"),
        'び' => Some("bi"),
        'ぶ' => Some("bu"),
        'べ' => Some("be"),
        'ぼ' => Some("bo"),
        'ぱ' => Some("pa"),
        'ぴ' => Some("pi"),
        'ぷ' => Some("pu"),
        'ぺ' => Some("pe"),
        'ぽ' => Some("po"),
        'ま' => Some("ma"),
        'み' => Some("mi"),
        'む' => Some("mu"),
        'め' => Some("me"),
        'も' => Some("mo"),
        'や' | 'ゃ' => Some("ya"),
        'ゆ' | 'ゅ' => Some("yu"),
        'よ' | 'ょ' => Some("yo"),
        'ら' => Some("ra"),
        'り' => Some("ri"),
        'る' => Some("ru"),
        'れ' => Some("re"),
        'ろ' => Some("ro"),
        'わ' | 'ゎ' => Some("wa"),
        'を' => Some("wo"),
        'ん' => Some("n"),
        'ー' => Some("-"),
        _ => None,
    }
}

/// Persists synced lyrics for a track into SQLite `lyrics_cache` for offline playback.
pub async fn save_cached_lyrics(
    pool: &SqlitePool,
    video_id: &str,
    source: &str,
    lines: &[LyricLine],
) -> Result<(), AppError> {
    let json = serde_json::to_string(lines)?;
    sqlx::query(
        r#"
        INSERT INTO lyrics_cache (video_id, source, lines_json, updated_at)
        VALUES (?1, ?2, ?3, CURRENT_TIMESTAMP)
        ON CONFLICT(video_id) DO UPDATE SET
            source = excluded.source,
            lines_json = excluded.lines_json,
            updated_at = CURRENT_TIMESTAMP
        "#,
    )
    .bind(video_id)
    .bind(source)
    .bind(json)
    .execute(pool)
    .await?;
    Ok(())
}

/// Loads cached synced lyrics from SQLite `lyrics_cache`, ignoring unsynced `"ytm"` fallback rows.
pub async fn load_cached_lyrics(
    pool: &SqlitePool,
    video_id: &str,
) -> Result<Option<(String, Vec<LyricLine>)>, AppError> {
    let row = sqlx::query(
        "SELECT source, lines_json FROM lyrics_cache WHERE video_id = ?1 AND source != 'ytm'",
    )
    .bind(video_id)
    .fetch_optional(pool)
    .await?;
    let Some(r) = row else {
        return Ok(None);
    };
    let source: String = r.try_get("source")?;
    let json: String = r.try_get("lines_json")?;
    let lines: Vec<LyricLine> = serde_json::from_str(&json).unwrap_or_default();
    if lines.is_empty() {
        Ok(None)
    } else {
        Ok(Some((source, lines)))
    }
}

const TTML_META_NS: &str = "http://www.w3.org/ns/ttml#metadata";

#[derive(Debug, Deserialize)]
struct BetterLyricsResponse {
    #[serde(default)]
    ttml: Option<String>,
}

fn attr_any<'a>(node: Node<'a, 'a>, ns: &str, local: &str) -> Option<&'a str> {
    node.attribute((ns, local)).or_else(|| {
        node.attributes()
            .find(|a| a.name() == local || a.name().ends_with(&format!(":{local}")))
            .map(|a| a.value())
    })
}

/// Parses TTML timestamps (`12.345s`, `MM:SS.xx`, `HH:MM:SS.xxx`) into milliseconds.
pub fn parse_ttml_clock(stamp: &str) -> Option<u64> {
    let trimmed = stamp.trim().trim_end_matches('s');
    if trimmed.is_empty() {
        return None;
    }
    let mut total_secs = 0.0_f64;
    for part in trimmed.split(':') {
        let val = part.parse::<f64>().ok()?;
        if !val.is_finite() || val < 0.0 {
            return None;
        }
        total_secs = total_secs * 60.0 + val;
    }
    Some((total_secs * 1000.0).round() as u64)
}

fn collect_ttml_words(parent: Node<'_, '_>) -> (Vec<LyricWord>, Vec<LyricWord>, String, String) {
    let mut main_words: Vec<LyricWord> = Vec::new();
    let mut bg_words: Vec<LyricWord> = Vec::new();
    let mut spoken_main = String::new();
    let mut spoken_bg = String::new();

    for child in parent.children() {
        if child.is_text() {
            let txt = child.text().unwrap_or_default();
            if let Some(last) = main_words.last_mut() {
                last.text.push_str(txt);
            } else {
                spoken_main.push_str(txt);
            }
            continue;
        }
        if !child.is_element() {
            continue;
        }
        let role = attr_any(child, TTML_META_NS, "role");
        if matches!(role, Some("x-translation") | Some("x-roman")) {
            continue;
        }
        if role == Some("x-bg") {
            let (nested_bg, _, nested_spoken, _) = collect_ttml_words(child);
            if !nested_bg.is_empty() {
                bg_words.extend(nested_bg);
            } else if !nested_spoken.trim().is_empty() {
                if !spoken_bg.is_empty() {
                    spoken_bg.push(' ');
                }
                spoken_bg.push_str(nested_spoken.trim());
            } else if let Some(begin) = child.attribute("begin").and_then(parse_ttml_clock) {
                let end = child
                    .attribute("end")
                    .and_then(parse_ttml_clock)
                    .unwrap_or(begin + 500)
                    .max(begin + 1);
                let txt: String = child
                    .descendants()
                    .filter(Node::is_text)
                    .filter_map(|n| n.text())
                    .collect();
                if !txt.trim().is_empty() {
                    bg_words.push(LyricWord {
                        start_time_ms: begin,
                        end_time_ms: end,
                        text: txt,
                    });
                }
            }
            continue;
        }

        if let Some(begin) = child.attribute("begin").and_then(parse_ttml_clock) {
            let end = child
                .attribute("end")
                .and_then(parse_ttml_clock)
                .unwrap_or(begin + 300)
                .max(begin + 1);
            let txt: String = child
                .children()
                .filter(Node::is_text)
                .filter_map(|n| n.text())
                .collect();
            if !txt.trim().is_empty() {
                main_words.push(LyricWord {
                    start_time_ms: begin,
                    end_time_ms: end,
                    text: txt,
                });
            }
        } else {
            let (nested_main, nested_bg, nested_sp_main, nested_sp_bg) = collect_ttml_words(child);
            main_words.extend(nested_main);
            bg_words.extend(nested_bg);
            if !nested_sp_main.trim().is_empty() {
                spoken_main.push_str(&nested_sp_main);
            }
            if !nested_sp_bg.trim().is_empty() {
                spoken_bg.push_str(&nested_sp_bg);
            }
        }
    }

    (main_words, bg_words, spoken_main, spoken_bg)
}

/// Parses TTML syllable/word-synced lyrics (Apple Music / BetterLyrics format), extracting
/// lead/counter duet voices (`ttm:agent`) and background vocal lanes (`ttm:role="x-bg"`).
pub fn parse_ttml_lyrics(xml: &str, duration_sec: u64) -> Option<Vec<LyricLine>> {
    let doc = Document::parse(xml).ok()?;
    let paragraphs: Vec<Node<'_, '_>> = doc
        .descendants()
        .filter(|n| n.is_element() && n.tag_name().name() == "p")
        .collect();
    if paragraphs.is_empty() {
        return None;
    }

    let lead_agent = paragraphs
        .iter()
        .find_map(|p| attr_any(*p, TTML_META_NS, "agent"))
        .map(ToOwned::to_owned);

    let mut lines: Vec<LyricLine> = Vec::with_capacity(paragraphs.len());
    for p in paragraphs {
        let (words, bg_words, spoken_main, spoken_bg) = collect_ttml_words(p);
        let text = if !words.is_empty() {
            words
                .iter()
                .map(|w| w.text.as_str())
                .collect::<String>()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
        } else {
            spoken_main.split_whitespace().collect::<Vec<_>>().join(" ")
        };
        let bg_text_str = if !bg_words.is_empty() {
            bg_words
                .iter()
                .map(|w| w.text.as_str())
                .collect::<String>()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
        } else {
            spoken_bg.split_whitespace().collect::<Vec<_>>().join(" ")
        };

        if text.is_empty() && bg_text_str.is_empty() {
            continue;
        }

        let Some(start_time_ms) = p
            .attribute("begin")
            .and_then(parse_ttml_clock)
            .or_else(|| words.first().map(|w| w.start_time_ms))
            .or_else(|| bg_words.first().map(|w| w.start_time_ms))
        else {
            continue;
        };

        let end_time_ms = p
            .attribute("end")
            .and_then(parse_ttml_clock)
            .or_else(|| words.last().map(|w| w.end_time_ms))
            .or_else(|| bg_words.last().map(|w| w.end_time_ms))
            .unwrap_or(start_time_ms + 2_500)
            .max(start_time_ms + 1);

        let voice = match (&lead_agent, attr_any(p, TTML_META_NS, "agent")) {
            (Some(lead), Some(agent)) if agent != lead => Some("counter".to_string()),
            (Some(_), Some(_)) => Some("lead".to_string()),
            _ => None,
        };

        lines.push(LyricLine {
            start_time_ms,
            end_time_ms,
            text,
            words: (!words.is_empty()).then_some(words),
            voice,
            bg_text: (!bg_text_str.is_empty()).then_some(bg_text_str),
            bg_words: (!bg_words.is_empty()).then_some(bg_words),
        });
    }

    if lines.is_empty() {
        return None;
    }

    lines.sort_by_key(|l| l.start_time_ms);
    let total_ms = duration_sec.saturating_mul(1000);
    for i in 0..lines.len() {
        if i + 1 < lines.len() {
            let next_start = lines[i + 1].start_time_ms;
            if next_start > lines[i].start_time_ms && lines[i].end_time_ms > next_start {
                lines[i].end_time_ms = next_start;
            }
        } else if total_ms > lines[i].start_time_ms && lines[i].end_time_ms < total_ms {
            lines[i].end_time_ms = lines[i].end_time_ms.max(lines[i].start_time_ms + 500);
        }
    }

    Some(lines)
}

/// Live BetterLyrics TTML client (`https://api.betterlyrics.org/getLyrics`).
pub struct BetterLyricsClient {
    http: reqwest::Client,
}

impl BetterLyricsClient {
    pub fn new() -> Self {
        Self {
            http: reqwest::Client::builder()
                .user_agent("Nocturne/0.1.0")
                .timeout(std::time::Duration::from_secs(4))
                .build()
                .unwrap_or_else(|_| reqwest::Client::new()),
        }
    }

    pub async fn fetch_ttml_lyrics(
        &self,
        title: &str,
        artist: &str,
        duration_sec: u64,
    ) -> Result<Option<Vec<LyricLine>>, AppError> {
        let clean_artist = clean_artist_name(artist);
        let query_artist = if clean_artist.is_empty() {
            artist
        } else {
            clean_artist.as_str()
        };
        let stripped_title = strip_artist_prefix(title, query_artist);
        let clean_title = clean_track_title(&stripped_title);
        let query_title = if clean_title.is_empty() {
            title
        } else {
            clean_title.as_str()
        };

        let mut params = vec![
            ("s", query_title.to_string()),
            ("a", query_artist.to_string()),
        ];
        if duration_sec > 0 {
            params.push(("d", duration_sec.to_string()));
        }

        let resp = self
            .http
            .get("https://api.betterlyrics.org/getLyrics")
            .query(&params)
            .send()
            .await?;

        if !resp.status().is_success() {
            return Ok(None);
        }
        let body = resp.text().await.unwrap_or_default();
        let trimmed = body.trim();
        if trimmed.is_empty() {
            return Ok(None);
        }
        let xml = if trimmed.starts_with('<') {
            trimmed.to_string()
        } else if let Ok(parsed) = serde_json::from_str::<BetterLyricsResponse>(trimmed) {
            match parsed.ttml {
                Some(t) if !t.trim().is_empty() => t,
                _ => return Ok(None),
            }
        } else {
            return Ok(None);
        };

        Ok(parse_ttml_lyrics(&xml, duration_sec))
    }
}

impl Default for BetterLyricsClient {
    fn default() -> Self {
        Self::new()
    }
}

fn is_stretched_shout(text: &str) -> bool {
    let mut has_upper = false;
    let mut has_lower = false;
    let mut prev: Option<char> = None;
    let mut run = 0usize;
    let mut longest = 0usize;
    for ch in text.chars().filter(|c| c.is_alphabetic()) {
        has_upper |= ch.is_uppercase();
        has_lower |= ch.is_lowercase();
        let folded = ch.to_lowercase().next().unwrap_or(ch);
        if prev == Some(folded) {
            run += 1;
        } else {
            prev = Some(folded);
            run = 1;
        }
        longest = longest.max(run);
    }
    has_upper && !has_lower && longest >= 3
}

/// Detects low-quality karaoke spam (e.g. repeated all-caps shouts across many lines).
pub fn is_low_quality_lyrics(lines: &[LyricLine]) -> bool {
    let total = lines.len();
    if total == 0 {
        return true;
    }
    let noisy = lines.iter().filter(|l| is_stretched_shout(&l.text)).count();
    noisy >= 3 && noisy.saturating_mul(6) >= total
}

/// Detects truncated lyric sheets that stop before 60% of the track's total duration.
pub fn is_truncated_lyrics(lines: &[LyricLine], duration_sec: u64) -> bool {
    if duration_sec < 45 {
        return false;
    }
    let Some(last_end_ms) = lines.last().map(|l| l.end_time_ms) else {
        return true;
    };
    let track_ms = duration_sec.saturating_mul(1000) as f64;
    (last_end_ms as f64) < track_ms * 0.6
}

/// Scores candidate lyrics sheets (Sonora `lyrics/mod.rs` ranking formula).
pub fn score_lyrics_candidate(lines: &[LyricLine], duration_sec: u64, source_trust: i64) -> i64 {
    if lines.is_empty() {
        return i64::MIN / 2;
    }
    let mut score = source_trust;
    let has_words = lines
        .iter()
        .any(|l| l.words.as_ref().is_some_and(|w| !w.is_empty()));
    let has_synced = lines.len() >= 2
        && lines
            .windows(2)
            .any(|w| w[1].start_time_ms > w[0].start_time_ms);
    let has_rich_lanes = lines
        .iter()
        .any(|l| l.bg_text.is_some() || l.voice.as_deref() == Some("counter"));

    if has_synced {
        score += 200;
    }
    if has_words {
        score += 400;
    }
    if has_rich_lanes {
        score += 60;
    }
    if duration_sec > 0 {
        let last_sec = lines.last().map(|l| l.end_time_ms / 1000).unwrap_or(0);
        let drift = last_sec.abs_diff(duration_sec);
        if drift <= 3 {
            score += 100 - (drift as i64) * 10;
        } else if drift > 15 {
            score -= 120;
        }
    }
    if is_truncated_lyrics(lines, duration_sec) {
        score -= 500;
    }
    if is_low_quality_lyrics(lines) {
        score -= 800;
    }
    score
}

#[allow(clippy::too_many_arguments)]
async fn fetch_best_auto_lyrics(
    pool: &SqlitePool,
    word_client: &impl WordSyncedProvider,
    lrc_client: &impl LrcProvider,
    ytm_lyrics: &impl YtmLyricsProvider,
    video_id: &str,
    title: &str,
    artist: &str,
    duration_sec: u64,
    offset_ms: i64,
) -> LyricsPayload {
    let better_client = BetterLyricsClient::new();
    let (better_res, word_res, lrc_res) = tokio::join!(
        better_client.fetch_ttml_lyrics(title, artist, duration_sec),
        word_client.fetch_word_synced(title, artist, duration_sec),
        lrc_client.fetch_lrc(title, artist, duration_sec)
    );

    let mut candidates: Vec<(&'static str, i64, Vec<LyricLine>)> = Vec::new();
    if let Ok(Some(lines)) = better_res {
        if !lines.is_empty() {
            let s = score_lyrics_candidate(&lines, duration_sec, 30);
            candidates.push(("betterlyrics", s, lines));
        }
    }
    if let Ok(Some(lines)) = word_res {
        if !lines.is_empty() {
            let s = score_lyrics_candidate(&lines, duration_sec, 25);
            candidates.push(("lyricsplus", s, lines));
        }
    }
    if let Ok(Some(raw)) = lrc_res {
        let lines = parse_lrc(&raw, duration_sec);
        if !lines.is_empty() {
            let s = score_lyrics_candidate(&lines, duration_sec, 10);
            candidates.push(("lrclib", s, lines));
        }
    }

    candidates.sort_by_key(|(_, score, _)| std::cmp::Reverse(*score));

    if let Some((source, _, lines)) = candidates.into_iter().next() {
        let _ = save_cached_lyrics(pool, video_id, source, &lines).await;
        return LyricsPayload {
            lines,
            source: source.to_string(),
            offset_ms,
        };
    }

    if let Ok(Some(lines)) = ytm_lyrics.fetch_ytm_lyrics(video_id).await {
        if !lines.is_empty() {
            // Do not cache unsynced YTM fallback lines so future synced lookups can retry.
            return LyricsPayload {
                lines,
                source: "ytm".to_string(),
                offset_ms,
            };
        }
    }

    LyricsPayload {
        lines: Vec::new(),
        source: "none".to_string(),
        offset_ms,
    }
}

/// Fetches word-synced lyrics (LyricsPlus) and LRCLIB concurrently, then falls back to YTM.
/// Uses SQLite `lyrics_cache` first so offline/replayed tracks display lyrics instantaneously.
#[allow(clippy::too_many_arguments)]
pub async fn get_synced_lyrics_auto(
    pool: &SqlitePool,
    word_client: &impl WordSyncedProvider,
    lrc_client: &impl LrcProvider,
    ytm_lyrics: &impl YtmLyricsProvider,
    video_id: &str,
    title: &str,
    artist: &str,
    duration_sec: u64,
) -> Result<LyricsPayload, AppError> {
    let offset_ms = load_lyric_offset(pool, video_id).await.unwrap_or(0);
    if let Ok(Some((source, lines))) = load_cached_lyrics(pool, video_id).await {
        return Ok(LyricsPayload {
            lines,
            source,
            offset_ms,
        });
    }

    Ok(fetch_best_auto_lyrics(
        pool,
        word_client,
        lrc_client,
        ytm_lyrics,
        video_id,
        title,
        artist,
        duration_sec,
        offset_ms,
    )
    .await)
}

/// Explicitly fetches lyrics from a specific provider (`"lyricsplus"`, `"lrclib"`, `"ytm"`, or `"auto"`)
/// bypassing the cache and updating `lyrics_cache` if non-empty (excluding unsynced `"ytm"`).
#[allow(clippy::too_many_arguments)]
pub async fn get_synced_lyrics_from_source(
    pool: &SqlitePool,
    word_client: &impl WordSyncedProvider,
    lrc_client: &impl LrcProvider,
    ytm_lyrics: &impl YtmLyricsProvider,
    video_id: &str,
    title: &str,
    artist: &str,
    duration_sec: u64,
    preferred_source: &str,
) -> Result<LyricsPayload, AppError> {
    let offset_ms = load_lyric_offset(pool, video_id).await.unwrap_or(0);
    let src = preferred_source.trim().to_ascii_lowercase();

    match src.as_str() {
        "betterlyrics" => {
            let better = BetterLyricsClient::new();
            if let Ok(Some(lines)) = better.fetch_ttml_lyrics(title, artist, duration_sec).await {
                if !lines.is_empty() {
                    let _ = save_cached_lyrics(pool, video_id, "betterlyrics", &lines).await;
                    return Ok(LyricsPayload {
                        lines,
                        source: "betterlyrics".to_string(),
                        offset_ms,
                    });
                }
            }
        }
        "lyricsplus" => {
            if let Ok(Some(lines)) = word_client
                .fetch_word_synced(title, artist, duration_sec)
                .await
            {
                if !lines.is_empty() {
                    let _ = save_cached_lyrics(pool, video_id, "lyricsplus", &lines).await;
                    return Ok(LyricsPayload {
                        lines,
                        source: "lyricsplus".to_string(),
                        offset_ms,
                    });
                }
            }
        }
        "lrclib" => {
            if let Ok(Some(lrc)) = lrc_client.fetch_lrc(title, artist, duration_sec).await {
                let lines = parse_lrc(&lrc, duration_sec);
                if !lines.is_empty() {
                    let _ = save_cached_lyrics(pool, video_id, "lrclib", &lines).await;
                    return Ok(LyricsPayload {
                        lines,
                        source: "lrclib".to_string(),
                        offset_ms,
                    });
                }
            }
        }
        "ytm" => {
            if let Ok(Some(lines)) = ytm_lyrics.fetch_ytm_lyrics(video_id).await {
                if !lines.is_empty() {
                    return Ok(LyricsPayload {
                        lines,
                        source: "ytm".to_string(),
                        offset_ms,
                    });
                }
            }
        }
        _ => {
            return Ok(fetch_best_auto_lyrics(
                pool,
                word_client,
                lrc_client,
                ytm_lyrics,
                video_id,
                title,
                artist,
                duration_sec,
                offset_ms,
            )
            .await);
        }
    }

    Ok(LyricsPayload {
        lines: Vec::new(),
        source: "none".to_string(),
        offset_ms,
    })
}

/// Fetches synced lyrics from LRCLIB first, falling back to YTM lyrics on miss/error,
/// and attaches the persisted `lyric_offsets` value from SQLite.
pub async fn get_synced_lyrics(
    pool: &SqlitePool,
    lrc_client: &impl LrcProvider,
    ytm_lyrics: &impl YtmLyricsProvider,
    video_id: &str,
    title: &str,
    artist: &str,
    duration_sec: u64,
) -> Result<LyricsPayload, AppError> {
    let offset_ms = load_lyric_offset(pool, video_id).await.unwrap_or(0);

    if let Ok(Some(lrc)) = lrc_client.fetch_lrc(title, artist, duration_sec).await {
        let lines = parse_lrc(&lrc, duration_sec);
        if !lines.is_empty() {
            return Ok(LyricsPayload {
                lines,
                source: "lrclib".to_string(),
                offset_ms,
            });
        }
    }

    if let Ok(Some(lines)) = ytm_lyrics.fetch_ytm_lyrics(video_id).await {
        if !lines.is_empty() {
            return Ok(LyricsPayload {
                lines,
                source: "ytm".to_string(),
                offset_ms,
            });
        }
    }

    Ok(LyricsPayload {
        lines: Vec::new(),
        source: "none".to_string(),
        offset_ms,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::sqlite::init_db;
    use tempfile::tempdir;

    struct MissLrc;

    #[async_trait]
    impl LrcProvider for MissLrc {
        async fn fetch_lrc(
            &self,
            _title: &str,
            _artist: &str,
            _duration_sec: u64,
        ) -> Result<Option<String>, AppError> {
            Ok(None)
        }
    }

    struct MockYtm;

    #[async_trait]
    impl YtmLyricsProvider for MockYtm {
        async fn fetch_ytm_lyrics(
            &self,
            _video_id: &str,
        ) -> Result<Option<Vec<LyricLine>>, AppError> {
            Ok(Some(vec![LyricLine {
                start_time_ms: 0,
                end_time_ms: 5_000,
                text: "Fallback YTM lyric line".to_string(),
                words: None,
                voice: None,
                bg_text: None,
                bg_words: None,
            }]))
        }
    }

    #[test]
    fn parse_lrc_computes_end_times_from_next_line_and_track_duration() {
        let lrc = "[00:10.50]Line 1\n[00:15.00]Line 2";
        let lines = parse_lrc(lrc, 30);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].start_time_ms, 10_500);
        assert_eq!(lines[0].end_time_ms, 15_000);
        assert_eq!(lines[0].text, "Line 1");
        assert_eq!(lines[1].start_time_ms, 15_000);
        assert_eq!(lines[1].end_time_ms, 30_000);
        assert_eq!(lines[1].text, "Line 2");
    }

    #[tokio::test]
    async fn lrclib_miss_falls_back_to_ytm_lyrics_and_applies_persisted_offset() {
        let dir = tempdir().expect("tempdir");
        let pool = init_db(&dir.path().join("lyrics.db"))
            .await
            .expect("init_db");

        set_lyric_offset(&pool, "vid1", -250)
            .await
            .expect("set_lyric_offset");

        let payload = get_synced_lyrics(&pool, &MissLrc, &MockYtm, "vid1", "Title", "Artist", 180)
            .await
            .expect("get_synced_lyrics");

        assert_eq!(payload.source, "ytm");
        assert_eq!(payload.offset_ms, -250);
        assert_eq!(payload.lines.len(), 1);
    }

    #[test]
    fn parse_lyricsplus_json_extracts_word_level_timings() {
        let json = r#"{
            "lyrics": [
                {
                    "time": 1000,
                    "duration": 2500,
                    "text": "Hello world",
                    "syllabus": [
                        {"time": 1000, "duration": 1000, "text": "Hello "},
                        {"time": 2000, "duration": 1500, "text": "world"}
                    ]
                }
            ]
        }"#;
        let lines = parse_lyricsplus_json(json, 180).expect("should parse lyricsplus");
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].start_time_ms, 1000);
        assert_eq!(lines[0].end_time_ms, 3500);
        let words = lines[0].words.as_ref().expect("words should exist");
        assert_eq!(words.len(), 2);
        assert_eq!(words[0].text, "Hello ");
        assert_eq!(words[1].start_time_ms, 2000);
        assert_eq!(words[1].end_time_ms, 3500);
    }

    #[test]
    fn romanize_text_handles_hangul_and_kana() {
        assert_eq!(romanize_text("사랑해"), "saranghae");
        assert_eq!(romanize_text("さくら"), "sakura");
        assert_eq!(romanize_text("カタカナ"), "katakana");
    }

    #[test]
    fn clean_track_title_strips_youtube_video_suffixes() {
        assert_eq!(clean_track_title("Yellow (Official Video)"), "Yellow");
        assert_eq!(
            clean_track_title("Backburner [Official Audio] (Lyrics)"),
            "Backburner"
        );
        assert_eq!(
            clean_track_title("Song Name - Official Lyric Video"),
            "Song Name"
        );
        assert_eq!(
            clean_track_title("Instant Crush (feat. Julian Casablancas)"),
            "Instant Crush (feat. Julian Casablancas)"
        );
        assert_eq!(
            strip_artist_prefix("NIKI - Backburner", "NIKI"),
            "Backburner"
        );
        assert_eq!(clean_artist_name("NIKI - Topic"), "NIKI");
        assert_eq!(
            clean_artist_name("Ade Govinda feat. Fadly, Gloria Jessica"),
            "Ade Govinda"
        );
    }

    #[tokio::test]
    async fn lyrics_cache_roundtrips_lines_in_sqlite() {
        let dir = tempdir().expect("tempdir");
        let pool = init_db(&dir.path().join("lyrics_cache.db"))
            .await
            .expect("init_db");

        let lines = vec![LyricLine {
            start_time_ms: 1_000,
            end_time_ms: 4_000,
            text: "Cached line".to_string(),
            words: None,
            voice: None,
            bg_text: None,
            bg_words: None,
        }];
        save_cached_lyrics(&pool, "vid_cache_1", "lrclib", &lines)
            .await
            .expect("save_cached_lyrics");

        let loaded = load_cached_lyrics(&pool, "vid_cache_1")
            .await
            .expect("load_cached_lyrics")
            .expect("should hit cache");
        assert_eq!(loaded.0, "lrclib");
        assert_eq!(loaded.1, lines);

        // Unsynced YTM fallback entries must never be served from cache.
        save_cached_lyrics(&pool, "vid_ytm_only", "ytm", &lines)
            .await
            .expect("save ytm row");
        assert!(load_cached_lyrics(&pool, "vid_ytm_only")
            .await
            .expect("load ytm row")
            .is_none());
    }

    #[test]
    fn parse_lyricsplus_json_clamps_overlaps_bridges_small_gaps_and_offsets_relative_syllabus() {
        let json = r#"{
            "lyrics": [
                {
                    "time": 10000,
                    "duration": 5000,
                    "text": "Line one",
                    "syllabus": [
                        {"time": 0, "duration": 1000, "text": "Line"},
                        {"time": 1000, "duration": 2000, "text": "one"}
                    ]
                },
                {
                    "time": 12500,
                    "duration": 1500,
                    "text": "Line two",
                    "syllabus": []
                },
                {
                    "time": 15500,
                    "duration": 2000,
                    "text": "Line three",
                    "syllabus": []
                }
            ]
        }"#;
        let lines = parse_lyricsplus_json(json, 60).expect("should parse");
        assert_eq!(lines.len(), 3);
        // Line 1 overlapped 15000ms > 12500ms -> clamped to 12500ms
        assert_eq!(lines[0].end_time_ms, 12500);
        let words = lines[0].words.as_ref().expect("words");
        assert_eq!(words[0].start_time_ms, 10000);
        assert_eq!(words[0].end_time_ms, 11000);
        assert_eq!(words[1].start_time_ms, 11000);
        assert_eq!(words[1].end_time_ms, 12500);
        // Line 2 ended at 14000ms with 1500ms gap before Line 3 (15500ms) -> bridged to 15500ms
        assert_eq!(lines[1].end_time_ms, 15500);
    }

    #[test]
    fn clean_track_title_preserves_words_with_substrings_like_alive_or_birthday() {
        assert_eq!(
            clean_track_title("Stay Alive (Official Video)"),
            "Stay Alive"
        );
        assert_eq!(
            clean_track_title("Birthday (Eclipse)"),
            "Birthday (Eclipse)"
        );
        assert_eq!(clean_track_title("Alive - Official Audio"), "Alive");
    }

    #[test]
    fn romanize_text_converts_japanese_kanji_via_kakasi() {
        let out = romanize_text("君の名は");
        assert!(
            out.contains("kimi") && out.contains("na"),
            "expected Kanji romanization to contain kimi/na, got: {out}"
        );
        let love = romanize_text("愛してる");
        assert!(
            love.contains("aishiteru"),
            "expected 愛してる -> aishiteru, got: {love}"
        );
    }

    #[test]
    fn parse_ttml_lyrics_extracts_words_counter_voice_and_background_lane() {
        let ttml = r#"
        <tt xmlns="http://www.w3.org/ns/ttml" xmlns:ttm="http://www.w3.org/ns/ttml#metadata">
          <body>
            <div>
              <p begin="00:01.00" end="00:04.50" ttm:agent="v1">
                <span begin="00:01.00" end="00:02.00">Hello </span>
                <span begin="00:02.00" end="00:03.20">world</span>
                <span ttm:role="x-bg">
                  <span begin="00:03.20" end="00:04.50">(yeah ooh)</span>
                </span>
              </p>
              <p begin="00:05.00" end="00:08.00" ttm:agent="v2">
                <span begin="00:05.00" end="00:06.50">Echo </span>
                <span begin="00:06.50" end="00:08.00">back</span>
              </p>
            </div>
          </body>
        </tt>
        "#;
        let lines = parse_ttml_lyrics(ttml, 120).expect("should parse TTML");
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].text, "Hello world");
        assert_eq!(lines[0].voice.as_deref(), Some("lead"));
        assert_eq!(lines[0].bg_text.as_deref(), Some("(yeah ooh)"));
        assert_eq!(lines[0].words.as_ref().unwrap().len(), 2);
        assert_eq!(lines[0].bg_words.as_ref().unwrap().len(), 1);
        assert_eq!(lines[1].text, "Echo back");
        assert_eq!(lines[1].voice.as_deref(), Some("counter"));
    }

    #[test]
    fn score_lyrics_candidate_penalizes_truncated_and_spam_sheets() {
        let good = vec![
            LyricLine {
                start_time_ms: 1_000,
                end_time_ms: 5_000,
                text: "Clean verse one".to_string(),
                words: Some(vec![LyricWord {
                    start_time_ms: 1_000,
                    end_time_ms: 5_000,
                    text: "Clean verse one".to_string(),
                }]),
                voice: None,
                bg_text: None,
                bg_words: None,
            },
            LyricLine {
                start_time_ms: 175_000,
                end_time_ms: 180_000,
                text: "Final chorus".to_string(),
                words: None,
                voice: None,
                bg_text: None,
                bg_words: None,
            },
        ];
        let truncated = vec![LyricLine {
            start_time_ms: 1_000,
            end_time_ms: 40_000,
            text: "Too short".to_string(),
            words: None,
            voice: None,
            bg_text: None,
            bg_words: None,
        }];
        let spam = vec![
            LyricLine {
                start_time_ms: 1_000,
                end_time_ms: 2_000,
                text: "AHHHHHHH!!!".to_string(),
                words: None,
                voice: None,
                bg_text: None,
                bg_words: None,
            },
            LyricLine {
                start_time_ms: 2_000,
                end_time_ms: 3_000,
                text: "WAVESSSSS!".to_string(),
                words: None,
                voice: None,
                bg_text: None,
                bg_words: None,
            },
            LyricLine {
                start_time_ms: 3_000,
                end_time_ms: 180_000,
                text: "NOOOOOO!".to_string(),
                words: None,
                voice: None,
                bg_text: None,
                bg_words: None,
            },
        ];
        let good_score = score_lyrics_candidate(&good, 180, 25);
        let trunc_score = score_lyrics_candidate(&truncated, 180, 25);
        let spam_score = score_lyrics_candidate(&spam, 180, 25);
        assert!(good_score > trunc_score);
        assert!(good_score > spam_score);
        assert!(is_low_quality_lyrics(&spam));
    }
}
