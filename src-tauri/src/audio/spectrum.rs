use std::f32::consts::PI;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::Arc;

const RING_LEN: usize = 512;
const FFT_SIZE: usize = 256;
pub const SPECTRUM_BANDS: usize = 16;

/// Lock-free ring buffer tapped from the real-time audio callback thread for 16-band FFT visualization.
#[derive(Clone)]
pub struct SharedSpectrumTap {
    ring: Arc<[AtomicU32; RING_LEN]>,
    write_pos: Arc<AtomicUsize>,
    sample_rate: Arc<AtomicU32>,
}

impl Default for SharedSpectrumTap {
    fn default() -> Self {
        Self::new()
    }
}

impl SharedSpectrumTap {
    pub fn new() -> Self {
        Self {
            ring: Arc::new(std::array::from_fn(|_| AtomicU32::new(0.0f32.to_bits()))),
            write_pos: Arc::new(AtomicUsize::new(0)),
            sample_rate: Arc::new(AtomicU32::new(48_000)),
        }
    }

    /// Writes a mono post-DSP sample into the lock-free ring buffer.
    #[inline]
    pub fn push_mono(&self, sample: f32, sample_rate: u32) {
        let pos = self.write_pos.load(Ordering::Relaxed);
        let safe = if sample.is_finite() { sample } else { 0.0 };
        self.ring[pos & (RING_LEN - 1)].store(safe.to_bits(), Ordering::Relaxed);
        self.write_pos.store(pos.wrapping_add(1), Ordering::Release);
        if sample_rate > 0 {
            self.sample_rate.store(sample_rate, Ordering::Relaxed);
        }
    }

    pub fn write_pos(&self) -> usize {
        self.write_pos.load(Ordering::Acquire)
    }

    /// Computes 16 log-spaced normalized spectrum bands (`0..=100`) from the latest 256 samples.
    pub fn compute_bands(&self, prev_smoothed: &mut [f32; SPECTRUM_BANDS]) -> [u8; SPECTRUM_BANDS] {
        let end = self.write_pos.load(Ordering::Acquire);
        let rate = self.sample_rate.load(Ordering::Relaxed).max(8_000) as f32;

        let mut re = [0.0f32; FFT_SIZE];
        let mut im = [0.0f32; FFT_SIZE];

        let start = end.wrapping_sub(FFT_SIZE);
        for (i, slot) in re.iter_mut().enumerate() {
            let raw = f32::from_bits(
                self.ring[start.wrapping_add(i) & (RING_LEN - 1)].load(Ordering::Relaxed),
            );
            let hann = 0.5 * (1.0 - (2.0 * PI * (i as f32) / ((FFT_SIZE - 1) as f32)).cos());
            *slot = raw * hann;
        }

        fft_radix2_256(&mut re, &mut im);

        let nyquist = rate * 0.5;
        let max_freq = nyquist.clamp(200.0, 16_000.0);
        let min_freq = 50.0_f32.min(max_freq * 0.5);
        let freq_per_bin = rate / (FFT_SIZE as f32);
        let half_bins = FFT_SIZE / 2;

        let mut out = [0u8; SPECTRUM_BANDS];
        let norm_scale = 2.0 / (FFT_SIZE as f32);

        for (band, out_val) in out.iter_mut().enumerate() {
            let t0 = band as f32 / SPECTRUM_BANDS as f32;
            let t1 = (band + 1) as f32 / SPECTRUM_BANDS as f32;
            let f0 = min_freq * (max_freq / min_freq).powf(t0);
            let f1 = min_freq * (max_freq / min_freq).powf(t1);

            let lo_bin = ((f0 / freq_per_bin).floor() as usize).clamp(1, half_bins - 1);
            let mut hi_bin = ((f1 / freq_per_bin).ceil() as usize).clamp(lo_bin + 1, half_bins);
            if hi_bin <= lo_bin {
                hi_bin = (lo_bin + 1).min(half_bins);
            }

            let mut sum_sq = 0.0f32;
            let count = (hi_bin - lo_bin).max(1) as f32;
            for bin in lo_bin..hi_bin {
                let mag = (re[bin] * re[bin] + im[bin] * im[bin]).sqrt() * norm_scale;
                sum_sq += mag * mag;
            }
            let rms = (sum_sq / count).sqrt();
            let db = 20.0 * (rms + 1e-6).log10();
            let normalized = ((db + 58.0) / 52.0).clamp(0.0, 1.0);

            let prev = prev_smoothed[band];
            let alpha = if normalized > prev { 0.62 } else { 0.22 };
            let next = prev + alpha * (normalized - prev);
            prev_smoothed[band] = next;
            *out_val = (next * 100.0).round().clamp(0.0, 100.0) as u8;
        }

        out
    }

    /// Decays active spectrum bands smoothly toward zero when playback pauses or ends.
    pub fn decay_bands(prev_smoothed: &mut [f32; SPECTRUM_BANDS]) -> ([u8; SPECTRUM_BANDS], bool) {
        let mut out = [0u8; SPECTRUM_BANDS];
        let mut any_active = false;
        for (i, slot) in prev_smoothed.iter_mut().enumerate() {
            *slot *= 0.68;
            if *slot < 0.015 {
                *slot = 0.0;
            } else {
                any_active = true;
            }
            out[i] = (*slot * 100.0).round().clamp(0.0, 100.0) as u8;
        }
        (out, any_active)
    }
}

fn fft_radix2_256(re: &mut [f32; FFT_SIZE], im: &mut [f32; FFT_SIZE]) {
    let mut j = 0usize;
    for i in 1..FFT_SIZE {
        let mut bit = FFT_SIZE >> 1;
        while (j & bit) != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }

    let mut len = 2usize;
    while len <= FFT_SIZE {
        let half = len / 2;
        let angle = -2.0 * PI / (len as f32);
        let wlen_r = angle.cos();
        let wlen_i = angle.sin();
        let mut start = 0usize;
        while start < FFT_SIZE {
            let mut wr = 1.0f32;
            let mut wi = 0.0f32;
            for k in 0..half {
                let idx0 = start + k;
                let idx1 = idx0 + half;
                let u_r = re[idx0];
                let u_i = im[idx0];
                let t_r = re[idx1] * wr - im[idx1] * wi;
                let t_i = re[idx1] * wi + im[idx1] * wr;

                re[idx0] = u_r + t_r;
                im[idx0] = u_i + t_i;
                re[idx1] = u_r - t_r;
                im[idx1] = u_i - t_i;

                let next_wr = wr * wlen_r - wi * wlen_i;
                wi = wr * wlen_i + wi * wlen_r;
                wr = next_wr;
            }
            start += len;
        }
        len <<= 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn silence_produces_zero_bands() {
        let tap = SharedSpectrumTap::new();
        for _ in 0..256 {
            tap.push_mono(0.0, 48_000);
        }
        let mut smoothed = [0.0f32; SPECTRUM_BANDS];
        let bands = tap.compute_bands(&mut smoothed);
        assert!(bands.iter().all(|&b| b == 0));
    }

    #[test]
    fn sine_wave_peaks_in_matching_frequency_band() {
        let tap = SharedSpectrumTap::new();
        let sr = 48_000u32;
        for n in 0..512 {
            let sample = 0.7 * (2.0 * PI * 1000.0 * (n as f32) / sr as f32).sin();
            tap.push_mono(sample, sr);
        }
        let mut smoothed = [0.0f32; SPECTRUM_BANDS];
        let bands = tap.compute_bands(&mut smoothed);
        let max_idx = bands
            .iter()
            .enumerate()
            .max_by_key(|(_, &v)| v)
            .map(|(idx, _)| idx)
            .unwrap();
        assert!(
            (6..=11).contains(&max_idx),
            "1 kHz sine should peak in mid band, got band {max_idx}: {bands:?}"
        );
        assert!(bands[max_idx] > 40, "expected strong peak, got {:?}", bands);
        assert!(bands[0] < bands[max_idx] / 2);
        assert!(bands[SPECTRUM_BANDS - 1] < bands[max_idx] / 2);
    }
}
