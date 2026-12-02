use tauri::{Manager, State, WebviewUrl, WebviewWindowBuilder};

use super::AppState;
use crate::diagnostics::{diagnose_error, read_recent_logs, ErrorDiagnosis};
use crate::models::{AppError, EngineDiagnostics};

#[tauri::command]
pub async fn get_engine_diagnostics(
    state: State<'_, AppState>,
) -> Result<EngineDiagnostics, AppError> {
    let (ytdlp_available, ytdlp_version) = match state.ytdlp.get_version().await {
        Ok(ver) => (true, ver),
        Err(err) => (false, err.to_string()),
    };
    let active_audio_engine = state
        .active_audio_engine
        .read()
        .unwrap_or_else(|p| p.into_inner())
        .clone();
    Ok(EngineDiagnostics {
        mpv_active: state.mpv_active,
        native_engine_active: state.native_engine_active,
        active_audio_engine,
        ytdlp_available,
        ytdlp_version,
        prefer_ytdlp: state.extractor.prefer_fallback(),
        memory_cache_entries: state.memory_cache.len().await,
    })
}

#[tauri::command]
pub async fn get_recent_logs(max_lines: Option<usize>) -> Result<Vec<String>, AppError> {
    Ok(read_recent_logs(max_lines.unwrap_or(100)))
}

#[tauri::command]
pub async fn diagnose_error_message(raw_error: String) -> Result<ErrorDiagnosis, AppError> {
    Ok(diagnose_error(&raw_error))
}

#[tauri::command]
pub async fn open_mini_player(app: tauri::AppHandle) -> Result<(), AppError> {
    if let Some(mini) = app.get_webview_window("mini") {
        let _ = mini.show();
        let _ = mini.set_focus();
        return Ok(());
    }
    WebviewWindowBuilder::new(&app, "mini", WebviewUrl::App("index.html?mode=mini".into()))
        .title("Nocturne Mini")
        .inner_size(340.0, 118.0)
        .decorations(false)
        .resizable(false)
        .always_on_top(true)
        .background_color(tauri::window::Color(14, 14, 18, 255))
        .build()
        .map_err(|e| AppError::Other(e.to_string()))?;
    Ok(())
}

#[tauri::command]
pub async fn close_mini_player(app: tauri::AppHandle) -> Result<(), AppError> {
    if let Some(mini) = app.get_webview_window("mini") {
        let _ = mini.close();
    }
    if let Some(main_win) = app.get_webview_window("main") {
        let _ = main_win.show();
        let _ = main_win.unminimize();
        let _ = main_win.set_focus();
    }
    Ok(())
}

fn parse_stream_url_telemetry(
    url: &str,
) -> (Option<u32>, Option<u64>, Option<f64>, Option<String>) {
    let host = url
        .split("://")
        .nth(1)
        .and_then(|rest| rest.split('/').next())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);

    let mut itag = None;
    let mut clen = None;
    let mut dur = None;
    if let Some((_, query)) = url.split_once('?') {
        for pair in query.split('&') {
            let Some((k, v)) = pair.split_once('=') else {
                continue;
            };
            match k {
                "itag" => itag = v.parse::<u32>().ok(),
                "clen" => clen = v.parse::<u64>().ok(),
                "dur" => dur = v.parse::<f64>().ok(),
                _ => {}
            }
        }
    }
    (itag, clen, dur, host)
}

#[tauri::command]
pub async fn get_stream_telemetry(
    video_id: String,
    state: State<'_, AppState>,
) -> Result<crate::models::StreamTelemetry, AppError> {
    let now = chrono::Utc::now().timestamp();
    let mut cached_info = None;
    for tier in ["high", "low", "auto"] {
        let key = crate::extractor::cache::MemoryStreamCache::cache_key(&video_id, tier);
        if let Some(info) = state.memory_cache.get(&key, now).await {
            cached_info = Some(info);
            break;
        }
    }

    let disk_cached = state.disk_cache.get_path(&video_id).is_some();
    let memory_cached = cached_info.is_some();
    let (source_tier, codec, bitrate_kbps, itag, content_length_bytes, duration_sec, stream_host) =
        if let Some(info) = cached_info {
            let (itag, clen, dur, host) = parse_stream_url_telemetry(&info.url);
            let estimated_kbps = match (clen, dur) {
                (Some(bytes), Some(secs)) if secs > 1.0 => {
                    ((bytes as f64 * 8.0) / secs / 1000.0).round() as u32
                }
                _ => match itag {
                    Some(249) => 50,
                    Some(250) => 70,
                    Some(251) => 160,
                    Some(774) => 256,
                    Some(139) => 48,
                    Some(140) => 128,
                    Some(141) => 256,
                    _ => 0,
                },
            };
            (
                format!("{:?}", info.source).to_ascii_lowercase(),
                info.format,
                estimated_kbps,
                itag,
                clen,
                dur,
                host,
            )
        } else {
            (
                if disk_cached {
                    "disk_cache".to_string()
                } else {
                    "unknown".to_string()
                },
                "opus/aac".to_string(),
                0,
                None,
                None,
                None,
                None,
            )
        };

    let sample_rate_hz = if codec.to_ascii_lowercase().contains("opus")
        || matches!(itag, Some(249 | 250 | 251 | 774))
    {
        48_000
    } else {
        44_100
    };

    Ok(crate::models::StreamTelemetry {
        video_id,
        source_tier,
        codec,
        bitrate_kbps,
        sample_rate_hz,
        itag,
        content_length_bytes,
        duration_sec,
        stream_host,
        memory_cached,
        disk_cached,
        primary_circuit_open: state.extractor.is_primary_circuit_open(),
        mpv_active: state.mpv_active,
    })
}

#[tauri::command]
pub async fn scrobble_now_playing(
    config: crate::os::scrobble::ScrobbleConfig,
    payload: crate::os::scrobble::ScrobblePayload,
) -> Result<(), AppError> {
    crate::os::scrobble::submit_now_playing(&config, &payload).await
}

#[tauri::command]
pub async fn scrobble_track(
    config: crate::os::scrobble::ScrobbleConfig,
    payload: crate::os::scrobble::ScrobblePayload,
) -> Result<usize, AppError> {
    crate::os::scrobble::submit_track_scrobble(&config, payload).await
}

#[cfg(test)]
mod telemetry_tests {
    use super::parse_stream_url_telemetry;

    #[test]
    fn parse_stream_url_telemetry_extracts_itag_clen_dur_and_host() {
        let url = "https://rr3---sn-4g5e6nsz.googlevideo.com/videoplayback?itag=251&clen=4123456&dur=214.5&mime=audio%2Fwebm";
        let (itag, clen, dur, host) = parse_stream_url_telemetry(url);
        assert_eq!(itag, Some(251));
        assert_eq!(clen, Some(4_123_456));
        assert_eq!(dur, Some(214.5));
        assert_eq!(host.as_deref(), Some("rr3---sn-4g5e6nsz.googlevideo.com"));
    }
}
