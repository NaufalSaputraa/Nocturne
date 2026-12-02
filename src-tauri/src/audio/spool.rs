use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use reqwest::header::{RANGE, REFERER, USER_AGENT};
use tokio::sync::watch;

use crate::diagnostics::log_line;
use crate::extractor::cache::LruDiskCache;
use crate::extractor::ytmusic_client::YtMusicHandle;
use crate::models::AppError;

/// Bytes required before opening the decoder (~several seconds of AAC/Opus audio).
pub const PREROLL_BYTES: usize = 256 * 1024;
/// Bounded HTTP range size per upstream request (prevents CDN throttling/drops).
pub const RANGE_CHUNK_BYTES: u64 = 1024 * 1024;
const READ_WAIT_TIMEOUT: Duration = Duration::from_secs(20);
const CHUNK_STALL_TIMEOUT: Duration = Duration::from_secs(8);
const MAX_CHUNK_RETRIES: u32 = 3;
const MAX_SPOOL_BYTES: usize = 128 * 1024 * 1024;

enum SpoolStorage {
    File { file: File, len: usize },
    Memory(Vec<u8>),
}

impl SpoolStorage {
    fn open_temp_or_memory(cache_dir: Option<&Path>) -> Self {
        if let Some(dir) = cache_dir {
            let _ = std::fs::create_dir_all(dir);
            if let Ok(file) = tempfile::tempfile_in(dir) {
                return Self::File { file, len: 0 };
            }
        }
        if let Ok(file) = tempfile::tempfile() {
            return Self::File { file, len: 0 };
        }
        Self::Memory(Vec::with_capacity(PREROLL_BYTES * 2))
    }

    fn len(&self) -> usize {
        match self {
            Self::File { len, .. } => *len,
            Self::Memory(buf) => buf.len(),
        }
    }

    fn append(&mut self, data: &[u8]) -> io::Result<()> {
        if self.len().saturating_add(data.len()) > MAX_SPOOL_BYTES {
            return Err(io::Error::other("progressive spool exceeded 128 MiB limit"));
        }
        match self {
            Self::File { file, len } => {
                file.seek(SeekFrom::Start(*len as u64))?;
                file.write_all(data)?;
                *len += data.len();
                Ok(())
            }
            Self::Memory(buf) => {
                buf.extend_from_slice(data);
                Ok(())
            }
        }
    }

    fn read_at(&mut self, offset: usize, dst: &mut [u8]) -> io::Result<usize> {
        let len = self.len();
        if offset >= len || dst.is_empty() {
            return Ok(0);
        }
        let max_read = dst.len().min(len - offset);
        match self {
            Self::File { file, .. } => {
                file.seek(SeekFrom::Start(offset as u64))?;
                file.read(&mut dst[..max_read])
            }
            Self::Memory(buf) => {
                dst[..max_read].copy_from_slice(&buf[offset..offset + max_read]);
                Ok(max_read)
            }
        }
    }

    fn read_all(&mut self) -> io::Result<Vec<u8>> {
        let total = self.len();
        let mut out = vec![0u8; total];
        let mut off = 0usize;
        while off < total {
            let n = self.read_at(off, &mut out[off..])?;
            if n == 0 {
                out.truncate(off);
                break;
            }
            off += n;
        }
        Ok(out)
    }
}

struct SpoolInner {
    storage: SpoolStorage,
    total: Option<u64>,
    complete: bool,
    failed: Option<String>,
    cancelled: bool,
}

struct SpoolShared {
    inner: Mutex<SpoolInner>,
    notify: Condvar,
    progress_tx: watch::Sender<usize>,
}

/// Progressive audio byte spool supporting instant 256 KB preroll, HTTP range resume, and `sidx` splicing.
#[derive(Clone)]
pub struct ProgressiveSpool {
    shared: Arc<SpoolShared>,
    progress_rx: watch::Receiver<usize>,
}

impl ProgressiveSpool {
    /// Creates an already-complete spool backed by an existing local audio file (zero copy).
    pub fn from_local_file(path: &Path) -> Result<Self, AppError> {
        let file = File::open(path)?;
        let len_u64 = file.metadata()?.len();
        let len = usize::try_from(len_u64).map_err(|_| {
            AppError::Audio("Local audio file exceeds addressable size".to_string())
        })?;
        let (progress_tx, progress_rx) = watch::channel(len);
        let shared = Arc::new(SpoolShared {
            inner: Mutex::new(SpoolInner {
                storage: SpoolStorage::File { file, len },
                total: Some(len_u64),
                complete: true,
                failed: None,
                cancelled: false,
            }),
            notify: Condvar::new(),
            progress_tx,
        });
        Ok(Self {
            shared,
            progress_rx,
        })
    }

    /// Creates an in-memory spool fed manually (primarily for tests).
    pub fn in_memory(total: Option<u64>) -> Self {
        let (progress_tx, progress_rx) = watch::channel(0usize);
        let shared = Arc::new(SpoolShared {
            inner: Mutex::new(SpoolInner {
                storage: SpoolStorage::Memory(Vec::new()),
                total,
                complete: false,
                failed: None,
                cancelled: false,
            }),
            notify: Condvar::new(),
            progress_tx,
        });
        Self {
            shared,
            progress_rx,
        }
    }

    /// Spawns a bounded 1 MiB HTTP Range downloader feeding this spool while it plays.
    pub fn from_http_ranged(
        rt: &tokio::runtime::Handle,
        url: String,
        user_agent: Option<String>,
        cache_dir: Option<PathBuf>,
        disk_cache_commit: Option<(Arc<LruDiskCache>, String, String)>,
        ytmusic_renew: Option<(YtMusicHandle, String)>,
    ) -> Self {
        let storage = SpoolStorage::open_temp_or_memory(cache_dir.as_deref());
        let (progress_tx, progress_rx) = watch::channel(0usize);
        let shared = Arc::new(SpoolShared {
            inner: Mutex::new(SpoolInner {
                storage,
                total: None,
                complete: false,
                failed: None,
                cancelled: false,
            }),
            notify: Condvar::new(),
            progress_tx,
        });

        let bg_shared = Arc::clone(&shared);
        rt.spawn(async move {
            download_ranged_into_spool(
                bg_shared,
                url,
                user_agent,
                disk_cache_commit,
                ytmusic_renew,
            )
            .await;
        });

        Self {
            shared,
            progress_rx,
        }
    }

    /// Appends bytes directly to the spool (useful for unit tests and synthetic feeds).
    pub fn append_bytes(&self, bytes: &[u8]) -> io::Result<()> {
        let new_len = {
            let mut guard = self.shared.inner.lock().unwrap_or_else(|p| p.into_inner());
            guard.storage.append(bytes)?;
            guard.storage.len()
        };
        let _ = self.shared.progress_tx.send(new_len);
        self.shared.notify.notify_all();
        Ok(())
    }

    /// Marks the spool complete or failed and wakes all awaiting readers.
    pub fn finish(&self, failed: Option<String>) {
        let final_len = {
            let mut guard = self.shared.inner.lock().unwrap_or_else(|p| p.into_inner());
            guard.complete = true;
            if failed.is_some() {
                guard.failed = failed;
            }
            guard.storage.len()
        };
        let _ = self.shared.progress_tx.send(final_len);
        self.shared.notify.notify_all();
    }

    /// Cancels background download and immediately unblocks any waiting decoder reader.
    pub fn cancel(&self) {
        let len = {
            let mut guard = self.shared.inner.lock().unwrap_or_else(|p| p.into_inner());
            guard.cancelled = true;
            guard.complete = true;
            guard.storage.len()
        };
        let _ = self.shared.progress_tx.send(len);
        self.shared.notify.notify_all();
    }

    /// Waits asynchronously until at least `PREROLL_BYTES` arrive or the download concludes.
    pub async fn wait_preroll(&self, timeout: Duration) -> Result<(), AppError> {
        let mut rx = self.progress_rx.clone();
        let deadline = tokio::time::Instant::now() + timeout;

        loop {
            {
                let guard = self.shared.inner.lock().unwrap_or_else(|p| p.into_inner());
                if guard.cancelled {
                    return Err(AppError::Audio("Audio spool cancelled".to_string()));
                }
                if let Some(ref err) = guard.failed {
                    return Err(AppError::Audio(format!("Spool download failed: {err}")));
                }
                if guard.storage.len() >= PREROLL_BYTES || guard.complete {
                    return Ok(());
                }
            }

            let now = tokio::time::Instant::now();
            if now >= deadline {
                return Err(AppError::Audio(
                    "Timed out waiting for 256 KB audio preroll".to_string(),
                ));
            }

            let remaining = deadline.saturating_duration_since(now);
            match tokio::time::timeout(remaining, rx.changed()).await {
                Ok(Ok(())) => continue,
                Ok(Err(_)) => continue,
                Err(_) => {
                    return Err(AppError::Audio(
                        "Timed out waiting for 256 KB audio preroll".to_string(),
                    ));
                }
            }
        }
    }

    /// Copies up to `max_len` bytes from the beginning of the spool.
    pub fn front_bytes(&self, max_len: usize) -> Vec<u8> {
        let mut guard = self.shared.inner.lock().unwrap_or_else(|p| p.into_inner());
        let avail = guard.storage.len().min(max_len);
        let mut out = vec![0u8; avail];
        let _ = guard.storage.read_at(0, &mut out);
        out
    }

    /// Opens a sequential/seekable blocking reader starting at byte 0.
    pub fn reader(&self) -> SpoolReader {
        SpoolReader {
            shared: Arc::clone(&self.shared),
            pos: 0,
            splice: None,
        }
    }

    /// Opens a virtual cursor splicing `0..head_end` directly onto `graft_offset..` for instant DASH seeks.
    pub fn spliced(&self, head_end: usize, graft_offset: usize) -> SpoolReader {
        SpoolReader {
            shared: Arc::clone(&self.shared),
            pos: 0,
            splice: Some((head_end, graft_offset)),
        }
    }

    pub fn arrived(&self) -> usize {
        self.shared
            .inner
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .storage
            .len()
    }

    pub fn is_complete(&self) -> bool {
        let guard = self.shared.inner.lock().unwrap_or_else(|p| p.into_inner());
        guard.complete && guard.failed.is_none() && !guard.cancelled
    }

    pub fn total(&self) -> Option<u64> {
        self.shared
            .inner
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .total
    }

    pub fn is_cancelled(&self) -> bool {
        self.shared
            .inner
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .cancelled
    }
}

/// Blocking `Read + Seek` reader over a `ProgressiveSpool` (optionally spliced for DASH `sidx` seek).
pub struct SpoolReader {
    shared: Arc<SpoolShared>,
    pos: u64,
    splice: Option<(usize, usize)>,
}

impl SpoolReader {
    fn map_physical(&self, logical: u64) -> Option<u64> {
        match self.splice {
            None => Some(logical),
            Some((head_end, graft)) => {
                let h = head_end as u64;
                if logical < h {
                    Some(logical)
                } else {
                    (graft as u64).checked_add(logical - h)
                }
            }
        }
    }

    fn logical_len(&self, phys_total: u64) -> u64 {
        match self.splice {
            None => phys_total,
            Some((head_end, graft)) => {
                let tail = phys_total.saturating_sub(graft as u64);
                (head_end as u64).saturating_add(tail)
            }
        }
    }
}

impl Read for SpoolReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }

        let Some(phys_pos_u64) = self.map_physical(self.pos) else {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "spool read offset overflow",
            ));
        };
        let phys_pos = usize::try_from(phys_pos_u64)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "offset exceeds usize"))?;

        let deadline = Instant::now() + READ_WAIT_TIMEOUT;
        let mut guard = self.shared.inner.lock().unwrap_or_else(|p| p.into_inner());

        while phys_pos >= guard.storage.len() {
            if guard.cancelled {
                return Err(io::Error::new(
                    io::ErrorKind::Interrupted,
                    "audio spool cancelled",
                ));
            }
            if let Some(ref err) = guard.failed {
                return Err(io::Error::other(err.clone()));
            }
            if guard.complete {
                return Ok(0);
            }
            if let Some(total) = guard.total {
                if phys_pos_u64 >= total {
                    return Ok(0);
                }
            }
            let now = Instant::now();
            if now >= deadline {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "timed out waiting for audio bytes",
                ));
            }
            let wait_for = deadline.saturating_duration_since(now);
            let (next_guard, wait_res) = self
                .shared
                .notify
                .wait_timeout(guard, wait_for)
                .unwrap_or_else(|p| p.into_inner());
            guard = next_guard;
            if wait_res.timed_out() && phys_pos >= guard.storage.len() && !guard.complete {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "timed out waiting for audio bytes",
                ));
            }
        }

        let allowed = match self.splice {
            Some((head_end, _)) if (self.pos as usize) < head_end => {
                buf.len().min(head_end - (self.pos as usize))
            }
            _ => buf.len(),
        };
        let n = guard.storage.read_at(phys_pos, &mut buf[..allowed])?;
        self.pos = self.pos.saturating_add(n as u64);
        Ok(n)
    }
}

impl Seek for SpoolReader {
    fn seek(&mut self, style: SeekFrom) -> io::Result<u64> {
        let base_end: Option<i128> = {
            let guard = self.shared.inner.lock().unwrap_or_else(|p| p.into_inner());
            let phys_len = if guard.complete {
                Some(guard.storage.len() as u64)
            } else {
                guard.total
            };
            phys_len.map(|l| i128::from(self.logical_len(l)))
        };

        let target: i128 = match style {
            SeekFrom::Start(p) => i128::from(p),
            SeekFrom::Current(delta) => i128::from(self.pos) + i128::from(delta),
            SeekFrom::End(delta) => {
                let Some(end) = base_end else {
                    return Err(io::Error::new(
                        io::ErrorKind::Unsupported,
                        "cannot seek from end before track length is known",
                    ));
                };
                end + i128::from(delta)
            }
        };

        if target < 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "cannot seek before byte 0",
            ));
        }
        self.pos = u64::try_from(target)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "seek position overflow"))?;
        Ok(self.pos)
    }
}

fn parse_content_range_total(header_val: &str) -> Option<u64> {
    let (_, total_part) = header_val.split_once('/')?;
    let trimmed = total_part.trim();
    if trimmed == "*" {
        return None;
    }
    trimmed.parse::<u64>().ok()
}

async fn download_ranged_into_spool(
    shared: Arc<SpoolShared>,
    mut url: String,
    mut user_agent: Option<String>,
    disk_cache_commit: Option<(Arc<LruDiskCache>, String, String)>,
    ytmusic_renew: Option<(YtMusicHandle, String)>,
) {
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .pool_max_idle_per_host(4)
        .build()
        .unwrap_or_else(|_| reqwest::Client::new());

    let mut offset: u64 = 0;
    let mut known_total: Option<u64> = None;
    let mut failures: u32 = 0;
    let mut renewed_at: Option<u64> = None;

    loop {
        if shared
            .inner
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .cancelled
        {
            return;
        }
        if known_total.is_some_and(|tot| offset >= tot) {
            break;
        }

        let range_end = match known_total {
            Some(tot) => offset.saturating_add(RANGE_CHUNK_BYTES - 1).min(tot - 1),
            None => offset.saturating_add(RANGE_CHUNK_BYTES - 1),
        };
        let mut req = client
            .get(&url)
            .header(RANGE, format!("bytes={offset}-{range_end}"));
        if let Some(ref ua) = user_agent {
            req = req.header(USER_AGENT, ua);
        }
        if ytmusic_renew.is_some() {
            req = req.header(REFERER, "https://music.youtube.com/");
        }

        let resp_res = tokio::time::timeout(CHUNK_STALL_TIMEOUT, req.send()).await;
        let mut resp = match resp_res {
            Ok(Ok(r)) => r,
            Ok(Err(err)) => {
                failures += 1;
                if failures > MAX_CHUNK_RETRIES {
                    finish_shared(&shared, Some(format!("HTTP error at byte {offset}: {err}")));
                    return;
                }
                tokio::time::sleep(Duration::from_millis(150)).await;
                continue;
            }
            Err(_) => {
                failures += 1;
                if failures > MAX_CHUNK_RETRIES {
                    finish_shared(&shared, Some(format!("Timeout at byte {offset}")));
                    return;
                }
                continue;
            }
        };

        let status = resp.status();
        if status.as_u16() == 416 && offset > 0 && known_total.is_none() {
            break;
        }
        if (status.as_u16() == 403 || status.as_u16() == 410) && renewed_at != Some(offset) {
            if let Some((ref handle, ref video_id)) = ytmusic_renew {
                renewed_at = Some(offset);
                log_line(&format!(
                    "[Nocturne] Spool HTTP {} at byte {} for {}; renewing URL via ytmusic-rs",
                    status.as_u16(),
                    offset,
                    video_id
                ));
                if let Ok(Ok(fresh)) = tokio::time::timeout(
                    Duration::from_secs(10),
                    handle.client().best_audio(video_id),
                )
                .await
                {
                    url = fresh.url;
                    user_agent = Some(fresh.user_agent.to_string());
                    failures = 0;
                    continue;
                }
            }
        }
        if !status.is_success() {
            failures += 1;
            if failures > MAX_CHUNK_RETRIES || status.is_client_error() {
                finish_shared(
                    &shared,
                    Some(format!("HTTP {} at byte {offset}", status.as_u16())),
                );
                return;
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
            continue;
        }

        if known_total.is_none() {
            let parsed_total = resp
                .headers()
                .get(reqwest::header::CONTENT_RANGE)
                .and_then(|h| h.to_str().ok())
                .and_then(parse_content_range_total)
                .or_else(|| {
                    (status == reqwest::StatusCode::OK)
                        .then(|| resp.content_length())
                        .flatten()
                });
            if let Some(tot) = parsed_total {
                known_total = Some(tot);
                shared.inner.lock().unwrap_or_else(|p| p.into_inner()).total = Some(tot);
            }
        }

        let is_unbounded_200 = status == reqwest::StatusCode::OK;
        let mut received_in_req = 0u64;
        let mut chunk_failed = false;

        loop {
            if shared
                .inner
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .cancelled
            {
                return;
            }
            match tokio::time::timeout(CHUNK_STALL_TIMEOUT, resp.chunk()).await {
                Ok(Ok(Some(chunk))) => {
                    failures = 0;
                    if chunk.is_empty() {
                        continue;
                    }
                    let mut slice = chunk.as_ref();
                    if is_unbounded_200 && received_in_req < offset {
                        let skip = (offset - received_in_req) as usize;
                        if skip >= slice.len() {
                            received_in_req += slice.len() as u64;
                            continue;
                        }
                        received_in_req += skip as u64;
                        slice = &slice[skip..];
                    }
                    received_in_req += slice.len() as u64;
                    offset += slice.len() as u64;

                    let append_res = {
                        let mut guard = shared.inner.lock().unwrap_or_else(|p| p.into_inner());
                        guard.storage.append(slice).map(|()| guard.storage.len())
                    };
                    match append_res {
                        Ok(new_len) => {
                            let _ = shared.progress_tx.send(new_len);
                            shared.notify.notify_all();
                        }
                        Err(err) => {
                            finish_shared(&shared, Some(err.to_string()));
                            return;
                        }
                    }
                }
                Ok(Ok(None)) => break,
                Ok(Err(err)) => {
                    failures += 1;
                    chunk_failed = true;
                    if failures > MAX_CHUNK_RETRIES {
                        finish_shared(
                            &shared,
                            Some(format!("Chunk stream error at {offset}: {err}")),
                        );
                        return;
                    }
                    break;
                }
                Err(_) => {
                    failures += 1;
                    chunk_failed = true;
                    if failures > MAX_CHUNK_RETRIES {
                        finish_shared(&shared, Some(format!("Chunk stall at {offset}")));
                        return;
                    }
                    break;
                }
            }
        }

        if chunk_failed {
            continue;
        }
        if is_unbounded_200 {
            break;
        }
        if received_in_req == 0 && known_total.is_none() {
            break;
        }
    }

    finish_shared(&shared, None);

    if let Some((cache, vid, fmt)) = disk_cache_commit {
        if cache.get_path(&vid).is_none() {
            let shared_for_cache = Arc::clone(&shared);
            let _ = tokio::task::spawn_blocking(move || {
                let bytes = {
                    let mut guard = shared_for_cache
                        .inner
                        .lock()
                        .unwrap_or_else(|p| p.into_inner());
                    if !guard.complete || guard.cancelled || guard.failed.is_some() {
                        return;
                    }
                    if let Some(expected) = guard.total {
                        if (guard.storage.len() as u64) < expected {
                            return;
                        }
                    }
                    guard.storage.read_all().ok()
                };
                if let Some(data) = bytes.filter(|b| !b.is_empty()) {
                    if cache.get_path(&vid).is_none() {
                        let _ = cache.put_bytes(&vid, &fmt, &data);
                    }
                }
            })
            .await;
        }
    }
}

fn finish_shared(shared: &Arc<SpoolShared>, failed: Option<String>) {
    let final_len = {
        let mut guard = shared.inner.lock().unwrap_or_else(|p| p.into_inner());
        guard.complete = true;
        if failed.is_some() {
            guard.failed = failed;
        }
        guard.storage.len()
    };
    let _ = shared.progress_tx.send(final_len);
    shared.notify.notify_all();
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    #[test]
    fn spool_serves_progressive_bytes_and_spliced_cursor_for_instant_seek() {
        let spool = ProgressiveSpool::in_memory(Some(10));
        spool.append_bytes(&[0, 1, 2, 3, 4]).unwrap();
        let mut reader = spool.reader();
        let mut out = [0u8; 5];
        assert_eq!(reader.read(&mut out).unwrap(), 5);
        assert_eq!(&out, &[0, 1, 2, 3, 4]);

        spool.append_bytes(&[5, 6, 7, 8, 9]).unwrap();
        spool.finish(None);

        assert_eq!(reader.seek(SeekFrom::Start(0)).unwrap(), 0);
        let mut all = Vec::new();
        reader.read_to_end(&mut all).unwrap();
        assert_eq!(all, vec![0, 1, 2, 3, 4, 5, 6, 7, 8, 9]);

        let mut spliced = spool.spliced(3, 7);
        assert_eq!(spliced.seek(SeekFrom::End(0)).unwrap(), 6);
        assert_eq!(spliced.seek(SeekFrom::Start(0)).unwrap(), 0);
        let mut spliced_bytes = Vec::new();
        spliced.read_to_end(&mut spliced_bytes).unwrap();
        assert_eq!(spliced_bytes, vec![0, 1, 2, 7, 8, 9]);
    }

    #[test]
    fn spool_cancel_wakes_blocked_reader_immediately() {
        let spool = ProgressiveSpool::in_memory(Some(1024));
        let bg = spool.clone();
        let reader_thread = std::thread::spawn(move || {
            let mut r = bg.reader();
            let mut buf = [0u8; 8];
            r.read(&mut buf)
        });

        std::thread::sleep(Duration::from_millis(30));
        spool.cancel();

        let res = reader_thread.join().unwrap();
        assert!(res.is_err());
        assert_eq!(res.unwrap_err().kind(), io::ErrorKind::Interrupted);
    }

    #[tokio::test]
    async fn spool_ranged_http_downloads_chunks_and_populates_disk_cache() {
        let payload = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ".to_vec();
        let total = payload.len();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();

        tokio::spawn(async move {
            if let Ok((mut sock, _)) = listener.accept().await {
                let mut req_buf = [0u8; 1024];
                let _ = sock.read(&mut req_buf).await;
                let end = total - 1;
                let hdr = format!(
                    "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 0-{end}/{total}\r\nContent-Length: {total}\r\nConnection: close\r\n\r\n"
                );
                let _ = sock.write_all(hdr.as_bytes()).await;
                let _ = sock.write_all(&payload).await;
                let _ = sock.flush().await;
            }
        });

        let cache_dir = tempfile::tempdir().unwrap();
        let disk_cache =
            Arc::new(LruDiskCache::new(cache_dir.path().to_path_buf(), 10 * 1024 * 1024).unwrap());
        let rt = tokio::runtime::Handle::current();

        let spool = ProgressiveSpool::from_http_ranged(
            &rt,
            format!("http://{addr}/audio.m4a"),
            Some("NocturneTest/1.0".to_string()),
            Some(cache_dir.path().to_path_buf()),
            Some((
                Arc::clone(&disk_cache),
                "spool_vid1".to_string(),
                "m4a".to_string(),
            )),
            None,
        );

        spool.wait_preroll(Duration::from_secs(3)).await.unwrap();
        assert_eq!(spool.front_bytes(6), b"012345");

        let mut cached_path = None;
        for _ in 0..25 {
            tokio::time::sleep(Duration::from_millis(25)).await;
            if let Some(p) = disk_cache.get_path("spool_vid1") {
                cached_path = Some(p);
                break;
            }
        }
        assert!(cached_path.is_some());
    }
}
