use std::collections::hash_map::RandomState;
use std::collections::HashMap;
use std::hash::BuildHasher;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use reqwest::header::{
    ACCEPT_RANGES, CONTENT_LENGTH, CONTENT_RANGE, CONTENT_TYPE, ORIGIN, RANGE, REFERER, USER_AGENT,
};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::RwLock;

const MAX_REGISTERED_TARGETS: usize = 64;
const DEFAULT_PROXY_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

#[derive(Debug, Clone)]
struct ProxyTarget {
    url: String,
    user_agent: String,
    referer: Option<String>,
    origin: Option<String>,
}

/// Lightweight in-process HTTP/1.1 streaming proxy (`127.0.0.1:<port>`) inspired by `Flow-Desktop`.
/// Allows `libmpv` to stream from localhost while `reqwest` handles TLS, connection pooling,
/// `Range` forwarding, and consistent `User-Agent` headers to upstream CDNs.
/// Generates a 128-bit per-session hex token seeded from the OS random source.
fn generate_session_token() -> String {
    let hi = RandomState::new().hash_one(0x9e37_79b9_7f4a_7c15_u64);
    let lo = RandomState::new().hash_one(0xbf58_476d_1ce4_e5b9_u64);
    format!("{hi:016x}{lo:016x}")
}

/// Constant-time byte slice comparison to avoid timing side-channels on local token checks.
fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

#[derive(Clone)]
pub struct StreamProxy {
    addr: SocketAddr,
    session_token: Arc<str>,
    targets: Arc<RwLock<HashMap<String, ProxyTarget>>>,
    next_id: Arc<AtomicU64>,
}

impl StreamProxy {
    /// Binds to an ephemeral loopback port and spawns the background accept loop.
    pub async fn start() -> Result<Self, std::io::Error> {
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let addr = listener.local_addr()?;
        let session_token: Arc<str> = Arc::from(generate_session_token());
        let targets: Arc<RwLock<HashMap<String, ProxyTarget>>> =
            Arc::new(RwLock::new(HashMap::new()));
        let http = reqwest::Client::builder()
            .pool_max_idle_per_host(16)
            .connect_timeout(std::time::Duration::from_secs(10))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());

        let accept_targets = Arc::clone(&targets);
        let accept_token = Arc::clone(&session_token);
        tokio::spawn(async move {
            loop {
                let Ok((stream, _)) = listener.accept().await else {
                    break;
                };
                let t = Arc::clone(&accept_targets);
                let client = http.clone();
                let tok = Arc::clone(&accept_token);
                tokio::spawn(async move {
                    let _ = handle_connection(stream, t, client, tok).await;
                });
            }
        });

        Ok(Self {
            addr,
            session_token,
            targets,
            next_id: Arc::new(AtomicU64::new(1)),
        })
    }

    /// Registers an upstream HTTP/HTTPS URL and returns a local `http://127.0.0.1:<port>/stream/<id>` URL.
    /// Local file paths are returned unchanged.
    pub async fn register(&self, upstream_url: &str, user_agent: Option<&str>) -> String {
        self.register_with_headers(upstream_url, user_agent, None, None)
            .await
    }

    /// Registers an upstream HTTP/HTTPS URL with optional `User-Agent`, `Referer`, and `Origin` headers.
    pub async fn register_with_headers(
        &self,
        upstream_url: &str,
        user_agent: Option<&str>,
        referer: Option<&str>,
        origin: Option<&str>,
    ) -> String {
        if !upstream_url.starts_with("http://") && !upstream_url.starts_with("https://") {
            return upstream_url.to_string();
        }
        let id = self.next_id.fetch_add(1, Ordering::Relaxed).to_string();
        let ua = user_agent.unwrap_or(DEFAULT_PROXY_UA).to_string();
        {
            let mut map = self.targets.write().await;
            if map.len() >= MAX_REGISTERED_TARGETS {
                if let Some(oldest_key) = map
                    .keys()
                    .min_by_key(|k| k.parse::<u64>().unwrap_or(0))
                    .cloned()
                {
                    map.remove(&oldest_key);
                }
            }
            map.insert(
                id.clone(),
                ProxyTarget {
                    url: upstream_url.to_string(),
                    user_agent: ua,
                    referer: referer.map(ToString::to_string),
                    origin: origin.map(ToString::to_string),
                },
            );
        }
        format!("http://{}/stream/{}/{id}", self.addr, self.session_token)
    }

    pub fn local_addr(&self) -> SocketAddr {
        self.addr
    }

    pub fn session_token(&self) -> &str {
        &self.session_token
    }
}

async fn handle_connection(
    stream: TcpStream,
    targets: Arc<RwLock<HashMap<String, ProxyTarget>>>,
    client: reqwest::Client,
    session_token: Arc<str>,
) -> Result<(), std::io::Error> {
    let (reader, mut writer) = stream.into_split();
    let mut buf_reader = BufReader::new(reader);

    let mut request_line = String::new();
    if buf_reader.read_line(&mut request_line).await? == 0 {
        return Ok(());
    }
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let path = parts.next().unwrap_or("");

    let mut range_header: Option<String> = None;
    loop {
        let mut line = String::new();
        let n = buf_reader.read_line(&mut line).await?;
        if n == 0 || line == "\r\n" || line == "\n" {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            if k.trim().eq_ignore_ascii_case("range") {
                range_header = Some(v.trim().to_string());
            }
        }
    }

    let is_head = method.eq_ignore_ascii_case("HEAD");
    if !method.eq_ignore_ascii_case("GET") && !is_head {
        writer
            .write_all(b"HTTP/1.1 405 Method Not Allowed\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .await?;
        return Ok(());
    }

    let Some(rest) = path.strip_prefix("/stream/") else {
        writer
            .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .await?;
        return Ok(());
    };
    let rest = rest.split('?').next().unwrap_or(rest);
    let Some((req_token, id)) = rest.split_once('/') else {
        writer
            .write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .await?;
        return Ok(());
    };
    if !constant_time_eq(req_token.as_bytes(), session_token.as_bytes()) {
        writer
            .write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .await?;
        return Ok(());
    }

    let target = {
        let map = targets.read().await;
        map.get(id).cloned()
    };

    let Some(target) = target else {
        writer
            .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .await?;
        return Ok(());
    };

    let mut resp = None;
    for attempt in 0..2 {
        let mut req = client
            .get(&target.url)
            .header(USER_AGENT, &target.user_agent);
        if let Some(ref referer) = target.referer {
            req = req.header(REFERER, referer);
        }
        if let Some(ref origin) = target.origin {
            req = req.header(ORIGIN, origin);
        }
        if let Some(range) = &range_header {
            req = req.header(RANGE, range);
        }
        match req.send().await {
            Ok(r) if r.status().is_server_error() && attempt == 0 => {
                tokio::time::sleep(std::time::Duration::from_millis(200)).await;
                continue;
            }
            Ok(r) => {
                if !r.status().is_success() {
                    crate::diagnostics::log_line(&format!(
                        "[Nocturne] StreamProxy upstream HTTP {} for id={id}",
                        r.status()
                    ));
                }
                resp = Some(r);
                break;
            }
            Err(e) if attempt == 0 => {
                crate::diagnostics::log_line(&format!(
                    "[Nocturne] StreamProxy upstream error (retrying): {e}"
                ));
                tokio::time::sleep(std::time::Duration::from_millis(200)).await;
                continue;
            }
            Err(e) => {
                crate::diagnostics::log_line(&format!(
                    "[Nocturne] StreamProxy upstream failed: {e}"
                ));
                writer
                    .write_all(b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                    .await?;
                return Ok(());
            }
        }
    }
    let mut resp = match resp {
        Some(r) => r,
        None => {
            writer
                .write_all(
                    b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                )
                .await?;
            return Ok(());
        }
    };

    let status = resp.status();
    let reason = status.canonical_reason().unwrap_or("OK");
    let mut header_buf = format!(
        "HTTP/1.1 {} {reason}\r\nConnection: close\r\n",
        status.as_u16()
    );

    if let Some(ct) = resp
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
    {
        header_buf.push_str(&format!("Content-Type: {ct}\r\n"));
    }
    if let Some(cl) = resp
        .headers()
        .get(CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
    {
        header_buf.push_str(&format!("Content-Length: {cl}\r\n"));
    }
    if let Some(cr) = resp
        .headers()
        .get(CONTENT_RANGE)
        .and_then(|v| v.to_str().ok())
    {
        header_buf.push_str(&format!("Content-Range: {cr}\r\n"));
    }
    let ar = resp
        .headers()
        .get(ACCEPT_RANGES)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("bytes");
    header_buf.push_str(&format!("Accept-Ranges: {ar}\r\n\r\n"));

    writer.write_all(header_buf.as_bytes()).await?;

    if !is_head {
        loop {
            match resp.chunk().await {
                Ok(Some(chunk)) => {
                    if writer.write_all(&chunk).await.is_err() {
                        break;
                    }
                }
                Ok(None) => break,
                Err(e) => {
                    crate::diagnostics::log_line(&format!(
                        "[Nocturne] StreamProxy upstream chunk interrupted for id={id}: {e}"
                    ));
                    break;
                }
            }
        }
    }
    let _ = writer.flush().await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn proxy_forwards_range_requests_and_streams_partial_content() {
        let upstream = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let upstream_addr = upstream.local_addr().unwrap();

        tokio::spawn(async move {
            let (mut sock, _) = upstream.accept().await.unwrap();
            let mut buf = [0u8; 512];
            let _ = tokio::io::AsyncReadExt::read(&mut sock, &mut buf).await;
            let body = b"2345";
            let resp = format!(
                "HTTP/1.1 206 Partial Content\r\nContent-Type: audio/webm\r\nContent-Range: bytes 2-5/10\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            sock.write_all(resp.as_bytes()).await.unwrap();
            sock.write_all(body).await.unwrap();
        });

        let proxy = StreamProxy::start().await.unwrap();
        let proxied_url = proxy
            .register(&format!("http://{upstream_addr}/audio.webm"), None)
            .await;

        let resp = reqwest::Client::new()
            .get(&proxied_url)
            .header(RANGE, "bytes=2-5")
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), reqwest::StatusCode::PARTIAL_CONTENT);
        assert_eq!(resp.bytes().await.unwrap().as_ref(), b"2345");
    }

    #[tokio::test]
    async fn proxy_rejects_missing_or_invalid_session_token_with_403() {
        let proxy = StreamProxy::start().await.unwrap();
        let addr = proxy.local_addr();
        let client = reqwest::Client::new();

        // Missing token segment (/stream/1) -> 403 Forbidden
        let resp = client
            .get(format!("http://{addr}/stream/1"))
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), reqwest::StatusCode::FORBIDDEN);

        // Wrong token segment (/stream/wrong/1) -> 403 Forbidden
        let resp = client
            .get(format!("http://{addr}/stream/wrongtoken/1"))
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), reqwest::StatusCode::FORBIDDEN);

        // Valid token but unknown target id -> 404 Not Found
        let resp = client
            .get(format!(
                "http://{addr}/stream/{}/999",
                proxy.session_token()
            ))
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), reqwest::StatusCode::NOT_FOUND);
    }
}
