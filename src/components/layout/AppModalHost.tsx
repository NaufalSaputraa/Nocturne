import React, { Suspense, lazy } from 'react';
import { CommandPaletteModal } from '../modals/CommandPaletteModal';
import {
  SettingsModal,
  type NocturneSettings,
  type SettingsTab,
} from '../modals/SettingsModal';
import { ToastContainer, type ToastItem } from '../ui/ToastContainer';
import {
  TrackContextMenu,
  type TrackContextMenuState,
} from '../ui/TrackContextMenu';
import type { DemoPlaylist, DemoTrack } from '../../data/mockLibrary';

const ShortcutsModal = lazy(() =>
  import('../modals/ShortcutsModal').then((m) => ({ default: m.ShortcutsModal })),
);
const TrackDetailModal = lazy(() =>
  import('../modals/TrackDetailModal').then((m) => ({
    default: m.TrackDetailModal,
  })),
);

interface AppModalHostProps {
  liveInspectedTrack: DemoTrack | null;
  playlists: DemoPlaylist[];
  tracks: DemoTrack[];
  settingsOpen: boolean;
  settingsTab: SettingsTab;
  settings: NocturneSettings;
  commandPaletteOpen: boolean;
  shortcutsOpen: boolean;
  isPlaying: boolean;
  sidebarCollapsed: boolean;
  contextMenu: TrackContextMenuState | null;
  toasts: ToastItem[];
  setInspectedTrack: React.Dispatch<React.SetStateAction<DemoTrack | null>>;
  setSettingsOpen: React.Dispatch<React.SetStateAction<boolean>>;
  setSettingsTab: React.Dispatch<React.SetStateAction<SettingsTab>>;
  setSettings: React.Dispatch<React.SetStateAction<NocturneSettings>>;
  setCommandPaletteOpen: React.Dispatch<React.SetStateAction<boolean>>;
  setShortcutsOpen: React.Dispatch<React.SetStateAction<boolean>>;
  setSidebarCollapsed: React.Dispatch<React.SetStateAction<boolean>>;
  setContextMenu: React.Dispatch<React.SetStateAction<TrackContextMenuState | null>>;
  onPlayTrack: (track: DemoTrack) => void;
  onAddToQueue: (track: DemoTrack) => void;
  onPlayNext: (track: DemoTrack) => void;
  onAddTrackToPlaylist: (playlistId: string, track: DemoTrack) => void;
  onToggleLike: (videoId: string) => void;
  onToggleOffline: (videoId: string) => void;
  onTogglePlay: () => void;
  onNext: () => void;
  onPrev: () => void;
  onOpenLyrics: () => void;
  onGoHome: () => void;
  onSaveSettings: (next: NocturneSettings) => void;
  onRefreshYtmLibrary: () => Promise<void>;
  upsertTracks: (incoming: DemoTrack[]) => void;
  showToast: (message: string, kind?: 'success' | 'info') => void;
}

export const AppModalHost: React.FC<AppModalHostProps> = ({
  liveInspectedTrack,
  playlists,
  tracks,
  settingsOpen,
  settingsTab,
  settings,
  commandPaletteOpen,
  shortcutsOpen,
  isPlaying,
  sidebarCollapsed,
  contextMenu,
  toasts,
  setInspectedTrack,
  setSettingsOpen,
  setSettingsTab,
  setSettings,
  setCommandPaletteOpen,
  setShortcutsOpen,
  setSidebarCollapsed,
  setContextMenu,
  onPlayTrack,
  onAddToQueue,
  onPlayNext,
  onAddTrackToPlaylist,
  onToggleLike,
  onToggleOffline,
  onTogglePlay,
  onNext,
  onPrev,
  onOpenLyrics,
  onGoHome,
  onSaveSettings,
  onRefreshYtmLibrary,
  upsertTracks,
  showToast,
}) => {
  return (
    <>
      {liveInspectedTrack && (
        <Suspense fallback={null}>
          <TrackDetailModal
            track={liveInspectedTrack}
            playlists={playlists}
            onClose={() => setInspectedTrack(null)}
            onPlayTrack={onPlayTrack}
            onAddToQueue={onAddToQueue}
            onAddToPlaylist={onAddTrackToPlaylist}
            onToggleLike={(videoId) => {
              if (liveInspectedTrack) upsertTracks([liveInspectedTrack]);
              onToggleLike(videoId);
            }}
            onToggleOffline={(videoId) => {
              if (liveInspectedTrack) upsertTracks([liveInspectedTrack]);
              onToggleOffline(videoId);
            }}
            onOpenLyrics={(track) => {
              onPlayTrack(track);
              onOpenLyrics();
            }}
          />
        </Suspense>
      )}

      {settingsOpen && (
        <Suspense fallback={null}>
          <SettingsModal
            open={settingsOpen}
            initialTab={settingsTab}
            settings={settings}
            onClose={() => setSettingsOpen(false)}
            onYtmStatusChanged={(ytmConnected) =>
              setSettings((prev) => ({ ...prev, ytmConnected }))
            }
            onYtmAccountChanged={() => void onRefreshYtmLibrary()}
            onSave={onSaveSettings}
          />
        </Suspense>
      )}

      <CommandPaletteModal
        open={commandPaletteOpen}
        tracks={tracks}
        actions={[
          {
            id: 'cmd-play-pause',
            label: isPlaying ? 'Pause Playback' : 'Resume Playback',
            hint: 'Space',
            category: 'Playback',
            onSelect: onTogglePlay,
          },
          {
            id: 'cmd-next',
            label: 'Next Track',
            category: 'Playback',
            onSelect: onNext,
          },
          {
            id: 'cmd-prev',
            label: 'Previous Track',
            category: 'Playback',
            onSelect: onPrev,
          },
          {
            id: 'cmd-zen',
            label: 'Open Zen Lyrics',
            hint: 'L',
            category: 'Navigation',
            onSelect: onOpenLyrics,
          },
          {
            id: 'cmd-home',
            label: 'Go to Home',
            category: 'Navigation',
            onSelect: onGoHome,
          },
          {
            id: 'cmd-settings',
            label: 'Open Settings',
            category: 'Navigation',
            onSelect: () => {
              setSettingsTab('audio');
              setSettingsOpen(true);
            },
          },
          {
            id: 'cmd-sidebar',
            label: sidebarCollapsed ? 'Expand Left Sidebar' : 'Collapse Left Sidebar',
            hint: 'Ctrl+B',
            category: 'Appearance',
            onSelect: () => setSidebarCollapsed((v) => !v),
          },
          {
            id: 'cmd-density',
            label:
              settings.layoutDensity === 'compact'
                ? 'Switch to Comfortable Density'
                : 'Switch to Compact Density',
            category: 'Appearance',
            onSelect: () =>
              setSettings((s) => ({
                ...s,
                layoutDensity:
                  s.layoutDensity === 'compact' ? 'comfortable' : 'compact',
              })),
          },
          {
            id: 'cmd-adaptive-accent',
            label: settings.adaptiveAccent
              ? 'Disable Adaptive Cover Accent'
              : 'Enable Adaptive Cover Accent',
            category: 'Appearance',
            onSelect: () =>
              setSettings((s) => ({ ...s, adaptiveAccent: !s.adaptiveAccent })),
          },
        ]}
        onPlayTrack={onPlayTrack}
        onClose={() => setCommandPaletteOpen(false)}
      />

      {shortcutsOpen && (
        <Suspense fallback={null}>
          <ShortcutsModal
            open={shortcutsOpen}
            onClose={() => setShortcutsOpen(false)}
          />
        </Suspense>
      )}

      <TrackContextMenu
        menu={contextMenu}
        playlists={playlists}
        onClose={() => setContextMenu(null)}
        onPlayNow={onPlayTrack}
        onPlayNext={onPlayNext}
        onAddToQueue={(track) => {
          onAddToQueue(track);
          showToast(`Added "${track.title}" to queue`);
        }}
        onOpenLyrics={(track) => {
          onPlayTrack(track);
          onOpenLyrics();
        }}
        onToggleLike={onToggleLike}
        onAddToPlaylist={(playlistId, track) => {
          onAddTrackToPlaylist(playlistId, track);
          showToast(`Added "${track.title}" to playlist`);
        }}
        onInspectTrack={(track) => setInspectedTrack(track)}
      />

      <ToastContainer toasts={toasts} />
    </>
  );
};
