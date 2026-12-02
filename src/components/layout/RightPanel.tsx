import React, { useEffect, useRef, useState } from 'react';
import { Reorder } from 'framer-motion';
import { GripVertical, Info, Mic2, Radio, RotateCcw, X } from 'lucide-react';
import { usePlaybackClock } from '../../hooks/usePlaybackClock';
import { formatTimeSec } from '../../lib/format';
import { useI18n } from '../../lib/i18n';
import type { DemoTrack, LyricLine } from '../../types/nocturne';
import {
  InteractiveLyricLine,
  findActiveLyricIndex,
} from '../lyrics/InteractiveLyricLine';
import { ArtworkImage } from '../ui/ArtworkImage';

export interface RightPanelProps {
  currentTrack: DemoTrack;
  queue: DemoTrack[];
  canUndoClear: boolean;
  autoplayEnabled: boolean;
  currentTimeMs?: number;
  lyrics: LyricLine[];
  isLoadingLyrics?: boolean;
  lyricOffsetMs?: number;
  onToggleAutoplay: () => void;
  onClearQueue: () => void;
  onUndoClearQueue: () => void;
  onSelectTrack: (track: DemoTrack) => void;
  onToggleLike: (videoId: string) => void;
  onSeekMs: (timeMs: number) => void;
  onOpenLyricsView: () => void;
  onInspectTrack?: (track: DemoTrack) => void;
  onReorderQueue?: (nextIds: string[]) => void;
  onRemoveFromQueue?: (videoId: string) => void;
  onCloseDrawer?: () => void;
  activeTab?: 'queue' | 'lyrics';
  onTabChange?: (tab: 'queue' | 'lyrics') => void;
}

const RightPanelLyrics: React.FC<{
  explicitTimeMs?: number;
  lyrics: LyricLine[];
  isLoadingLyrics: boolean;
  lyricOffsetMs: number;
  onSeekMs: (timeMs: number) => void;
  onOpenLyricsView: () => void;
}> = ({
  explicitTimeMs,
  lyrics,
  isLoadingLyrics,
  lyricOffsetMs,
  onSeekMs,
  onOpenLyricsView,
}) => {
  const clockTimeMs = usePlaybackClock();
  const currentTimeMs = explicitTimeMs ?? clockTimeMs;
  const activeLyricRef = useRef<HTMLDivElement>(null);
  const effectiveTimeMs = currentTimeMs + lyricOffsetMs;
  const activeLyricIdx = findActiveLyricIndex(lyrics, effectiveTimeMs);

  useEffect(() => {
    if (activeLyricRef.current?.scrollIntoView) {
      activeLyricRef.current.scrollIntoView({ behavior: 'smooth', block: 'center' });
    }
  }, [activeLyricIdx]);

  return (
    <div className="flex flex-col gap-3 flex-1 min-h-0">
      <div className="flex items-center justify-between shrink-0">
        <span className="text-xs font-medium text-[var(--text-muted)] whitespace-nowrap">
          Synced lyrics
        </span>
        <button
          type="button"
          onClick={onOpenLyricsView}
          className="inline-flex items-center gap-1 text-xs text-[var(--accent-coral-text)] hover:underline whitespace-nowrap"
        >
          <Mic2 className="w-3 h-3" />
          <span>Zen Lyrics</span>
        </button>
      </div>
      <div className="flex-1 overflow-y-auto space-y-2 pl-5 pr-1">
        {isLoadingLyrics ? (
          <p className="text-xs text-[var(--text-muted)] py-6 text-center animate-pulse">
            Fetching synced lyrics...
          </p>
        ) : lyrics.length === 0 ? (
          <p className="text-xs text-[var(--text-muted)] py-6 text-center">
            No synced lyrics available for this track.
          </p>
        ) : (
          lyrics.map((line, idx) => {
            const isActive = idx === activeLyricIdx;
            const isPast = effectiveTimeMs >= line.end_time_ms;
            return (
              <div
                key={line.start_time_ms}
                ref={isActive ? activeLyricRef : undefined}
              >
                <InteractiveLyricLine
                  text={line.text}
                  startTimeMs={line.start_time_ms}
                  endTimeMs={line.end_time_ms}
                  currentTimeMs={effectiveTimeMs}
                  isActive={isActive}
                  isPast={isPast}
                  words={line.words}
                  fontSizeClass="text-sm"
                  tabIndex={isActive || (activeLyricIdx === -1 && idx === 0) ? 0 : -1}
                  onClickLine={(t) => onSeekMs(Math.max(0, t - lyricOffsetMs))}
                />
              </div>
            );
          })
        )}
      </div>
    </div>
  );
};

export const RightPanel: React.FC<RightPanelProps> = ({
  currentTrack,
  queue,
  canUndoClear,
  autoplayEnabled,
  currentTimeMs,
  lyrics,
  isLoadingLyrics = false,
  lyricOffsetMs = 0,
  onToggleAutoplay,
  onClearQueue,
  onUndoClearQueue,
  onSelectTrack,
  onSeekMs,
  onOpenLyricsView,
  onInspectTrack,
  onReorderQueue,
  onRemoveFromQueue,
  onCloseDrawer,
  activeTab: controlledTab,
  onTabChange,
}) => {
  const { t } = useI18n();
  const [internalTab, setInternalTab] = useState<'queue' | 'lyrics'>('queue');
  const activeTab = controlledTab ?? internalTab;
  const setActiveTab = (tab: 'queue' | 'lyrics') => {
    setInternalTab(tab);
    onTabChange?.(tab);
  };

  return (
    <>
      {onCloseDrawer && (
        <div
          onClick={onCloseDrawer}
          aria-hidden="true"
          className="fixed inset-0 bg-black/50 z-30 lg:hidden"
        />
      )}
      <aside className="fixed inset-y-12 right-0 bottom-20 lg:static lg:inset-auto w-[300px] shrink-0 bg-[var(--bg-panel)] border-l border-white/[0.07] p-4 flex flex-col gap-4 overflow-hidden select-none z-40 shadow-2xl lg:shadow-none">
      {/* Segmented Tab Switch */}
      <div
        role="tablist"
        aria-label="Queue and lyrics panel"
        className="flex items-center p-1 bg-[#141415] rounded-lg border border-white/[0.07] shrink-0"
      >
        <button
          type="button"
          role="tab"
          aria-selected={activeTab === 'queue'}
          onClick={() => setActiveTab('queue')}
          className={`tactile-press flex-1 py-1 text-xs font-medium rounded-md transition-colors whitespace-nowrap ${
            activeTab === 'queue'
              ? 'bg-[#232325] text-[#EDEDED] shadow-[inset_0_1px_0_rgba(255,255,255,0.08)]'
              : 'text-[#A1A1A6] hover:text-[#EDEDED]'
          }`}
        >
          {t('player.queue')}
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={activeTab === 'lyrics'}
          onClick={() => setActiveTab('lyrics')}
          className={`tactile-press flex-1 py-1 text-xs font-medium rounded-md transition-colors whitespace-nowrap ${
            activeTab === 'lyrics'
              ? 'bg-[#232325] text-[#EDEDED] shadow-[inset_0_1px_0_rgba(255,255,255,0.08)]'
              : 'text-[#A1A1A6] hover:text-[#EDEDED]'
          }`}
        >
          {t('rightPanel.lyrics')}
        </button>
      </div>

      {/* Compact Playing Context Strip (avoids duplicating PlayerDock) */}
      {currentTrack.video_id && (
        <div className="flex items-center justify-between gap-2 px-3 py-2 rounded-xl bg-[var(--bg-surface)] border border-white/[0.07] shrink-0">
          <div className="min-w-0">
            <h2 className="text-[11px] font-medium text-[var(--text-muted)] uppercase tracking-wider">
              Playing from
            </h2>
            <p className="text-xs font-medium text-[var(--text-primary)] truncate">
              {currentTrack.album || currentTrack.artist}
            </p>
          </div>
          {onInspectTrack && (
            <button
              type="button"
              onClick={() => onInspectTrack(currentTrack)}
              aria-label={`Details for ${currentTrack.title}`}
              title="Track details"
              className="tactile-press inline-flex items-center gap-1 px-2.5 py-1 rounded-lg bg-[var(--bg-elevated)] hover:bg-[var(--border-subtle)] text-[11px] font-medium text-[var(--text-secondary)] hover:text-white transition-colors shrink-0"
            >
              <Info className="w-3 h-3" />
              <span>Details</span>
            </button>
          )}
        </div>
      )}

      {activeTab === 'queue' ? (
        <div className="flex flex-col gap-2 flex-1 min-h-0">
          <div className="flex items-center justify-between gap-2 shrink-0">
            <span className="text-xs font-medium text-[#8E8E98] whitespace-nowrap">
              Next in queue
            </span>
            <div className="flex items-center gap-2">
              <button
                type="button"
                onClick={onToggleAutoplay}
                aria-pressed={autoplayEnabled}
                title="Automatically queue related tracks"
                className={`tactile-press inline-flex items-center gap-1 px-2 py-0.5 rounded-lg text-[11px] font-medium border transition-colors whitespace-nowrap ${
                  autoplayEnabled
                    ? 'bg-[var(--accent-coral)]/15 text-[var(--accent-coral-text)] border-[var(--accent-coral)]/40'
                    : 'bg-[#222226] text-[#A1A1AA] border-[#27272A] hover:text-white'
                }`}
              >
                <Radio className="w-3 h-3" />
                <span>Autoplay</span>
              </button>
              {queue.length > 0 && (
                <button
                  type="button"
                  onClick={onClearQueue}
                  className="text-xs text-[#8E8E98] hover:text-white transition-colors whitespace-nowrap"
                >
                  Clear
                </button>
              )}
            </div>
          </div>

          {canUndoClear && queue.length === 0 && (
            <div className="flex items-center justify-between px-3 py-2 rounded-lg bg-[#222226] border border-[#27272A] text-xs shrink-0">
              <span className="text-[#A1A1AA]">Queue cleared</span>
              <button
                type="button"
                onClick={onUndoClearQueue}
                className="inline-flex items-center gap-1 text-[var(--accent-coral-text)] font-medium hover:underline whitespace-nowrap"
              >
                <RotateCcw className="w-3 h-3" />
                <span>Undo</span>
              </button>
            </div>
          )}

          <div className="flex flex-col gap-1 overflow-y-auto pr-0.5 flex-1 min-h-0">
            {queue.length === 0 ? (
              <div className="py-8 text-center text-xs text-[var(--text-muted)] px-3">
                {autoplayEnabled
                  ? 'Autoplay is on — related tracks will queue automatically.'
                  : 'Your queue is empty. Pick a song to start listening.'}
              </div>
            ) : onReorderQueue ? (
              <Reorder.Group
                axis="y"
                values={queue.map((t) => t.video_id)}
                onReorder={onReorderQueue}
                className="flex flex-col gap-1"
              >
                {queue.map((track, idx) => (
                  <Reorder.Item
                    key={track.video_id}
                    value={track.video_id}
                    className="flex items-center gap-1.5 p-1.5 rounded-lg hover:bg-[var(--bg-elevated)] transition-colors group"
                  >
                    <span
                      aria-hidden="true"
                      className="text-[var(--text-muted)] opacity-0 group-hover:opacity-70 cursor-grab active:cursor-grabbing shrink-0"
                    >
                      <GripVertical className="w-3.5 h-3.5" />
                    </span>
                    <button
                      type="button"
                      onClick={() => onSelectTrack(track)}
                      onKeyDown={(e) => {
                        if (!e.altKey) return;
                        if (e.key === 'ArrowUp' && idx > 0) {
                          e.preventDefault();
                          const ids = queue.map((t) => t.video_id);
                          [ids[idx - 1], ids[idx]] = [ids[idx], ids[idx - 1]];
                          onReorderQueue(ids);
                        } else if (e.key === 'ArrowDown' && idx < queue.length - 1) {
                          e.preventDefault();
                          const ids = queue.map((t) => t.video_id);
                          [ids[idx], ids[idx + 1]] = [ids[idx + 1], ids[idx]];
                          onReorderQueue(ids);
                        }
                      }}
                      className="flex-1 flex items-center gap-2.5 min-w-0 text-left focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent-coral-text)] rounded"
                    >
                      <ArtworkImage
                        src={track.thumbnail_url}
                        alt={track.title}
                        className="w-9 h-9 rounded-md aspect-square object-cover shrink-0"
                      />
                      <div className="flex-1 min-w-0">
                        <p className="text-xs font-medium text-[var(--text-primary)] truncate group-hover:text-white">
                          {track.title}
                        </p>
                        <p className="text-[11px] text-[var(--text-secondary)] truncate">
                          {track.artist}
                        </p>
                      </div>
                    </button>
                    <span className="text-[11px] font-mono text-[var(--text-muted)] tabular-nums shrink-0 group-hover:hidden group-focus-within:hidden">
                      {formatTimeSec(track.duration_sec)}
                    </span>
                    {onRemoveFromQueue && (
                      <button
                        type="button"
                        onClick={() => onRemoveFromQueue(track.video_id)}
                        aria-label={`Remove ${track.title} from queue`}
                        title="Remove from queue"
                        className="hidden group-hover:flex group-focus-within:flex focus:flex p-1 rounded text-[var(--text-muted)] hover:text-[var(--accent-coral-text)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent-coral-text)] shrink-0"
                      >
                        <X className="w-3.5 h-3.5" />
                      </button>
                    )}
                  </Reorder.Item>
                ))}
              </Reorder.Group>
            ) : (
              queue.map((track) => (
                <button
                  key={track.video_id}
                  type="button"
                  onClick={() => onSelectTrack(track)}
                  className="w-full flex items-center gap-3 p-1.5 rounded-lg hover:bg-[var(--bg-elevated)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent-coral-text)] transition-colors text-left group"
                >
                  <ArtworkImage
                    src={track.thumbnail_url}
                    alt={track.title}
                    className="w-10 h-10 rounded-md aspect-square object-cover shrink-0"
                  />
                  <div className="flex-1 min-w-0">
                    <p className="text-xs font-medium text-[var(--text-primary)] truncate group-hover:text-white">
                      {track.title}
                    </p>
                    <p className="text-[11px] text-[var(--text-secondary)] truncate">{track.artist}</p>
                  </div>
                  <span className="text-xs font-mono text-[var(--text-muted)] tabular-nums shrink-0">
                    {formatTimeSec(track.duration_sec)}
                  </span>
                </button>
              ))
            )}
          </div>
        </div>
      ) : (
        <RightPanelLyrics
          explicitTimeMs={currentTimeMs}
          lyrics={lyrics}
          isLoadingLyrics={isLoadingLyrics}
          lyricOffsetMs={lyricOffsetMs}
          onSeekMs={onSeekMs}
          onOpenLyricsView={onOpenLyricsView}
        />
      )}
    </aside>
    </>
  );
};
