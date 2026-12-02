use std::collections::HashMap;
use std::sync::{OnceLock, RwLock};

use crate::models::AppError;

static AI_DISCLOSURE_CACHE: OnceLock<RwLock<HashMap<String, bool>>> = OnceLock::new();

fn ai_cache() -> &'static RwLock<HashMap<String, bool>> {
    AI_DISCLOSURE_CACHE.get_or_init(|| RwLock::new(HashMap::new()))
}

fn text_indicates_ai_disclosure(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.contains("altered or synthetic content")
        || lower.contains("synthetic content")
        || lower.contains("ai-generated")
        || lower.contains("digitally altered")
}

/// Recursively inspects YouTube `next` response JSON for YouTube's official
/// "Altered or synthetic content" badge or disclosure section.
pub fn has_ai_synthetic_badge(val: &serde_json::Value) -> bool {
    match val {
        serde_json::Value::Object(map) => {
            if let Some(badge) = map.get("metadataBadgeRenderer") {
                let icon_type = badge
                    .pointer("/icon/iconType")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default();
                if icon_type == "AUDIO_BADGE" || icon_type == "SYNTHETIC_MEDIA" {
                    return true;
                }
                for candidate in [
                    badge.get("label").and_then(|v| v.as_str()),
                    badge
                        .pointer("/accessibilityData/label")
                        .and_then(|v| v.as_str()),
                    badge.pointer("/tooltip").and_then(|v| v.as_str()),
                ]
                .into_iter()
                .flatten()
                {
                    if text_indicates_ai_disclosure(candidate) {
                        return true;
                    }
                }
            }

            if map.contains_key("howThisWasMadeSectionRenderer") {
                return true;
            }

            for child in map.values() {
                if has_ai_synthetic_badge(child) {
                    return true;
                }
            }
            false
        }
        serde_json::Value::Array(arr) => arr.iter().any(has_ai_synthetic_badge),
        _ => false,
    }
}

/// Checks whether YouTube marks `video_id` with an "Altered or synthetic content" disclosure.
/// Uses an in-memory cache and safely defaults to `false` on network failures.
pub async fn check_ai_disclosure(video_id: &str) -> Result<bool, AppError> {
    let trimmed = video_id.trim();
    if trimmed.is_empty() {
        return Ok(false);
    }

    if let Ok(guard) = ai_cache().read() {
        if let Some(&cached) = guard.get(trimmed) {
            return Ok(cached);
        }
    }

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(6))
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/133.0.0.0 Safari/537.36")
        .build()
        .map_err(|e| AppError::Other(format!("AI filter HTTP client error: {e}")))?;

    let body = serde_json::json!({
        "videoId": trimmed,
        "context": {
            "client": {
                "clientName": "WEB",
                "clientVersion": "2.20240101.00.00"
            }
        }
    });

    let flagged = match client
        .post("https://www.youtube.com/youtubei/v1/next?alt=json")
        .header("Origin", "https://www.youtube.com")
        .json(&body)
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => resp
            .json::<serde_json::Value>()
            .await
            .map(|json| has_ai_synthetic_badge(&json))
            .unwrap_or(false),
        _ => false,
    };

    if let Ok(mut guard) = ai_cache().write() {
        if guard.len() > 2000 {
            guard.clear();
        }
        guard.insert(trimmed.to_string(), flagged);
    }

    Ok(flagged)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn has_ai_synthetic_badge_detects_synthetic_disclosure_and_ignores_verified_artist() {
        let synthetic_json = serde_json::json!({
            "contents": {
                "twoColumnWatchNextResults": {
                    "results": {
                        "results": {
                            "contents": [{
                                "videoPrimaryInfoRenderer": {
                                    "badges": [{
                                        "metadataBadgeRenderer": {
                                            "icon": { "iconType": "AUDIO_BADGE" },
                                            "label": "Altered or synthetic content"
                                        }
                                    }]
                                }
                            }]
                        }
                    }
                }
            }
        });
        assert!(has_ai_synthetic_badge(&synthetic_json));

        let human_json = serde_json::json!({
            "contents": {
                "metadataBadgeRenderer": {
                    "style": "BADGE_STYLE_TYPE_VERIFIED_ARTIST",
                    "tooltip": "Official Artist Channel"
                }
            }
        });
        assert!(!has_ai_synthetic_badge(&human_json));
    }
}
