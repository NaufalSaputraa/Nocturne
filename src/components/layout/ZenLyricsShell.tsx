import React, { Suspense, lazy } from 'react';
import { usePlaybackClock } from '../../hooks/usePlaybackClock';
import { isTauriRuntime, tauriApi } from '../../lib/tauri';
import type { DemoLyricLine, DemoPlaylist, DemoTrack } from '../../data/mockLibrary';
import type { ZenLyricsViewProps } from '../../views/ZenLyricsView';
import {
  SettingsModal,
  type NocturneSettings,
  type SettingsTab,
} from '../modals/SettingsModal';

type LyricSource = NonNullable<ZenLyricsViewProps['lyricSource']>;

const ZenLyricsView = lazy(() =>
  import('../../views/ZenLyricsView').then((m) => ({ default: m.ZenLyricsView })),
);
const TrackDetailModal = lazy(() =>
  import('../modals/TrackDetailModal').then((m) => ({
    default: m.TrackDetailModal,
  })),
);

const ClockedZenLyricsView: React.FC<Omit<ZenLyricsViewProps, 'currentTimeMs'>> = (
  props,
) => {
  const currentTimeMs = usePlaybackClock();
  return <ZenLyricsView {...props} currentTimeMs={currentTimeMs} />;
};

interface ZenLyricsShellProps {
  currentTrack: DemoTrack;
  isPlaying: boolean;
  durationMs: number;
  shuffle: boolean;
  repeatMode: 'off' | 'all' | 'one';
  queueTracks: DemoTrack[];
  lyricsLines: DemoLyricLine[];
  lyricOffsetMs: number;
  lyricSource: LyricSource;
  detectedIntroMs: number | null;
  isSwitchingLyricSource: boolean;
  settings: NocturneSettings;
  settingsOpen: boolean;
  settingsTab: SettingsTab;
  liveInspectedTrack: DemoTrack | null;
  playlists: DemoPlaylist[];
  onBack: () => void;
  onTogglePlay: () => void;
  onPrev: () => void;
  onNext: () => void;
  onToggleShuffle: () => void;
  onCycleRepeat: () => void;
  onToggleLike: (videoId: string) => void;
  onToggleOffline: (videoId: string) => void;
  onSeekMs: (ms: number) => void;
  onSelectTrack: (track: DemoTrack) => void;
  onAdjustOffsetMs: (deltaMs: number) => void;
  onApplyOffsetMs: (nextOffset: number) => void;
  onSwitchLyricSource: (source: 'betterlyrics' | 'lyricsplus' | 'lrclib' | 'ytm') => void;
  onSetLyricsLines: (lines: DemoLyricLine[]) => void;
  onSetLyricOffsetMs: (offsetMs: number) => void;
  onSetLyricSource: (source: LyricSource) => void;
  onSetIsSwitchingLyricSource: (loading: boolean) => void;
  onCloseSettings: () => void;
  onYtmStatusChanged: (connected: boolean) => void;
  onYtmAccountChanged: () => void;
  onSaveSettings: (next: NocturneSettings) => void;
  onCloseInspectedTrack: () => void;
  onAddToQueue: (track: DemoTrack) => void;
  onAddToPlaylist: (playlistId: string, track: DemoTrack) => void;
  onUpsertTracks: (tracks: DemoTrack[]) => void;
  onOpenLyricsForTrack: (track: DemoTrack) => void;
  showToast: (message: string, kind?: 'success' | 'info') => void;
  reportIpcError: (err: unknown) => void;
}

export const ZenLyricsShell: React.FC<ZenLyricsShellProps> = ({
  currentTrack,
  isPlaying,
  durationMs,
  shuffle,
  repeatMode,
  queueTracks,
  lyricsLines,
  lyricOffsetMs,
  lyricSource,
  detectedIntroMs,
  isSwitchingLyricSource,
  settings,
  settingsOpen,
  settingsTab,
  liveInspectedTrack,
  playlists,
  onBack,
  onTogglePlay,
  onPrev,
  onNext,
  onToggleShuffle,
  onCycleRepeat,
  onToggleLike,
  onToggleOffline,
  onSeekMs,
  onSelectTrack,
  onAdjustOffsetMs,
  onApplyOffsetMs,
  onSwitchLyricSource,
  onSetLyricsLines,
  onSetLyricOffsetMs,
  onSetLyricSource,
  onSetIsSwitchingLyricSource,
  onCloseSettings,
  onYtmStatusChanged,
  onYtmAccountChanged,
  onSaveSettings,
  onCloseInspectedTrack,
  onAddToQueue,
  onAddToPlaylist,
  onUpsertTracks,
  onOpenLyricsForTrack,
  showToast,
  reportIpcError,
}) => (
  <Suspense
    fallback={
      <div className="h-screen w-screen bg-[var(--bg-canvas)] text-[var(--text-muted)] flex items-center justify-center text-sm">
        Loading Zen Lyrics...
      </div>
    }
  >
    <ClockedZenLyricsView
      currentTrack={currentTrack}
      isPlaying={isPlaying}
      durationMs={durationMs}
      shuffle={shuffle}
      repeatMode={repeatMode}
      upNext={queueTracks}
      lyrics={lyricsLines}
      lyricOffsetMs={lyricOffsetMs}
      lyricSource={lyricSource}
      detectedIntroMs={detectedIntroMs}
      isSwitchingLyricSource={isSwitchingLyricSource}
      ambientBackdrop={settings.ambientBackdrop !== false}
      onBack={onBack}
      onTogglePlay={onTogglePlay}
      onPrev={onPrev}
      onNext={onNext}
      onToggleShuffle={onToggleShuffle}
      onCycleRepeat={onCycleRepeat}
      onToggleLike={onToggleLike}
      onSeekMs={onSeekMs}
      onSelectTrack={onSelectTrack}
      onAdjustOffsetMs={onAdjustOffsetMs}
      onApplyOffsetMs={onApplyOffsetMs}
      onSwitchLyricSource={onSwitchLyricSource}
      onSearchCustomLyrics={async (query) => {
        if (!isTauriRuntime()) {
          showToast('Custom lyric search is available in desktop mode', 'info');
          return;
        }
        onSetIsSwitchingLyricSource(true);
        try {
          const payload = await tauriApi.getSyncedLyrics(
            currentTrack.video_id,
            query,
            '',
            currentTrack.duration_sec,
          );
          if (payload && payload.lines.length > 0) {
            onSetLyricsLines(payload.lines);
            onSetLyricOffsetMs(payload.offset_ms);
            onSetLyricSource(
              payload.source === 'betterlyrics'
                ? 'BetterLyrics'
                : payload.source === 'lyricsplus'
                  ? 'LyricsPlus'
                  : payload.source === 'lrclib'
                    ? 'LRCLIB'
                    : payload.source === 'ytm'
                      ? 'YouTube Music'
                      : 'None',
            );
            showToast(`Loaded ${payload.lines.length} lyric lines`);
          } else {
            showToast('No matching lyrics found for that query', 'info');
          }
        } catch (err) {
          reportIpcError(err);
        } finally {
          onSetIsSwitchingLyricSource(false);
        }
      }}
    />
    <SettingsModal
      open={settingsOpen}
      initialTab={settingsTab}
      settings={settings}
      onClose={onCloseSettings}
      onYtmStatusChanged={onYtmStatusChanged}
      onYtmAccountChanged={onYtmAccountChanged}
      onSave={onSaveSettings}
    />
    <TrackDetailModal
      track={liveInspectedTrack}
      playlists={playlists}
      onClose={onCloseInspectedTrack}
      onPlayTrack={onSelectTrack}
      onAddToQueue={onAddToQueue}
      onAddToPlaylist={onAddToPlaylist}
      onToggleLike={(videoId) => {
        if (liveInspectedTrack) onUpsertTracks([liveInspectedTrack]);
        onToggleLike(videoId);
      }}
      onToggleOffline={(videoId) => {
        if (liveInspectedTrack) onUpsertTracks([liveInspectedTrack]);
        onToggleOffline(videoId);
      }}
      onOpenLyrics={onOpenLyricsForTrack}
    />
  </Suspense>
);
