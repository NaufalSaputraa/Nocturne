import React, { useEffect, useRef } from 'react';
import { m } from 'framer-motion';
import {
  Heart,
  Info,
  ListEnd,
  ListMusic,
  ListPlus,
  Mic2,
  Play,
} from 'lucide-react';
import { useI18n } from '../../lib/i18n';
import type { DemoPlaylist, DemoTrack } from '../../types/nocturne';

export interface TrackContextMenuState {
  track: DemoTrack;
  x: number;
  y: number;
}

export interface TrackContextMenuProps {
  menu: TrackContextMenuState | null;
  playlists: DemoPlaylist[];
  onClose: () => void;
  onPlayNow: (track: DemoTrack) => void;
  onPlayNext: (track: DemoTrack) => void;
  onAddToQueue: (track: DemoTrack) => void;
  onOpenLyrics: (track: DemoTrack) => void;
  onToggleLike: (videoId: string) => void;
  onAddToPlaylist: (playlistId: string, track: DemoTrack) => void;
  onInspectTrack: (track: DemoTrack) => void;
}

export const TrackContextMenu: React.FC<TrackContextMenuProps> = ({
  menu,
  playlists,
  onClose,
  onPlayNow,
  onPlayNext,
  onAddToQueue,
  onOpenLyrics,
  onToggleLike,
  onAddToPlaylist,
  onInspectTrack,
}) => {
  const { t } = useI18n();
  const menuRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!menu) return;
    const handlePointer = (e: MouseEvent) => {
      if (menuRef.current && !menuRef.current.contains(e.target as Node)) {
        onClose();
      }
    };
    const handleKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.preventDefault();
        onClose();
      }
    };
    document.addEventListener('mousedown', handlePointer);
    window.addEventListener('keydown', handleKey);
    return () => {
      document.removeEventListener('mousedown', handlePointer);
      window.removeEventListener('keydown', handleKey);
    };
  }, [menu, onClose]);

  if (!menu) return null;

  const vw = typeof window !== 'undefined' ? window.innerWidth : 1280;
  const vh = typeof window !== 'undefined' ? window.innerHeight : 800;
  const left = Math.min(menu.x, vw - 230);
  const top = Math.min(menu.y, vh - 320);

  return (
    <m.div
      ref={menuRef}
      role="menu"
      aria-label={`Actions for ${menu.track.title}`}
      initial={{ opacity: 0, scale: 0.96, y: -4 }}
      animate={{ opacity: 1, scale: 1, y: 0 }}
      transition={{ duration: 0.14, ease: [0.22, 1, 0.36, 1] }}
      style={{ left, top }}
      className="fixed z-50 w-52 rounded-xl glass-overlay p-1.5 select-none"
    >
      <div className="px-2.5 py-1.5 border-b border-[var(--border-subtle)] mb-1">
        <p className="text-xs font-semibold text-[var(--text-primary)] truncate">
          {menu.track.title}
        </p>
        <p className="text-[11px] text-[var(--text-muted)] truncate">
          {menu.track.artist}
        </p>
      </div>

      <button
        type="button"
        role="menuitem"
        onClick={() => {
          onPlayNow(menu.track);
          onClose();
        }}
        className="w-full flex items-center gap-2.5 px-2.5 py-1.5 rounded-lg text-xs text-[var(--text-primary)] hover:bg-[var(--bg-elevated)] transition-colors text-left"
      >
        <Play className="w-3.5 h-3.5 text-[var(--accent-coral-text)]" />
        <span>{t('modals.context.playNow')}</span>
      </button>

      <button
        type="button"
        role="menuitem"
        onClick={() => {
          onPlayNext(menu.track);
          onClose();
        }}
        className="w-full flex items-center gap-2.5 px-2.5 py-1.5 rounded-lg text-xs text-[var(--text-primary)] hover:bg-[var(--bg-elevated)] transition-colors text-left"
      >
        <ListMusic className="w-3.5 h-3.5 text-[var(--text-secondary)]" />
        <span>{t('modals.context.playNext')}</span>
      </button>

      <button
        type="button"
        role="menuitem"
        onClick={() => {
          onAddToQueue(menu.track);
          onClose();
        }}
        className="w-full flex items-center gap-2.5 px-2.5 py-1.5 rounded-lg text-xs text-[var(--text-primary)] hover:bg-[var(--bg-elevated)] transition-colors text-left"
      >
        <ListEnd className="w-3.5 h-3.5 text-[var(--text-secondary)]" />
        <span>Add to Queue</span>
      </button>

      <button
        type="button"
        role="menuitem"
        onClick={() => {
          onOpenLyrics(menu.track);
          onClose();
        }}
        className="w-full flex items-center gap-2.5 px-2.5 py-1.5 rounded-lg text-xs text-[var(--text-primary)] hover:bg-[var(--bg-elevated)] transition-colors text-left"
      >
        <Mic2 className="w-3.5 h-3.5 text-[var(--text-secondary)]" />
        <span>Open Zen Lyrics</span>
      </button>

      <button
        type="button"
        role="menuitem"
        onClick={() => {
          onToggleLike(menu.track.video_id);
          onClose();
        }}
        className="w-full flex items-center gap-2.5 px-2.5 py-1.5 rounded-lg text-xs text-[var(--text-primary)] hover:bg-[var(--bg-elevated)] transition-colors text-left"
      >
        <Heart
          className={`w-3.5 h-3.5 ${
            menu.track.liked ? 'text-[var(--accent-coral-text)] fill-[var(--accent-coral)]' : 'text-[var(--text-secondary)]'
          }`}
        />
        <span>{menu.track.liked ? 'Remove from Liked' : 'Add to Liked'}</span>
      </button>

      {playlists.length > 0 && (
        <div className="my-1 pt-1 border-t border-[var(--border-subtle)]">
          <p className="px-2.5 py-1 text-[10px] font-medium text-[var(--text-muted)] flex items-center gap-1.5">
            <ListPlus className="w-3 h-3" />
            <span>Add to Playlist</span>
          </p>
          <div className="max-h-28 overflow-y-auto">
            {playlists.map((pl) => (
              <button
                key={pl.id}
                type="button"
                role="menuitem"
                onClick={() => {
                  onAddToPlaylist(pl.id, menu.track);
                  onClose();
                }}
                className="w-full px-2.5 py-1 rounded-lg text-xs text-[var(--text-secondary)] hover:text-white hover:bg-[var(--bg-elevated)] truncate text-left"
              >
                {pl.name}
              </button>
            ))}
          </div>
        </div>
      )}

      <div className="mt-1 pt-1 border-t border-[var(--border-subtle)]">
        <button
          type="button"
          role="menuitem"
          onClick={() => {
            onInspectTrack(menu.track);
            onClose();
          }}
          className="w-full flex items-center gap-2.5 px-2.5 py-1.5 rounded-lg text-xs text-[var(--text-secondary)] hover:text-white hover:bg-[var(--bg-elevated)] transition-colors text-left"
        >
          <Info className="w-3.5 h-3.5" />
          <span>Track Details</span>
        </button>
      </div>
    </m.div>
  );
};
