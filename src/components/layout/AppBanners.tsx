import React from 'react';
import type { DemoPlaylist, DemoTrack } from '../../data/mockLibrary';
import { isTauriRuntime, tauriApi } from '../../lib/tauri';
import type { ErrorDiagnosis } from '../../types/nocturne';

interface AppBannersProps {
  ipcError: string | null;
  ipcDiagnosis: ErrorDiagnosis | null;
  isOnline: boolean;
  currentTrack: DemoTrack;
  isPlaying: boolean;
  removedPlaylistTrackBackup: {
    playlistId: string;
    track: DemoTrack;
    index: number;
  } | null;
  onDismissIpcError: () => void;
  onSetPlaylists: React.Dispatch<React.SetStateAction<DemoPlaylist[]>>;
  onDismissRemovedBackup: () => void;
  reportIpcError: (err: unknown) => void;
}

export const AppBanners: React.FC<AppBannersProps> = ({
  ipcError,
  ipcDiagnosis,
  isOnline,
  currentTrack,
  isPlaying,
  removedPlaylistTrackBackup,
  onDismissIpcError,
  onSetPlaylists,
  onDismissRemovedBackup,
  reportIpcError,
}) => (
  <>
    {ipcError && (
      <div
        role="alert"
        className="px-6 py-2 bg-[#F43F5E]/15 border-b border-[#F43F5E]/40 text-xs text-[#FAFAFA] flex items-center justify-between gap-4 shrink-0"
      >
        <span className="truncate">
          {ipcDiagnosis ? `${ipcDiagnosis.summary} — ${ipcDiagnosis.hint}` : ipcError}
        </span>
        <button
          type="button"
          onClick={onDismissIpcError}
          className="text-xs font-medium text-[#F43F5E] hover:underline whitespace-nowrap"
        >
          Dismiss
        </button>
      </div>
    )}

    {!isOnline && (
      <output className="px-6 py-1.5 bg-amber-500/10 border-b border-amber-500/30 text-xs text-amber-200 flex items-center justify-between gap-3 shrink-0">
        <span>Offline mode — only downloaded tracks are available for playback.</span>
      </output>
    )}

    <div aria-live="polite" className="sr-only">
      {currentTrack.video_id
        ? `${isPlaying ? 'Playing' : 'Paused'}: ${currentTrack.title} by ${currentTrack.artist}`
        : ''}
    </div>

    {removedPlaylistTrackBackup && (
      <output className="px-6 py-2 bg-[var(--bg-elevated)] border-b border-[var(--border-subtle)] text-xs text-[var(--text-primary)] flex items-center justify-between gap-4 shrink-0">
        <span className="truncate">
          Removed <strong className="font-semibold">{removedPlaylistTrackBackup.track.title}</strong> from playlist.
        </span>
        <div className="flex items-center gap-3 shrink-0">
          <button
            type="button"
            onClick={() => {
              const { playlistId, track, index } = removedPlaylistTrackBackup;
              onSetPlaylists((prev) =>
                prev.map((p) => {
                  if (p.id !== playlistId || p.tracks.includes(track.video_id)) return p;
                  const nextTracks = [...p.tracks];
                  nextTracks.splice(Math.min(index, nextTracks.length), 0, track.video_id);
                  return { ...p, tracks: nextTracks };
                }),
              );
              const numericId = Number(playlistId);
              if (isTauriRuntime() && Number.isFinite(numericId)) {
                void tauriApi.addTrackToPlaylist(numericId, track).catch(reportIpcError);
              }
              onDismissRemovedBackup();
            }}
            className="text-xs font-semibold text-[var(--accent-coral-text)] hover:underline"
          >
            Undo
          </button>
          <button
            type="button"
            onClick={onDismissRemovedBackup}
            className="text-xs text-[var(--text-muted)] hover:text-white"
          >
            Dismiss
          </button>
        </div>
      </output>
    )}
  </>
);
