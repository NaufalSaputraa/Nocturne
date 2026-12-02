import React from 'react';
import {
  DEMO_ALBUMS,
  DEMO_ARTISTS,
  type DemoPlaylist,
  type DemoTrack,
} from '../../data/mockLibrary';
import { buildInitialStreak } from '../../lib/appHelpers';
import { isTauriRuntime, tauriApi } from '../../lib/tauri';
import type {
  DownloadQueueItem,
  ListeningStreakSummary,
  SearchResult,
} from '../../types/nocturne';
import { HomeView } from '../../views/HomeView';
import { PlaylistDetailView } from '../../views/PlaylistDetailView';
import { SearchView } from '../../views/SearchView';
import { StatsView } from '../../views/StatsView';
import type { NocturneSettings } from '../modals/SettingsModal';
import type { NavSection } from './Sidebar';

export type MainRoute =
  | { kind: 'nav'; section: NavSection }
  | { kind: 'search' }
  | { kind: 'playlist'; playlistId: string };

interface MainContentRouterProps {
  route: MainRoute;
  inTauri: boolean;
  searchQuery: string;
  tracks: DemoTrack[];
  playlists: DemoPlaylist[];
  activePlaylist: DemoPlaylist | null;
  activeTrackId: string;
  currentTrack: DemoTrack;
  isPlaying: boolean;
  settings: NocturneSettings;
  remoteSearchResult: SearchResult | null;
  isSearching: boolean;
  searchError: string | null;
  likedIdSet: Set<string>;
  offlineIdSet: Set<string>;
  playlistDlProgress: { completed: number; total: number } | null;
  bannerSaved: boolean;
  streak: ListeningStreakSummary;
  streakIgniting: boolean;
  downloadQueue: DownloadQueueItem[];
  getSectionTracks: (section: NavSection) => DemoTrack[];
  onPushRoute: (route: MainRoute) => void;
  onSetSearchQuery: (q: string) => void;
  onPlayTrack: (track: DemoTrack) => void;
  onPlayAll: (list: DemoTrack[]) => void;
  onToggleLike: (videoId: string) => void;
  onToggleOffline: (videoId: string) => void;
  onAddTrackToPlaylist: (playlistId: string, track: DemoTrack) => void;
  onRemoveTrackFromPlaylist: (playlistId: string, videoId: string) => void;
  onUpsertTracks: (tracks: DemoTrack[]) => void;
  onInspectTrack: (track: DemoTrack) => void;
  onOpenContextMenu: (track: DemoTrack, x: number, y: number) => void;
  onSetShuffle: (val: boolean) => void;
  onSetPlaylistDlProgress: (p: { completed: number; total: number } | null) => void;
  onSetTracks: React.Dispatch<React.SetStateAction<DemoTrack[]>>;
  onSetPlaylists: React.Dispatch<React.SetStateAction<DemoPlaylist[]>>;
  onSetBannerSaved: (saved: boolean) => void;
  onSetPlayHistoryIds: (ids: string[]) => void;
  onSetStreak: (s: ListeningStreakSummary) => void;
  onSetSmartPlaylists: (pls: DemoPlaylist[]) => void;
  onRefreshStreakAndSmart: () => Promise<void>;
  onPauseDownload: (videoId: string) => void;
  onResumeDownload: (videoId: string) => void;
  onRetryDownload: (videoId: string) => void;
  onCancelDownload: (videoId: string) => void;
  onClearFinishedDownloads: () => void;
  showToast: (message: string, kind?: 'success' | 'info') => void;
  reportIpcError: (err: unknown) => void;
}

export const MainContentRouter: React.FC<MainContentRouterProps> = ({
  route,
  inTauri,
  searchQuery,
  tracks,
  playlists,
  activePlaylist,
  activeTrackId,
  currentTrack,
  isPlaying,
  settings,
  remoteSearchResult,
  isSearching,
  searchError,
  likedIdSet,
  offlineIdSet,
  playlistDlProgress,
  bannerSaved,
  streak,
  streakIgniting,
  downloadQueue,
  getSectionTracks,
  onPushRoute,
  onSetSearchQuery,
  onPlayTrack,
  onPlayAll,
  onToggleLike,
  onToggleOffline,
  onAddTrackToPlaylist,
  onRemoveTrackFromPlaylist,
  onUpsertTracks,
  onInspectTrack,
  onOpenContextMenu,
  onSetShuffle,
  onSetPlaylistDlProgress,
  onSetTracks,
  onSetPlaylists,
  onSetBannerSaved,
  onSetPlayHistoryIds,
  onSetStreak,
  onSetSmartPlaylists,
  onRefreshStreakAndSmart,
  onPauseDownload,
  onResumeDownload,
  onRetryDownload,
  onCancelDownload,
  onClearFinishedDownloads,
  showToast,
  reportIpcError,
}) => (
  <div
    key={
      route.kind === 'nav'
        ? `nav-${route.section}`
        : route.kind === 'playlist'
          ? `pl-${route.playlistId}`
          : route.kind
    }
    className="animate-view-enter"
  >
    {route.kind === 'search' && (
      <SearchView
        query={searchQuery}
        tracks={tracks}
        albums={inTauri ? [] : DEMO_ALBUMS}
        artists={inTauri ? [] : DEMO_ARTISTS}
        playlists={playlists}
        remoteResult={searchQuery.trim() ? remoteSearchResult : null}
        isSearching={searchQuery.trim() ? isSearching : false}
        searchError={searchQuery.trim() ? searchError : null}
        likedIds={likedIdSet}
        offlineIds={offlineIdSet}
        onPlayTrack={onPlayTrack}
        onPlayAll={onPlayAll}
        onToggleLike={onToggleLike}
        onSelectPlaylist={(playlistId) => onPushRoute({ kind: 'playlist', playlistId })}
        onClearSearch={() => onSetSearchQuery('')}
        onAddToPlaylist={onAddTrackToPlaylist}
        onTracksDiscovered={onUpsertTracks}
        onInspectTrack={onInspectTrack}
        onTrackContextMenu={(e, track) => onOpenContextMenu(track, e.clientX, e.clientY)}
      />
    )}

    {route.kind === 'playlist' && activePlaylist && (
      <PlaylistDetailView
        playlist={activePlaylist}
        tracks={activePlaylist.tracks
          .map((id) => tracks.find((t) => t.video_id === id))
          .filter((t): t is DemoTrack => Boolean(t))}
        activeTrackId={activeTrackId}
        isPlaying={isPlaying}
        externalDownloadProgress={playlistDlProgress}
        onPlayTrack={onPlayTrack}
        onPlayAll={onPlayAll}
        onShufflePlay={(list) => {
          onSetShuffle(true);
          const shuffled = [...list];
          for (let i = shuffled.length - 1; i > 0; i -= 1) {
            const j = Math.floor(Math.random() * (i + 1));
            [shuffled[i], shuffled[j]] = [shuffled[j], shuffled[i]];
          }
          onPlayAll(shuffled);
        }}
        onToggleLike={onToggleLike}
        onDownloadAll={async (list) => {
          if (isTauriRuntime() && list.length > 0) {
            onSetPlaylistDlProgress({ completed: 0, total: list.length });
            const quality = settings.audioQuality.toLowerCase().includes('m4a')
              ? 'aac_128'
              : 'opus_160';
            try {
              await tauriApi.downloadPlaylist(list, quality);
              const ids = new Set(list.map((t) => t.video_id));
              onSetTracks((prev) =>
                prev.map((t) => (ids.has(t.video_id) ? { ...t, offline: true } : t)),
              );
            } catch (err) {
              reportIpcError(err);
            } finally {
              onSetPlaylistDlProgress(null);
            }
          } else {
            const ids = new Set(list.map((t) => t.video_id));
            onSetTracks((prev) =>
              prev.map((t) => (ids.has(t.video_id) ? { ...t, offline: true } : t)),
            );
          }
        }}
        onRenamePlaylist={(id, newName) => {
          onSetPlaylists((prev) =>
            prev.map((p) => (p.id === id ? { ...p, name: newName } : p)),
          );
          const numericId = Number(id);
          if (isTauriRuntime() && Number.isFinite(numericId)) {
            void tauriApi.renamePlaylist(numericId, newName).catch(reportIpcError);
          }
        }}
        onDeletePlaylist={(id) => {
          onSetPlaylists((prev) => prev.filter((p) => p.id !== id));
          const numericId = Number(id);
          if (isTauriRuntime() && Number.isFinite(numericId)) {
            void tauriApi.deletePlaylist(numericId).catch(reportIpcError);
          }
          onPushRoute({ kind: 'nav', section: 'home' });
        }}
        onRemoveTrack={onRemoveTrackFromPlaylist}
        onInspectTrack={onInspectTrack}
        onTrackContextMenu={(e, track) => onOpenContextMenu(track, e.clientX, e.clientY)}
        downloadQueue={downloadQueue}
        onPauseDownload={onPauseDownload}
        onResumeDownload={onResumeDownload}
        onRetryDownload={onRetryDownload}
        onCancelDownload={onCancelDownload}
        onClearFinishedDownloads={onClearFinishedDownloads}
      />
    )}

    {route.kind === 'nav' && route.section === 'stats' && (
      <StatsView
        historyTracks={getSectionTracks('history')}
        streak={streak}
        streakIgniting={streakIgniting}
        onPlayTrack={onPlayTrack}
        onHistoryCleared={() => {
          onSetPlayHistoryIds([]);
          onSetStreak(buildInitialStreak(false));
          if (isTauriRuntime()) {
            void onRefreshStreakAndSmart();
          } else {
            onSetSmartPlaylists([]);
          }
          showToast('Play history cleared', 'info');
        }}
      />
    )}

    {route.kind === 'nav' && route.section !== 'stats' && (
      <HomeView
        sectionTitle={
          route.section === 'home'
            ? undefined
            : route.section === 'liked'
              ? 'Liked Songs'
              : route.section === 'offline'
                ? 'Offline Downloads'
                : route.section.charAt(0).toUpperCase() + route.section.slice(1)
        }
        tracks={getSectionTracks(route.section)}
        albums={inTauri ? [] : DEMO_ALBUMS}
        playlists={playlists}
        activeTrackId={activeTrackId}
        isPlaying={isPlaying}
        bannerSaved={bannerSaved}
        bannerTitle={inTauri ? 'YouTube Music Top & Trending' : undefined}
        bannerCoverUrl={inTauri ? tracks[0]?.thumbnail_url : undefined}
        accentColor={currentTrack.accentColor}
        initialFilter={route.section === 'offline' ? 'Offline' : 'All'}
        onPlayTrack={onPlayTrack}
        onPlayAll={onPlayAll}
        onToggleSaveBanner={() => {
          const featuredTitle = inTauri
            ? 'YouTube Music Top & Trending'
            : 'Chill Coding & Lo-Fi Beats';
          const sectionTracks = getSectionTracks(route.section);
          if (bannerSaved) {
            onSetBannerSaved(false);
            onSetPlaylists((prev) => prev.filter((p) => p.name !== featuredTitle));
            return;
          }
          onSetBannerSaved(true);
          if (!playlists.some((p) => p.name === featuredTitle)) {
            if (isTauriRuntime()) {
              void (async () => {
                try {
                  const summary = await tauriApi.createPlaylist(featuredTitle, 'local');
                  if (!summary) return;
                  for (const tr of sectionTracks.slice(0, 10)) {
                    await tauriApi.addTrackToPlaylist(summary.id, tr).catch(() => null);
                  }
                  onSetPlaylists((prev) => [
                    ...prev,
                    {
                      id: String(summary.id),
                      name: summary.name,
                      description: 'Saved from Home featured mix',
                      source: 'local',
                      curator: 'Local Library',
                      cover_url: sectionTracks[0]?.thumbnail_url ?? '',
                      tracks: sectionTracks.slice(0, 10).map((t) => t.video_id),
                    },
                  ]);
                } catch (err) {
                  reportIpcError(err);
                }
              })();
            } else {
              onSetPlaylists((prev) => [
                ...prev,
                {
                  id: `saved-featured-${Date.now()}`,
                  name: featuredTitle,
                  description: 'Saved from Home featured mix',
                  source: 'local',
                  curator: 'Local Library',
                  cover_url: sectionTracks[0]?.thumbnail_url ?? '',
                  tracks: sectionTracks.map((t) => t.video_id),
                },
              ]);
            }
          }
        }}
        onToggleLike={onToggleLike}
        onToggleOffline={onToggleOffline}
        onSelectPlaylist={(playlistId) => onPushRoute({ kind: 'playlist', playlistId })}
        onAddToPlaylist={onAddTrackToPlaylist}
        onTracksDiscovered={onUpsertTracks}
        onInspectTrack={onInspectTrack}
        onTrackContextMenu={(e, track) => onOpenContextMenu(track, e.clientX, e.clientY)}
        downloadQueue={downloadQueue}
        onPauseDownload={onPauseDownload}
        onResumeDownload={onResumeDownload}
        onRetryDownload={onRetryDownload}
        onCancelDownload={onCancelDownload}
        onClearFinishedDownloads={onClearFinishedDownloads}
      />
    )}
  </div>
);
