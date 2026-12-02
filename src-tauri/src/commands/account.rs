use serde::Deserialize;
use std::path::PathBuf;
use tauri::{Manager, State};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use super::AppState;
use crate::models::{AppError, YtmAccountStatus};

const CHROME_SANITISED_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/133.0.0.0 Safari/537.36";

fn sync_ytmusic_auth(state: &AppState) {
    let (cookie, authuser, page_id) = state.sync_engine.stored_auth_snapshot();
    state
        .ytmusic
        .apply_auth(cookie.as_deref(), authuser, page_id.as_deref());
}

#[tauri::command]
pub async fn get_ytm_account_status(
    state: State<'_, AppState>,
) -> Result<YtmAccountStatus, AppError> {
    state.sync_engine.account_status().await
}

fn serialize_ytm_cookie_pairs<'a, I>(cookies: I) -> Option<String>
where
    I: IntoIterator<Item = (Option<&'a str>, &'a str, &'a str)>,
{
    const ESSENTIAL_COOKIES: &[&str] = &[
        "SAPISID",
        "__Secure-1PAPISID",
        "__Secure-3PAPISID",
        "SID",
        "__Secure-1PSID",
        "__Secure-3PSID",
        "HSID",
        "SSID",
        "APISID",
        "LOGIN_INFO",
        "SIDCC",
        "__Secure-1PSIDCC",
        "__Secure-3PSIDCC",
        "__Secure-1PSIDTS",
        "__Secure-3PSIDTS",
    ];
    let mut pairs = std::collections::BTreeMap::<String, String>::new();
    for (domain_opt, name, value) in cookies {
        if let Some(domain) = domain_opt {
            let trimmed = domain.trim_start_matches('.');
            if trimmed != "youtube.com" && !trimmed.ends_with(".youtube.com") {
                continue;
            }
        }
        if !ESSENTIAL_COOKIES.contains(&name) {
            continue;
        }
        let val = value.trim();
        if !val.is_empty() {
            pairs.insert(name.to_string(), val.to_string());
        }
    }
    let has_sapisid = ["SAPISID", "__Secure-3PAPISID", "__Secure-1PAPISID"]
        .iter()
        .any(|k| pairs.contains_key(*k));
    let has_session = ["SID", "__Secure-3PSID", "LOGIN_INFO"]
        .iter()
        .any(|k| pairs.contains_key(*k));
    if !has_sapisid || !has_session {
        return None;
    }
    Some(
        pairs
            .into_iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join("; "),
    )
}

fn serialize_ytm_auth_cookies(
    cookies: &[tauri::webview::cookie::Cookie<'static>],
) -> Option<String> {
    serialize_ytm_cookie_pairs(cookies.iter().map(|c| (c.domain(), c.name(), c.value())))
}

#[derive(Debug, Deserialize)]
struct CdpCookieItem {
    name: String,
    value: String,
    #[serde(default)]
    domain: String,
}

#[derive(Debug, Deserialize)]
struct CdpCookiesResult {
    cookies: Vec<CdpCookieItem>,
}

#[derive(Debug, Deserialize)]
struct CdpResponse {
    id: Option<u64>,
    result: Option<CdpCookiesResult>,
}

fn encode_ws_masked_text_frame(payload: &[u8]) -> Vec<u8> {
    let mask = [0x37u8, 0xFA, 0x21, 0x9C];
    let len = payload.len();
    let mut frame = Vec::with_capacity(len + 14);
    frame.push(0x81); // FIN + text opcode
    if len <= 125 {
        frame.push(0x80 | (len as u8));
    } else if len <= u16::MAX as usize {
        frame.push(0x80 | 126);
        frame.extend_from_slice(&(len as u16).to_be_bytes());
    } else {
        frame.push(0x80 | 127);
        frame.extend_from_slice(&(len as u64).to_be_bytes());
    }
    frame.extend_from_slice(&mask);
    for (idx, b) in payload.iter().enumerate() {
        frame.push(b ^ mask[idx & 3]);
    }
    frame
}

fn find_system_chromium_binary() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    for env_key in ["PROGRAMFILES", "PROGRAMFILES(X86)", "LOCALAPPDATA"] {
        if let Ok(base) = std::env::var(env_key) {
            let root = PathBuf::from(base);
            candidates.push(root.join(r"Google\Chrome\Application\chrome.exe"));
            candidates.push(root.join(r"Microsoft\Edge\Application\msedge.exe"));
            candidates.push(root.join(r"BraveSoftware\Brave-Browser\Application\brave.exe"));
            candidates.push(root.join(r"Vivaldi\Application\vivaldi.exe"));
        }
    }
    candidates.into_iter().find(|p| p.is_file())
}

async fn read_ws_text_frame(stream: &mut tokio::net::TcpStream) -> Result<String, AppError> {
    let mut message = Vec::new();
    loop {
        let mut hdr = [0u8; 2];
        stream
            .read_exact(&mut hdr)
            .await
            .map_err(|e| AppError::Auth(format!("CDP read error: {e}")))?;
        let fin = (hdr[0] & 0x80) != 0;
        let opcode = hdr[0] & 0x0F;
        let masked = (hdr[1] & 0x80) != 0;
        let mut payload_len = (hdr[1] & 0x7F) as u64;

        if payload_len == 126 {
            let mut ext = [0u8; 2];
            stream
                .read_exact(&mut ext)
                .await
                .map_err(|e| AppError::Auth(format!("CDP frame length error: {e}")))?;
            payload_len = u16::from_be_bytes(ext) as u64;
        } else if payload_len == 127 {
            let mut ext = [0u8; 8];
            stream
                .read_exact(&mut ext)
                .await
                .map_err(|e| AppError::Auth(format!("CDP frame length64 error: {e}")))?;
            payload_len = u64::from_be_bytes(ext);
        }

        if payload_len > 8 * 1024 * 1024 {
            return Err(AppError::Auth(
                "CDP payload exceeded safety limit".to_string(),
            ));
        }

        let mask_key = if masked {
            let mut k = [0u8; 4];
            stream
                .read_exact(&mut k)
                .await
                .map_err(|e| AppError::Auth(format!("CDP mask error: {e}")))?;
            Some(k)
        } else {
            None
        };

        let mut payload = vec![0u8; payload_len as usize];
        stream
            .read_exact(&mut payload)
            .await
            .map_err(|e| AppError::Auth(format!("CDP payload read error: {e}")))?;

        if let Some(key) = mask_key {
            for (idx, byte) in payload.iter_mut().enumerate() {
                *byte ^= key[idx & 3];
            }
        }

        if opcode == 0x08 {
            return Err(AppError::Auth("CDP WebSocket closed".to_string()));
        }
        if opcode == 0x09 || opcode == 0x0A {
            continue;
        }
        message.extend_from_slice(&payload);
        if fin {
            break;
        }
    }
    String::from_utf8(message).map_err(|e| AppError::Auth(format!("CDP UTF-8 error: {e}")))
}

async fn cdp_fetch_ytm_cookie_header(port: u16, ws_path: &str) -> Result<Option<String>, AppError> {
    let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .map_err(|e| AppError::Auth(format!("Failed to connect to CDP port {port}: {e}")))?;

    let req = format!(
        "GET {ws_path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n"
    );
    stream
        .write_all(req.as_bytes())
        .await
        .map_err(|e| AppError::Auth(format!("CDP handshake write error: {e}")))?;

    let mut header_buf = Vec::with_capacity(512);
    let mut byte = [0u8; 1];
    while header_buf.len() < 8192 {
        stream
            .read_exact(&mut byte)
            .await
            .map_err(|e| AppError::Auth(format!("CDP handshake read error: {e}")))?;
        header_buf.push(byte[0]);
        if header_buf.ends_with(b"\r\n\r\n") {
            break;
        }
    }
    let handshake = String::from_utf8_lossy(&header_buf);
    if !handshake.contains("101") {
        return Err(AppError::Auth("CDP WebSocket upgrade rejected".to_string()));
    }

    let cmd_frame = encode_ws_masked_text_frame(br#"{"id":1,"method":"Storage.getCookies"}"#);
    stream
        .write_all(&cmd_frame)
        .await
        .map_err(|e| AppError::Auth(format!("CDP command write error: {e}")))?;

    for _ in 0..8 {
        let text = tokio::time::timeout(
            std::time::Duration::from_secs(3),
            read_ws_text_frame(&mut stream),
        )
        .await
        .map_err(|_| AppError::Auth("CDP cookie read timed out".to_string()))??;
        let Ok(parsed) = serde_json::from_str::<CdpResponse>(&text) else {
            continue;
        };
        if parsed.id == Some(1) {
            if let Some(res) = parsed.result {
                return Ok(serialize_ytm_cookie_pairs(res.cookies.iter().map(|c| {
                    (Some(c.domain.as_str()), c.name.as_str(), c.value.as_str())
                })));
            }
            return Ok(None);
        }
    }
    Ok(None)
}

#[tauri::command]
pub async fn login_ytm_webview(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<YtmAccountStatus, AppError> {
    if let Some(existing) = app.get_webview_window("ytm-login") {
        let _ = existing.close();
        tokio::time::sleep(std::time::Duration::from_millis(150)).await;
    }

    let ytm_url: tauri::Url = "https://music.youtube.com"
        .parse()
        .map_err(|e| AppError::Auth(format!("Invalid YouTube Music URL: {e}")))?;
    let signin_url: tauri::Url = "https://accounts.google.com/ServiceLogin?service=youtube&uilel=3&passive=true&continue=https%3A%2F%2Fmusic.youtube.com%2F"
        .parse()
        .map_err(|e| AppError::Auth(format!("Invalid Google Sign-In URL: {e}")))?;

    let win = tauri::WebviewWindowBuilder::new(
        &app,
        "ytm-login",
        tauri::WebviewUrl::External(signin_url),
    )
    .title("Sign in to YouTube Music — Nocturne")
    .user_agent(CHROME_SANITISED_UA)
    .inner_size(520.0, 680.0)
    .resizable(true)
    .center()
    .incognito(true)
    .build()
    .map_err(|e| AppError::Auth(format!("Failed to open login window: {e}")))?;

    for _ in 0..360 {
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        if app.get_webview_window("ytm-login").is_none() {
            return Err(AppError::Auth(
                "Login window was closed before sign-in completed.".to_string(),
            ));
        }

        let win_read = win.clone();
        let url_read = ytm_url.clone();
        let cookies = tokio::task::spawn_blocking(move || win_read.cookies_for_url(url_read))
            .await
            .map_err(|e| AppError::Auth(format!("Cookie read task failed: {e}")))?
            .map_err(|e| AppError::Auth(format!("Failed to read WebView cookies: {e}")))?;

        if serialize_ytm_auth_cookies(&cookies).is_some() {
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
            let win_final = win.clone();
            let url_final = ytm_url.clone();
            let settled_cookies =
                tokio::task::spawn_blocking(move || win_final.cookies_for_url(url_final))
                    .await
                    .ok()
                    .and_then(|res| res.ok())
                    .unwrap_or(cookies);

            if let Some(cookie_header) = serialize_ytm_auth_cookies(&settled_cookies) {
                let _ = win.close();
                state
                    .sync_engine
                    .connect_and_merge_likes(&cookie_header)
                    .await?;
                sync_ytmusic_auth(&state);
                return state.sync_engine.account_status().await;
            }
        }
    }

    let _ = win.close();
    Err(AppError::Auth(
        "YouTube Music sign-in timed out after 3 minutes.".to_string(),
    ))
}

#[tauri::command]
pub async fn login_ytm_system_browser(
    state: State<'_, AppState>,
) -> Result<YtmAccountStatus, AppError> {
    let browser_path = find_system_chromium_binary().ok_or_else(|| {
        AppError::Auth(
            "No supported Chromium browser (Chrome, Edge, Brave, or Vivaldi) was found for System Browser login."
                .to_string(),
        )
    })?;

    let nonce = chrono::Utc::now().timestamp_millis();
    let profile_dir = std::env::temp_dir().join(format!("nocturne-ytm-auth-{nonce}"));
    std::fs::create_dir_all(&profile_dir)?;

    let login_url = "https://accounts.google.com/ServiceLogin?ltmpl=music&service=youtube&uilel=3&passive=true&continue=https%3A%2F%2Fmusic.youtube.com%2F";
    let mut cmd = tokio::process::Command::new(&browser_path);
    cmd.arg(format!("--user-data-dir={}", profile_dir.display()))
        .arg("--remote-debugging-port=0")
        .arg("--no-first-run")
        .arg("--no-default-browser-check")
        .arg("--disable-default-apps")
        .arg("--window-size=540,720")
        .arg(format!("--app={login_url}"));
    #[cfg(target_os = "windows")]
    cmd.creation_flags(0x0800_0000);

    let mut child = cmd
        .spawn()
        .map_err(|e| AppError::Auth(format!("Failed to launch system browser: {e}")))?;

    let active_port_path = profile_dir.join("DevToolsActivePort");
    let mut cdp_target: Option<(u16, String)> = None;
    for _ in 0..40 {
        if child.try_wait().ok().flatten().is_some() {
            break;
        }
        if let Ok(content) = std::fs::read_to_string(&active_port_path) {
            let mut lines = content.lines();
            if let (Some(port_str), Some(ws_path)) = (lines.next(), lines.next()) {
                if let Ok(port) = port_str.trim().parse::<u16>() {
                    cdp_target = Some((port, ws_path.trim().to_string()));
                    break;
                }
            }
        }
        tokio::time::sleep(std::time::Duration::from_millis(250)).await;
    }

    let Some((port, ws_path)) = cdp_target else {
        let _ = child.kill().await;
        let _ = std::fs::remove_dir_all(&profile_dir);
        return Err(AppError::Auth(
            "System browser sign-in did not expose a debugging port (or was closed too early)."
                .to_string(),
        ));
    };

    let mut captured_header: Option<String> = None;
    for _ in 0..180 {
        tokio::time::sleep(std::time::Duration::from_millis(900)).await;
        if child.try_wait().ok().flatten().is_some() {
            break;
        }
        if let Ok(Some(_)) = cdp_fetch_ytm_cookie_header(port, &ws_path).await {
            tokio::time::sleep(std::time::Duration::from_millis(600)).await;
            if let Ok(Some(settled)) = cdp_fetch_ytm_cookie_header(port, &ws_path).await {
                captured_header = Some(settled);
                break;
            }
        }
    }

    let _ = child.kill().await;
    let _ = tokio::time::timeout(std::time::Duration::from_secs(2), child.wait()).await;
    let _ = std::fs::remove_dir_all(&profile_dir);

    let Some(cookie_header) = captured_header else {
        return Err(AppError::Auth(
            "System browser window closed or timed out before Google sign-in completed."
                .to_string(),
        ));
    };

    state
        .sync_engine
        .connect_and_merge_likes(&cookie_header)
        .await?;
    sync_ytmusic_auth(&state);
    state.sync_engine.account_status().await
}

#[tauri::command]
pub async fn select_ytm_account(
    account_index: u32,
    page_id: Option<String>,
    state: State<'_, AppState>,
) -> Result<YtmAccountStatus, AppError> {
    let status = state
        .sync_engine
        .select_account(account_index, page_id)
        .await?;
    sync_ytmusic_auth(&state);
    Ok(status)
}

#[tauri::command]
pub async fn connect_ytm_account(
    state: State<'_, AppState>,
    credential: String,
) -> Result<(), AppError> {
    state
        .sync_engine
        .connect_and_merge_likes(&credential)
        .await?;
    sync_ytmusic_auth(&state);
    Ok(())
}

#[tauri::command]
pub async fn disconnect_ytm_account(state: State<'_, AppState>) -> Result<(), AppError> {
    state.sync_engine.disconnect().await?;
    sync_ytmusic_auth(&state);
    Ok(())
}

#[tauri::command]
pub async fn reconcile_ytm_sync(state: State<'_, AppState>) -> Result<(), AppError> {
    state.sync_engine.reconcile_two_way().await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serialize_ytm_cookie_pairs_filters_non_ytm_and_builds_header() {
        let cookies = [
            (Some(".google.com"), "SAPISID", "ignored_domain"),
            (Some(".youtube.com"), "SAPISID", "abc_sapisid"),
            (Some(".youtube.com"), "LOGIN_INFO", "xyz_login"),
            (
                Some("music.youtube.com"),
                "__Secure-3PAPISID",
                "sec_papisid",
            ),
            (Some(".youtube.com"), "PREF", "ignored_pref"),
        ];
        let header = serialize_ytm_cookie_pairs(cookies).expect("should serialize");
        assert!(header.contains("SAPISID=abc_sapisid"));
        assert!(header.contains("LOGIN_INFO=xyz_login"));
        assert!(header.contains("__Secure-3PAPISID=sec_papisid"));
        assert!(!header.contains("ignored_domain"));
        assert!(!header.contains("PREF="));
    }

    #[test]
    fn encode_ws_masked_text_frame_masks_payload_and_sets_fin() {
        let payload = br#"{"id":1}"#;
        let frame = encode_ws_masked_text_frame(payload);
        assert_eq!(frame[0], 0x81);
        assert_eq!(frame[1], 0x80 | (payload.len() as u8));
        let mask = &frame[2..6];
        let unmasked: Vec<u8> = frame[6..]
            .iter()
            .enumerate()
            .map(|(i, b)| b ^ mask[i & 3])
            .collect();
        assert_eq!(unmasked, payload);
    }
}
