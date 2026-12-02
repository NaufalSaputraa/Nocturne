use std::ffi::{c_char, c_double, c_int, c_void, CStr, CString};
use std::path::{Path, PathBuf};

use libloading::{Library, Symbol};

use crate::models::{AppError, AudioDeviceInfo, StreamSource};

/// Snapshot of live backend playback state polled by the audio worker.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BackendState {
    pub position_ms: u64,
    pub duration_ms: u64,
    pub is_playing: bool,
    pub is_buffering: bool,
    pub eof_reached: bool,
    pub playback_failed: bool,
    pub gapless_advanced: bool,
}

/// Configures Windows DLL search paths so `libmpv-2.dll` bundled inside Tauri's
/// `resource_dir` (or `resource_dir/binaries`) is always found even when launched
/// from the Start Menu or System Tray.
pub fn configure_windows_dll_search_path(resource_dir: &Path) -> Result<(), AppError> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::System::LibraryLoader::SetDllDirectoryW;

        let binaries_dir = resource_dir.join("binaries");
        let target_dir = if binaries_dir.exists() {
            binaries_dir.as_path()
        } else {
            resource_dir
        };

        let mut wide: Vec<u16> = target_dir.as_os_str().encode_wide().collect();
        wide.push(0);
        // SAFETY: `wide` is a valid null-terminated UTF-16 path string.
        let ok = unsafe { SetDllDirectoryW(wide.as_ptr()) };
        if ok == 0 {
            return Err(AppError::Audio(format!(
                "SetDllDirectoryW failed for {}",
                target_dir.display()
            )));
        }

        let current_path = std::env::var_os("PATH").unwrap_or_default();
        let mut paths = vec![target_dir.to_path_buf()];
        if target_dir != resource_dir {
            paths.push(resource_dir.to_path_buf());
        }
        paths.extend(std::env::split_paths(&current_path));
        if let Ok(joined) = std::env::join_paths(paths) {
            std::env::set_var("PATH", joined);
        }
    }

    #[cfg(not(windows))]
    {
        let _ = resource_dir;
    }

    Ok(())
}

/// Converts YouTube `perceptualLoudnessDb` into a bounded linear pre-amp scale `[0.25, 2.0]`.
/// When `normalize_enabled` is false, always returns `1.0`.
pub fn compute_preamp_volume_scale(
    perceptual_loudness_db: Option<f32>,
    normalize_enabled: bool,
) -> f64 {
    if !normalize_enabled {
        return 1.0;
    }
    match perceptual_loudness_db {
        Some(db) if db.is_finite() => 10f64.powf((db as f64) / 20.0).clamp(0.25, 2.0),
        _ => 1.0,
    }
}

/// Standard 10-band equalizer center frequencies (Hz).
pub const EQ_BAND_FREQUENCIES: [u32; 10] = [32, 64, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];

/// Formats a 10-band EQ gain array (in dB, clamped to `[-12.0, 12.0]`) into an mpv `lavfi` filter string.
/// Returns `None` when all bands are effectively flat (`|gain| <= 0.05`).
pub fn build_eq_lavfi_filter(gains_db: &[f32]) -> Option<String> {
    let filters: Vec<String> = EQ_BAND_FREQUENCIES
        .iter()
        .zip(gains_db.iter())
        .filter_map(|(&freq, &gain)| {
            let clamped = if gain.is_finite() {
                gain.clamp(-12.0, 12.0)
            } else {
                0.0
            };
            if clamped.abs() <= 0.05 {
                None
            } else {
                Some(format!("equalizer=f={freq}:t=q:w=1.4:g={clamped:.1}"))
            }
        })
        .collect();
    if filters.is_empty() {
        None
    } else {
        Some(format!("lavfi=[{}]", filters.join(",")))
    }
}

/// Abstraction over the audio playback backend so worker logic can be unit-tested
/// without requiring a live `libmpv-2.dll` binary in headless environments.
pub trait AudioBackend: Send {
    fn load_and_play(
        &mut self,
        url: &str,
        preamp_scale: f64,
        initial_volume: f32,
    ) -> Result<(), AppError>;
    #[allow(clippy::too_many_arguments)]
    fn load_track_stream(
        &mut self,
        _video_id: &str,
        _quality: &str,
        url: &str,
        _source: StreamSource,
        _user_agent: Option<&str>,
        preamp_scale: f64,
        initial_volume: f32,
    ) -> Result<(), AppError> {
        self.load_and_play(url, preamp_scale, initial_volume)
    }
    fn append_next(&mut self, _url: &str) -> Result<(), AppError> {
        Ok(())
    }
    fn append_next_stream(
        &mut self,
        _video_id: &str,
        _quality: &str,
        url: &str,
        _source: StreamSource,
        _user_agent: Option<&str>,
        _preamp_scale: f64,
    ) -> Result<(), AppError> {
        self.append_next(url)
    }
    fn clear_queued_next(&mut self) -> Result<(), AppError> {
        Ok(())
    }
    fn set_paused(&mut self, paused: bool) -> Result<(), AppError>;
    fn seek_ms(&mut self, position_ms: u64) -> Result<(), AppError>;
    fn set_volume(&mut self, volume: f32, preamp_scale: f64) -> Result<(), AppError>;
    fn set_speed(&mut self, _speed: f64) -> Result<(), AppError> {
        Ok(())
    }
    fn set_equalizer(&mut self, _gains_db: &[f32]) -> Result<(), AppError> {
        Ok(())
    }
    fn list_audio_devices(&mut self) -> Vec<AudioDeviceInfo> {
        vec![AudioDeviceInfo {
            name: "auto".to_string(),
            description: "Default System Output".to_string(),
        }]
    }
    fn set_audio_device(&mut self, _device_name: &str) -> Result<(), AppError> {
        Ok(())
    }
    fn stop(&mut self) -> Result<(), AppError>;
    fn poll_state(&mut self) -> BackendState;
    fn set_engine_mode(&mut self, _mode: &str) -> Result<(), AppError> {
        Ok(())
    }
    fn active_engine_name(&self) -> &'static str {
        "mpv"
    }
}

const MPV_FORMAT_FLAG: c_int = 3;
const MPV_FORMAT_INT64: c_int = 4;
const MPV_FORMAT_DOUBLE: c_int = 5;

type MpvCreateFn = unsafe extern "C" fn() -> *mut c_void;
type MpvInitializeFn = unsafe extern "C" fn(*mut c_void) -> c_int;
type MpvTerminateDestroyFn = unsafe extern "C" fn(*mut c_void);
type MpvSetOptionStringFn =
    unsafe extern "C" fn(*mut c_void, *const c_char, *const c_char) -> c_int;
type MpvCommandFn = unsafe extern "C" fn(*mut c_void, *mut *const c_char) -> c_int;
type MpvSetPropertyFn =
    unsafe extern "C" fn(*mut c_void, *const c_char, c_int, *mut c_void) -> c_int;
type MpvGetPropertyFn =
    unsafe extern "C" fn(*mut c_void, *const c_char, c_int, *mut c_void) -> c_int;
type MpvGetPropertyStringFn = unsafe extern "C" fn(*mut c_void, *const c_char) -> *mut c_char;
type MpvSetPropertyStringFn =
    unsafe extern "C" fn(*mut c_void, *const c_char, *const c_char) -> c_int;
type MpvFreeFn = unsafe extern "C" fn(*mut c_void);

/// Isolated `libmpv-2.dll` audio engine loaded dynamically via `libloading`.
pub struct MpvAudioEngine {
    _lib: Library,
    handle: *mut c_void,
    mpv_terminate_destroy: MpvTerminateDestroyFn,
    mpv_command: MpvCommandFn,
    mpv_set_property: MpvSetPropertyFn,
    mpv_get_property: MpvGetPropertyFn,
    mpv_get_property_string: MpvGetPropertyStringFn,
    mpv_set_property_string: MpvSetPropertyStringFn,
    mpv_free: MpvFreeFn,
    has_active_track: bool,
    awaiting_load_start: bool,
    queued_next_armed: bool,
    pending_volume: Option<f64>,
    last_duration_ms: u64,
    last_position_ms: u64,
}

// SAFETY: `MpvAudioEngine` is exclusively owned by the single-threaded audio worker actor
// and `libmpv` API calls on a single handle from that owning thread are safe.
unsafe impl Send for MpvAudioEngine {}

impl MpvAudioEngine {
    /// Checks whether the `libmpv` dynamic library exists in `resource_dir`, next to the
    /// executable, or in the current working directory without loading it into memory.
    pub fn is_available(resource_dir: Option<&Path>) -> bool {
        let lib_name = if cfg!(windows) {
            "libmpv-2.dll"
        } else if cfg!(target_os = "macos") {
            "libmpv.2.dylib"
        } else {
            "libmpv.so.2"
        };

        let mut candidates: Vec<PathBuf> = Vec::new();
        if let Some(dir) = resource_dir {
            candidates.push(dir.join("binaries").join(lib_name));
            candidates.push(dir.join(lib_name));
        }
        if let Ok(exe) = std::env::current_exe() {
            if let Some(parent) = exe.parent() {
                candidates.push(parent.join("binaries").join(lib_name));
                candidates.push(parent.join(lib_name));
            }
        }
        candidates.push(PathBuf::from(lib_name));
        candidates.into_iter().any(|p| p.exists())
    }

    /// Loads `libmpv-2.dll` (or `libmpv.so` on Unix) from `resource_dir` or system paths
    /// and initializes an audio-only `mpv` instance.
    pub fn new(resource_dir: Option<&Path>) -> Result<Self, AppError> {
        if let Some(dir) = resource_dir {
            configure_windows_dll_search_path(dir)?;
        }

        let lib_name = if cfg!(windows) {
            "libmpv-2.dll"
        } else if cfg!(target_os = "macos") {
            "libmpv.2.dylib"
        } else {
            "libmpv.so.2"
        };

        let mut candidates: Vec<PathBuf> = Vec::new();
        if let Some(dir) = resource_dir {
            candidates.push(dir.join("binaries").join(lib_name));
            candidates.push(dir.join(lib_name));
        }
        candidates.push(PathBuf::from(lib_name));

        let mut last_err = None;
        let mut loaded_lib = None;
        for candidate in candidates {
            // SAFETY: Loading the verified dynamic library path.
            match unsafe { Library::new(&candidate) } {
                Ok(lib) => {
                    loaded_lib = Some(lib);
                    break;
                }
                Err(e) => last_err = Some(e),
            }
        }

        let lib = loaded_lib.ok_or_else(|| {
            AppError::Audio(format!(
                "Failed to load {lib_name}: {}",
                last_err
                    .map(|e| e.to_string())
                    .unwrap_or_else(|| "not found".to_string())
            ))
        })?;

        // SAFETY: Resolving standard libmpv C API symbols.
        unsafe {
            let mpv_create: Symbol<MpvCreateFn> = lib
                .get(b"mpv_create\0")
                .map_err(|e| AppError::Audio(format!("mpv_create missing: {e}")))?;
            let mpv_initialize: Symbol<MpvInitializeFn> = lib
                .get(b"mpv_initialize\0")
                .map_err(|e| AppError::Audio(format!("mpv_initialize missing: {e}")))?;
            let mpv_terminate_destroy: MpvTerminateDestroyFn = *lib
                .get(b"mpv_terminate_destroy\0")
                .map_err(|e| AppError::Audio(format!("mpv_terminate_destroy missing: {e}")))?;
            let mpv_set_option_string: Symbol<MpvSetOptionStringFn> = lib
                .get(b"mpv_set_option_string\0")
                .map_err(|e| AppError::Audio(format!("mpv_set_option_string missing: {e}")))?;
            let mpv_command: MpvCommandFn = *lib
                .get(b"mpv_command\0")
                .map_err(|e| AppError::Audio(format!("mpv_command missing: {e}")))?;
            let mpv_set_property: MpvSetPropertyFn = *lib
                .get(b"mpv_set_property\0")
                .map_err(|e| AppError::Audio(format!("mpv_set_property missing: {e}")))?;
            let mpv_get_property: MpvGetPropertyFn = *lib
                .get(b"mpv_get_property\0")
                .map_err(|e| AppError::Audio(format!("mpv_get_property missing: {e}")))?;
            let mpv_get_property_string: MpvGetPropertyStringFn = *lib
                .get(b"mpv_get_property_string\0")
                .map_err(|e| AppError::Audio(format!("mpv_get_property_string missing: {e}")))?;
            let mpv_set_property_string: MpvSetPropertyStringFn = *lib
                .get(b"mpv_set_property_string\0")
                .map_err(|e| AppError::Audio(format!("mpv_set_property_string missing: {e}")))?;
            let mpv_free: MpvFreeFn = *lib
                .get(b"mpv_free\0")
                .map_err(|e| AppError::Audio(format!("mpv_free missing: {e}")))?;

            let handle = mpv_create();
            if handle.is_null() {
                return Err(AppError::Audio("mpv_create returned null".to_string()));
            }

            for (key, val) in [
                ("vo", "null"),
                ("vid", "no"),
                ("idle", "yes"),
                ("keep-open", "yes"),
                ("gapless-audio", "yes"),
                ("prefetch-playlist", "yes"),
                ("ytdl", "no"),
                ("cache", "yes"),
                ("cache-secs", "60"),
                ("demuxer-max-bytes", "8388608"),
                ("demuxer-max-back-bytes", "4194304"),
                ("demuxer-readahead-secs", "30"),
                ("network-timeout", "15"),
                (
                    "stream-lavf-o",
                    "reconnect=1,reconnect_streamed=1,reconnect_delay_max=5",
                ),
                ("audio-buffer", "0.2"),
                ("volume-max", "150"),
                ("tls-verify", "no"),
                ("terminal", "yes"),
                ("msg-level", "all=warn"),
            ] {
                let k = CString::new(key).map_err(|e| AppError::Audio(e.to_string()))?;
                let v = CString::new(val).map_err(|e| AppError::Audio(e.to_string()))?;
                mpv_set_option_string(handle, k.as_ptr(), v.as_ptr());
            }

            let init_rc = mpv_initialize(handle);
            if init_rc < 0 {
                mpv_terminate_destroy(handle);
                return Err(AppError::Audio(format!(
                    "mpv_initialize failed with code {init_rc}"
                )));
            }

            Ok(Self {
                _lib: lib,
                handle,
                mpv_terminate_destroy,
                mpv_command,
                mpv_set_property,
                mpv_get_property,
                mpv_get_property_string,
                mpv_set_property_string,
                mpv_free,
                has_active_track: false,
                awaiting_load_start: false,
                queued_next_armed: false,
                pending_volume: None,
                last_duration_ms: 0,
                last_position_ms: 0,
            })
        }
    }

    fn run_command(&self, args: &[&str]) -> Result<(), AppError> {
        let c_args: Vec<CString> = args
            .iter()
            .map(|a| CString::new(*a).map_err(|e| AppError::Audio(e.to_string())))
            .collect::<Result<_, _>>()?;
        let mut ptrs: Vec<*const c_char> = c_args.iter().map(|s| s.as_ptr()).collect();
        ptrs.push(std::ptr::null());

        // SAFETY: `ptrs` is null-terminated and `handle` is valid.
        let rc = unsafe { (self.mpv_command)(self.handle, ptrs.as_mut_ptr()) };
        if rc < 0 {
            return Err(AppError::Audio(format!("mpv_command failed ({rc})")));
        }
        Ok(())
    }

    fn set_flag(&self, name: &str, value: bool) -> Result<(), AppError> {
        let c_name = CString::new(name).map_err(|e| AppError::Audio(e.to_string()))?;
        let mut flag: c_int = if value { 1 } else { 0 };
        // SAFETY: Passing a valid pointer to `flag` for `MPV_FORMAT_FLAG`.
        let rc = unsafe {
            (self.mpv_set_property)(
                self.handle,
                c_name.as_ptr(),
                MPV_FORMAT_FLAG,
                (&mut flag as *mut c_int).cast(),
            )
        };
        if rc < 0 {
            return Err(AppError::Audio(format!(
                "mpv_set_property({name}) failed ({rc})"
            )));
        }
        Ok(())
    }

    fn set_double(&self, name: &str, value: f64) -> Result<(), AppError> {
        let c_name = CString::new(name).map_err(|e| AppError::Audio(e.to_string()))?;
        let mut val: c_double = value;
        // SAFETY: Passing a valid pointer to `val` for `MPV_FORMAT_DOUBLE`.
        let rc = unsafe {
            (self.mpv_set_property)(
                self.handle,
                c_name.as_ptr(),
                MPV_FORMAT_DOUBLE,
                (&mut val as *mut c_double).cast(),
            )
        };
        if rc < 0 {
            return Err(AppError::Audio(format!(
                "mpv_set_property({name}) failed ({rc})"
            )));
        }
        Ok(())
    }

    fn get_double(&self, name: &str) -> Option<f64> {
        let c_name = CString::new(name).ok()?;
        let mut val: c_double = 0.0;
        // SAFETY: Passing a valid pointer to `val` for `MPV_FORMAT_DOUBLE`.
        let rc = unsafe {
            (self.mpv_get_property)(
                self.handle,
                c_name.as_ptr(),
                MPV_FORMAT_DOUBLE,
                (&mut val as *mut c_double).cast(),
            )
        };
        if rc >= 0 && val.is_finite() {
            Some(val)
        } else {
            None
        }
    }

    fn get_flag(&self, name: &str) -> Option<bool> {
        let c_name = CString::new(name).ok()?;
        let mut flag: c_int = 0;
        // SAFETY: Passing a valid pointer to `flag` for `MPV_FORMAT_FLAG`.
        let rc = unsafe {
            (self.mpv_get_property)(
                self.handle,
                c_name.as_ptr(),
                MPV_FORMAT_FLAG,
                (&mut flag as *mut c_int).cast(),
            )
        };
        if rc >= 0 {
            Some(flag != 0)
        } else {
            None
        }
    }

    fn get_i64(&self, name: &str) -> Option<i64> {
        let c_name = CString::new(name).ok()?;
        let mut val: i64 = 0;
        // SAFETY: Passing a valid pointer to `val` for `MPV_FORMAT_INT64`.
        let rc = unsafe {
            (self.mpv_get_property)(
                self.handle,
                c_name.as_ptr(),
                MPV_FORMAT_INT64,
                (&mut val as *mut i64).cast(),
            )
        };
        if rc >= 0 {
            Some(val)
        } else {
            None
        }
    }
}

impl Drop for MpvAudioEngine {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            // SAFETY: `self.handle` was created by `mpv_create` and is destroyed once on drop.
            unsafe { (self.mpv_terminate_destroy)(self.handle) };
            self.handle = std::ptr::null_mut();
        }
    }
}

impl AudioBackend for MpvAudioEngine {
    fn load_and_play(
        &mut self,
        url: &str,
        preamp_scale: f64,
        initial_volume: f32,
    ) -> Result<(), AppError> {
        self.queued_next_armed = false;
        self.awaiting_load_start = true;
        self.last_duration_ms = 0;
        self.last_position_ms = 0;
        self.run_command(&["loadfile", url, "replace"])?;
        self.set_paused(false)?;
        self.has_active_track = true;
        let _ = self.set_volume(initial_volume, preamp_scale);
        Ok(())
    }

    fn append_next(&mut self, url: &str) -> Result<(), AppError> {
        let _ = self.run_command(&["playlist-clear"]);
        self.run_command(&["loadfile", url, "append"])?;
        self.queued_next_armed = true;
        Ok(())
    }

    fn clear_queued_next(&mut self) -> Result<(), AppError> {
        self.queued_next_armed = false;
        let _ = self.run_command(&["playlist-clear"]);
        Ok(())
    }

    fn set_paused(&mut self, paused: bool) -> Result<(), AppError> {
        self.set_flag("pause", paused)
    }

    fn seek_ms(&mut self, position_ms: u64) -> Result<(), AppError> {
        let sec_str = format!("{:.3}", (position_ms as f64) / 1000.0);
        self.run_command(&["seek", &sec_str, "absolute"])
    }

    fn set_volume(&mut self, volume: f32, preamp_scale: f64) -> Result<(), AppError> {
        let effective = ((volume.clamp(0.0, 1.0) as f64) * 100.0 * preamp_scale).clamp(0.0, 150.0);
        match self.set_double("volume", effective) {
            Ok(()) => {
                self.pending_volume = None;
                Ok(())
            }
            // `MPV_ERROR_PROPERTY_UNAVAILABLE` (-9) occurs when mpv's audio output
            // isn't active yet (idle/loading). Defer and apply in `poll_state()`.
            Err(AppError::Audio(ref msg)) if msg.contains("(-9)") => {
                self.pending_volume = Some(effective);
                Ok(())
            }
            Err(e) => Err(e),
        }
    }

    fn set_speed(&mut self, speed: f64) -> Result<(), AppError> {
        let clamped = if speed.is_finite() {
            speed.clamp(0.25, 3.0)
        } else {
            1.0
        };
        self.set_double("speed", clamped)
    }

    fn set_equalizer(&mut self, gains_db: &[f32]) -> Result<(), AppError> {
        match build_eq_lavfi_filter(gains_db) {
            Some(filter) => self.run_command(&["af", "set", &filter]),
            None => self.run_command(&["af", "clr", ""]),
        }
    }

    fn list_audio_devices(&mut self) -> Vec<AudioDeviceInfo> {
        let Ok(c_name) = CString::new("audio-device-list") else {
            return Vec::new();
        };
        // SAFETY: `self.handle` is valid and `c_name` is null-terminated.
        let ptr = unsafe { (self.mpv_get_property_string)(self.handle, c_name.as_ptr()) };
        if ptr.is_null() {
            return Vec::new();
        }
        // SAFETY: `ptr` is a valid C string allocated by libmpv and freed below.
        let json_str = unsafe { CStr::from_ptr(ptr) }
            .to_string_lossy()
            .into_owned();
        unsafe { (self.mpv_free)(ptr.cast()) };
        serde_json::from_str::<Vec<AudioDeviceInfo>>(&json_str).unwrap_or_default()
    }

    fn set_audio_device(&mut self, device_name: &str) -> Result<(), AppError> {
        let target = if device_name.trim().is_empty() {
            "auto"
        } else {
            device_name.trim()
        };
        let c_name = CString::new("audio-device").map_err(|e| AppError::Audio(e.to_string()))?;
        let c_val = CString::new(target).map_err(|e| AppError::Audio(e.to_string()))?;
        // SAFETY: Both CStrings are valid null-terminated UTF-8 strings.
        let rc =
            unsafe { (self.mpv_set_property_string)(self.handle, c_name.as_ptr(), c_val.as_ptr()) };
        if rc < 0 {
            return Err(AppError::Audio(format!(
                "mpv set audio-device({target}) failed ({rc})"
            )));
        }
        Ok(())
    }

    fn stop(&mut self) -> Result<(), AppError> {
        self.has_active_track = false;
        self.awaiting_load_start = false;
        self.queued_next_armed = false;
        self.last_duration_ms = 0;
        self.last_position_ms = 0;
        self.run_command(&["stop"])
    }

    fn poll_state(&mut self) -> BackendState {
        if let Some(vol) = self.pending_volume {
            if self.set_double("volume", vol).is_ok() {
                self.pending_volume = None;
            }
        }
        let mut gapless_advanced = false;
        if self.queued_next_armed && self.get_i64("playlist-pos").unwrap_or(0) >= 1 {
            self.queued_next_armed = false;
            self.awaiting_load_start = false;
            let _ = self.run_command(&["playlist-remove", "0"]);
            self.last_duration_ms = 0;
            self.last_position_ms = 0;
            gapless_advanced = true;
        }
        let pos_sec = self.get_double("time-pos").unwrap_or(0.0).max(0.0);
        let dur_sec = self.get_double("duration").unwrap_or(0.0).max(0.0);
        let pos_ms = (pos_sec * 1000.0) as u64;
        let dur_ms = (dur_sec * 1000.0) as u64;
        let paused = self.get_flag("pause").unwrap_or(true);
        let buffering = self.get_flag("paused-for-cache").unwrap_or(false);
        let eof_flag = self.get_flag("eof-reached").unwrap_or(false);
        let idle_active = self.get_flag("idle-active").unwrap_or(false);

        if self.awaiting_load_start {
            if dur_ms > 0 && !eof_flag && pos_ms < 5_000 {
                self.awaiting_load_start = false;
            } else if idle_active && !eof_flag {
                // New load failed immediately before opening.
                self.awaiting_load_start = false;
            } else {
                return BackendState {
                    position_ms: 0,
                    duration_ms: 0,
                    is_playing: false,
                    is_buffering: true,
                    eof_reached: false,
                    playback_failed: false,
                    gapless_advanced: false,
                };
            }
        }

        if dur_ms > 0 {
            self.last_duration_ms = dur_ms;
        }
        if pos_ms > 0 {
            self.last_position_ms = pos_ms;
        }
        let raw_eof = !gapless_advanced && self.has_active_track && eof_flag;
        let near_natural_end = !gapless_advanced
            && self.has_active_track
            && idle_active
            && self.last_duration_ms > 2_000
            && self.last_position_ms.saturating_add(3_000) >= self.last_duration_ms;
        let eof = raw_eof || near_natural_end;
        let playback_failed =
            !gapless_advanced && self.has_active_track && idle_active && dur_sec == 0.0 && !eof;
        if gapless_advanced {
            self.has_active_track = true;
        } else if eof || playback_failed {
            self.has_active_track = false;
        }

        BackendState {
            position_ms: pos_ms,
            duration_ms: dur_ms,
            is_playing: self.has_active_track && !paused && !eof,
            is_buffering: buffering,
            eof_reached: eof,
            playback_failed,
            gapless_advanced,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn perceptual_loudness_db_maps_to_bounded_preamp_gain() {
        let quiet = compute_preamp_volume_scale(Some(-6.0), true);
        let neutral = compute_preamp_volume_scale(Some(0.0), true);
        let boosted = compute_preamp_volume_scale(Some(4.0), true);
        let extreme_low = compute_preamp_volume_scale(Some(-40.0), true);
        let extreme_high = compute_preamp_volume_scale(Some(40.0), true);

        assert!(quiet < neutral);
        assert!((neutral - 1.0).abs() < 1e-6);
        assert!(boosted > neutral && boosted <= 2.0);
        assert!((extreme_low - 0.25).abs() < 1e-6);
        assert!((extreme_high - 2.0).abs() < 1e-6);

        assert!((compute_preamp_volume_scale(Some(-6.0), false) - 1.0).abs() < 1e-6);
        assert!((compute_preamp_volume_scale(Some(4.0), false) - 1.0).abs() < 1e-6);
    }
}
