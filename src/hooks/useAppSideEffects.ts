import { useEffect, type MutableRefObject } from 'react';
import { DEMO_TRACKS, type DemoTrack } from '../data/mockLibrary';
import {
  applyThemeAndPalette,
  extractPaletteFromArtwork,
  prefetchArtworkPalette,
  THEME_PRESETS,
  type ThemePresetId,
} from '../lib/colorExtract';
import { isTauriRuntime, tauriApi } from '../lib/tauri';
import type { SearchResult } from '../types/nocturne';
import type { NocturneSettings } from '../components/modals/SettingsModal';
import { setClockAnchor } from './usePlaybackClock';

interface UseAppSideEffectsParams {
  searchQuery: string;
  settings: NocturneSettings;
  sidebarCollapsed: boolean;
  currentTrack: DemoTrack;
  queueTracks: DemoTrack[];
  isPlaying: boolean;
  handleNextRef: MutableRefObject<() => void>;
  handlePrevRef: MutableRefObject<() => void>;
  setIsSearching: (v: boolean) => void;
  setSearchError: (err: string | null) => void;
  setRemoteSearchResult: (res: SearchResult | null) => void;
  setIsPlaying: (v: boolean) => void;
  reportIpcError: (err: unknown) => void;
}

export function useAppSideEffects({
  searchQuery,
  settings,
  sidebarCollapsed,
  currentTrack,
  queueTracks,
  isPlaying,
  handleNextRef,
  handlePrevRef,
  setIsSearching,
  setSearchError,
  setRemoteSearchResult,
  setIsPlaying,
  reportIpcError,
}: UseAppSideEffectsParams): void {
  useEffect(() => {
    const trimmed = searchQuery.trim();
    if (!isTauriRuntime() || trimmed.length === 0) {
      return;
    }

    let cancelled = false;
    const timer = window.setTimeout(() => {
      setIsSearching(true);
      setSearchError(null);
      void tauriApi
        .searchCatalog(trimmed)
        .then((res) => {
          if (cancelled) return;
          setRemoteSearchResult(res);
          setIsSearching(false);
        })
        .catch((err) => {
          if (cancelled) return;
          setSearchError(`YouTube Music search failed: ${String(err)}`);
          setIsSearching(false);
        });
    }, 350);

    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [searchQuery, setIsSearching, setRemoteSearchResult, setSearchError]);

  useEffect(() => {
    if (!isTauriRuntime()) {
      setClockAnchor({
        position_ms: 84_000,
        duration_ms: DEMO_TRACKS[0].duration_sec * 1000,
        is_playing: true,
        is_buffering: false,
        server_ts_ms: Date.now(),
      });
    }
  }, []);

  useEffect(() => {
    try {
      localStorage.setItem('nocturne:adaptiveAccent', String(settings.adaptiveAccent ?? true));
      localStorage.setItem('nocturne:themePreset', settings.themePreset ?? 'adaptive-tonal');
      localStorage.setItem('nocturne:ambientBackdrop', String(settings.ambientBackdrop ?? true));
      localStorage.setItem('nocturne:dynamicGlass', String(settings.dynamicGlass ?? true));
      localStorage.setItem(
        'nocturne:excludeAiGenerated',
        String(settings.excludeAiGenerated ?? false),
      );
      localStorage.setItem(
        'nocturne:sponsorBlockAutoSkip',
        String(settings.sponsorBlockAutoSkip ?? false),
      );
      if (settings.scrobbleConfig) {
        localStorage.setItem(
          'nocturne:scrobbleConfig',
          JSON.stringify(settings.scrobbleConfig),
        );
      }
      localStorage.setItem('nocturne:layoutDensity', settings.layoutDensity ?? 'comfortable');
      localStorage.setItem('nocturne:sidebarCollapsed', String(sidebarCollapsed));
    } catch {
      // ignore storage errors
    }
  }, [
    settings.adaptiveAccent,
    settings.themePreset,
    settings.ambientBackdrop,
    settings.dynamicGlass,
    settings.excludeAiGenerated,
    settings.sponsorBlockAutoSkip,
    settings.scrobbleConfig,
    settings.layoutDensity,
    sidebarCollapsed,
  ]);

  useEffect(() => {
    document.documentElement.dataset.glass =
      settings.dynamicGlass === false ? 'off' : 'on';
  }, [settings.dynamicGlass]);

  useEffect(() => {
    const syncVisibility = () => {
      document.documentElement.dataset.windowHidden = document.hidden ? 'true' : 'false';
    };
    syncVisibility();
    document.addEventListener('visibilitychange', syncVisibility);
    return () => document.removeEventListener('visibilitychange', syncVisibility);
  }, []);

  useEffect(() => {
    const preset: ThemePresetId =
      settings.themePreset ??
      (settings.adaptiveAccent === false ? 'nocturne-rose' : 'adaptive-tonal');
    const isAdaptive = THEME_PRESETS[preset]?.adaptive && settings.adaptiveAccent !== false;
    if (!isAdaptive || !currentTrack.thumbnail_url) {
      applyThemeAndPalette(isAdaptive ? 'nocturne-rose' : preset, null);
      return;
    }
    let cancelled = false;
    void extractPaletteFromArtwork(currentTrack.thumbnail_url).then((palette) => {
      if (!cancelled) applyThemeAndPalette(preset, palette);
    });
    if (queueTracks[0]?.thumbnail_url) {
      prefetchArtworkPalette(queueTracks[0].thumbnail_url);
    }
    return () => {
      cancelled = true;
    };
  }, [
    settings.adaptiveAccent,
    settings.themePreset,
    currentTrack.thumbnail_url,
    queueTracks,
  ]);

  useEffect(() => {
    if (
      typeof navigator === 'undefined' ||
      !('mediaSession' in navigator) ||
      !currentTrack.video_id
    ) {
      return;
    }
    try {
      navigator.mediaSession.metadata = new MediaMetadata({
        title: currentTrack.title,
        artist: currentTrack.artist,
        album: currentTrack.album || 'Nocturne',
        artwork: currentTrack.thumbnail_url
          ? [{ src: currentTrack.thumbnail_url, sizes: '512x512', type: 'image/jpeg' }]
          : [],
      });
      navigator.mediaSession.playbackState = isPlaying ? 'playing' : 'paused';
      navigator.mediaSession.setActionHandler('play', () => {
        if (!isPlaying) void tauriApi.togglePlayback().catch(reportIpcError);
        setIsPlaying(true);
      });
      navigator.mediaSession.setActionHandler('pause', () => {
        if (isPlaying) void tauriApi.togglePlayback().catch(reportIpcError);
        setIsPlaying(false);
      });
      navigator.mediaSession.setActionHandler('nexttrack', () => handleNextRef.current());
      navigator.mediaSession.setActionHandler('previoustrack', () => handlePrevRef.current());
    } catch {
      // ignore unsupported MediaSession handlers
    }
  }, [currentTrack, isPlaying, reportIpcError, handleNextRef, handlePrevRef, setIsPlaying]);
}
