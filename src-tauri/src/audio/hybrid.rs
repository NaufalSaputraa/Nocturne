use std::sync::{Arc, RwLock};

use crate::audio::engine::{AudioBackend, BackendState};
use crate::diagnostics::log_line;
use crate::models::{AppError, AudioDeviceInfo, StreamSource};

/// User-selected audio playback backend preference.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioEngineMode {
    Native,
    Mpv,
}

impl AudioEngineMode {
    pub fn parse(raw: &str) -> Self {
        if raw.trim().eq_ignore_ascii_case("mpv") {
            Self::Mpv
        } else {
            Self::Native
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Native => "native",
            Self::Mpv => "mpv",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EngineSlot {
    Native,
    Mpv,
}

/// Deferred factory that initializes `libmpv` only when first needed.
pub type MpvFactory = Box<dyn FnOnce() -> Result<Box<dyn AudioBackend>, AppError> + Send>;

/// Hybrid audio coordinator pairing the pure-Rust `NativeAudioEngine` (`rodio` + `cpal`)
/// with `libmpv` as automatic codec/speed/availability fallback or explicit user choice.
pub struct HybridAudioBackend {
    native: Option<Box<dyn AudioBackend>>,
    mpv: Option<Box<dyn AudioBackend>>,
    mpv_factory: Option<MpvFactory>,
    preferred: AudioEngineMode,
    active_slot: EngineSlot,
    active_label: Arc<RwLock<String>>,
    current_speed: f64,
    current_volume: f32,
    current_preamp: f64,
    current_eq: Vec<f32>,
    current_device: String,
}

impl HybridAudioBackend {
    /// Creates a `HybridAudioBackend` from optional native and `libmpv` backends.
    pub fn new(
        native: Option<Box<dyn AudioBackend>>,
        mpv: Option<Box<dyn AudioBackend>>,
        initial_mode: &str,
    ) -> Self {
        let preferred = AudioEngineMode::parse(initial_mode);
        let active_slot = match (preferred, native.is_some(), mpv.is_some()) {
            (AudioEngineMode::Mpv, _, true) => EngineSlot::Mpv,
            (AudioEngineMode::Mpv, true, false) => EngineSlot::Native,
            (AudioEngineMode::Native, true, _) => EngineSlot::Native,
            (AudioEngineMode::Native, false, true) => EngineSlot::Mpv,
            (_, false, false) => EngineSlot::Mpv,
        };
        let label_str = match active_slot {
            EngineSlot::Native => "native",
            EngineSlot::Mpv => "mpv",
        };
        Self {
            native,
            mpv,
            mpv_factory: None,
            preferred,
            active_slot,
            active_label: Arc::new(RwLock::new(label_str.to_string())),
            current_speed: 1.0,
            current_volume: 0.8,
            current_preamp: 1.0,
            current_eq: vec![0.0; 10],
            current_device: "auto".to_string(),
        }
    }

    /// Creates a `HybridAudioBackend` that initializes `libmpv` lazily via `mpv_factory`
    /// only when `mpv` mode, non-unit speed, or an `.opus`/`.webm`/fallback track needs it.
    pub fn with_lazy_mpv(
        native: Option<Box<dyn AudioBackend>>,
        mpv_factory: Option<MpvFactory>,
        initial_mode: &str,
    ) -> Self {
        let mut backend = Self::new(native, None, initial_mode);
        backend.mpv_factory = mpv_factory;
        if backend.preferred == AudioEngineMode::Mpv || backend.native.is_none() {
            let _ = backend.ensure_mpv();
            let slot = if backend.mpv.is_some() {
                EngineSlot::Mpv
            } else if backend.native.is_some() {
                EngineSlot::Native
            } else {
                EngineSlot::Mpv
            };
            backend.set_active_slot(slot);
        }
        backend
    }

    fn has_mpv(&self) -> bool {
        self.mpv.is_some() || self.mpv_factory.is_some()
    }

    fn ensure_mpv(&mut self) -> Option<&mut Box<dyn AudioBackend>> {
        if self.mpv.is_none() {
            if let Some(factory) = self.mpv_factory.take() {
                match factory() {
                    Ok(mut engine) => {
                        let _ = engine.set_volume(self.current_volume, self.current_preamp);
                        let _ = engine.set_equalizer(&self.current_eq);
                        let _ = engine.set_speed(self.current_speed);
                        if self.current_device != "auto" {
                            let _ = engine.set_audio_device(&self.current_device);
                        }
                        self.mpv = Some(engine);
                    }
                    Err(err) => {
                        log_line(&format!(
                            "[Nocturne] Lazy libmpv initialization failed: {err}"
                        ));
                    }
                }
            }
        }
        self.mpv.as_mut()
    }

    /// Returns a shared handle updated whenever the active slot switches between `native` and `mpv`.
    pub fn active_label_handle(&self) -> Arc<RwLock<String>> {
        Arc::clone(&self.active_label)
    }

    fn set_active_slot(&mut self, slot: EngineSlot) {
        self.active_slot = slot;
        let label = match slot {
            EngineSlot::Native => "native",
            EngineSlot::Mpv => "mpv",
        };
        let mut guard = self.active_label.write().unwrap_or_else(|p| p.into_inner());
        *guard = label.to_string();
    }

    fn active_backend_mut(&mut self) -> Option<&mut Box<dyn AudioBackend>> {
        match self.active_slot {
            EngineSlot::Native => self.native.as_mut().or(self.mpv.as_mut()),
            EngineSlot::Mpv => self.mpv.as_mut().or(self.native.as_mut()),
        }
    }

    fn select_target_slot(&self, url: &str) -> EngineSlot {
        if self.preferred == AudioEngineMode::Mpv {
            return if self.has_mpv() {
                EngineSlot::Mpv
            } else {
                EngineSlot::Native
            };
        }
        if (self.current_speed - 1.0).abs() > 0.01 && self.has_mpv() {
            return EngineSlot::Mpv;
        }
        if is_mpv_preferred_url(url) && self.has_mpv() {
            return EngineSlot::Mpv;
        }
        if self.native.is_some() {
            EngineSlot::Native
        } else {
            EngineSlot::Mpv
        }
    }
}

fn is_mpv_preferred_url(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    lower.ends_with(".webm")
        || lower.ends_with(".opus")
        || lower.contains("mime=audio%2fwebm")
        || lower.contains("mime=audio/webm")
        || lower.contains("mime=audio%2fopus")
        || lower.contains("mime=audio/opus")
}

impl AudioBackend for HybridAudioBackend {
    fn load_and_play(
        &mut self,
        url: &str,
        preamp_scale: f64,
        initial_volume: f32,
    ) -> Result<(), AppError> {
        self.load_track_stream(
            "",
            "auto",
            url,
            StreamSource::YtMusic,
            None,
            preamp_scale,
            initial_volume,
        )
    }

    fn load_track_stream(
        &mut self,
        video_id: &str,
        quality: &str,
        url: &str,
        source: StreamSource,
        user_agent: Option<&str>,
        preamp_scale: f64,
        initial_volume: f32,
    ) -> Result<(), AppError> {
        self.current_volume = initial_volume;
        self.current_preamp = preamp_scale;
        let target = self.select_target_slot(url);

        match target {
            EngineSlot::Native => {
                if let Some(mpv) = self.mpv.as_mut() {
                    let _ = mpv.stop();
                }
                if let Some(native) = self.native.as_mut() {
                    match native.load_track_stream(
                        video_id,
                        quality,
                        url,
                        source,
                        user_agent,
                        preamp_scale,
                        initial_volume,
                    ) {
                        Ok(()) => {
                            self.set_active_slot(EngineSlot::Native);
                            return Ok(());
                        }
                        Err(err) => {
                            let eq = self.current_eq.clone();
                            let speed = self.current_speed;
                            if self.has_mpv() && self.ensure_mpv().is_some() {
                                log_line(&format!(
                                    "[Nocturne] Native engine handoff to libmpv for {video_id} ({err})"
                                ));
                                self.set_active_slot(EngineSlot::Mpv);
                                if let Some(mpv) = self.mpv.as_mut() {
                                    let res = mpv.load_and_play(url, preamp_scale, initial_volume);
                                    let _ = mpv.set_equalizer(&eq);
                                    let _ = mpv.set_speed(speed);
                                    return res;
                                }
                            }
                            return Err(err);
                        }
                    }
                }
                Err(AppError::Audio("No audio engine available".to_string()))
            }
            EngineSlot::Mpv => {
                if let Some(native) = self.native.as_mut() {
                    let _ = native.stop();
                }
                let _ = self.ensure_mpv();
                if self.mpv.is_some() {
                    self.set_active_slot(EngineSlot::Mpv);
                    let eq = self.current_eq.clone();
                    let speed = self.current_speed;
                    if let Some(mpv) = self.mpv.as_mut() {
                        let res = mpv.load_and_play(url, preamp_scale, initial_volume);
                        let _ = mpv.set_equalizer(&eq);
                        let _ = mpv.set_speed(speed);
                        return res;
                    }
                }
                if self.native.is_some() {
                    self.set_active_slot(EngineSlot::Native);
                    if let Some(native) = self.native.as_mut() {
                        return native.load_track_stream(
                            video_id,
                            quality,
                            url,
                            source,
                            user_agent,
                            preamp_scale,
                            initial_volume,
                        );
                    }
                }
                Err(AppError::Audio("No audio engine available".to_string()))
            }
        }
    }

    fn append_next(&mut self, url: &str) -> Result<(), AppError> {
        self.append_next_stream("", "auto", url, StreamSource::YtMusic, None, 1.0)
    }

    fn append_next_stream(
        &mut self,
        video_id: &str,
        quality: &str,
        url: &str,
        source: StreamSource,
        user_agent: Option<&str>,
        preamp_scale: f64,
    ) -> Result<(), AppError> {
        match self.active_slot {
            EngineSlot::Native => {
                if is_mpv_preferred_url(url) || (self.current_speed - 1.0).abs() > 0.01 {
                    return Ok(());
                }
                if let Some(native) = self.native.as_mut() {
                    native.append_next_stream(
                        video_id,
                        quality,
                        url,
                        source,
                        user_agent,
                        preamp_scale,
                    )
                } else {
                    Ok(())
                }
            }
            EngineSlot::Mpv => {
                if let Some(mpv) = self.mpv.as_mut() {
                    mpv.append_next(url)
                } else {
                    Ok(())
                }
            }
        }
    }

    fn clear_queued_next(&mut self) -> Result<(), AppError> {
        if let Some(native) = self.native.as_mut() {
            let _ = native.clear_queued_next();
        }
        if let Some(mpv) = self.mpv.as_mut() {
            let _ = mpv.clear_queued_next();
        }
        Ok(())
    }

    fn set_paused(&mut self, paused: bool) -> Result<(), AppError> {
        match self.active_backend_mut() {
            Some(b) => b.set_paused(paused),
            None => Ok(()),
        }
    }

    fn seek_ms(&mut self, position_ms: u64) -> Result<(), AppError> {
        match self.active_backend_mut() {
            Some(b) => b.seek_ms(position_ms),
            None => Ok(()),
        }
    }

    fn set_volume(&mut self, volume: f32, preamp_scale: f64) -> Result<(), AppError> {
        self.current_volume = volume;
        self.current_preamp = preamp_scale;
        if let Some(native) = self.native.as_mut() {
            let _ = native.set_volume(volume, preamp_scale);
        }
        if let Some(mpv) = self.mpv.as_mut() {
            let _ = mpv.set_volume(volume, preamp_scale);
        }
        Ok(())
    }

    fn set_speed(&mut self, speed: f64) -> Result<(), AppError> {
        self.current_speed = speed;
        if let Some(mpv) = self.mpv.as_mut() {
            let _ = mpv.set_speed(speed);
        }
        Ok(())
    }

    fn set_equalizer(&mut self, gains_db: &[f32]) -> Result<(), AppError> {
        self.current_eq = gains_db.to_vec();
        if let Some(native) = self.native.as_mut() {
            let _ = native.set_equalizer(gains_db);
        }
        if let Some(mpv) = self.mpv.as_mut() {
            let _ = mpv.set_equalizer(gains_db);
        }
        Ok(())
    }

    fn list_audio_devices(&mut self) -> Vec<AudioDeviceInfo> {
        if let Some(b) = self.active_backend_mut() {
            b.list_audio_devices()
        } else {
            vec![AudioDeviceInfo {
                name: "auto".to_string(),
                description: "Default System Output".to_string(),
            }]
        }
    }

    fn set_audio_device(&mut self, device_name: &str) -> Result<(), AppError> {
        self.current_device = device_name.to_string();
        let mut last_err = None;
        if let Some(native) = self.native.as_mut() {
            if let Err(err) = native.set_audio_device(device_name) {
                last_err = Some(err);
            }
        }
        if let Some(mpv) = self.mpv.as_mut() {
            if let Err(err) = mpv.set_audio_device(device_name) {
                last_err = Some(err);
            }
        }
        match last_err {
            Some(err) if self.active_slot == EngineSlot::Native && self.mpv.is_none() => Err(err),
            _ => Ok(()),
        }
    }

    fn stop(&mut self) -> Result<(), AppError> {
        if let Some(native) = self.native.as_mut() {
            let _ = native.stop();
        }
        if let Some(mpv) = self.mpv.as_mut() {
            let _ = mpv.stop();
        }
        Ok(())
    }

    fn poll_state(&mut self) -> BackendState {
        match self.active_backend_mut() {
            Some(b) => b.poll_state(),
            None => BackendState::default(),
        }
    }

    fn set_engine_mode(&mut self, mode: &str) -> Result<(), AppError> {
        let next = AudioEngineMode::parse(mode);
        self.preferred = next;
        if next == AudioEngineMode::Mpv {
            let _ = self.ensure_mpv();
        }
        let idle = !self.poll_state().is_playing;
        if idle {
            let slot = match (next, self.native.is_some(), self.mpv.is_some()) {
                (AudioEngineMode::Native, true, _) => EngineSlot::Native,
                (AudioEngineMode::Mpv, _, true) => EngineSlot::Mpv,
                (_, true, false) => EngineSlot::Native,
                _ => EngineSlot::Mpv,
            };
            self.set_active_slot(slot);
        }
        Ok(())
    }

    fn active_engine_name(&self) -> &'static str {
        match self.active_slot {
            EngineSlot::Native => "native",
            EngineSlot::Mpv => "mpv",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    struct StubEngine {
        name: &'static str,
        loads: Arc<AtomicUsize>,
        stops: Arc<AtomicUsize>,
        fail_load: Arc<AtomicBool>,
        playing: Arc<AtomicBool>,
    }

    impl StubEngine {
        fn create(
            name: &'static str,
            fail_load: bool,
        ) -> (
            Box<dyn AudioBackend>,
            Arc<AtomicUsize>,
            Arc<AtomicUsize>,
            Arc<AtomicBool>,
        ) {
            let loads = Arc::new(AtomicUsize::new(0));
            let stops = Arc::new(AtomicUsize::new(0));
            let fail = Arc::new(AtomicBool::new(fail_load));
            let playing = Arc::new(AtomicBool::new(false));
            let engine = Box::new(Self {
                name,
                loads: Arc::clone(&loads),
                stops: Arc::clone(&stops),
                fail_load: Arc::clone(&fail),
                playing,
            });
            (engine, loads, stops, fail)
        }
    }

    impl AudioBackend for StubEngine {
        fn load_and_play(&mut self, _url: &str, _p: f64, _v: f32) -> Result<(), AppError> {
            self.loads.fetch_add(1, Ordering::SeqCst);
            if self.fail_load.load(Ordering::SeqCst) {
                return Err(AppError::Audio("native_unsupported_codec".to_string()));
            }
            self.playing.store(true, Ordering::SeqCst);
            Ok(())
        }
        fn set_paused(&mut self, paused: bool) -> Result<(), AppError> {
            self.playing.store(!paused, Ordering::SeqCst);
            Ok(())
        }
        fn seek_ms(&mut self, _position_ms: u64) -> Result<(), AppError> {
            Ok(())
        }
        fn set_volume(&mut self, _v: f32, _p: f64) -> Result<(), AppError> {
            Ok(())
        }
        fn stop(&mut self) -> Result<(), AppError> {
            self.stops.fetch_add(1, Ordering::SeqCst);
            self.playing.store(false, Ordering::SeqCst);
            Ok(())
        }
        fn poll_state(&mut self) -> BackendState {
            BackendState {
                is_playing: self.playing.load(Ordering::SeqCst),
                ..Default::default()
            }
        }
        fn active_engine_name(&self) -> &'static str {
            self.name
        }
    }

    #[test]
    fn hybrid_defaults_to_native_and_falls_back_to_mpv_on_codec_error() {
        let (native, n_loads, _, n_fail) = StubEngine::create("native", false);
        let (mpv, m_loads, m_stops, _) = StubEngine::create("mpv", false);
        let mut hybrid = HybridAudioBackend::new(Some(native), Some(mpv), "native");

        assert_eq!(hybrid.active_engine_name(), "native");
        hybrid
            .load_track_stream(
                "v1",
                "auto",
                "https://cdn.local/audio.m4a",
                StreamSource::YtMusic,
                None,
                1.0,
                0.8,
            )
            .unwrap();
        assert_eq!(hybrid.active_engine_name(), "native");
        assert_eq!(n_loads.load(Ordering::SeqCst), 1);
        assert_eq!(m_loads.load(Ordering::SeqCst), 0);
        assert_eq!(m_stops.load(Ordering::SeqCst), 1);

        // Next track fails native codec decode -> seamless fallback to mpv.
        n_fail.store(true, Ordering::SeqCst);
        hybrid
            .load_track_stream(
                "v2",
                "auto",
                "https://cdn.local/audio.m4a",
                StreamSource::YtMusic,
                None,
                1.0,
                0.8,
            )
            .unwrap();
        assert_eq!(hybrid.active_engine_name(), "mpv");
        assert_eq!(m_loads.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn hybrid_routes_non_unit_speed_and_webm_to_mpv_when_available() {
        let (native, n_loads, n_stops, _) = StubEngine::create("native", false);
        let (mpv, m_loads, _, _) = StubEngine::create("mpv", false);
        let mut hybrid = HybridAudioBackend::new(Some(native), Some(mpv), "native");

        hybrid
            .load_track_stream(
                "v1",
                "opus",
                "https://cdn.local/track.webm",
                StreamSource::Rustypipe,
                None,
                1.0,
                0.8,
            )
            .unwrap();
        assert_eq!(hybrid.active_engine_name(), "mpv");
        assert_eq!(m_loads.load(Ordering::SeqCst), 1);
        assert_eq!(n_loads.load(Ordering::SeqCst), 0);

        hybrid.set_speed(1.5).unwrap();
        hybrid
            .load_track_stream(
                "v2",
                "aac",
                "https://cdn.local/track.m4a",
                StreamSource::YtMusic,
                None,
                1.0,
                0.8,
            )
            .unwrap();
        assert_eq!(hybrid.active_engine_name(), "mpv");
        assert_eq!(m_loads.load(Ordering::SeqCst), 2);
        assert_eq!(n_stops.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn hybrid_set_engine_mode_switches_preferred_backend_and_stops_inactive() {
        let (native, n_loads, n_stops, _) = StubEngine::create("native", false);
        let (mpv, m_loads, _, _) = StubEngine::create("mpv", false);
        let mut hybrid = HybridAudioBackend::new(Some(native), Some(mpv), "native");

        hybrid.set_engine_mode("mpv").unwrap();
        assert_eq!(hybrid.active_engine_name(), "mpv");
        hybrid
            .load_track_stream(
                "v1",
                "aac",
                "https://cdn.local/a.m4a",
                StreamSource::YtMusic,
                None,
                1.0,
                0.8,
            )
            .unwrap();
        assert_eq!(m_loads.load(Ordering::SeqCst), 1);
        assert_eq!(n_loads.load(Ordering::SeqCst), 0);
        assert_eq!(n_stops.load(Ordering::SeqCst), 1);

        hybrid.stop().unwrap();
        hybrid.set_engine_mode("native").unwrap();
        assert_eq!(hybrid.active_engine_name(), "native");
        assert_eq!(*hybrid.active_label_handle().read().unwrap(), "native");
    }

    #[test]
    fn hybrid_routes_local_opus_files_to_mpv_without_touching_native() {
        let (native, n_loads, _, _) = StubEngine::create("native", false);
        let (mpv, m_loads, _, _) = StubEngine::create("mpv", false);
        let mut hybrid = HybridAudioBackend::new(Some(native), Some(mpv), "native");

        hybrid
            .load_track_stream(
                "YKK5_OQiEa4",
                "opus",
                "C:\\Users\\test\\cache\\YKK5_OQiEa4.opus",
                StreamSource::LocalFile,
                None,
                1.0,
                0.8,
            )
            .unwrap();
        assert_eq!(hybrid.active_engine_name(), "mpv");
        assert_eq!(m_loads.load(Ordering::SeqCst), 1);
        assert_eq!(n_loads.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn hybrid_lazy_loads_mpv_only_when_needed() {
        let (native, n_loads, _, _) = StubEngine::create("native", false);
        let (mpv_engine, m_loads, _, _) = StubEngine::create("mpv", false);
        let factory_calls = Arc::new(AtomicUsize::new(0));
        let calls_ref = Arc::clone(&factory_calls);
        let mpv_holder = std::sync::Mutex::new(Some(mpv_engine));

        let factory: MpvFactory = Box::new(move || {
            calls_ref.fetch_add(1, Ordering::SeqCst);
            Ok(mpv_holder.lock().unwrap().take().unwrap())
        });

        let mut hybrid = HybridAudioBackend::with_lazy_mpv(Some(native), Some(factory), "native");
        assert_eq!(factory_calls.load(Ordering::SeqCst), 0);

        hybrid
            .load_track_stream(
                "v1",
                "aac",
                "https://cdn.local/song.m4a",
                StreamSource::YtMusic,
                None,
                1.0,
                0.8,
            )
            .unwrap();
        assert_eq!(factory_calls.load(Ordering::SeqCst), 0);
        assert_eq!(n_loads.load(Ordering::SeqCst), 1);

        hybrid
            .load_track_stream(
                "v2",
                "opus",
                "https://cdn.local/song.opus",
                StreamSource::YtMusic,
                None,
                1.0,
                0.8,
            )
            .unwrap();
        assert_eq!(factory_calls.load(Ordering::SeqCst), 1);
        assert_eq!(hybrid.active_engine_name(), "mpv");
        assert_eq!(m_loads.load(Ordering::SeqCst), 1);

        hybrid
            .load_track_stream(
                "v3",
                "opus",
                "https://cdn.local/song2.opus",
                StreamSource::YtMusic,
                None,
                1.0,
                0.8,
            )
            .unwrap();
        assert_eq!(factory_calls.load(Ordering::SeqCst), 1);
        assert_eq!(m_loads.load(Ordering::SeqCst), 2);
    }
}
