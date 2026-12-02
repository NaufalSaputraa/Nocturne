import React, { useEffect, useRef, useState } from 'react';
import {
  Heart,
  ListMusic,
  Loader2,
  Mic2,
  Moon,
  Pause,
  PictureInPicture2,
  Play,
  Repeat,
  Repeat1,
  Shuffle,
  SkipBack,
  SkipForward,
  Volume2,
  VolumeX,
} from 'lucide-react';
import { usePlaybackClock } from '../../hooks/usePlaybackClock';
import { formatTimeSec } from '../../lib/format';
import { useI18n } from '../../lib/i18n';
import { isTauriRuntime, tauriApi } from '../../lib/tauri';
import { useNocturneStore } from '../../store/useNocturneStore';
import type { DemoTrack } from '../../types/nocturne';
import { ArtworkImage } from '../ui/ArtworkImage';
import { AudioVisualizer } from '../ui/AudioVisualizer';

const SPEED_CYCLE = [1.0, 1.25, 1.5, 2.0, 0.75] as const;

export interface PlayerDockProps {
  currentTrack: DemoTrack;
  isPlaying: boolean;
  isBuffering?: boolean;
  currentTimeMs?: number;
  durationMs: number;
  shuffle: boolean;
  repeatMode: 'off' | 'all' | 'one';
  volume: number;
  muted: boolean;
  showRightPanel: boolean;
  sleepTimerLabel?: string | null;
  onSetSleepTimer?: (choice: number | 'end' | 'off') => void;
  onTogglePlay: () => void;
  onPrev: () => void;
  onNext: () => void;
  onToggleShuffle: () => void;
  onCycleRepeat: () => void;
  onSeekMs: (timeMs: number) => void;
  onVolumeChange: (v: number) => void;
  onToggleMute: () => void;
  onToggleLike: (videoId: string) => void;
  onOpenZenMode: () => void;
  onOpenMiniPlayer?: () => void;
  onToggleRightPanel: () => void;
  onInspectTrack?: (track: DemoTrack) => void;
}

const LiveSeekBar: React.FC<{
  hasTrack: boolean;
  explicitTimeMs?: number;
  durationMs: number;
  onSeekMs: (timeMs: number) => void;
}> = ({ hasTrack, explicitTimeMs, durationMs, onSeekMs }) => {
  const clockTimeMs = usePlaybackClock();
  const [hoverRatio, setHoverRatio] = useState<number | null>(null);
  const currentTimeMs = explicitTimeMs ?? clockTimeMs;
  const progressPct =
    durationMs > 0 ? Math.min(100, Math.max(0, (currentTimeMs / durationMs) * 100)) : 0;

  const computeRatio = (e: React.MouseEvent<HTMLDivElement>) => {
    const rect = e.currentTarget.getBoundingClientRect();
    if (rect.width <= 0) return 0;
    return Math.min(1, Math.max(0, (e.clientX - rect.left) / rect.width));
  };

  const handleBarSeek = (e: React.MouseEvent<HTMLDivElement>) => {
    onSeekMs(Math.round(computeRatio(e) * durationMs));
  };

  return (
    <div className="w-full max-w-lg flex items-center gap-3">
      <span className="text-xs font-mono text-[var(--text-secondary)] w-10 text-right tabular-nums">
        {formatTimeSec(currentTimeMs / 1000)}
      </span>
      <div
        onClick={hasTrack ? handleBarSeek : undefined}
        onMouseMove={(e) => {
          if (!hasTrack || durationMs <= 0) return;
          setHoverRatio(computeRatio(e));
        }}
        onMouseLeave={() => setHoverRatio(null)}
        onPointerDown={(e) => {
          if (!hasTrack) return;
          e.currentTarget.setPointerCapture?.(e.pointerId);
          handleBarSeek(e);
        }}
        onPointerMove={(e) => {
          if (hasTrack && e.buttons === 1) handleBarSeek(e);
        }}
        onKeyDown={(e) => {
          if (!hasTrack) return;
          if (e.key === 'ArrowRight') {
            e.preventDefault();
            onSeekMs(Math.min(durationMs, currentTimeMs + 5_000));
          } else if (e.key === 'ArrowLeft') {
            e.preventDefault();
            onSeekMs(Math.max(0, currentTimeMs - 5_000));
          }
        }}
        tabIndex={hasTrack ? 0 : -1}
        // oxlint-disable-next-line jsx-a11y/prefer-tag-over-role -- custom pointer-capture seek bar with hover timestamp preview
        role="slider"
        aria-label="Seek position"
        aria-disabled={!hasTrack}
        aria-valuemin={0}
        aria-valuemax={durationMs}
        aria-valuenow={Math.round(currentTimeMs)}
        aria-valuetext={`${formatTimeSec(currentTimeMs / 1000)} of ${formatTimeSec(durationMs / 1000)}`}
        className={`relative flex-1 py-2 group focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent-coral-text)] rounded ${
          hasTrack ? 'cursor-pointer' : 'opacity-40 pointer-events-none'
        }`}
      >
        {hasTrack && hoverRatio !== null && durationMs > 0 && (
          <div
            data-testid="seek-preview-tooltip"
            style={{ left: `${hoverRatio * 100}%` }}
            className="pointer-events-none absolute -top-7 -translate-x-1/2 px-1.5 py-0.5 rounded bg-[var(--bg-elevated)] border border-white/15 text-[10px] font-mono tabular-nums text-[var(--text-primary)] shadow-lg whitespace-nowrap"
          >
            {formatTimeSec((hoverRatio * durationMs) / 1000)}
          </div>
        )}
        <div className="h-1.5 group-hover:h-2 transition-all duration-150 w-full bg-[var(--border-subtle)] rounded-full relative flex items-center">
          <div
            className="h-full bg-[var(--text-primary)] group-hover:bg-[var(--accent-coral)] transition-colors rounded-full"
            style={{ width: `${progressPct}%` }}
          />
          {hasTrack && (
            <span
              aria-hidden="true"
              style={{ left: `${progressPct}%` }}
              className="pointer-events-none absolute -translate-x-1/2 w-3 h-3 rounded-full bg-white shadow-[0_0_10px_var(--accent-coral)] scale-0 group-hover:scale-100 group-focus-visible:scale-100 transition-transform duration-150"
            />
          )}
        </div>
      </div>
      <span className="text-xs font-mono text-[var(--text-muted)] w-10 tabular-nums">
        {formatTimeSec(durationMs / 1000)}
      </span>
    </div>
  );
};

export const PlayerDock: React.FC<PlayerDockProps> = ({
  currentTrack,
  isPlaying,
  isBuffering = false,
  currentTimeMs,
  durationMs,
  shuffle,
  repeatMode,
  volume,
  muted,
  showRightPanel,
  sleepTimerLabel = null,
  onSetSleepTimer,
  onTogglePlay,
  onPrev,
  onNext,
  onToggleShuffle,
  onCycleRepeat,
  onSeekMs,
  onVolumeChange,
  onToggleMute,
  onToggleLike,
  onOpenZenMode,
  onOpenMiniPlayer,
  onToggleRightPanel,
  onInspectTrack,
}) => {
  const { t } = useI18n();
  const hasTrack = Boolean(currentTrack.video_id);
  const [sleepMenuOpen, setSleepMenuOpen] = useState(false);
  const sleepMenuRef = useRef<HTMLDivElement>(null);
  const playbackSpeed = useNocturneStore((s) => s.playbackSpeed);
  const setPlaybackSpeed = useNocturneStore((s) => s.setPlaybackSpeed);

  const cyclePlaybackSpeed = () => {
    const idx = SPEED_CYCLE.findIndex((s) => Math.abs(s - playbackSpeed) < 0.01);
    const next = SPEED_CYCLE[(idx + 1) % SPEED_CYCLE.length];
    setPlaybackSpeed(next);
    if (isTauriRuntime()) {
      void tauriApi.setPlaybackSpeed(next).catch(() => {});
    }
  };

  useEffect(() => {
    if (!sleepMenuOpen) return;
    const handleClickOutside = (e: MouseEvent) => {
      if (sleepMenuRef.current && !sleepMenuRef.current.contains(e.target as Node)) {
        setSleepMenuOpen(false);
      }
    };
    document.addEventListener('mousedown', handleClickOutside);
    return () => document.removeEventListener('mousedown', handleClickOutside);
  }, [sleepMenuOpen]);

  return (
    <footer className="h-20 w-full glass-dock shrink-0 px-4 md:px-6 flex items-center justify-between gap-2 select-none z-40">
      {/* Left: Currently Playing Song (25%) */}
      <div className="w-1/4 min-w-[140px] flex items-center gap-2 md:gap-3">
        <button
          type="button"
          disabled={!hasTrack}
          onClick={() => onInspectTrack?.(currentTrack)}
          title={hasTrack ? 'View track details' : 'No track selected'}
          className="tactile-press flex items-center gap-3 min-w-0 text-left group rounded-lg hover:bg-[#222226]/60 disabled:opacity-60 disabled:pointer-events-none pr-2 py-1 transition-colors"
        >
          <div
            className={`w-12 h-12 rounded-md overflow-hidden shrink-0 border border-[#27272A] transition-shadow duration-300 ${
              hasTrack && isPlaying ? 'ring-1 ring-[var(--accent-coral)]/35' : ''
            }`}
          >
            <ArtworkImage
              src={currentTrack.thumbnail_url}
              alt={currentTrack.title}
              className="cover-zoom w-full h-full aspect-square object-cover"
            />
          </div>
          <div className="flex flex-col min-w-0">
            <span className="text-sm font-medium text-[#FAFAFA] group-hover:text-white truncate">
              {currentTrack.title}
            </span>
            <span className="text-xs text-[#A1A1AA] truncate">{currentTrack.artist}</span>
          </div>
        </button>
        <button
          type="button"
          disabled={!hasTrack}
          onClick={() => onToggleLike(currentTrack.video_id)}
          aria-label={currentTrack.liked ? 'Unlike song' : 'Like song'}
          title={currentTrack.liked ? 'Liked' : 'Like song'}
          className={`tactile-press ml-1 p-2 rounded-lg transition-colors shrink-0 disabled:opacity-40 disabled:pointer-events-none ${
            currentTrack.liked
              ? 'text-[var(--accent-coral-text)] hover:bg-[var(--bg-elevated)]'
              : 'text-[var(--text-muted)] hover:text-white hover:bg-[var(--bg-elevated)]'
          }`}
        >
          <Heart className={`w-4 h-4 ${currentTrack.liked ? 'fill-[var(--accent-coral)] animate-like-pop' : ''}`} />
        </button>
      </div>

      {/* Center: Transport Controls & Scrub Bar (50%) */}
      <div className="flex-1 max-w-2xl flex flex-col items-center gap-1 px-2 md:px-4 min-w-0">
        <div className="flex items-center gap-4 md:gap-6">
          <button
            type="button"
            disabled={!hasTrack}
            onClick={onToggleShuffle}
            aria-label="Shuffle"
            title="Shuffle"
            className={`tactile-press p-1.5 rounded-lg transition-colors disabled:opacity-40 disabled:pointer-events-none ${
              shuffle ? 'text-[var(--accent-coral-text)]' : 'text-[var(--text-muted)] hover:text-[#FAFAFA]'
            }`}
          >
            <Shuffle className="w-4 h-4" />
          </button>

          <button
            type="button"
            disabled={!hasTrack}
            onClick={onPrev}
            aria-label="Previous"
            title="Previous"
            className="tactile-press p-1.5 rounded-lg text-[#A1A1AA] hover:text-[#FAFAFA] transition-colors disabled:opacity-40 disabled:pointer-events-none"
          >
            <SkipBack className="w-5 h-5 fill-current" />
          </button>

          <button
            type="button"
            disabled={!hasTrack}
            onClick={onTogglePlay}
            aria-label={isBuffering ? 'Buffering' : isPlaying ? 'Pause' : 'Play'}
            title={isBuffering ? 'Loading stream...' : isPlaying ? 'Pause' : 'Play'}
            className="w-10 h-10 rounded-full bg-white text-black flex items-center justify-center hover:bg-[#E4E4E7] hover:scale-105 active:scale-95 transition-all disabled:opacity-40 disabled:pointer-events-none shadow-md"
          >
            {isBuffering ? (
              <Loader2 className="w-5 h-5 animate-spin" />
            ) : isPlaying ? (
              <Pause className="w-5 h-5 fill-current" />
            ) : (
              <Play className="w-5 h-5 fill-current ml-0.5" />
            )}
          </button>

          <button
            type="button"
            disabled={!hasTrack}
            onClick={onNext}
            aria-label="Next"
            title="Next"
            className="tactile-press p-1.5 rounded-lg text-[#A1A1AA] hover:text-[#FAFAFA] transition-colors disabled:opacity-40 disabled:pointer-events-none"
          >
            <SkipForward className="w-5 h-5 fill-current" />
          </button>

          <button
            type="button"
            disabled={!hasTrack}
            onClick={onCycleRepeat}
            aria-label={`Repeat: ${repeatMode}`}
            title={`Repeat: ${repeatMode}`}
            className={`tactile-press relative p-1.5 rounded-lg transition-colors disabled:opacity-40 disabled:pointer-events-none ${
              repeatMode !== 'off'
                ? 'text-[var(--accent-coral-text)]'
                : 'text-[var(--text-muted)] hover:text-[#FAFAFA]'
            }`}
          >
            {repeatMode === 'one' ? (
              <Repeat1 className="w-4 h-4" />
            ) : (
              <Repeat className="w-4 h-4" />
            )}
            {repeatMode !== 'off' && (
              <span className="absolute bottom-0 left-1/2 -translate-x-1/2 w-1 h-1 bg-[var(--accent-coral)] rounded-full" />
            )}
          </button>
        </div>

        <LiveSeekBar
          hasTrack={hasTrack}
          explicitTimeMs={currentTimeMs}
          durationMs={durationMs}
          onSeekMs={onSeekMs}
        />
      </div>

      {/* Right: Sleep Timer, Zen Lyrics Trigger, Queue Toggle & Volume (25%) */}
      <div className="w-1/4 min-w-[140px] flex items-center justify-end gap-1.5 md:gap-2.5 text-[var(--text-secondary)]">
        {onSetSleepTimer && (
          <div ref={sleepMenuRef} className="relative">
            <button
              type="button"
              onClick={() => setSleepMenuOpen((v) => !v)}
              aria-label="Sleep Timer"
              title={sleepTimerLabel ? `Sleep timer: ${sleepTimerLabel}` : 'Sleep Timer'}
              className={`tactile-press inline-flex items-center gap-1.5 px-2.5 py-1.5 rounded-lg border text-xs font-medium transition-colors whitespace-nowrap ${
                sleepTimerLabel
                  ? 'bg-[var(--accent-coral-glow)] border-[var(--accent-coral)]/40 text-[var(--accent-coral-text)]'
                  : 'bg-transparent border-transparent text-[var(--text-muted)] hover:text-white hover:bg-[var(--bg-elevated)]'
              }`}
            >
              <Moon className="w-3.5 h-3.5" />
              {sleepTimerLabel && (
                <span className="font-mono tabular-nums text-[11px]">{sleepTimerLabel}</span>
              )}
            </button>
            {sleepMenuOpen && (
              <div className="absolute right-0 bottom-full mb-2 w-44 rounded-xl bg-[var(--bg-surface)] border border-[var(--border-subtle)] p-1.5 shadow-2xl z-50">
                <p className="px-2.5 py-1 text-[10px] font-medium text-[var(--text-muted)] uppercase tracking-wider">
                  Sleep Timer
                </p>
                {([15, 30, 45, 60] as const).map((mins) => (
                  <button
                    key={mins}
                    type="button"
                    onClick={() => {
                      onSetSleepTimer(mins);
                      setSleepMenuOpen(false);
                    }}
                    className="w-full text-left px-2.5 py-1.5 rounded-lg text-xs text-[var(--text-primary)] hover:bg-[var(--bg-elevated)] transition-colors"
                  >
                    {mins} minutes
                  </button>
                ))}
                <button
                  type="button"
                  onClick={() => {
                    onSetSleepTimer('end');
                    setSleepMenuOpen(false);
                  }}
                  className="w-full text-left px-2.5 py-1.5 rounded-lg text-xs text-[var(--text-primary)] hover:bg-[var(--bg-elevated)] transition-colors"
                >
                  End of current track
                </button>
                {sleepTimerLabel && (
                  <button
                    type="button"
                    onClick={() => {
                      onSetSleepTimer('off');
                      setSleepMenuOpen(false);
                    }}
                    className="w-full text-left px-2.5 py-1.5 mt-0.5 border-t border-[var(--border-subtle)] rounded-lg text-xs text-[var(--accent-coral-text)] hover:bg-[var(--bg-elevated)] transition-colors"
                  >
                    Turn off timer
                  </button>
                )}
              </div>
            )}
          </div>
        )}
        <AudioVisualizer
          isPlaying={isPlaying && hasTrack}
          bars={12}
          className="hidden lg:inline-flex mr-1"
        />

        <button
          type="button"
          onClick={cyclePlaybackSpeed}
          aria-label="Playback Speed"
          title="Cycle Playback Speed"
          className={`tactile-press px-2 py-1 rounded-lg text-[11px] font-mono tabular-nums transition-colors ${
            Math.abs(playbackSpeed - 1.0) > 0.01
              ? 'bg-[var(--accent-coral-fill)]/20 text-[var(--accent-coral-text)] border border-[var(--accent-coral)]/40'
              : 'text-[var(--text-muted)] hover:text-white hover:bg-[var(--bg-elevated)]'
          }`}
        >
          {playbackSpeed === 1 ? '1x' : `${playbackSpeed}x`}
        </button>

        <button
          type="button"
          onClick={onOpenZenMode}
          title={t('player.zenLyrics')}
          className="tactile-press inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg bg-[#222226] border border-[#27272A] text-xs font-medium text-[#FAFAFA] hover:border-[#3F3F46] hover:bg-[#28282D] transition-colors whitespace-nowrap"
        >
          <Mic2 className="w-3.5 h-3.5 text-[var(--accent-coral)]" />
          <span>{t('rightPanel.lyrics')}</span>
        </button>

        {onOpenMiniPlayer && (
          <button
            type="button"
            onClick={onOpenMiniPlayer}
            aria-label="Open Floating Mini Player"
            title="Open Floating Mini Player"
            className="tactile-press hidden sm:inline-flex p-2 rounded-lg text-[var(--text-muted)] hover:text-white hover:bg-[var(--bg-elevated)] transition-colors"
          >
            <PictureInPicture2 className="w-4 h-4" />
          </button>
        )}

        <button
          type="button"
          onClick={onToggleRightPanel}
          aria-label="Toggle Queue Panel"
          title="Toggle Queue Panel"
          className={`tactile-press p-1.5 rounded-lg transition-colors ${
            showRightPanel
              ? 'text-white bg-[#222226]'
              : 'text-[#A1A1AA] hover:text-white'
          }`}
        >
          <ListMusic className="w-4 h-4" />
        </button>

        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={onToggleMute}
            aria-label={muted ? 'Unmute' : 'Mute'}
            className="tactile-press hover:text-white transition-colors"
          >
            {muted || volume === 0 ? (
              <VolumeX className="w-4 h-4" />
            ) : (
              <Volume2 className="w-4 h-4" />
            )}
          </button>
          <input
            id="player-volume-slider"
            name="volume"
            type="range"
            min={0}
            max={100}
            value={muted ? 0 : Math.round(volume * 100)}
            onChange={(e) => onVolumeChange(Number(e.target.value) / 100)}
            aria-label="Volume"
            className="w-20 accent-[var(--accent-coral)] cursor-pointer h-1 bg-[#27272A] rounded-full"
          />
        </div>
      </div>
    </footer>
  );
};
