import React, { useEffect, useState } from 'react';
import { Maximize2, Pause, Play, SkipBack, SkipForward, X } from 'lucide-react';
import {
  setClockAnchor,
  usePlaybackClock,
} from '../../hooks/usePlaybackClock';
import { isTauriRuntime, subscribeTauriEvents, tauriApi } from '../../lib/tauri';
import type { TrackMetadata } from '../../types/nocturne';
import { ArtworkImage } from '../ui/ArtworkImage';

export const MiniPlayerView: React.FC = () => {
  const [track, setTrack] = useState<TrackMetadata | null>(null);
  const [isPlaying, setIsPlaying] = useState(false);
  const [durationMs, setDurationMs] = useState(0);
  const currentTimeMs = usePlaybackClock();

  useEffect(() => {
    if (!isTauriRuntime()) return;
    let unlisten: (() => void) | undefined;
    void (async () => {
      const session = await tauriApi.restoreSession();
      if (session?.current_track) {
        setTrack(session.current_track);
        setDurationMs(session.current_track.duration_sec * 1000);
      }
      unlisten = await subscribeTauriEvents({
        onPlaybackSync: (payload) => {
          setClockAnchor(payload);
          setIsPlaying(payload.is_playing);
          if (payload.duration_ms > 0) setDurationMs(payload.duration_ms);
        },
        onTrackChanged: (nextTrack) => {
          if (!nextTrack) return;
          setTrack(nextTrack);
          setDurationMs(nextTrack.duration_sec * 1000);
        },
      });
    })();
    return () => {
      unlisten?.();
    };
  }, []);

  const progressPct =
    durationMs > 0
      ? Math.min(100, Math.max(0, (currentTimeMs / durationMs) * 100))
      : 0;

  return (
    <div className="h-screen w-screen bg-[var(--bg-canvas)] text-[var(--text-primary)] border border-[var(--border-subtle)] flex flex-col justify-between overflow-hidden select-none">
      <div
        data-tauri-drag-region
        className="flex items-center gap-3 px-3.5 pt-3 pb-2 flex-1 min-h-0"
      >
        <ArtworkImage
          src={track?.thumbnail_url ?? ''}
          alt={track?.title ?? 'Nocturne'}
          className="w-14 h-14 rounded-lg aspect-square object-cover shrink-0 border border-[var(--border-subtle)]"
        />

        <div data-tauri-drag-region className="flex-1 min-w-0">
          <p className="text-xs font-semibold text-[var(--text-primary)] truncate">
            {track?.title ?? 'No track playing'}
          </p>
          <p className="text-[11px] text-[var(--text-secondary)] truncate">
            {track?.artist ?? 'Nocturne Mini'}
          </p>

          <div className="flex items-center gap-2 mt-2">
            <button
              type="button"
              onClick={() => void tauriApi.prevTrack()}
              aria-label="Previous"
              className="p-1 rounded text-[var(--text-secondary)] hover:text-white transition-colors"
            >
              <SkipBack className="w-3.5 h-3.5 fill-current" />
            </button>
            <button
              type="button"
              onClick={() => void tauriApi.togglePlayback()}
              aria-label={isPlaying ? 'Pause' : 'Play'}
              className="w-7 h-7 rounded-full bg-white text-black flex items-center justify-center hover:bg-[#E4E4E7] active:scale-95 transition-all"
            >
              {isPlaying ? (
                <Pause className="w-3.5 h-3.5 fill-current" />
              ) : (
                <Play className="w-3.5 h-3.5 fill-current ml-0.5" />
              )}
            </button>
            <button
              type="button"
              onClick={() => void tauriApi.nextTrack()}
              aria-label="Next"
              className="p-1 rounded text-[var(--text-secondary)] hover:text-white transition-colors"
            >
              <SkipForward className="w-3.5 h-3.5 fill-current" />
            </button>
          </div>
        </div>

        <div className="flex flex-col items-end justify-between self-stretch shrink-0">
          <button
            type="button"
            onClick={() => void tauriApi.closeMiniPlayer()}
            aria-label="Close Mini Player"
            title="Close Mini Player"
            className="p-1 rounded text-[var(--text-muted)] hover:text-white hover:bg-[var(--bg-elevated)]"
          >
            <X className="w-3.5 h-3.5" />
          </button>
          <button
            type="button"
            onClick={() => void tauriApi.closeMiniPlayer()}
            aria-label="Expand to Main Window"
            title="Expand to Main Window"
            className="p-1 rounded text-[var(--text-muted)] hover:text-[var(--accent-coral-text)] hover:bg-[var(--bg-elevated)]"
          >
            <Maximize2 className="w-3.5 h-3.5" />
          </button>
        </div>
      </div>

      <div className="h-1 w-full bg-[var(--border-subtle)] shrink-0">
        <div
          className="h-full bg-[var(--accent-coral)] transition-[width] duration-200"
          style={{ width: `${progressPct}%` }}
        />
      </div>
    </div>
  );
};
