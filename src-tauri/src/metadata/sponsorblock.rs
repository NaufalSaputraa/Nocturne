use serde::{Deserialize, Serialize};

use crate::models::AppError;

/// A SponsorBlock time range (in milliseconds) that can be auto-skipped during playback.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SkipSegment {
    pub start_ms: u64,
    pub end_ms: u64,
    pub category: String,
}

#[derive(Debug, Deserialize)]
struct RawSponsorSegment {
    segment: [f64; 2],
    category: String,
}

/// Parses SponsorBlock JSON array into `SkipSegment` entries in milliseconds.
pub fn parse_sponsorblock_segments(json_body: &str) -> Vec<SkipSegment> {
    let Ok(raw) = serde_json::from_str::<Vec<RawSponsorSegment>>(json_body) else {
        return Vec::new();
    };
    raw.into_iter()
        .filter_map(|item| {
            let start = (item.segment[0].max(0.0) * 1000.0) as u64;
            let end = (item.segment[1].max(0.0) * 1000.0) as u64;
            if end > start {
                Some(SkipSegment {
                    start_ms: start,
                    end_ms: end,
                    category: item.category,
                })
            } else {
                None
            }
        })
        .collect()
}

/// Fetches non-music / intro / outro SponsorBlock segments for `video_id`.
/// Returns an empty list on 404 or network error so playback is never blocked.
pub async fn fetch_skip_segments(video_id: &str) -> Result<Vec<SkipSegment>, AppError> {
    let client = reqwest::Client::builder()
        .user_agent("Nocturne/0.1.0")
        .timeout(std::time::Duration::from_secs(3))
        .build()
        .unwrap_or_else(|_| reqwest::Client::new());

    let resp = client
        .get("https://sponsor.ajay.app/api/skipSegments")
        .query(&[
            ("videoID", video_id),
            ("categories", r#"["music_offtopic","intro","outro"]"#),
        ])
        .send()
        .await;

    let Ok(resp) = resp else {
        return Ok(Vec::new());
    };
    if !resp.status().is_success() {
        return Ok(Vec::new());
    }
    let body = resp.text().await.unwrap_or_default();
    Ok(parse_sponsorblock_segments(&body))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_sponsorblock_segments_converts_seconds_to_ms() {
        let json = r#"[
            {"segment": [0.0, 12.5], "category": "music_offtopic"},
            {"segment": [180.25, 195.0], "category": "outro"}
        ]"#;
        let segs = parse_sponsorblock_segments(json);
        assert_eq!(segs.len(), 2);
        assert_eq!(segs[0].start_ms, 0);
        assert_eq!(segs[0].end_ms, 12_500);
        assert_eq!(segs[0].category, "music_offtopic");
        assert_eq!(segs[1].start_ms, 180_250);
        assert_eq!(segs[1].end_ms, 195_000);
    }
}
