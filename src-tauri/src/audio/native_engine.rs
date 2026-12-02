use std::num::NonZero;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use ardftsrc::RealtimeResampler;
use cpal::traits::{DeviceTrait as _, HostTrait as _};
use rodio::buffer::SamplesBuffer;
use rodio::{Decoder, DeviceSinkBuilder, MixerDeviceSink, Player, Source};

use crate::audio::aac::Aac;
use crate::audio::dsp::{AudioCue, BufferPool, DspChain, PacedChunk, SharedEq, SharedGain};
use crate::audio::engine::{AudioBackend, BackendState};
use crate::audio::mp4_index::{Mp4Trim, Segments, TrimmedSource};
use crate::audio::spectrum::SharedSpectrumTap;
use crate::audio::spool::{ProgressiveSpool, SpoolReader, PREROLL_BYTES};
use crate::diagnostics::log_line;
use crate::extractor::cache::LruDiskCache;
use crate::extractor::ytmusic_client::YtMusicHandle;
use crate::models::{AppError, AudioDeviceInfo, StreamSource};

const QUEUED_CHUNKS: usize = 26;
const CHUNK_FRAMES: usize = 4096;
const TAIL_FRAMES: usize = 1024;
const DRAIN_POLL: Duration = Duration::from_millis(10);
const DEFAULT_BUFFER_FRAMES: u32 = 2048;
const PREROLL_TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Clone, Default)]
struct NativeTelemetry {
    position_ms: u64,
    duration_ms: u64,
    is_playing: bool,
    is_buffering: bool,
    eof_reached: bool,
    playback_failed: bool,
    gapless_advanced: bool,
}

impl NativeTelemetry {
    fn take_state(&mut self) -> BackendState {
        let gapless_advanced = std::mem::replace(&mut self.gapless_advanced, false);
        let eof_reached = std::mem::replace(&mut self.eof_reached, false);
        let playback_failed = std::mem::replace(&mut self.playback_failed, false);
        BackendState {
            position_ms: self.position_ms,
            duration_ms: self.duration_ms,
            is_playing: self.is_playing,
            is_buffering: self.is_buffering,
            eof_reached,
            playback_failed,
            gapless_advanced,
        }
    }
}

struct PreparedTrack {
    video_id: String,
    spool: ProgressiveSpool,
    segments: Option<Segments>,
    trim: Option<Mp4Trim>,
    is_local: bool,
    duration_ms: u64,
    preamp_scale: f64,
}

type BoxedSource = Box<dyn Source<Item = f32> + Send>;
type DecodedSource = (BoxedSource, u16, u32, u64);

struct ActivePlayback {
    spool: ProgressiveSpool,
    segments: Option<Segments>,
    trim: Option<Mp4Trim>,
    source: BoxedSource,
    source_channels: u16,
    source_rate: u32,
    is_local: bool,
    base_position_ms: u64,
    duration_ms: u64,
}

struct GaplessPendingMeta {
    old_base_ms: u64,
    old_duration_ms: u64,
    next_duration_ms: u64,
    next_preamp_scale: f64,
}

enum NativeCmd {
    Load {
        video_id: String,
        url: String,
        source: StreamSource,
        user_agent: Option<String>,
        preamp_scale: f64,
        initial_volume: f32,
        reply: mpsc::SyncSender<Result<(), AppError>>,
    },
    SetPaused(bool),
    SeekMs(u64),
    SetVolume(f32, f64),
    SetAudioDevice {
        name: String,
        reply: mpsc::SyncSender<Result<(), AppError>>,
    },
    Stop,
    Shutdown,
}

/// Pure-Rust native audio engine backed by `rodio` + `cpal` + `symphonia` + `rusty_aac` + `ardftsrc`.
///
/// Owns all `!Send` CPAL/WASAPI stream handles strictly on a dedicated background audio thread.
pub struct NativeAudioEngine {
    cmd_tx: mpsc::Sender<NativeCmd>,
    telemetry: Arc<Mutex<NativeTelemetry>>,
    eq: SharedEq,
    gain: SharedGain,
    spectrum_tap: SharedSpectrumTap,
    rt: tokio::runtime::Handle,
    ytmusic: YtMusicHandle,
    disk_cache: Option<Arc<LruDiskCache>>,
    spool_dir: PathBuf,
    ready_next: Arc<Mutex<Option<PreparedTrack>>>,
    next_gen: Arc<AtomicU64>,
    volume: f32,
    preamp_scale: f64,
    thread_handle: Option<JoinHandle<()>>,
}

impl NativeAudioEngine {
    /// Starts the dedicated native CPAL/rodio audio thread and verifies output device availability.
    pub fn new(
        rt: tokio::runtime::Handle,
        ytmusic: YtMusicHandle,
        disk_cache: Option<Arc<LruDiskCache>>,
        spool_dir: PathBuf,
        initial_device: Option<&str>,
    ) -> Result<Self, AppError> {
        let _ = std::fs::create_dir_all(&spool_dir);
        let (cmd_tx, cmd_rx) = mpsc::channel::<NativeCmd>();
        let (init_tx, init_rx) = mpsc::sync_channel::<Result<(), AppError>>(1);
        let telemetry = Arc::new(Mutex::new(NativeTelemetry::default()));
        let eq = SharedEq::new();
        let gain = SharedGain::new(0.8);
        let spectrum_tap = SharedSpectrumTap::new();
        let ready_next: Arc<Mutex<Option<PreparedTrack>>> = Arc::new(Mutex::new(None));
        let next_gen = Arc::new(AtomicU64::new(0));
        let requested_device = initial_device
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("auto")
            .to_string();

        let t_telemetry = Arc::clone(&telemetry);
        let t_eq = eq.clone();
        let t_gain = gain.clone();
        let t_spectrum_tap = spectrum_tap.clone();
        let t_rt = rt.clone();
        let t_ytmusic = ytmusic.clone();
        let t_disk_cache = disk_cache.clone();
        let t_spool_dir = spool_dir.clone();
        let t_ready_next = Arc::clone(&ready_next);

        let handle = std::thread::Builder::new()
            .name("nocturne-native-audio".to_string())
            .spawn(move || {
                audio_thread_main(
                    requested_device,
                    cmd_rx,
                    init_tx,
                    t_telemetry,
                    t_eq,
                    t_gain,
                    t_spectrum_tap,
                    t_rt,
                    t_ytmusic,
                    t_disk_cache,
                    t_spool_dir,
                    t_ready_next,
                );
            })
            .map_err(|e| AppError::Audio(format!("Failed to spawn native audio thread: {e}")))?;

        match init_rx.recv_timeout(Duration::from_secs(4)) {
            Ok(Ok(())) => Ok(Self {
                cmd_tx,
                telemetry,
                eq,
                gain,
                spectrum_tap,
                rt,
                ytmusic,
                disk_cache,
                spool_dir,
                ready_next,
                next_gen,
                volume: 0.8,
                preamp_scale: 1.0,
                thread_handle: Some(handle),
            }),
            Ok(Err(err)) => {
                let _ = handle.join();
                Err(err)
            }
            Err(_) => Err(AppError::Audio(
                "Native audio thread initialization timed out".to_string(),
            )),
        }
    }

    pub fn spectrum_tap(&self) -> SharedSpectrumTap {
        self.spectrum_tap.clone()
    }

    fn cancel_ready_next(&self) {
        self.next_gen.fetch_add(1, Ordering::AcqRel);
        if let Some(prev) = self
            .ready_next
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .take()
        {
            prev.spool.cancel();
        }
    }
}

impl Drop for NativeAudioEngine {
    fn drop(&mut self) {
        self.cancel_ready_next();
        let _ = self.cmd_tx.send(NativeCmd::Shutdown);
        if let Some(handle) = self.thread_handle.take() {
            let _ = handle.join();
        }
    }
}

impl AudioBackend for NativeAudioEngine {
    fn load_and_play(
        &mut self,
        url: &str,
        preamp_scale: f64,
        initial_volume: f32,
    ) -> Result<(), AppError> {
        let source = if Path::new(url).is_file() {
            StreamSource::LocalFile
        } else {
            StreamSource::YtMusic
        };
        self.load_track_stream("", "auto", url, source, None, preamp_scale, initial_volume)
    }

    fn load_track_stream(
        &mut self,
        video_id: &str,
        _quality: &str,
        url: &str,
        source: StreamSource,
        user_agent: Option<&str>,
        preamp_scale: f64,
        initial_volume: f32,
    ) -> Result<(), AppError> {
        self.cancel_ready_next();
        self.volume = initial_volume.clamp(0.0, 1.0);
        self.preamp_scale = preamp_scale;

        let (reply_tx, reply_rx) = mpsc::sync_channel(1);
        self.cmd_tx
            .send(NativeCmd::Load {
                video_id: video_id.to_string(),
                url: url.to_string(),
                source,
                user_agent: user_agent.map(ToOwned::to_owned),
                preamp_scale,
                initial_volume: self.volume,
                reply: reply_tx,
            })
            .map_err(|_| AppError::Audio("Native audio thread stopped".to_string()))?;

        match reply_rx.recv_timeout(Duration::from_secs(18)) {
            Ok(res) => res,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                Err(AppError::Audio("Native track load timed out".to_string()))
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => Err(AppError::Audio(
                "Native audio thread exited unexpectedly".to_string(),
            )),
        }
    }

    fn append_next(&mut self, url: &str) -> Result<(), AppError> {
        let source = if Path::new(url).is_file() {
            StreamSource::LocalFile
        } else {
            StreamSource::YtMusic
        };
        self.append_next_stream("", "auto", url, source, None, 1.0)
    }

    fn append_next_stream(
        &mut self,
        video_id: &str,
        _quality: &str,
        url: &str,
        source: StreamSource,
        user_agent: Option<&str>,
        preamp_scale: f64,
    ) -> Result<(), AppError> {
        self.cancel_ready_next();
        let my_gen = self.next_gen.load(Ordering::Acquire);
        let gen_ref = Arc::clone(&self.next_gen);
        let ready_slot = Arc::clone(&self.ready_next);
        let vid = video_id.to_string();
        let url_owned = url.to_string();
        let ua = user_agent.map(ToOwned::to_owned);
        let disk_cache = self.disk_cache.clone();
        let spool_dir = self.spool_dir.clone();
        let ytmusic = self.ytmusic.clone();
        let rt_handle = self.rt.clone();

        self.rt.spawn(async move {
            let prepared = prepare_track(
                &rt_handle,
                vid,
                url_owned,
                source,
                ua,
                preamp_scale,
                disk_cache,
                spool_dir,
                ytmusic,
            )
            .await;

            match prepared {
                Ok(track) => {
                    if gen_ref.load(Ordering::Acquire) == my_gen {
                        let mut guard = ready_slot.lock().unwrap_or_else(|p| p.into_inner());
                        *guard = Some(track);
                    } else {
                        track.spool.cancel();
                    }
                }
                Err(err) => {
                    log_line(&format!("[Nocturne] Native preload ignored: {err}"));
                }
            }
        });
        Ok(())
    }

    fn clear_queued_next(&mut self) -> Result<(), AppError> {
        self.cancel_ready_next();
        Ok(())
    }

    fn set_paused(&mut self, paused: bool) -> Result<(), AppError> {
        self.cmd_tx
            .send(NativeCmd::SetPaused(paused))
            .map_err(|_| AppError::Audio("Native audio thread stopped".to_string()))
    }

    fn seek_ms(&mut self, position_ms: u64) -> Result<(), AppError> {
        self.cancel_ready_next();
        self.cmd_tx
            .send(NativeCmd::SeekMs(position_ms))
            .map_err(|_| AppError::Audio("Native audio thread stopped".to_string()))
    }

    fn set_volume(&mut self, volume: f32, preamp_scale: f64) -> Result<(), AppError> {
        self.volume = volume.clamp(0.0, 1.0);
        self.preamp_scale = preamp_scale;
        let linear = (f64::from(self.volume) * preamp_scale).clamp(0.0, 2.0) as f32;
        self.gain.set(linear);
        let _ = self
            .cmd_tx
            .send(NativeCmd::SetVolume(self.volume, preamp_scale));
        Ok(())
    }

    fn set_equalizer(&mut self, gains_db: &[f32]) -> Result<(), AppError> {
        self.eq.set_gains(gains_db);
        Ok(())
    }

    fn list_audio_devices(&mut self) -> Vec<AudioDeviceInfo> {
        let mut list = vec![AudioDeviceInfo {
            name: "auto".to_string(),
            description: "Default System Output (CPAL)".to_string(),
        }];
        let host = cpal::default_host();
        if let Ok(devices) = host.output_devices() {
            for dev in devices {
                let id = dev
                    .id()
                    .map(|i| i.to_string())
                    .unwrap_or_else(|_| String::new());
                let desc = dev
                    .description()
                    .map(|d| d.name().to_string())
                    .unwrap_or_else(|_| id.clone());
                if !id.is_empty() || !desc.is_empty() {
                    let key = if id.is_empty() { desc.clone() } else { id };
                    list.push(AudioDeviceInfo {
                        name: key,
                        description: desc,
                    });
                }
            }
        }
        list
    }

    fn set_audio_device(&mut self, device_name: &str) -> Result<(), AppError> {
        let (reply_tx, reply_rx) = mpsc::sync_channel(1);
        self.cmd_tx
            .send(NativeCmd::SetAudioDevice {
                name: device_name.to_string(),
                reply: reply_tx,
            })
            .map_err(|_| AppError::Audio("Native audio thread stopped".to_string()))?;
        reply_rx
            .recv_timeout(Duration::from_secs(4))
            .map_err(|_| AppError::Audio("Switching native audio device timed out".to_string()))?
    }

    fn stop(&mut self) -> Result<(), AppError> {
        self.cancel_ready_next();
        let _ = self.cmd_tx.send(NativeCmd::Stop);
        Ok(())
    }

    fn poll_state(&mut self) -> BackendState {
        let mut guard = self.telemetry.lock().unwrap_or_else(|p| p.into_inner());
        guard.take_state()
    }

    fn active_engine_name(&self) -> &'static str {
        "native"
    }
}

struct AudioOutputHandle {
    sink: MixerDeviceSink,
    player: Player,
    device_rate: u32,
    failed: Arc<AtomicBool>,
}

fn open_cpal_output(
    device_name: &str,
    eq: SharedEq,
    gain: SharedGain,
    spectrum_tap: SharedSpectrumTap,
) -> Result<AudioOutputHandle, AppError> {
    let host = cpal::default_host();
    let trimmed = device_name.trim();
    let device = if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("auto") {
        host.default_output_device().ok_or_else(|| {
            AppError::Audio("No default audio output device available".to_string())
        })?
    } else {
        let mut found = None;
        if let Ok(devices) = host.output_devices() {
            for dev in devices {
                let id_match = dev.id().ok().is_some_and(|i| i.to_string() == trimmed);
                let name_match = dev.description().ok().is_some_and(|d| d.name() == trimmed);
                if id_match || name_match {
                    found = Some(dev);
                    break;
                }
            }
        }
        found
            .or_else(|| host.default_output_device())
            .ok_or_else(|| AppError::Audio(format!("Audio device '{trimmed}' not available")))?
    };

    let default_cfg = device
        .default_output_config()
        .map_err(|e| AppError::Audio(format!("Cannot inspect CPAL output config: {e}")))?;
    let device_rate = default_cfg.sample_rate().max(1);
    let frames = match *default_cfg.buffer_size() {
        cpal::SupportedBufferSize::Range { min, max } if max > 0 => {
            DEFAULT_BUFFER_FRAMES.clamp(min, max.max(min))
        }
        _ => DEFAULT_BUFFER_FRAMES,
    };

    let failed = Arc::new(AtomicBool::new(false));
    let cb_failed = Arc::clone(&failed);
    let builder = DeviceSinkBuilder::default()
        .with_device(device)
        .with_config(&default_cfg.config())
        .with_buffer_size(cpal::BufferSize::Fixed(frames))
        .with_sample_format(default_cfg.sample_format())
        .with_error_callback(move |err| {
            log_line(&format!("[Nocturne] CPAL output stream error: {err}"));
            cb_failed.store(true, Ordering::Release);
        });

    let mut sink = builder
        .open_stream()
        .map_err(|e| AppError::Audio(format!("Failed to open CPAL stream: {e}")))?;
    sink.log_on_drop(false);
    sink.pause();

    let (player, source) = Player::new();
    let chained = DspChain::new(source, eq, gain).with_spectrum_tap(spectrum_tap);
    sink.mixer().add(chained);

    Ok(AudioOutputHandle {
        sink,
        player,
        device_rate,
        failed,
    })
}

fn build_resampler(device_rate: u32) -> RealtimeResampler {
    let rate = device_rate.max(1) as usize;
    let config = ardftsrc::PRESET_GOOD
        .with_input_rate(rate)
        .with_output_rate(rate)
        .with_channels(2);
    RealtimeResampler::new(config).expect("PRESET_GOOD stereo resampler at non-zero rate is valid")
}

#[allow(clippy::too_many_arguments)]
async fn prepare_track(
    rt: &tokio::runtime::Handle,
    video_id: String,
    url: String,
    source: StreamSource,
    user_agent: Option<String>,
    preamp_scale: f64,
    disk_cache: Option<Arc<LruDiskCache>>,
    spool_dir: PathBuf,
    ytmusic: YtMusicHandle,
) -> Result<PreparedTrack, AppError> {
    let is_local = source == StreamSource::LocalFile || Path::new(&url).is_file();
    let spool = if is_local {
        ProgressiveSpool::from_local_file(Path::new(&url))?
    } else {
        let fmt = if url.ends_with(".webm") {
            "webm"
        } else {
            "m4a"
        };
        let disk_commit = (!video_id.is_empty())
            .then(|| disk_cache.map(|dc| (dc, video_id.clone(), fmt.to_string())))
            .flatten();
        let renew = (source == StreamSource::YtMusic && !video_id.is_empty())
            .then(|| (ytmusic, video_id.clone()));
        ProgressiveSpool::from_http_ranged(rt, url, user_agent, Some(spool_dir), disk_commit, renew)
    };

    spool.wait_preroll(PREROLL_TIMEOUT).await?;
    let front = spool.front_bytes(PREROLL_BYTES);
    let (segments, trim) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        (Segments::read(&front), Mp4Trim::from_mp4(&front))
    }))
    .map_err(|_| AppError::Audio("native_parser_panic".to_string()))?;
    let duration_ms = trim
        .and_then(|t| t.take)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);

    Ok(PreparedTrack {
        video_id,
        spool,
        segments,
        trim,
        is_local,
        duration_ms,
        preamp_scale,
    })
}

fn build_decoded_source(
    reader: SpoolReader,
    is_seekable: bool,
    trim_skip: Duration,
    trim_take: Option<Duration>,
    total_duration_hint_ms: u64,
) -> Result<DecodedSource, AppError> {
    let decoder = Decoder::builder()
        .with_symphonia_decoder::<Aac>()
        .with_data(reader)
        .with_seekable(is_seekable)
        .build()
        .map_err(|e| AppError::Audio(format!("native_unsupported_codec: {e}")))?;

    let channels = decoder.channels().get();
    let sample_rate = decoder.sample_rate().get();
    let dec_dur_ms = decoder
        .total_duration()
        .map(|d| d.as_millis() as u64)
        .unwrap_or(total_duration_hint_ms);

    let wrapped: BoxedSource = if !trim_skip.is_zero() || trim_take.is_some() {
        Box::new(TrimmedSource::new(decoder, trim_skip, trim_take))
    } else {
        Box::new(decoder)
    };
    Ok((wrapped, channels, sample_rate, dec_dur_ms))
}

fn empty_silence_source() -> BoxedSource {
    Box::new(SamplesBuffer::new(
        NonZero::new(2).unwrap(),
        NonZero::new(48_000).unwrap(),
        Vec::new(),
    ))
}

fn queue_ready_spans(
    resampler: &mut RealtimeResampler,
    frames_per_chunk: usize,
    player: &Player,
    cue: &AudioCue,
    generation: u32,
    live_chunks: &Arc<AtomicUsize>,
    pool: &BufferPool,
) {
    while let Some(span) = resampler.read_span(frames_per_chunk) {
        let ch_u16 = span.channels() as u16;
        let rate_u32 = span.sample_rate() as u32;
        let (Some(ch), Some(sr)) = (NonZero::new(ch_u16), NonZero::new(rate_u32)) else {
            continue;
        };
        let mut samples = pool.take(span.len());
        samples.extend(span.map(|s| s as f32));
        if samples.is_empty() {
            pool.keep(samples);
            continue;
        }
        cue.record_appended(samples.len(), ch_u16, rate_u32);
        let chunk = PacedChunk::new(
            samples,
            ch,
            sr,
            generation,
            cue.clone(),
            Arc::clone(live_chunks),
            pool.clone(),
        );
        player.append(chunk);
    }
}

#[allow(clippy::too_many_arguments)]
fn audio_thread_main(
    initial_device: String,
    cmd_rx: mpsc::Receiver<NativeCmd>,
    init_tx: mpsc::SyncSender<Result<(), AppError>>,
    telemetry: Arc<Mutex<NativeTelemetry>>,
    eq: SharedEq,
    gain: SharedGain,
    spectrum_tap: SharedSpectrumTap,
    rt: tokio::runtime::Handle,
    ytmusic: YtMusicHandle,
    disk_cache: Option<Arc<LruDiskCache>>,
    spool_dir: PathBuf,
    ready_next: Arc<Mutex<Option<PreparedTrack>>>,
) {
    let mut output = match open_cpal_output(
        &initial_device,
        eq.clone(),
        gain.clone(),
        spectrum_tap.clone(),
    ) {
        Ok(out) => {
            let _ = init_tx.send(Ok(()));
            out
        }
        Err(err) => {
            let _ = init_tx.send(Err(err));
            return;
        }
    };

    let mut resampler = build_resampler(output.device_rate);
    let cue = AudioCue::default();
    let pool = BufferPool::default();
    let live_chunks = Arc::new(AtomicUsize::new(0));

    let mut active: Option<ActivePlayback> = None;
    let mut pending_meta: Option<GaplessPendingMeta> = None;
    let mut paused = true;
    let mut draining_eof = false;
    let mut current_vol: f32 = 0.8;

    let set_effective_gain = |vol: f32, preamp: f64| {
        let linear = ((f64::from(vol.clamp(0.0, 1.0))) * preamp).clamp(0.0, 2.0) as f32;
        gain.set(linear);
    };

    'event_loop: loop {
        // 1. Drain commands cleanly before decoding next block.
        loop {
            let next_cmd = if active.is_none() || paused {
                match cmd_rx.recv_timeout(DRAIN_POLL) {
                    Ok(cmd) => Some(cmd),
                    Err(mpsc::RecvTimeoutError::Timeout) => None,
                    Err(mpsc::RecvTimeoutError::Disconnected) => break 'event_loop,
                }
            } else {
                match cmd_rx.try_recv() {
                    Ok(cmd) => Some(cmd),
                    Err(mpsc::TryRecvError::Empty) => None,
                    Err(mpsc::TryRecvError::Disconnected) => break 'event_loop,
                }
            };

            let Some(cmd) = next_cmd else {
                break;
            };

            match cmd {
                NativeCmd::Shutdown => {
                    if let Some(prev) = active.take() {
                        prev.spool.cancel();
                    }
                    cue.clear();
                    output.player.pause();
                    output.sink.pause();
                    break 'event_loop;
                }
                NativeCmd::Stop => {
                    if let Some(prev) = active.take() {
                        prev.spool.cancel();
                    }
                    pending_meta = None;
                    draining_eof = false;
                    paused = true;
                    cue.clear();
                    resampler.reset();
                    output.player.pause();
                    output.sink.pause();
                    let mut guard = telemetry.lock().unwrap_or_else(|p| p.into_inner());
                    *guard = NativeTelemetry::default();
                }
                NativeCmd::SetPaused(p) => {
                    paused = p;
                    if paused {
                        output.player.pause();
                    } else {
                        output.sink.play();
                        output.player.play();
                    }
                }
                NativeCmd::SetVolume(vol, preamp) => {
                    current_vol = vol;
                    set_effective_gain(vol, preamp);
                }
                NativeCmd::SetAudioDevice { name, reply } => {
                    let was_playing = !paused && active.is_some();
                    output.player.pause();
                    output.sink.pause();
                    match open_cpal_output(&name, eq.clone(), gain.clone(), spectrum_tap.clone()) {
                        Ok(new_out) => {
                            output = new_out;
                            resampler = build_resampler(output.device_rate);
                            cue.clear();
                            if was_playing {
                                output.sink.play();
                                output.player.play();
                            }
                            let _ = reply.send(Ok(()));
                        }
                        Err(err) => {
                            if was_playing {
                                output.sink.play();
                                output.player.play();
                            }
                            let _ = reply.send(Err(err));
                        }
                    }
                }
                NativeCmd::SeekMs(pos_ms) => {
                    pending_meta = None;
                    draining_eof = false;
                    cue.clear();
                    resampler.reset();
                    if let Some(act) = active.as_mut() {
                        let target = Duration::from_millis(pos_ms);
                        let priming = act.trim.map(|t| t.skip).unwrap_or_default();
                        let reopen_res =
                            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                                if let Some(entry) = act
                                    .segments
                                    .as_ref()
                                    .and_then(|s| s.entry(target + priming))
                                {
                                    let reader = act.spool.spliced(entry.head, entry.graft);
                                    build_decoded_source(
                                        reader,
                                        false,
                                        entry.into,
                                        None,
                                        act.duration_ms,
                                    )
                                } else if act.is_local {
                                    let reader = act.spool.reader();
                                    match Decoder::builder()
                                        .with_symphonia_decoder::<Aac>()
                                        .with_data(reader)
                                        .with_seekable(true)
                                        .build()
                                    {
                                        Ok(mut dec) => {
                                            let _ = dec.try_seek(target + priming);
                                            let ch = dec.channels().get();
                                            let sr = dec.sample_rate().get();
                                            let d = dec
                                                .total_duration()
                                                .map(|dur| dur.as_millis() as u64)
                                                .unwrap_or(act.duration_ms);
                                            Ok((
                                                Box::new(dec) as Box<dyn Source<Item = f32> + Send>,
                                                ch,
                                                sr,
                                                d,
                                            ))
                                        }
                                        Err(e) => {
                                            Err(AppError::Audio(format!("seek decode failed: {e}")))
                                        }
                                    }
                                } else {
                                    let reader = act.spool.reader();
                                    build_decoded_source(
                                        reader,
                                        false,
                                        target + priming,
                                        None,
                                        act.duration_ms,
                                    )
                                }
                            }));
                        let reopen = match reopen_res {
                            Ok(res) => res,
                            Err(_) => Err(AppError::Audio("native_seek_panic".to_string())),
                        };

                        match reopen {
                            Ok((src, ch, sr, _)) => {
                                act.source = src;
                                act.source_channels = ch;
                                act.source_rate = sr;
                                act.base_position_ms = pos_ms;
                            }
                            Err(err) => {
                                log_line(&format!("[Nocturne] Native seek failed: {err}"));
                                act.source = empty_silence_source();
                            }
                        }
                    }
                }
                NativeCmd::Load {
                    video_id,
                    url,
                    source,
                    user_agent,
                    preamp_scale,
                    initial_volume,
                    reply,
                } => {
                    if let Some(prev) = active.take() {
                        prev.spool.cancel();
                    }
                    pending_meta = None;
                    draining_eof = false;
                    cue.clear();
                    resampler.reset();
                    current_vol = initial_volume;
                    set_effective_gain(initial_volume, preamp_scale);

                    {
                        let mut guard = telemetry.lock().unwrap_or_else(|p| p.into_inner());
                        guard.position_ms = 0;
                        guard.duration_ms = 0;
                        guard.is_playing = false;
                        guard.is_buffering = true;
                        guard.eof_reached = false;
                        guard.playback_failed = false;
                        guard.gapless_advanced = false;
                    }

                    let prepared = rt.block_on(prepare_track(
                        &rt,
                        video_id,
                        url,
                        source,
                        user_agent,
                        preamp_scale,
                        disk_cache.clone(),
                        spool_dir.clone(),
                        ytmusic.clone(),
                    ));

                    match prepared {
                        Ok(prep) => {
                            let use_seekable = prep.is_local && prep.segments.is_none();
                            let skip = prep.trim.map(|t| t.skip).unwrap_or_default();
                            let take = prep.trim.and_then(|t| t.take);
                            let decoded_res =
                                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                                    build_decoded_source(
                                        prep.spool.reader(),
                                        use_seekable,
                                        skip,
                                        take,
                                        prep.duration_ms,
                                    )
                                }));
                            let decoded = match decoded_res {
                                Ok(res) => res,
                                Err(_) => Err(AppError::Audio("native_decoder_panic".to_string())),
                            };
                            match decoded {
                                Ok((src, ch, sr, dur_ms)) => {
                                    active = Some(ActivePlayback {
                                        spool: prep.spool,
                                        segments: prep.segments,
                                        trim: prep.trim,
                                        source: src,
                                        source_channels: ch,
                                        source_rate: sr,
                                        is_local: prep.is_local,
                                        base_position_ms: 0,
                                        duration_ms: dur_ms,
                                    });
                                    paused = false;
                                    output.sink.play();
                                    output.player.play();
                                    let _ = reply.send(Ok(()));
                                }
                                Err(err) => {
                                    prep.spool.cancel();
                                    let _ = reply.send(Err(err));
                                }
                            }
                        }
                        Err(err) => {
                            let _ = reply.send(Err(err));
                        }
                    }
                }
            }
        }

        if output.failed.swap(false, Ordering::AcqRel) {
            log_line("[Nocturne] Recovering CPAL stream after error callback");
            if let Ok(new_out) =
                open_cpal_output("auto", eq.clone(), gain.clone(), spectrum_tap.clone())
            {
                output = new_out;
                resampler = build_resampler(output.device_rate);
                cue.clear();
                if !paused && active.is_some() {
                    output.sink.play();
                    output.player.play();
                }
            } else if let Some(prev) = active.take() {
                prev.spool.cancel();
                let mut guard = telemetry.lock().unwrap_or_else(|p| p.into_inner());
                guard.playback_failed = true;
                guard.is_playing = false;
            }
        }

        // 2. Check if the heard output crossed a queued gapless boundary.
        if cue.take_boundary_crossed() {
            if let Some(meta) = pending_meta.take() {
                set_effective_gain(current_vol, meta.next_preamp_scale);
                if let Some(act) = active.as_mut() {
                    act.base_position_ms = 0;
                    if act.duration_ms == 0 {
                        act.duration_ms = meta.next_duration_ms;
                    }
                }
                let mut guard = telemetry.lock().unwrap_or_else(|p| p.into_inner());
                guard.position_ms = 0;
                guard.duration_ms = active.as_ref().map(|a| a.duration_ms).unwrap_or(0);
                guard.gapless_advanced = true;
                guard.eof_reached = false;
            }
        }

        // 3. Feed decoder -> ardftsrc resampler -> PacedChunk while queue has room.
        if !paused && !draining_eof {
            if let Some(act) = active.as_mut() {
                let mut throttled = false;
                while live_chunks.load(Ordering::Relaxed) <= QUEUED_CHUNKS {
                    let ch = usize::from(act.source_channels.max(1));
                    let target_samples = CHUNK_FRAMES * ch;
                    let mut buf = pool.take(target_samples);
                    for _ in 0..target_samples {
                        match act.source.next() {
                            Some(sample) => buf.push(sample),
                            None => break,
                        }
                    }

                    let got_samples = buf.len();
                    if got_samples > 0 {
                        let frames = got_samples / ch;
                        let out_frames = ((frames as u64 * u64::from(output.device_rate))
                            .div_ceil(u64::from(act.source_rate.max(1))))
                            as usize;
                        let written = resampler.write_span(
                            act.source_rate as usize,
                            ch,
                            buf.iter().map(|&s| f64::from(s)),
                        );
                        pool.keep(buf);
                        if let Err(err) = written {
                            log_line(&format!("[Nocturne] Native resampler span error: {err}"));
                            resampler.reset();
                        } else {
                            let generation = cue.generation();
                            queue_ready_spans(
                                &mut resampler,
                                out_frames.max(256),
                                &output.player,
                                &cue,
                                generation,
                                &live_chunks,
                                &pool,
                            );
                        }
                    } else {
                        pool.keep(buf);
                    }

                    if got_samples < target_samples {
                        // Active decoder exhausted. Seamlessly splice ready next track if available!
                        let next_opt = ready_next.lock().unwrap_or_else(|p| p.into_inner()).take();
                        if let Some(next_prep) = next_opt {
                            let boundary = cue
                                .appended_samples()
                                .saturating_add(resampler.samples_outstanding() as u64);
                            let use_seekable = next_prep.is_local && next_prep.segments.is_none();
                            let skip = next_prep.trim.map(|t| t.skip).unwrap_or_default();
                            let take = next_prep.trim.and_then(|t| t.take);

                            match build_decoded_source(
                                next_prep.spool.reader(),
                                use_seekable,
                                skip,
                                take,
                                next_prep.duration_ms,
                            ) {
                                Ok((next_src, next_ch, next_sr, next_dur)) => {
                                    cue.arm_gapless_boundary(boundary);
                                    pending_meta = Some(GaplessPendingMeta {
                                        old_base_ms: act.base_position_ms,
                                        old_duration_ms: act.duration_ms,
                                        next_duration_ms: next_dur,
                                        next_preamp_scale: next_prep.preamp_scale,
                                    });
                                    act.spool = next_prep.spool;
                                    act.segments = next_prep.segments;
                                    act.trim = next_prep.trim;
                                    act.source = next_src;
                                    act.source_channels = next_ch;
                                    act.source_rate = next_sr;
                                    act.is_local = next_prep.is_local;
                                    act.base_position_ms = 0;
                                    act.duration_ms = next_dur;
                                    continue;
                                }
                                Err(err) => {
                                    next_prep.spool.cancel();
                                    log_line(&format!(
                                        "[Nocturne] Gapless next track decode error for {}: {err}",
                                        next_prep.video_id
                                    ));
                                }
                            }
                        }

                        // No gapless next track ready -> flush tail and drain to hardware EOF.
                        if !resampler.is_empty() && resampler.finalize().is_ok() {
                            let generation = cue.generation();
                            queue_ready_spans(
                                &mut resampler,
                                TAIL_FRAMES,
                                &output.player,
                                &cue,
                                generation,
                                &live_chunks,
                                &pool,
                            );
                        }
                        draining_eof = true;
                        break;
                    }

                    throttled = true;
                }

                if throttled && !draining_eof {
                    std::thread::sleep(DRAIN_POLL);
                }
            }
        } else if draining_eof && !paused {
            if output.player.empty() || live_chunks.load(Ordering::Relaxed) == 0 {
                draining_eof = false;
                active = None;
                let mut guard = telemetry.lock().unwrap_or_else(|p| p.into_inner());
                guard.is_playing = false;
                guard.is_buffering = false;
                guard.eof_reached = true;
            } else {
                std::thread::sleep(DRAIN_POLL);
            }
        }

        // 4. Refresh live position telemetry for 250ms worker polls.
        if let Some(act) = active.as_ref() {
            let played = cue.played_ms();
            let (base_ms, dur_ms) = match pending_meta.as_ref() {
                Some(meta) => (meta.old_base_ms, meta.old_duration_ms),
                None => (act.base_position_ms, act.duration_ms),
            };
            let mut guard = telemetry.lock().unwrap_or_else(|p| p.into_inner());
            guard.position_ms = base_ms.saturating_add(played);
            guard.duration_ms = dur_ms;
            guard.is_playing = !paused;
            guard.is_buffering = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_telemetry_consumes_eof_and_failure_flags_once() {
        let mut telemetry = NativeTelemetry {
            position_ms: 120_000,
            duration_ms: 180_000,
            is_playing: false,
            is_buffering: false,
            eof_reached: true,
            playback_failed: true,
            gapless_advanced: true,
        };

        let first = telemetry.take_state();
        assert!(first.eof_reached);
        assert!(first.playback_failed);
        assert!(first.gapless_advanced);
        assert_eq!(first.position_ms, 120_000);
        assert_eq!(first.duration_ms, 180_000);

        let second = telemetry.take_state();
        assert!(!second.eof_reached);
        assert!(!second.playback_failed);
        assert!(!second.gapless_advanced);
    }
}
