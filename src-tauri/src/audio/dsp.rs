use std::f64::consts::PI;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rodio::{ChannelCount, SampleRate, Source};

use crate::audio::engine::EQ_BAND_FREQUENCIES;
use crate::audio::spectrum::SharedSpectrumTap;

const MAX_SPARES: usize = 28;
const RAMP_DURATION_MS: f32 = 15.0;

/// Atomic generation and sample-position tracker separating decode-ahead from heard output.
#[derive(Clone, Default)]
pub struct AudioCue {
    generation: Arc<AtomicU32>,
    played_samples: Arc<AtomicU64>,
    appended_samples: Arc<AtomicU64>,
    pace_samples_per_sec: Arc<AtomicU32>,
    boundary_armed: Arc<AtomicBool>,
    boundary_at_sample: Arc<AtomicU64>,
    boundary_crossed: Arc<AtomicBool>,
}

impl AudioCue {
    /// Retires all queued packets from older generations and resets position counters.
    pub fn clear(&self) {
        self.generation.fetch_add(1, Ordering::AcqRel);
        self.played_samples.store(0, Ordering::Release);
        self.appended_samples.store(0, Ordering::Release);
        self.boundary_armed.store(false, Ordering::Release);
        self.boundary_crossed.store(false, Ordering::Release);
    }

    pub fn generation(&self) -> u32 {
        self.generation.load(Ordering::Acquire)
    }

    pub fn record_appended(&self, samples: usize, channels: u16, sample_rate: u32) {
        self.pace_samples_per_sec
            .store(u32::from(channels) * sample_rate, Ordering::Relaxed);
        self.appended_samples
            .fetch_add(samples as u64, Ordering::Relaxed);
    }

    pub fn appended_samples(&self) -> u64 {
        self.appended_samples.load(Ordering::Acquire)
    }

    /// Arms a gapless track transition marker at `at_sample` inside the continuous stream.
    pub fn arm_gapless_boundary(&self, at_sample: u64) {
        self.boundary_at_sample.store(at_sample, Ordering::Release);
        self.boundary_crossed.store(false, Ordering::Release);
        self.boundary_armed.store(true, Ordering::Release);
    }

    pub fn take_boundary_crossed(&self) -> bool {
        self.boundary_crossed.swap(false, Ordering::AcqRel)
    }

    pub fn played_ms(&self) -> u64 {
        let pace = u64::from(self.pace_samples_per_sec.load(Ordering::Relaxed));
        if pace == 0 {
            return 0;
        }
        let played = self.played_samples.load(Ordering::Relaxed);
        played.saturating_mul(1000) / pace
    }

    pub fn note_played_sample(&self) {
        let next = self.played_samples.fetch_add(1, Ordering::Relaxed) + 1;
        if self.boundary_armed.load(Ordering::Acquire)
            && next >= self.boundary_at_sample.load(Ordering::Acquire)
        {
            self.boundary_armed.store(false, Ordering::Release);
            self.boundary_crossed.store(true, Ordering::Release);
            self.played_samples.store(0, Ordering::Release);
        }
    }
}

/// Reusable `Vec<f32>` buffer pool avoiding per-chunk heap allocations on the audio path.
#[derive(Clone, Default)]
pub struct BufferPool {
    spares: Arc<Mutex<Vec<Vec<f32>>>>,
}

impl BufferPool {
    pub fn take(&self, capacity: usize) -> Vec<f32> {
        let mut guard = self.spares.lock().unwrap_or_else(|p| p.into_inner());
        match guard.pop() {
            Some(mut vec) => {
                vec.clear();
                if vec.capacity() < capacity {
                    vec.reserve(capacity - vec.capacity());
                }
                vec
            }
            None => Vec::with_capacity(capacity),
        }
    }

    pub fn keep(&self, mut buf: Vec<f32>) {
        buf.clear();
        let mut guard = self.spares.lock().unwrap_or_else(|p| p.into_inner());
        if guard.len() < MAX_SPARES {
            guard.push(buf);
        }
    }
}

/// Resampled packet handed to `rodio::Player`, automatically retiring on cue generation change.
pub struct PacedChunk {
    samples: Vec<f32>,
    cursor: usize,
    channels: ChannelCount,
    sample_rate: SampleRate,
    generation: u32,
    cue: AudioCue,
    live_chunks: Arc<AtomicUsize>,
    pool: BufferPool,
    finished: bool,
}

impl PacedChunk {
    pub fn new(
        samples: Vec<f32>,
        channels: ChannelCount,
        sample_rate: SampleRate,
        generation: u32,
        cue: AudioCue,
        live_chunks: Arc<AtomicUsize>,
        pool: BufferPool,
    ) -> Self {
        live_chunks.fetch_add(1, Ordering::Relaxed);
        Self {
            samples,
            cursor: 0,
            channels,
            sample_rate,
            generation,
            cue,
            live_chunks,
            pool,
            finished: false,
        }
    }

    fn mark_finished(&mut self) {
        if !self.finished {
            self.finished = true;
            self.live_chunks.fetch_sub(1, Ordering::Relaxed);
            let buf = std::mem::take(&mut self.samples);
            self.pool.keep(buf);
        }
    }
}

impl Drop for PacedChunk {
    fn drop(&mut self) {
        self.mark_finished();
    }
}

impl Iterator for PacedChunk {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if self.cue.generation() != self.generation {
            self.mark_finished();
            return None;
        }
        let Some(&sample) = self.samples.get(self.cursor) else {
            self.mark_finished();
            return None;
        };
        self.cursor += 1;
        self.cue.note_played_sample();
        Some(sample)
    }
}

impl Source for PacedChunk {
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> ChannelCount {
        self.channels
    }

    fn sample_rate(&self) -> SampleRate {
        self.sample_rate
    }

    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

/// Lock-free 10-band EQ gain store shared between IPC commands and the audio callback thread.
#[derive(Clone)]
pub struct SharedEq {
    gains_bits: Arc<[AtomicU32; 10]>,
    version: Arc<AtomicU32>,
}

impl Default for SharedEq {
    fn default() -> Self {
        Self::new()
    }
}

impl SharedEq {
    pub fn new() -> Self {
        Self {
            gains_bits: Arc::new(std::array::from_fn(|_| AtomicU32::new(0.0f32.to_bits()))),
            version: Arc::new(AtomicU32::new(1)),
        }
    }

    pub fn set_gains(&self, gains_db: &[f32]) {
        for (idx, slot) in self.gains_bits.iter().enumerate() {
            let raw = gains_db.get(idx).copied().unwrap_or(0.0);
            let clamped = if raw.is_finite() {
                raw.clamp(-12.0, 12.0)
            } else {
                0.0
            };
            slot.store(clamped.to_bits(), Ordering::Relaxed);
        }
        self.version.fetch_add(1, Ordering::Release);
    }

    pub fn version(&self) -> u32 {
        self.version.load(Ordering::Acquire)
    }

    pub fn gains(&self) -> [f32; 10] {
        std::array::from_fn(|i| f32::from_bits(self.gains_bits[i].load(Ordering::Relaxed)))
    }
}

#[derive(Clone, Copy)]
struct BiquadCoeffs {
    active: bool,
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
}

impl Default for BiquadCoeffs {
    fn default() -> Self {
        Self {
            active: false,
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
        }
    }
}

impl BiquadCoeffs {
    fn peaking(sample_rate: u32, freq_hz: u32, gain_db: f32) -> Self {
        if gain_db.abs() <= 0.05
            || sample_rate == 0
            || f64::from(freq_hz) >= f64::from(sample_rate) * 0.48
        {
            return Self::default();
        }
        let a = 10f64.powf(f64::from(gain_db) / 40.0);
        let w0 = 2.0 * PI * f64::from(freq_hz) / f64::from(sample_rate);
        let sin_w0 = w0.sin();
        let cos_w0 = w0.cos();
        let q = 1.4_f64;
        let alpha = sin_w0 / (2.0 * q);

        let a0 = 1.0 + alpha / a;
        let b0 = (1.0 + alpha * a) / a0;
        let b1 = (-2.0 * cos_w0) / a0;
        let b2 = (1.0 - alpha * a) / a0;
        let a1 = (-2.0 * cos_w0) / a0;
        let a2 = (1.0 - alpha / a) / a0;

        Self {
            active: true,
            b0,
            b1,
            b2,
            a1,
            a2,
        }
    }
}

/// Direct Form II Transposed 10-band biquad EQ stage supporting up to 2 channels.
pub struct BiquadStage {
    shared: SharedEq,
    seen_version: u32,
    sample_rate: u32,
    coeffs: [BiquadCoeffs; 10],
    z1: [[f64; 10]; 2],
    z2: [[f64; 10]; 2],
}

impl BiquadStage {
    pub fn new(shared: SharedEq, sample_rate: u32) -> Self {
        let mut stage = Self {
            shared,
            seen_version: 0,
            sample_rate,
            coeffs: [BiquadCoeffs::default(); 10],
            z1: [[0.0; 10]; 2],
            z2: [[0.0; 10]; 2],
        };
        stage.refresh_if_needed(sample_rate);
        stage
    }

    pub fn reset_state(&mut self) {
        self.z1 = [[0.0; 10]; 2];
        self.z2 = [[0.0; 10]; 2];
    }

    fn refresh_if_needed(&mut self, sample_rate: u32) {
        let ver = self.shared.version();
        if ver == self.seen_version && sample_rate == self.sample_rate {
            return;
        }
        self.seen_version = ver;
        self.sample_rate = sample_rate;
        let gains = self.shared.gains();
        for (i, &freq) in EQ_BAND_FREQUENCIES.iter().enumerate() {
            self.coeffs[i] = BiquadCoeffs::peaking(sample_rate, freq, gains[i]);
        }
    }

    pub fn process_sample(&mut self, sample: f32, channel: usize, sample_rate: u32) -> f32 {
        self.refresh_if_needed(sample_rate);
        let ch = channel.min(1);
        let mut x = f64::from(sample);
        for band in 0..10 {
            let c = &self.coeffs[band];
            if !c.active {
                continue;
            }
            let y = c.b0 * x + self.z1[ch][band];
            self.z1[ch][band] = c.b1 * x - c.a1 * y + self.z2[ch][band];
            self.z2[ch][band] = c.b2 * x - c.a2 * y;
            x = y;
        }
        x as f32
    }
}

/// Lock-free target volume * preamp scalar shared with the real-time volume ramp.
#[derive(Clone)]
pub struct SharedGain {
    target_bits: Arc<AtomicU32>,
}

impl Default for SharedGain {
    fn default() -> Self {
        Self::new(1.0)
    }
}

impl SharedGain {
    pub fn new(initial: f32) -> Self {
        let clamped = if initial.is_finite() {
            initial.clamp(0.0, 2.5)
        } else {
            1.0
        };
        Self {
            target_bits: Arc::new(AtomicU32::new(clamped.to_bits())),
        }
    }

    pub fn set(&self, gain: f32) {
        let clamped = if gain.is_finite() {
            gain.clamp(0.0, 2.5)
        } else {
            1.0
        };
        self.target_bits.store(clamped.to_bits(), Ordering::Relaxed);
    }

    pub fn get(&self) -> f32 {
        f32::from_bits(self.target_bits.load(Ordering::Relaxed))
    }
}

/// Real-time 10-band EQ -> per-frame smooth volume ramp -> hard full-scale limiter wrapping mixer input.
pub struct DspChain<S> {
    input: S,
    eq: BiquadStage,
    gain: SharedGain,
    spectrum_tap: Option<SharedSpectrumTap>,
    left_sample: f32,
    current_gain: f32,
    target_gain: f32,
    step_gain: f32,
    ramp_frames_left: u32,
    frame_channel: u16,
    channels: u16,
    sample_rate: u32,
}

impl<S: Source> DspChain<S> {
    pub fn new(input: S, shared_eq: SharedEq, gain: SharedGain) -> Self {
        let channels = input.channels().get();
        let sample_rate = input.sample_rate().get();
        let initial = gain.get();
        Self {
            input,
            eq: BiquadStage::new(shared_eq, sample_rate),
            gain,
            spectrum_tap: None,
            left_sample: 0.0,
            current_gain: initial,
            target_gain: initial,
            step_gain: 0.0,
            ramp_frames_left: 0,
            frame_channel: 0,
            channels,
            sample_rate,
        }
    }

    pub fn with_spectrum_tap(mut self, tap: SharedSpectrumTap) -> Self {
        self.spectrum_tap = Some(tap);
        self
    }
}

impl<S: Source> Iterator for DspChain<S> {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        let sample = self.input.next()?;
        let rate = self.input.sample_rate().get();
        let channels = self.input.channels().get();
        if channels != self.channels || rate != self.sample_rate {
            self.channels = channels;
            self.sample_rate = rate;
            self.frame_channel = 0;
        }

        let ch = self.frame_channel as usize;
        if self.frame_channel == 0 {
            let next_target = self.gain.get();
            if (next_target - self.target_gain).abs() > 1e-5 {
                let ramp_frames = ((f32::from(rate.min(192_000) as u16)
                    * (RAMP_DURATION_MS / 1000.0))
                    .round() as u32)
                    .max(64);
                self.target_gain = next_target;
                self.step_gain = (next_target - self.current_gain) / ramp_frames as f32;
                self.ramp_frames_left = ramp_frames;
            }
            if self.ramp_frames_left > 0 {
                self.current_gain += self.step_gain;
                self.ramp_frames_left -= 1;
                if self.ramp_frames_left == 0 {
                    self.current_gain = self.target_gain;
                }
            } else {
                self.current_gain = self.target_gain;
            }
        }

        let eqed = self.eq.process_sample(sample, ch, rate);
        let scaled = (eqed * self.current_gain).clamp(-1.0, 1.0);

        if let Some(ref tap) = self.spectrum_tap {
            if self.channels <= 1 {
                tap.push_mono(scaled, rate);
            } else if ch == 0 {
                self.left_sample = scaled;
            } else if ch == 1 || self.frame_channel + 1 >= self.channels {
                tap.push_mono(0.5 * (self.left_sample + scaled), rate);
            }
        }

        self.frame_channel += 1;
        if self.frame_channel >= self.channels {
            self.frame_channel = 0;
        }
        Some(scaled)
    }
}

impl<S: Source> Source for DspChain<S> {
    fn current_span_len(&self) -> Option<usize> {
        self.input.current_span_len()
    }

    fn channels(&self) -> ChannelCount {
        self.input.channels()
    }

    fn sample_rate(&self) -> SampleRate {
        self.input.sample_rate()
    }

    fn total_duration(&self) -> Option<Duration> {
        self.input.total_duration()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rodio::buffer::SamplesBuffer;
    use std::num::NonZero;

    fn sine_wave(freq_hz: f32, sample_rate: u32, frames: usize, amp: f32) -> Vec<f32> {
        let mut out = Vec::with_capacity(frames * 2);
        for n in 0..frames {
            let s = amp
                * (2.0 * std::f32::consts::PI * freq_hz * (n as f32) / sample_rate as f32).sin();
            out.push(s);
            out.push(s);
        }
        out
    }

    fn rms(samples: &[f32]) -> f32 {
        let sum: f32 = samples.iter().map(|s| s * s).sum();
        (sum / samples.len().max(1) as f32).sqrt()
    }

    #[test]
    fn biquad_eq_is_transparent_at_0db_and_boosts_target_band() {
        let eq = SharedEq::new();
        let mut flat = BiquadStage::new(eq.clone(), 48_000);
        let samples = sine_wave(1000.0, 48_000, 1024, 0.25);

        let flat_out: Vec<f32> = samples
            .iter()
            .enumerate()
            .map(|(i, &s)| flat.process_sample(s, i % 2, 48_000))
            .collect();
        for (a, b) in samples.iter().zip(flat_out.iter()) {
            assert!((a - b).abs() < 1e-6);
        }

        // Band 5 = 1000 Hz. Boost +9 dB.
        eq.set_gains(&[0.0, 0.0, 0.0, 0.0, 0.0, 9.0, 0.0, 0.0, 0.0, 0.0]);
        let boosted_out: Vec<f32> = samples
            .iter()
            .enumerate()
            .map(|(i, &s)| flat.process_sample(s, i % 2, 48_000))
            .collect();
        assert!(rms(&boosted_out[256..]) > rms(&samples[256..]) * 1.8);
    }

    #[test]
    fn volume_ramp_smoothly_converges_without_step_discontinuity() {
        let eq = SharedEq::new();
        let gain = SharedGain::new(0.0);
        let ones = vec![0.5f32; 4800 * 2];
        let src = SamplesBuffer::new(
            NonZero::new(2).unwrap(),
            NonZero::new(48_000).unwrap(),
            ones,
        );
        let mut chain = DspChain::new(src, eq, gain.clone());
        assert_eq!(chain.next().unwrap(), 0.0);
        assert_eq!(chain.next().unwrap(), 0.0);

        gain.set(1.0);
        let mut left_channel = Vec::new();
        for i in 0..2400 {
            let l = chain.next().unwrap();
            let _r = chain.next().unwrap();
            left_channel.push(l);
            if i == 0 {
                // First ramped frame should not jump straight to 0.5 (step discontinuity).
                assert!(
                    l > 0.0 && l < 0.05,
                    "unexpected step jump on first ramp frame: {l}"
                );
            }
        }
        assert!(
            (*left_channel.last().unwrap() - 0.5).abs() < 1e-4,
            "ramp should converge cleanly to target gain"
        );
    }

    #[test]
    fn cue_generation_clear_retires_old_chunks_immediately_and_detects_gapless_boundary() {
        let cue = AudioCue::default();
        let pool = BufferPool::default();
        let live = Arc::new(AtomicUsize::new(0));
        let ch = NonZero::new(2).unwrap();
        let sr = NonZero::new(48_000).unwrap();

        let gen0 = cue.generation();
        let mut c0 = PacedChunk::new(
            vec![1.0, 2.0, 3.0, 4.0],
            ch,
            sr,
            gen0,
            cue.clone(),
            Arc::clone(&live),
            pool.clone(),
        );
        cue.record_appended(4, 2, 48_000);
        assert_eq!(c0.next(), Some(1.0));
        cue.clear();
        assert_eq!(
            c0.next(),
            None,
            "old generation chunk must retire immediately after clear"
        );
        drop(c0);
        assert_eq!(live.load(Ordering::Relaxed), 0);

        let gen1 = cue.generation();
        let mut c1 = PacedChunk::new(
            vec![0.1, 0.2, 0.3, 0.4, 0.5, 0.6],
            ch,
            sr,
            gen1,
            cue.clone(),
            Arc::clone(&live),
            pool,
        );
        cue.record_appended(6, 2, 48_000);
        cue.arm_gapless_boundary(4);
        assert!(!cue.take_boundary_crossed());
        for _ in 0..4 {
            assert!(c1.next().is_some());
        }
        assert!(cue.take_boundary_crossed());
        assert!(
            !cue.take_boundary_crossed(),
            "crossing flag must clear on take"
        );
    }

    #[test]
    fn paced_chunk_releases_live_count_when_exhausted_even_before_drop() {
        let cue = AudioCue::default();
        let pool = BufferPool::default();
        let live = Arc::new(AtomicUsize::new(0));
        let ch = NonZero::new(2).unwrap();
        let sr = NonZero::new(48_000).unwrap();

        let (player, mut output_src) = rodio::Player::new();
        let chunk = PacedChunk::new(
            vec![0.1, 0.2, 0.3, 0.4],
            ch,
            sr,
            cue.generation(),
            cue,
            Arc::clone(&live),
            pool,
        );
        player.append(chunk);
        player.play();
        assert_eq!(live.load(Ordering::Relaxed), 1);

        for _ in 0..64 {
            let _ = output_src.next();
            if player.empty() {
                break;
            }
        }

        assert!(
            player.empty(),
            "player queue should report empty after exhaustion"
        );
        assert_eq!(
            live.load(Ordering::Relaxed),
            0,
            "live_chunks must drop to 0 on exhaustion even while rodio retains the last source"
        );
        drop(output_src);
    }
}
