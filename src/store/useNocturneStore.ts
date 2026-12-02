import { create } from 'zustand';
import { setClockPlaybackRate } from '../hooks/usePlaybackClock';
import type { Language } from '../lib/i18n';

export const DEFAULT_EQ_GAINS: number[] = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0];

function readInitialLanguage(): Language {
  try {
    return localStorage.getItem('nocturne:language') === 'id' ? 'id' : 'en';
  } catch {
    return 'en';
  }
}

interface NocturneAudioState {
  playbackSpeed: number;
  eqGains: number[];
  language: Language;
  setPlaybackSpeed: (speed: number) => void;
  setEqGains: (gains: number[]) => void;
  setLanguage: (lang: Language) => void;
}

/**
 * Shared Zustand store for playback rate, 10-band EQ, and UI language state
 * so settings and the 60-144fps lyric clock stay synchronized without full-tree re-renders.
 */
export const useNocturneStore = create<NocturneAudioState>((set) => ({
  playbackSpeed: 1.0,
  eqGains: [...DEFAULT_EQ_GAINS],
  language: readInitialLanguage(),
  setPlaybackSpeed: (speed) => {
    const safeSpeed = Number.isFinite(speed) && speed > 0 ? speed : 1.0;
    setClockPlaybackRate(safeSpeed);
    set({ playbackSpeed: safeSpeed });
  },
  setEqGains: (gains) => {
    const normalized =
      gains.length === 10 ? [...gains] : [...DEFAULT_EQ_GAINS];
    set({ eqGains: normalized });
  },
  setLanguage: (lang) => {
    const safeLang: Language = lang === 'id' ? 'id' : 'en';
    try {
      localStorage.setItem('nocturne:language', safeLang);
    } catch {
      // ignore storage errors in restricted environments
    }
    set({ language: safeLang });
  },
}));
