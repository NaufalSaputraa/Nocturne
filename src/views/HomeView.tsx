import React, { useEffect, useState } from 'react';
import {
  BookmarkPlus,
  Check,
  Clock,
  Download,
  Heart,
  Info,
  ListPlus,
  Play,
} from 'lucide-react';
import {
  FEATURED_BANNER_COVER,
  formatTimeSec,
  type DemoAlbum,
  type DemoPlaylist,
  type DemoTrack,
} from '../data/mockLibrary';
import type { DownloadQueueItem, TrackMetadata } from '../types/nocturne';
import { ArtworkImage } from '../components/ui/ArtworkImage';
import { DownloadQueuePanel } from '../components/ui/DownloadQueuePanel';
import { useI18n } from '../lib/i18n';
import {
  cancelPrefetchTrack,
  isTauriRuntime,
  schedulePrefetchTrack,
  tauriApi,
} from '../lib/tauri';

export type HomeFilter = 'All' | 'Songs' | 'Albums' | 'Playlists' | 'Offline';

export interface HomeViewProps {
  sectionTitle?: string;
  tracks: DemoTrack[];
  albums: DemoAlbum[];
  playlists: DemoPlaylist[];
  activeTrackId: string;
  isPlaying?: boolean;
  bannerSaved: boolean;
  bannerTitle?: string;
  bannerCoverUrl?: string;
  accentColor?: string;
  initialFilter?: HomeFilter;
  onPlayTrack: (track: DemoTrack) => void;
  onPlayAll: (tracks: DemoTrack[]) => void;
  onToggleSaveBanner: () => void;
  onToggleLike: (videoId: string) => void;
  onToggleOffline: (videoId: string) => void;
  onSelectPlaylist: (id: string) => void;
  onAddToPlaylist?: (playlistId: string, track: DemoTrack) => void;
  onTracksDiscovered?: (tracks: DemoTrack[]) => void;
  onInspectTrack?: (track: DemoTrack) => void;
  onTrackContextMenu?: (e: React.MouseEvent, track: DemoTrack) => void;
  downloadQueue?: DownloadQueueItem[];
  onPauseDownload?: (videoId: string) => void;
  onResumeDownload?: (videoId: string) => void;
  onRetryDownload?: (videoId: string) => void;
  onCancelDownload?: (videoId: string) => void;
  onClearFinishedDownloads?: () => void;
}

const FILTER_PILLS: HomeFilter[] = ['All', 'Songs', 'Albums', 'Playlists', 'Offline'];

function mapRemoteAlbumTrack(t: TrackMetadata): DemoTrack {
  return {
    ...t,
    album: t.album ?? 'Single',
    year: new Date().getFullYear(),
    date_added: 'YouTube Music',
    accentColor: '#F43F5E',
    liked: false,
    offline: false,
  };
}

const HomeViewInner: React.FC<HomeViewProps> = ({
  sectionTitle,
  tracks,
  albums,
  playlists,
  activeTrackId,
  isPlaying = true,
  bannerSaved,
  bannerTitle = 'Chill Coding & Lo-Fi Beats',
  bannerCoverUrl,
  accentColor = '#F43F5E',
  initialFilter = 'All',
  onPlayTrack,
  onPlayAll,
  onToggleSaveBanner,
  onToggleLike,
  onToggleOffline,
  onSelectPlaylist,
  onAddToPlaylist,
  onTracksDiscovered,
  onInspectTrack,
  onTrackContextMenu,
  downloadQueue = [],
  onPauseDownload,
  onResumeDownload,
  onRetryDownload,
  onCancelDownload,
  onClearFinishedDownloads,
}) => {
  const { t } = useI18n();
  const [filter, setFilter] = useState<HomeFilter>(initialFilter);
  const [prevInitialFilter, setPrevInitialFilter] = useState<HomeFilter>(initialFilter);
  if (initialFilter !== prevInitialFilter) {
    setPrevInitialFilter(initialFilter);
    setFilter(initialFilter);
  }
  const [playlistMenuTrackId, setPlaylistMenuTrackId] = useState<string | null>(null);

  useEffect(() => {
    if (!playlistMenuTrackId) return;
    const onPointerDown = (e: MouseEvent) => {
      const target = e.target as HTMLElement | null;
      if (!target?.closest('[data-add-playlist-menu]')) {
        setPlaylistMenuTrackId(null);
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setPlaylistMenuTrackId(null);
    };
    document.addEventListener('mousedown', onPointerDown);
    window.addEventListener('keydown', onKeyDown);
    return () => {
      document.removeEventListener('mousedown', onPointerDown);
      window.removeEventListener('keydown', onKeyDown);
    };
  }, [playlistMenuTrackId]);

  const visibleTracks =
    filter === 'Offline' ? tracks.filter((t) => t.offline) : tracks;

  const playAlbumTracks = async (album: DemoAlbum) => {
    if (isTauriRuntime()) {
      const remote = await tauriApi.getAlbumTracks(album.id).catch(() => null);
      if (remote && remote.length > 0) {
        const mapped = remote.map(mapRemoteAlbumTrack);
        onTracksDiscovered?.(mapped);
        onPlayAll(mapped);
        return;
      }
    }
    const matched = tracks.filter(
      (t) =>
        t.album.toLowerCase() === album.title.toLowerCase() ||
        t.artist.toLowerCase() === album.artist.toLowerCase(),
    );
    onPlayAll(matched.length > 0 ? matched : tracks);
  };

  return (
    <div className="flex flex-col w-full gap-6">
      {sectionTitle && (
        <h1 className="text-2xl font-semibold text-[#FAFAFA]">
          {sectionTitle}
        </h1>
      )}

      {/* Top Filter Pills */}
      <div className="flex items-center gap-2 overflow-x-auto no-scrollbar py-0.5">
        {FILTER_PILLS.map((pill) => {
          const active = filter === pill;
          return (
            <button
              key={pill}
              type="button"
              onClick={() => setFilter(pill)}
              className={`tactile-press h-8 px-3.5 rounded-lg text-xs transition-colors whitespace-nowrap shrink-0 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent-coral-text)]/60 ${
                active
                  ? 'bg-[#EDEDED] text-[#0F0F10] font-medium shadow-sm'
                  : 'bg-[var(--bg-surface)] border border-[var(--border-subtle)] text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:bg-[var(--bg-elevated)] font-medium'
              }`}
            >
              {pill}
            </button>
          );
        })}
      </div>

      {/* Featured Hero Banner */}
      {(filter === 'All' || filter === 'Playlists') && !sectionTitle && (
        <section
          className="group bg-[var(--bg-surface)] border border-white/[0.07] rounded-2xl p-6 flex flex-col sm:flex-row gap-6 items-center relative overflow-hidden transition-colors hover:border-white/[0.12]"
          style={{
            backgroundImage: `radial-gradient(circle at 18% 20%, ${accentColor}16 0%, transparent 65%)`,
          }}
        >
          <div className="relative w-40 h-40 shrink-0 rounded-xl overflow-hidden bg-[#141415] border border-white/[0.07]">
            <ArtworkImage
              src={bannerCoverUrl || FEATURED_BANNER_COVER}
              alt={bannerTitle}
              kind="playlist"
              className="cover-zoom w-full h-full aspect-square object-cover"
            />
          </div>
          <div className="flex-1 flex flex-col justify-center min-w-0">
            <span className="text-xs font-medium text-[var(--accent-coral)] mb-1 whitespace-nowrap">
              Curated playlist
            </span>
            <h1 className="text-2xl font-semibold text-[#EDEDED] mb-2">
              {bannerTitle}
            </h1>
            <p className="text-sm text-[#A1A1A6] mb-5">
              Curated for deep focus • {tracks.length} songs • Direct high-bitrate stream
            </p>
            <div className="flex items-center gap-3 flex-wrap">
              <button
                type="button"
                onClick={() => onPlayAll(tracks)}
                className="tactile-press h-9 px-4 rounded-lg bg-[#EDEDED] text-[#0F0F10] font-medium text-sm inline-flex items-center gap-2 hover:bg-white transition-colors whitespace-nowrap shrink-0"
              >
                <Play className="w-4 h-4 fill-current shrink-0" />
                <span>{t('home.playAll')}</span>
              </button>
              <button
                type="button"
                onClick={onToggleSaveBanner}
                className="tactile-press h-9 px-4 rounded-lg bg-[#232325] border border-white/[0.08] text-[#EDEDED] font-medium text-sm inline-flex items-center gap-2 hover:bg-[#2B2B2E] transition-colors whitespace-nowrap shrink-0"
              >
                {bannerSaved ? (
                  <Check className="w-4 h-4 text-emerald-400 shrink-0" />
                ) : (
                  <BookmarkPlus className="w-4 h-4 shrink-0" />
                )}
                <span>{bannerSaved ? 'Saved to Library' : 'Save to Library'}</span>
              </button>
            </div>
          </div>
        </section>
      )}

      {/* Albums Grid */}
      {downloadQueue.length > 0 &&
        (filter === 'Offline' ||
          downloadQueue.some(
            (q) => q.status === 'downloading' || q.status === 'paused' || q.status === 'failed',
          )) &&
        onPauseDownload &&
        onResumeDownload &&
        onRetryDownload &&
        onCancelDownload &&
        onClearFinishedDownloads && (
          <DownloadQueuePanel
            items={downloadQueue}
            onPause={onPauseDownload}
            onResume={onResumeDownload}
            onRetry={onRetryDownload}
            onCancel={onCancelDownload}
            onClearFinished={onClearFinishedDownloads}
          />
        )}

      {filter === 'Albums' && (
        albums.length === 0 ? (
          <div className="rounded-2xl bg-[var(--bg-surface)] border border-[var(--border-subtle)] p-10 text-center flex flex-col items-center gap-2">
            <p className="text-sm font-medium text-[var(--text-primary)]">{t('home.noAlbums')}</p>
            <p className="text-xs text-[var(--text-muted)] max-w-sm">
              Use the search bar (press <kbd className="px-1.5 py-0.5 rounded bg-[var(--bg-elevated)] border border-[var(--border-subtle)] text-[10px]">/</kbd>) to discover albums on YouTube Music.
            </p>
          </div>
        ) : (
        <section className="grid grid-cols-2 md:grid-cols-4 gap-4">
          {albums.map((album) => (
            <button
              key={album.id}
              type="button"
              onClick={() => playAlbumTracks(album)}
              className="text-left card-hover-lift bg-[var(--bg-surface)] border border-[var(--border-subtle)] rounded-xl p-3.5 hover:bg-[var(--bg-elevated)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent-coral-text)]/60 cursor-pointer group"
            >
              <div className="relative w-full aspect-square rounded-lg overflow-hidden bg-[var(--bg-elevated)] mb-3">
                <ArtworkImage
                  src={album.cover_url}
                  alt={album.title}
                  kind="album"
                  className="cover-zoom w-full h-full aspect-square object-cover"
                />
                <span
                  aria-hidden="true"
                  className="absolute bottom-2.5 right-2.5 w-9 h-9 rounded-full bg-[var(--accent-coral-fill)] text-white shadow-lg flex items-center justify-center translate-y-2 opacity-0 group-hover:translate-y-0 group-hover:opacity-100 transition-all duration-200"
                >
                  <Play className="w-4 h-4 fill-current ml-0.5" />
                </span>
              </div>
              <h2 className="text-sm font-semibold text-[var(--text-primary)] truncate">
                {album.title}
              </h2>
              <p className="text-xs text-[var(--text-secondary)] truncate mt-0.5">
                {album.artist} • {album.year}
              </p>
            </button>
          ))}
        </section>
        )
      )}

      {/* Playlists Grid */}
      {filter === 'Playlists' && (
        <section className="grid grid-cols-2 md:grid-cols-3 gap-4">
          {playlists.map((pl) => (
            <button
              key={pl.id}
              type="button"
              onClick={() => onSelectPlaylist(pl.id)}
              className="card-hover-lift group bg-[var(--bg-surface)] border border-[var(--border-subtle)] rounded-xl p-4 hover:bg-[var(--bg-elevated)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent-coral-text)]/60 text-left flex items-center gap-4"
            >
              <div className="w-16 h-16 rounded-lg overflow-hidden shrink-0 bg-[var(--bg-elevated)]">
                <ArtworkImage
                  src={pl.cover_url}
                  alt={pl.name}
                  kind="playlist"
                  className="cover-zoom w-full h-full aspect-square object-cover"
                />
              </div>
              <div className="min-w-0">
                <span className="text-[11px] font-medium text-[var(--accent-coral-text)]">
                  {pl.source === 'ytm' ? 'YouTube Music' : 'Local Library'}
                </span>
                <h2 className="text-sm font-semibold text-[var(--text-primary)] truncate">
                  {pl.name}
                </h2>
                <p className="text-xs text-[var(--text-secondary)] truncate">
                  {pl.tracks.length} songs
                </p>
              </div>
            </button>
          ))}
        </section>
      )}

      {/* Clean Tracklist Table */}
      {(filter === 'All' || filter === 'Songs' || filter === 'Offline') && (
        <div className="w-full">
          {visibleTracks.length === 0 ? (
            <div className="rounded-2xl bg-[var(--bg-surface)] border border-[var(--border-subtle)] p-10 text-center flex flex-col items-center gap-3">
              <p className="text-sm font-medium text-[#FAFAFA]">
                No tracks here yet
              </p>
              <p className="text-xs text-[var(--text-muted)] max-w-sm">
                {filter === 'Offline'
                  ? 'Download tracks from any playlist or library list to play them offline.'
                  : tracks.length === 0
                    ? 'Search YouTube Music in the top bar or import a playlist to populate your library.'
                    : 'Play or like songs to populate this list.'}
              </p>
              {filter !== 'All' && (
                <button
                  type="button"
                  onClick={() => setFilter('All')}
                  className="px-4 py-1.5 rounded-lg bg-white text-black text-xs font-semibold hover:bg-[#E4E4E7] whitespace-nowrap"
                >
                  Show All Tracks
                </button>
              )}
            </div>
          ) : (
            <>
              <div className="grid grid-cols-12 gap-4 px-4 py-2 text-xs font-medium text-[var(--text-muted)] border-b border-[#27272A] select-none">
                <div className="col-span-1 flex items-center">#</div>
                <div className="col-span-5 flex items-center whitespace-nowrap">Title</div>
                <div className="col-span-3 hidden md:flex items-center whitespace-nowrap">Album</div>
                <div className="col-span-1 flex items-center justify-center whitespace-nowrap">
                  Offline
                </div>
                <div className="col-span-1 flex items-center justify-center" title="Favorite" aria-label="Favorite">
                  <Heart className="w-4 h-4" />
                </div>
                <div className="col-span-1 flex items-center justify-end" title="Duration" aria-label="Duration">
                  <Clock className="w-4 h-4" />
                </div>
              </div>

              <div className="divide-y divide-[#27272A]/40">
                {visibleTracks.map((track, idx) => {
                  const isActive = track.video_id === activeTrackId;
                  return (
                    <div
                      key={track.video_id}
                      onMouseEnter={() => schedulePrefetchTrack(track.video_id)}
                      onMouseLeave={cancelPrefetchTrack}
                      onContextMenu={(e) => {
                        if (onTrackContextMenu) {
                          e.preventDefault();
                          onTrackContextMenu(e, track);
                        }
                      }}
                      className={`track-row-perf grid grid-cols-12 gap-4 px-4 h-[52px] items-center rounded-lg transition-colors group ${
                        isActive
                          ? 'bg-[var(--bg-active-row)] shadow-[inset_0_1px_0_rgba(255,255,255,0.06)]'
                          : 'hover:bg-[var(--bg-elevated)]/60'
                      }`}
                    >
                      <div className="col-span-1 flex items-center">
                        <button
                          type="button"
                          onClick={() => onPlayTrack(track)}
                          aria-label={`Play ${track.title}`}
                          className="p-1.5 -ml-1.5 rounded-md focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent-coral-text)]"
                        >
                          {isActive ? (
                            <div
                              className="flex items-end gap-0.5 h-3.5 w-3.5"
                              aria-label={isPlaying ? 'Playing' : 'Paused'}
                            >
                              <span className={`w-1 bg-[var(--accent-coral)] rounded-full ${isPlaying ? 'h-full animate-eq-1' : 'h-1.5 opacity-60'}`} />
                              <span className={`w-1 bg-[var(--accent-coral)] rounded-full ${isPlaying ? 'h-full animate-eq-2' : 'h-1.5 opacity-60'}`} />
                              <span className={`w-1 bg-[var(--accent-coral)] rounded-full ${isPlaying ? 'h-full animate-eq-3' : 'h-1.5 opacity-60'}`} />
                            </div>
                          ) : (
                            <>
                              <span className="text-xs font-medium text-[var(--text-muted)] tabular-nums group-hover:hidden">
                                {idx + 1}
                              </span>
                              <Play className="w-4 h-4 text-white fill-current hidden group-hover:block" />
                            </>
                          )}
                        </button>
                      </div>

                      <div className="col-span-8 md:col-span-5 flex items-center gap-3 min-w-0">
                        <button
                          type="button"
                          onClick={() => {
                            if (onInspectTrack) {
                              onInspectTrack(track);
                            } else {
                              onPlayTrack(track);
                            }
                          }}
                          title={onInspectTrack ? 'View track details' : undefined}
                          className="shrink-0 rounded-md overflow-hidden hover:ring-2 hover:ring-[var(--accent-coral)]/70 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent-coral-text)] transition-shadow"
                        >
                          <ArtworkImage
                            src={track.thumbnail_url}
                            alt={track.title}
                            className="w-9 h-9 rounded-md aspect-square object-cover transition-transform duration-200 group-hover:scale-105"
                          />
                        </button>
                        <button
                          type="button"
                          onClick={() => onPlayTrack(track)}
                          className="flex flex-col min-w-0 text-left focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent-coral-text)] rounded"
                        >
                          <span
                            className={`text-sm font-medium truncate ${
                              isActive ? 'text-[var(--accent-coral-text)]' : 'text-[#FAFAFA]'
                            }`}
                          >
                            {track.title}
                          </span>
                          <span className="text-xs text-[#A1A1AA] truncate">
                            {track.artist}
                          </span>
                        </button>
                      </div>

                      <div className="col-span-3 hidden md:block text-sm text-[#A1A1AA] truncate">
                        {track.album}
                      </div>

                      <div className="col-span-1 flex items-center justify-center">
                        <button
                          type="button"
                          onClick={(e) => {
                            e.stopPropagation();
                            onToggleOffline(track.video_id);
                          }}
                          aria-label={
                            track.offline
                              ? `Remove ${track.title} from offline`
                              : `Download ${track.title} for offline`
                          }
                          title={
                            track.offline ? 'Available Offline' : 'Download for Offline'
                          }
                          className={`tactile-press p-1 rounded transition-colors ${
                            track.offline
                              ? 'text-emerald-400'
                              : 'text-[#8E8E98] hover:text-white opacity-60 group-hover:opacity-100 group-focus-within:opacity-100 focus:opacity-100'
                          }`}
                        >
                          <Download className="w-4 h-4" />
                        </button>
                      </div>

                      <div className="col-span-1 flex items-center justify-center gap-1 relative">
                        <button
                          type="button"
                          onClick={(e) => {
                            e.stopPropagation();
                            onToggleLike(track.video_id);
                          }}
                          aria-label={`Like ${track.title}`}
                          className={`tactile-press p-1 rounded transition-colors ${
                            track.liked
                              ? 'text-[var(--accent-coral)]'
                              : 'text-[#8E8E98] hover:text-white opacity-60 group-hover:opacity-100 group-focus-within:opacity-100 focus:opacity-100'
                          }`}
                        >
                          <Heart
                            className={`w-4 h-4 ${track.liked ? 'fill-[var(--accent-coral)] animate-like-pop' : ''}`}
                          />
                        </button>
                        {onAddToPlaylist && playlists.length > 0 && (
                          <div className="relative" data-add-playlist-menu>
                            <button
                              type="button"
                              onClick={(e) => {
                                e.stopPropagation();
                                setPlaylistMenuTrackId((prev) =>
                                  prev === track.video_id ? null : track.video_id,
                                );
                              }}
                              aria-label={`Add ${track.title} to playlist`}
                              title="Add to playlist"
                              className="p-1 rounded text-[#8E8E98] hover:text-white opacity-60 group-hover:opacity-100 group-focus-within:opacity-100 focus:opacity-100 transition-colors"
                            >
                              <ListPlus className="w-4 h-4" />
                            </button>
                            {playlistMenuTrackId === track.video_id && (
                              <div
                                role="menu"
                                tabIndex={-1}
                                aria-label="Add to playlist"
                                onClick={(e) => e.stopPropagation()}
                                onKeyDown={(e) => e.stopPropagation()}
                                className="absolute right-0 bottom-full mb-1.5 w-44 rounded-xl bg-[var(--bg-surface)] border border-[var(--border-subtle)] p-1 shadow-2xl z-40"
                              >
                                <p className="px-2.5 py-1 text-[11px] font-medium text-[var(--text-muted)]">
                                  Add to playlist
                                </p>
                                {playlists.map((pl) => (
                                  <button
                                    key={pl.id}
                                    type="button"
                                    onClick={() => {
                                      onAddToPlaylist(pl.id, track);
                                      setPlaylistMenuTrackId(null);
                                    }}
                                    className="w-full text-left px-2.5 py-1.5 rounded-lg text-xs text-[var(--text-primary)] hover:bg-[var(--bg-elevated)] truncate"
                                  >
                                    {pl.name}
                                  </button>
                                ))}
                              </div>
                            )}
                          </div>
                        )}
                        {onInspectTrack && (
                          <button
                            type="button"
                            onClick={(e) => {
                              e.stopPropagation();
                              onInspectTrack(track);
                            }}
                            aria-label={`Details for ${track.title}`}
                            title="Track details"
                            className="p-1 rounded text-[#8E8E98] hover:text-white opacity-60 group-hover:opacity-100 group-focus-within:opacity-100 focus:opacity-100 transition-colors"
                          >
                            <Info className="w-4 h-4" />
                          </button>
                        )}
                      </div>

                      <div
                        className={`col-span-1 flex items-center justify-end text-xs font-mono tabular-nums ${
                          isActive ? 'text-[var(--accent-coral-text)] font-medium' : 'text-[var(--text-muted)]'
                        }`}
                      >
                        {formatTimeSec(track.duration_sec)}
                      </div>
                    </div>
                  );
                })}
              </div>
            </>
          )}
        </div>
      )}
    </div>
  );
};

export const HomeView = React.memo(HomeViewInner);
