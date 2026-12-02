import React, { useEffect, useState } from 'react';
import {
  ArrowLeft,
  BadgeCheck,
  Heart,
  Info,
  ListPlus,
  Loader2,
  Play,
  SearchX,
} from 'lucide-react';
import type {
  DemoAlbum,
  DemoArtist,
  DemoPlaylist,
  DemoTrack,
  SearchResult,
  TrackMetadata,
} from '../types/nocturne';
import { formatTimeSec } from '../lib/format';
import { useI18n } from '../lib/i18n';
import {
  cancelPrefetchTrack,
  isTauriRuntime,
  schedulePrefetchTrack,
  tauriApi,
} from '../lib/tauri';
import { ArtworkImage } from '../components/ui/ArtworkImage';

export type SearchFilter = 'All' | 'Songs' | 'Albums' | 'Artists' | 'Playlists';

export interface SearchViewProps {
  query: string;
  tracks: DemoTrack[];
  albums: DemoAlbum[];
  artists: DemoArtist[];
  playlists: DemoPlaylist[];
  remoteResult?: SearchResult | null;
  isSearching?: boolean;
  searchError?: string | null;
  likedIds?: Set<string>;
  offlineIds?: Set<string>;
  onPlayTrack: (track: DemoTrack) => void;
  onPlayAll: (tracks: DemoTrack[]) => void;
  onToggleLike: (videoId: string) => void;
  onSelectPlaylist: (id: string) => void;
  onClearSearch: () => void;
  onAddToPlaylist?: (playlistId: string, track: DemoTrack) => void;
  onTracksDiscovered?: (tracks: DemoTrack[]) => void;
  onInspectTrack?: (track: DemoTrack) => void;
  onTrackContextMenu?: (e: React.MouseEvent, track: DemoTrack) => void;
}

function toDemoTrackFromSearch(
  t: TrackMetadata,
  likedIds?: Set<string>,
  offlineIds?: Set<string>,
): DemoTrack {
  return {
    ...t,
    album: t.album ?? 'Single',
    year: new Date().getFullYear(),
    date_added: 'YouTube Music',
    accentColor: '#F43F5E',
    liked: likedIds?.has(t.video_id) ?? false,
    offline: offlineIds?.has(t.video_id) ?? false,
  };
}

const SEARCH_FILTERS: SearchFilter[] = ['All', 'Songs', 'Albums', 'Artists', 'Playlists'];

const SearchViewInner: React.FC<SearchViewProps> = ({
  query,
  tracks,
  albums,
  artists,
  playlists,
  remoteResult = null,
  isSearching = false,
  searchError = null,
  likedIds,
  offlineIds,
  onPlayTrack,
  onPlayAll,
  onToggleLike,
  onSelectPlaylist,
  onClearSearch,
  onAddToPlaylist,
  onTracksDiscovered,
  onInspectTrack,
  onTrackContextMenu,
}) => {
  const { t } = useI18n();
  const [filter, setFilter] = useState<SearchFilter>('All');
  const [selectedArtist, setSelectedArtist] = useState<DemoArtist | null>(null);
  const [artistTracksRemote, setArtistTracksRemote] = useState<DemoTrack[] | null>(null);
  const [loadingArtist, setLoadingArtist] = useState(false);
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

  const normalized = query.trim().toLowerCase();
  const useRemote = Boolean(remoteResult) && normalized.length > 0;

  const matchingTracks: DemoTrack[] = useRemote
    ? (remoteResult?.songs ?? []).map((t) =>
        toDemoTrackFromSearch(t, likedIds, offlineIds),
      )
    : normalized.length > 0
      ? tracks.filter(
          (t) =>
            t.title.toLowerCase().includes(normalized) ||
            t.artist.toLowerCase().includes(normalized) ||
            t.album.toLowerCase().includes(normalized),
        )
      : tracks.filter((t) => t.artist === 'Perunggu');

  const matchingAlbums: DemoAlbum[] = useRemote
    ? (remoteResult?.albums ?? []).map((a) => ({
        id: a.id,
        title: a.title,
        artist: a.artist,
        year: a.year ?? new Date().getFullYear(),
        kind: 'Album' as const,
        cover_url: a.thumbnail_url,
      }))
    : normalized.length > 0
      ? albums.filter(
          (a) =>
            a.title.toLowerCase().includes(normalized) ||
            a.artist.toLowerCase().includes(normalized),
        )
      : albums;

  const matchingArtists: DemoArtist[] = useRemote
    ? (remoteResult?.artists ?? []).map((a) => ({
        id: a.id,
        name: a.name,
        listeners: a.subscribers ?? 'YouTube Music Artist',
        verified: true,
        avatar_url: a.thumbnail_url,
      }))
    : normalized.length > 0
      ? artists.filter((a) => a.name.toLowerCase().includes(normalized))
      : artists;

  const matchingPlaylists =
    normalized.length > 0
      ? playlists.filter((p) => p.name.toLowerCase().includes(normalized))
      : playlists;

  const hasAnyResults =
    matchingTracks.length > 0 ||
    matchingAlbums.length > 0 ||
    matchingArtists.length > 0 ||
    matchingPlaylists.length > 0;

  const topSongs = matchingTracks.slice(0, 4);
  const topArtist = matchingArtists[0] ?? null;

  const openArtist = async (artist: DemoArtist) => {
    setSelectedArtist(artist);
    setArtistTracksRemote(null);
    if (isTauriRuntime() && artist.id) {
      setLoadingArtist(true);
      try {
        const remote = await tauriApi.getArtistTracks(artist.id);
        if (remote && remote.length > 0) {
          const mapped = remote.map((t) => toDemoTrackFromSearch(t, likedIds, offlineIds));
          setArtistTracksRemote(mapped);
          onTracksDiscovered?.(mapped);
        }
      } catch {
        // Fallback to local cached tracks
      } finally {
        setLoadingArtist(false);
      }
    }
  };

  const playAlbumTracks = async (album: DemoAlbum) => {
    if (isTauriRuntime() && album.id) {
      const remote = await tauriApi.getAlbumTracks(album.id).catch(() => null);
      if (remote && remote.length > 0) {
        const mapped = remote.map((t) => toDemoTrackFromSearch(t, likedIds, offlineIds));
        onTracksDiscovered?.(mapped);
        onPlayAll(mapped);
        return;
      }
    }
    const albumTracks = tracks.filter(
      (t) =>
        t.album.toLowerCase() === album.title.toLowerCase() ||
        t.artist.toLowerCase() === album.artist.toLowerCase(),
    );
    if (albumTracks.length > 0) {
      onPlayAll(albumTracks);
    }
  };

  if (selectedArtist) {
    const localArtistTracks = tracks.filter(
      (t) => t.artist.toLowerCase() === selectedArtist.name.toLowerCase(),
    );
    const artistTracks =
      artistTracksRemote && artistTracksRemote.length > 0
        ? artistTracksRemote
        : localArtistTracks;
    return (
      <div className="flex flex-col w-full gap-6">
        <button
          type="button"
          onClick={() => {
            setSelectedArtist(null);
            setArtistTracksRemote(null);
          }}
          className="self-start inline-flex items-center gap-2 px-3.5 py-1.5 rounded-lg bg-[#19191B] border border-white/[0.07] text-xs font-medium text-[#EDEDED] hover:bg-[#232325] whitespace-nowrap"
        >
          <ArrowLeft className="w-3.5 h-3.5" />
          <span>Back to Search Results</span>
        </button>

        <div className="flex items-center gap-5 bg-[#19191B] border border-white/[0.07] rounded-2xl p-6">
          <ArtworkImage
            src={selectedArtist.avatar_url}
            alt={selectedArtist.name}
            kind="artist"
            className="w-24 h-24 rounded-full aspect-square object-cover border border-white/[0.07]"
          />
          <div>
            <div className="flex items-center gap-2">
              <h1 className="text-3xl font-semibold text-[#EDEDED] tracking-tight">
                {selectedArtist.name}
              </h1>
              {selectedArtist.verified && (
                <BadgeCheck className="w-5 h-5 text-[#FAFAFA]" />
              )}
            </div>
            <p className="text-sm text-[#A1A1AA] mt-1">{selectedArtist.listeners}</p>
          </div>
          {artistTracks.length > 0 && (
            <button
              type="button"
              onClick={() => onPlayAll(artistTracks)}
              className="ml-auto h-9 px-4 rounded-lg bg-[#EDEDED] text-[#0F0F10] text-xs font-semibold inline-flex items-center gap-1.5 hover:bg-white transition-colors whitespace-nowrap"
            >
              <Play className="w-3.5 h-3.5 fill-current" />
              <span>{t('home.playAll')}</span>
            </button>
          )}
        </div>

        <div className="flex flex-col gap-1">
          {loadingArtist ? (
            <div className="py-8 flex items-center gap-2 text-xs text-[#A1A1AA]">
              <Loader2 className="w-4 h-4 animate-spin text-[var(--accent-coral)]" />
              <span>Loading top tracks for {selectedArtist.name}…</span>
            </div>
          ) : artistTracks.length === 0 ? (
            <p className="text-sm text-[#8E8E98] py-6">
              No cached tracks found for {selectedArtist.name}.
            </p>
          ) : (
            artistTracks.map((track) => (
              <button
                key={track.video_id}
                type="button"
                onMouseEnter={() => schedulePrefetchTrack(track.video_id)}
                onMouseLeave={cancelPrefetchTrack}
                onClick={() => onPlayTrack(track)}
                className="w-full text-left flex items-center justify-between px-3 py-2 rounded-lg hover:bg-[#1E1E21] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent-coral)]/60 transition-colors cursor-pointer group"
              >
                <div className="flex items-center gap-3.5 min-w-0">
                  <ArtworkImage
                    src={track.thumbnail_url}
                    alt={track.title}
                    className="w-10 h-10 rounded-md aspect-square object-cover shrink-0"
                  />
                  <div className="min-w-0">
                    <p className="text-sm font-medium text-[#FAFAFA] truncate">
                      {track.title}
                    </p>
                    <p className="text-xs text-[#A1A1AA] truncate">
                      {track.artist} • {track.album}
                    </p>
                  </div>
                </div>
                <span className="text-xs font-mono text-[#8E8E98] tabular-nums">
                  {formatTimeSec(track.duration_sec)}
                </span>
              </button>
            ))
          )}
        </div>
      </div>
    );
  }

  return (
    <div className="flex flex-col w-full gap-7">
      {normalized.length > 0 && (
        <div className="flex items-center justify-between gap-4">
          <h1 className="text-lg font-semibold text-[#FAFAFA]">
            Results for &ldquo;{query.trim()}&rdquo;
          </h1>
          {isSearching && (
            <span className="inline-flex items-center gap-2 text-xs text-[#A1A1AA]">
              <Loader2 className="w-3.5 h-3.5 animate-spin text-[var(--accent-coral)]" />
              <span>Searching YouTube Music…</span>
            </span>
          )}
        </div>
      )}

      {searchError && (
        <div className="rounded-xl bg-[var(--accent-coral)]/10 border border-[var(--accent-coral)]/30 px-4 py-2.5 text-xs text-[#FAFAFA]">
          {searchError}
        </div>
      )}

      {/* Filter Chips (audio-only scope: no Videos chip) */}
      <section className="flex items-center gap-2 overflow-x-auto no-scrollbar py-0.5">
        {SEARCH_FILTERS.map((chip) => {
          const active = filter === chip;
          return (
            <button
              key={chip}
              type="button"
              onClick={() => setFilter(chip)}
              className={`tactile-press h-8 px-3.5 rounded-lg text-xs whitespace-nowrap shrink-0 transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent-coral)]/60 ${
                active
                  ? 'bg-[#EDEDED] text-[#0F0F10] font-medium shadow-sm'
                  : 'bg-[#19191B] border border-white/[0.07] text-[#A1A1A6] hover:text-[#EDEDED] hover:bg-[#232325] font-medium'
              }`}
            >
              {chip}
            </button>
          );
        })}
      </section>

      {isSearching && !hasAnyResults ? (
        <div className="flex flex-col gap-2" aria-label="Loading search results">
          {[0, 1, 2, 3, 4].map((i) => (
            <div
              key={i}
              className="flex items-center justify-between px-3 py-2.5 rounded-lg bg-[var(--bg-surface)] border border-[var(--border-subtle)]/60 animate-pulse"
            >
              <div className="flex items-center gap-3.5">
                <div className="w-10 h-10 rounded-md bg-[var(--bg-elevated)]" />
                <div className="flex flex-col gap-1.5">
                  <div className="h-3.5 w-44 rounded bg-[var(--bg-elevated)]" />
                  <div className="h-2.5 w-28 rounded bg-[var(--bg-elevated)]" />
                </div>
              </div>
              <div className="h-3 w-10 rounded bg-[var(--bg-elevated)]" />
            </div>
          ))}
        </div>
      ) : !hasAnyResults ? (
        <div className="rounded-2xl bg-[#18181B] border border-[#27272A] p-12 text-center flex flex-col items-center gap-3">
          <SearchX className="w-8 h-8 text-[#8E8E98]" />
          <p className="text-sm font-semibold text-[#FAFAFA]">
            No results found for &ldquo;{query.trim()}&rdquo;
          </p>
          <p className="text-xs text-[#8E8E98] max-w-sm">
            Try checking the spelling, searching an artist name, or pasting a direct YouTube Music URL.
          </p>
          <button
            type="button"
            onClick={onClearSearch}
            className="mt-1 px-4 py-1.5 rounded-full bg-white text-black text-xs font-semibold hover:bg-[#E4E4E7] whitespace-nowrap"
          >
            Clear search
          </button>
        </div>
      ) : (
        <>
          {/* Split Top Results Grid */}
          {(filter === 'All' || filter === 'Songs') && (
            <section className="grid grid-cols-12 gap-6 items-start">
              {topArtist && (
                <div className="col-span-12 lg:col-span-5 flex flex-col">
                  <h2 className="text-lg font-semibold text-white mb-3 px-1">
                    Top Result
                  </h2>
                  <div className="card-hover-lift bg-[#19191B] border border-white/[0.07] rounded-2xl p-6 relative group hover:bg-[#232325] flex flex-col justify-between min-h-60">
                    <button
                      type="button"
                      onClick={() => void openArtist(topArtist)}
                      className="flex flex-col items-start text-left focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent-coral-text)] rounded-xl"
                    >
                      <div className="w-24 h-24 rounded-full overflow-hidden bg-[#27272A] shrink-0">
                        <ArtworkImage
                          src={topArtist.avatar_url}
                          alt={topArtist.name}
                          kind="artist"
                          className="cover-zoom w-full h-full aspect-square object-cover"
                        />
                      </div>
                      <div className="flex items-center gap-2 mt-4">
                        <h3 className="text-2xl font-semibold text-white leading-none">
                          {topArtist.name}
                        </h3>
                        {topArtist.verified && (
                          <BadgeCheck className="w-4 h-4 text-[#FAFAFA]" />
                        )}
                      </div>
                      <div className="inline-flex items-center gap-1.5 px-3 py-1 rounded-lg bg-[#27272A]/80 text-[#A1A1AA] text-xs font-medium mt-2.5 whitespace-nowrap">
                        <span>Artist</span>
                        <span className="text-[var(--text-muted)]">•</span>
                        <span>{topArtist.listeners}</span>
                      </div>
                    </button>

                    <button
                      type="button"
                      onClick={() => {
                        if (topSongs[0]) onPlayTrack(topSongs[0]);
                      }}
                      aria-label={`Play ${topArtist.name}`}
                      className="tactile-press absolute bottom-6 right-6 w-12 h-12 rounded-full bg-white text-black flex items-center justify-center hover:bg-[#E4E4E7] hover:scale-105 shadow-lg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent-coral-text)] transition-all"
                    >
                      <Play className="w-5 h-5 fill-current ml-0.5" />
                    </button>
                  </div>
                </div>
              )}

              <div
                className={`col-span-12 ${
                  topArtist ? 'lg:col-span-7' : ''
                } flex flex-col`}
              >
                <div className="flex items-center justify-between mb-3 px-1">
                  <h2 className="text-lg font-semibold text-[#EDEDED] tracking-tight">Songs</h2>
                  {matchingTracks.length > 4 && (
                    <button
                      type="button"
                      onClick={() => setFilter('Songs')}
                      className="text-xs text-[#A1A1AA] hover:text-white transition-colors font-medium whitespace-nowrap"
                    >
                      See All
                    </button>
                  )}
                </div>

                {matchingTracks.length === 0 ? (
                  <p className="text-xs text-[#8E8E98] px-1 py-4">
                    No matching songs found.
                  </p>
                ) : (
                  <div className="flex flex-col gap-1">
                    {(filter === 'Songs' ? matchingTracks : topSongs).map((track) => (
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
                        className="track-row-perf flex items-center justify-between px-3 py-2 rounded-lg hover:bg-[var(--bg-elevated)]/60 transition-colors group"
                      >
                        <div className="flex items-center gap-3.5 min-w-0 pr-4 flex-1">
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
                            className="relative w-10 h-10 rounded-md overflow-hidden bg-[#27272A] shrink-0 hover:ring-2 hover:ring-[var(--accent-coral)]/70 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent-coral-text)] transition-all"
                          >
                            <ArtworkImage
                              src={track.thumbnail_url}
                              alt={track.title}
                              className="w-full h-full aspect-square object-cover"
                            />
                          </button>
                          <button
                            type="button"
                            onClick={() => onPlayTrack(track)}
                            className="flex flex-col min-w-0 text-left focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent-coral-text)] rounded"
                          >
                            <span className="text-sm font-medium text-[#FAFAFA] truncate group-hover:text-white">
                              {track.title}
                            </span>
                            <span className="text-xs text-[#A1A1AA] truncate">
                              {track.artist} • {track.album}
                            </span>
                          </button>
                        </div>
                        <div className="flex items-center gap-2 shrink-0 relative">
                          <button
                            type="button"
                            onClick={() => onToggleLike(track.video_id)}
                            aria-label={`Like ${track.title}`}
                            className={`p-1.5 rounded transition-colors ${
                              track.liked
                                ? 'text-[var(--accent-coral-text)]'
                                : 'text-[var(--text-muted)] hover:text-white opacity-60 group-hover:opacity-100 group-focus-within:opacity-100 focus:opacity-100'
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
                                onClick={() => {
                                  setPlaylistMenuTrackId((prev) =>
                                    prev === track.video_id ? null : track.video_id,
                                  );
                                }}
                                aria-label={`Add ${track.title} to playlist`}
                                title="Add to playlist"
                                className="p-1.5 rounded text-[var(--text-muted)] hover:text-white opacity-60 group-hover:opacity-100 group-focus-within:opacity-100 focus:opacity-100 transition-colors"
                              >
                                <ListPlus className="w-4 h-4" />
                              </button>
                              {playlistMenuTrackId === track.video_id && (
                                <div className="absolute right-0 bottom-full mb-1.5 w-44 rounded-xl bg-[var(--bg-surface)] border border-[var(--border-subtle)] p-1 shadow-2xl z-40">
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
                              onClick={() => onInspectTrack(track)}
                              aria-label={`Details for ${track.title}`}
                              title="Track details"
                              className="p-1.5 rounded text-[var(--text-muted)] hover:text-white opacity-60 group-hover:opacity-100 group-focus-within:opacity-100 focus:opacity-100 transition-colors"
                            >
                              <Info className="w-4 h-4" />
                            </button>
                          )}
                          <span className="text-xs font-mono text-[var(--text-muted)] tabular-nums w-11 text-right">
                            {formatTimeSec(track.duration_sec)}
                          </span>
                        </div>
                      </div>
                    ))}
                  </div>
                )}
              </div>
            </section>
          )}

          {/* Albums Grid */}
          {(filter === 'All' || filter === 'Albums') && matchingAlbums.length > 0 && (
            <section className="flex flex-col gap-3">
              <div className="flex items-center justify-between px-1">
                <h2 className="text-lg font-semibold text-white">Albums</h2>
                <button
                  type="button"
                  onClick={() => setFilter('Albums')}
                  className="text-xs text-[#A1A1AA] hover:text-white transition-colors font-medium whitespace-nowrap"
                >
                  Show all
                </button>
              </div>
              <div className="grid grid-cols-2 md:grid-cols-4 gap-4">
                {matchingAlbums.map((album) => (
                  <button
                    key={album.id}
                    type="button"
                    onClick={() => playAlbumTracks(album)}
                    className="text-left card-hover-lift bg-[var(--bg-surface)] border border-[var(--border-subtle)] rounded-xl p-3.5 hover:bg-[var(--bg-elevated)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent-coral-text)]/60 group flex flex-col cursor-pointer"
                  >
                    <div className="relative w-full aspect-square rounded-lg overflow-hidden bg-[var(--bg-elevated)] mb-3">
                      <img
                        src={album.cover_url}
                        alt={album.title}
                        className="cover-zoom w-full h-full aspect-square object-cover"
                      />
                      <span
                        aria-hidden="true"
                        className="absolute bottom-2.5 right-2.5 w-9 h-9 rounded-full bg-[var(--accent-coral-fill)] text-white shadow-lg flex items-center justify-center opacity-0 translate-y-2 group-hover:opacity-100 group-hover:translate-y-0 transition-all duration-200"
                      >
                        <Play className="w-4 h-4 fill-current ml-0.5" />
                      </span>
                    </div>
                    <h4 className="text-sm font-semibold text-[var(--text-primary)] truncate">
                      {album.title}
                    </h4>
                    <p className="text-xs text-[var(--text-secondary)] truncate mt-0.5">
                      {album.year} • {album.kind}
                    </p>
                  </button>
                ))}
              </div>
            </section>
          )}

          {/* Artists Grid */}
          {(filter === 'All' || filter === 'Artists') && matchingArtists.length > 0 && (
            <section className="flex flex-col gap-3 pb-4">
              <div className="flex items-center justify-between px-1">
                <h2 className="text-lg font-semibold text-[var(--text-primary)]">Artists</h2>
                <button
                  type="button"
                  onClick={() => setFilter('Artists')}
                  className="text-xs text-[var(--text-secondary)] hover:text-[var(--text-primary)] transition-colors font-medium whitespace-nowrap"
                >
                  Show all
                </button>
              </div>
              <div className="grid grid-cols-2 md:grid-cols-4 gap-4">
                {matchingArtists.map((artist) => (
                  <button
                    key={artist.id}
                    type="button"
                    onClick={() => void openArtist(artist)}
                    className="card-hover-lift bg-[var(--bg-surface)] border border-[var(--border-subtle)] rounded-xl p-4 hover:bg-[var(--bg-elevated)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent-coral-text)]/60 group flex flex-col items-center text-center cursor-pointer"
                  >
                    <div className="w-28 h-28 rounded-full overflow-hidden bg-[var(--bg-elevated)] mb-3">
                      <img
                        src={artist.avatar_url}
                        alt={artist.name}
                        className="cover-zoom w-full h-full aspect-square object-cover"
                      />
                    </div>
                    <h4 className="text-sm font-semibold text-[#FAFAFA] truncate w-full">
                      {artist.name}
                    </h4>
                    <p className="text-xs text-[#A1A1AA] mt-0.5">Artist</p>
                  </button>
                ))}
              </div>
            </section>
          )}

          {/* Playlists Grid */}
          {filter === 'Playlists' && (
            <section className="grid grid-cols-2 md:grid-cols-3 gap-4">
              {matchingPlaylists.map((pl) => (
                <button
                  key={pl.id}
                  type="button"
                  onClick={() => onSelectPlaylist(pl.id)}
                  className="bg-[#18181B] border border-[#27272A] rounded-xl p-4 hover:bg-[#222226] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent-coral)]/60 transition-colors text-left flex items-center gap-3.5"
                >
                  <img
                    src={pl.cover_url}
                    alt={pl.name}
                    className="w-14 h-14 rounded-lg aspect-square object-cover shrink-0"
                  />
                  <div className="min-w-0">
                    <h4 className="text-sm font-semibold text-[#FAFAFA] truncate">
                      {pl.name}
                    </h4>
                    <p className="text-xs text-[#A1A1AA] truncate">
                      {pl.source === 'ytm' ? 'YouTube Music' : 'Local Library'} •{' '}
                      {pl.tracks.length} songs
                    </p>
                  </div>
                </button>
              ))}
            </section>
          )}
        </>
      )}
    </div>
  );
};

export const SearchView = React.memo(SearchViewInner);
