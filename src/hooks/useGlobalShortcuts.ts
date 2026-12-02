import { useEffect, type MutableRefObject } from 'react';
import { computeClockTimeMs, getClockAnchor, resetClockAnchorForSeek, setClockAnchor } from './usePlaybackClock';
import { isTauriRuntime, tauriApi } from '../lib/tauri';

interface UseGlobalShortcutsOptions {
  durationMs: number;
  volume: number;
  isLyricsRoute: boolean;
  canGoBack: boolean;
  modalOpen: boolean;
  onToggleCommandPalette: () => void;
  onToggleSidebar: () => void;
  onTogglePlayState: (computeNext: (prev: boolean) => boolean) => void;
  onToggleMutedState: (computeNext: (prev: boolean) => boolean) => void;
  onGoBack: () => void;
  onOpenLyrics: () => void;
  onOpenShortcuts: () => void;
  onNextRef: MutableRefObject<() => void>;
  onPrevRef: MutableRefObject<() => void>;
  onError: (err: unknown) => void;
}

/**
 * Registers global keyboard shortcuts (Ctrl+K, Ctrl+B, Space, ArrowLeft/Right,
 * M, L, N, P, ?) while ignoring events inside text inputs or open modals.
 */
export function useGlobalShortcuts({
  durationMs,
  volume,
  isLyricsRoute,
  canGoBack,
  modalOpen,
  onToggleCommandPalette,
  onToggleSidebar,
  onTogglePlayState,
  onToggleMutedState,
  onGoBack,
  onOpenLyrics,
  onOpenShortcuts,
  onNextRef,
  onPrevRef,
  onError,
}: UseGlobalShortcutsOptions) {
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k') {
        e.preventDefault();
        onToggleCommandPalette();
        return;
      }
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'b') {
        e.preventDefault();
        onToggleSidebar();
        return;
      }
      const target = e.target as HTMLElement | null;
      const tag = target?.tagName?.toLowerCase();
      const inputType = tag === 'input' ? (target as HTMLInputElement).type : '';
      const isTextInput =
        (tag === 'input' && inputType !== 'range' && inputType !== 'button') ||
        tag === 'textarea' ||
        tag === 'select' ||
        Boolean(target?.isContentEditable);
      if (isTextInput || modalOpen) {
        return;
      }
      if (e.code === 'Space') {
        if (target?.closest('[role="dialog"]')) return;
        e.preventDefault();
        e.stopPropagation();
        onTogglePlayState((prev) => {
          const next = !prev;
          if (!isTauriRuntime()) {
            const curPos = computeClockTimeMs(getClockAnchor(), performance.now());
            setClockAnchor({
              position_ms: curPos,
              duration_ms: durationMs,
              is_playing: next,
              is_buffering: false,
              server_ts_ms: Date.now(),
            });
          }
          return next;
        });
        void tauriApi.togglePlayback().catch(onError);
      } else if (e.key === 'ArrowRight') {
        if (target?.closest('[role="slider"], input[type="range"]')) return;
        e.preventDefault();
        const livePos = computeClockTimeMs(getClockAnchor(), performance.now());
        const nextPos = Math.min(durationMs, livePos + 5_000);
        resetClockAnchorForSeek(nextPos);
        void tauriApi.seekTo(nextPos).catch(onError);
      } else if (e.key === 'ArrowLeft') {
        if (target?.closest('[role="slider"], input[type="range"]')) return;
        e.preventDefault();
        const livePos = computeClockTimeMs(getClockAnchor(), performance.now());
        const nextPos = Math.max(0, livePos - 5_000);
        resetClockAnchorForSeek(nextPos);
        void tauriApi.seekTo(nextPos).catch(onError);
      } else if (e.key.toLowerCase() === 'm') {
        onToggleMutedState((m) => {
          const next = !m;
          void tauriApi.setVolume(next ? 0 : volume).catch(onError);
          return next;
        });
      } else if (e.key.toLowerCase() === 'l') {
        if (isLyricsRoute) {
          if (canGoBack) onGoBack();
        } else {
          onOpenLyrics();
        }
      } else if (e.key === '?') {
        e.preventDefault();
        onOpenShortcuts();
      } else if (e.key.toLowerCase() === 'n' && !e.ctrlKey && !e.metaKey && !e.altKey) {
        e.preventDefault();
        onNextRef.current();
      } else if (e.key.toLowerCase() === 'p' && !e.ctrlKey && !e.metaKey && !e.altKey) {
        e.preventDefault();
        onPrevRef.current();
      }
    };
    window.addEventListener('keydown', onKeyDown, true);
    return () => window.removeEventListener('keydown', onKeyDown, true);
  }, [
    canGoBack,
    durationMs,
    isLyricsRoute,
    modalOpen,
    onError,
    onGoBack,
    onNextRef,
    onOpenLyrics,
    onOpenShortcuts,
    onPrevRef,
    onToggleCommandPalette,
    onToggleMutedState,
    onTogglePlayState,
    onToggleSidebar,
    volume,
  ]);
}
