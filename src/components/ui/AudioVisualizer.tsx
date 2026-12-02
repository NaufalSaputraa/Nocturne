import { useEffect, useRef, useState, type CSSProperties } from 'react';
import { getLiveSpectrumSnapshot } from '../../lib/audioSpectrum';

interface AudioVisualizerProps {
  isPlaying: boolean;
  bars?: number;
  className?: string;
  heightClass?: string;
}

const BAR_DURATIONS_SEC = [0.72, 0.58, 0.86, 0.64, 0.78, 0.54, 0.82, 0.68];
const BAR_DELAYS_SEC = [0, 0.14, 0.28, 0.08, 0.22, 0.34, 0.12, 0.26];

/**
 * Spectrum bar visualizer that drives bar heights directly from live 16-band native PCM
 * FFT frames via `barRefs` (zero per-frame React re-renders) and gracefully falls back to
 * GPU-composited CSS `scaleY` animation when running in libmpv/browser ambient mode.
 */
export const AudioVisualizer: React.FC<AudioVisualizerProps> = ({
  isPlaying,
  bars = 16,
  className = '',
  heightClass = 'h-4',
}) => {
  const containerRef = useRef<HTMLSpanElement | null>(null);
  const barRefs = useRef<(HTMLSpanElement | null)[]>([]);
  const [reducedMotion, setReducedMotion] = useState(() =>
    typeof window !== 'undefined' && Boolean(window.matchMedia?.('(prefers-reduced-motion: reduce)').matches),
  );

  useEffect(() => {
    if (typeof window === 'undefined' || !window.matchMedia) return;
    const mq = window.matchMedia('(prefers-reduced-motion: reduce)');
    const handler = (e: MediaQueryListEvent) => setReducedMotion(e.matches);
    mq.addEventListener('change', handler);
    return () => mq.removeEventListener('change', handler);
  }, []);

  useEffect(() => {
    const container = containerRef.current;
    if (!isPlaying || reducedMotion) {
      if (container) container.dataset.spectrumMode = 'idle';
      for (const bar of barRefs.current) {
        if (!bar) continue;
        bar.classList.remove('animate-eq-bar');
        bar.style.transform = 'scaleY(0.24)';
      }
      return;
    }

    let rafId = 0;
    const syncFrame = () => {
      const { bands, isLive } = getLiveSpectrumSnapshot();
      if (container) {
        container.dataset.spectrumMode = isLive ? 'live' : 'ambient';
      }
      if (isLive) {
        for (let i = 0; i < bars; i++) {
          const el = barRefs.current[i];
          if (!el) continue;
          el.classList.remove('animate-eq-bar');
          const bandIdx = Math.min(
            bands.length - 1,
            Math.floor((i * bands.length) / Math.max(1, bars)),
          );
          const pct = bands[bandIdx] ?? 0;
          const scale = 0.2 + (pct / 100) * 0.8;
          el.style.transform = `scaleY(${scale.toFixed(3)})`;
        }
      } else {
        for (let i = 0; i < bars; i++) {
          const el = barRefs.current[i];
          if (!el) continue;
          if (!el.classList.contains('animate-eq-bar')) {
            el.style.transform = '';
            el.classList.add('animate-eq-bar');
          }
        }
      }
      rafId = requestAnimationFrame(syncFrame);
    };

    syncFrame();
    return () => cancelAnimationFrame(rafId);
  }, [bars, isPlaying, reducedMotion]);

  return (
    <span
      ref={containerRef}
      aria-hidden="true"
      data-spectrum-mode={isPlaying && !reducedMotion ? 'ambient' : 'idle'}
      className={`inline-flex items-end gap-[2px] ${heightClass} ${className}`}
    >
      {Array.from({ length: bars }, (_, idx) => {
        const duration = BAR_DURATIONS_SEC[idx % BAR_DURATIONS_SEC.length];
        const delay = BAR_DELAYS_SEC[idx % BAR_DELAYS_SEC.length];
        const style = {
          height: '100%',
          transformOrigin: 'bottom',
          '--eq-duration': `${duration}s`,
          '--eq-delay': `${delay}s`,
          ...(isPlaying && !reducedMotion ? {} : { transform: 'scaleY(0.24)' }),
        } as CSSProperties;

        return (
          <span
            key={idx}
            ref={(el) => {
              barRefs.current[idx] = el;
            }}
            className={`w-[2.5px] rounded-full bg-[var(--accent-coral)] transition-transform duration-75 ${
              isPlaying && !reducedMotion ? 'animate-eq-bar' : ''
            }`}
            style={style}
          />
        );
      })}
    </span>
  );
};
