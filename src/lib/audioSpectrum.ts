import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { isTauriRuntime } from './tauri';

const SPECTRUM_BANDS = 16;
const LIVE_STALE_MS = 400;

let latestBands: number[] = Array.from({ length: SPECTRUM_BANDS }, () => 0);
let lastFrameMs = 0;

/**
 * Subscribes to live 16-band PCM FFT frames emitted by the native Rust audio engine
 * without triggering React state re-renders.
 */
export async function startSpectrumListener(): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    return () => {};
  }
  return listen<number[]>('audio-spectrum', (event) => {
    const incoming = event.payload;
    if (!Array.isArray(incoming) || incoming.length === 0) return;
    latestBands = incoming.slice(0, SPECTRUM_BANDS).map((v) => {
      const n = Number(v);
      return Number.isFinite(n) ? Math.max(0, Math.min(100, n)) : 0;
    });
    lastFrameMs = typeof performance !== 'undefined' ? performance.now() : Date.now();
  });
}

/**
 * Returns the most recent FFT band array (`0..100`) and whether a live native audio frame
 * arrived within the last 400ms.
 */
export function getLiveSpectrumSnapshot(): { bands: number[]; isLive: boolean } {
  const now = typeof performance !== 'undefined' ? performance.now() : Date.now();
  const isLive = lastFrameMs > 0 && now - lastFrameMs < LIVE_STALE_MS;
  return { bands: latestBands, isLive };
}

/**
 * Injects a synthetic spectrum frame for deterministic unit testing.
 */
export function pushMockSpectrumFrame(bands: number[], timestampMs?: number): void {
  latestBands = Array.from({ length: SPECTRUM_BANDS }, (_, i) => {
    const n = Number(bands[i] ?? 0);
    return Number.isFinite(n) ? Math.max(0, Math.min(100, n)) : 0;
  });
  lastFrameMs =
    timestampMs ?? (typeof performance !== 'undefined' ? performance.now() : Date.now());
}

/**
 * Resets spectrum state for unit tests.
 */
export function resetSpectrumSnapshot(): void {
  latestBands = Array.from({ length: SPECTRUM_BANDS }, () => 0);
  lastFrameMs = 0;
}
