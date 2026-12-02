import React, { useEffect, useRef, useState } from 'react';
import { useVirtualizer } from '@tanstack/react-virtual';
import {
  ArrowUpDown,
  BadgeCheck,
  Clock,
  Download,
  Heart,
  Info,
  LayoutGrid,
  List,
  MoreHorizontal,
  Pencil,
  Play,
  Search,
  Shuffle,
  Trash2,
} from 'lucide-react';
import {
  InteractiveDropdown,
  type DropdownOption,
} from '../components/ui/InteractiveDropdown';
import { formatTimeSec } from '../lib/format';
import { cancelPrefetchTrack, schedulePrefetchTrack } from '../lib/tauri';
import type { DemoPlaylist, DemoTrack, DownloadQueueItem } from '../types/nocturne';
import { ArtworkImage } from '../components/ui/ArtworkImage';
import { DownloadQueuePanel } from '../components/ui/DownloadQueuePanel';
import { useI18n } from '../lib/i18n';

type SortKey = 'custom' | 'title' | 'duration';

const SORT_OPTIONS: DropdownOption<SortKey>[] = [
  { value: 'custom', label: 'Sort: Custom Order' },
  { value: 'title', label: 'Sort: Title (A–Z)' },
  { value: 'duration', label: 'Sort: Duration' },
];

export interface PlaylistDetailViewProps {
  playlist: DemoPlaylist;
  tracks: DemoTrack[];
  activeTrackId: string;
  isPlaying?: boolean;
  externalDownloadProgress?: { completed: number; total: number } | null;
  onPlayTrack: (track: DemoTrack) => void;
  onPlayAll: (tracks: DemoTrack[]) => void;
  onShufflePlay: (tracks: DemoTrack[]) => void;
  onToggleLike: (videoId: string) => void;
  onDownloadAll: (tracks: DemoTrack[]) => void | Promise<void>;
  onRenamePlaylist: (id: string, newName: string) => void;
  onDeletePlaylist: (id: string) => void;
  onRemoveTrack?: (playlistId: string, videoId: string) => void;
  onInspectTrack?: (track: DemoTrack) => void;
  onTrackContextMenu?: (e: React.MouseEvent, track: DemoTrack) => void;
  downloadQueue?: DownloadQueueItem[];
  onPauseDownload?: (videoId: string) => void;
  onResumeDownload?: (videoId: string) => void;
  onRetryDownload?: (videoId: string) => void;
  onCancelDownload?: (videoId: string) => void;
  onClearFinishedDownloads?: () => void;
}

const PlaylistDetailViewInner: React.FC<PlaylistDetailViewProps> = ({
  playlist,
  tracks,
  activeTrackId,
  isPlaying = true,
  externalDownloadProgress = null,
  onPlayTrack,
  onPlayAll,
  onShufflePlay,
  onToggleLike,
  onDownloadAll,
  onRenamePlaylist,
  onDeletePlaylist,
  onRemoveTrack,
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
  const [filterText, setFilterText] = useState('');
  const [sortKey, setSortKey] = useState<SortKey>('custom');
  const [layoutMode, setLayoutMode] = useState<'list' | 'grid'>('list');
  const [editingName, setEditingName] = useState(false);
  const [draftName, setDraftName] = useState(playlist.name);
  const [menuOpen, setMenuOpen] = useState(false);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const [downloadProgress, setDownloadProgress] = useState<number | null>(null);

  useEffect(() => {
    setDraftName(playlist.name);
    setEditingName(false);
    setMenuOpen(false);
    setConfirmDelete(false);
    setDownloadProgress(null);
  }, [playlist.id, playlist.name]);

  useEffect(() => {
    if (!menuOpen) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        setMenuOpen(false);
        setConfirmDelete(false);
      }
    };
    const onPointerDown = (e: MouseEvent) => {
      const target = e.target as HTMLElement | null;
      if (!target?.closest('[data-playlist-menu]')) {
        setMenuOpen(false);
        setConfirmDelete(false);
      }
    };
    window.addEventListener('keydown', onKeyDown);
    document.addEventListener('mousedown', onPointerDown);
    return () => {
      window.removeEventListener('keydown', onKeyDown);
      document.removeEventListener('mousedown', onPointerDown);
    };
  }, [menuOpen]);

  const filtered = tracks
    .filter(
      (t) =>
        t.title.toLowerCase().includes(filterText.trim().toLowerCase()) ||
        t.artist.toLowerCase().includes(filterText.trim().toLowerCase()) ||
        t.album.toLowerCase().includes(filterText.trim().toLowerCase()),
    )
    .sort((a, b) => {
      if (sortKey === 'title') return a.title.localeCompare(b.title);
      if (sortKey === 'duration') return a.duration_sec - b.duration_sec;
      return 0;
    });

  const totalSec = tracks.reduce((sum, t) => sum + t.duration_sec, 0);
  const listParentRef = useRef<HTMLDivElement | null>(null);
  const renameInputRef = useRef<HTMLInputElement | null>(null);
  useEffect(() => {
    if (editingName) {
      renameInputRef.current?.focus();
    }
  }, [editingName]);
  const shouldVirtualize = filtered.length > 60;
  // oxlint-disable-next-line react-hooks/incompatible-library -- TanStack Virtual useVirtualizer returns unmemoizable helper functions
  const rowVirtualizer = useVirtualizer({
    count: shouldVirtualize ? filtered.length : 0,
    getScrollElement: () => listParentRef.current,
    estimateSize: () => 52,
    overscan: 8,
  });
  const totalMins = Math.round(totalSec / 60);
  const durationLabel =
    totalMins >= 60
      ? `${Math.floor(totalMins / 60)} hr ${totalMins % 60} min`
      : `${totalMins} min`;

  const handleDownloadPlaylist = async () => {
    setDownloadProgress(5);
    try {
      await onDownloadAll(tracks);
      setDownloadProgress(100);
    } catch {
      setDownloadProgress(null);
    }
  };

  const effectiveProgress =
    externalDownloadProgress && externalDownloadProgress.total > 0
      ? Math.round((externalDownloadProgress.completed / externalDownloadProgress.total) * 100)
      : downloadProgress;

  return (
    <div className="flex flex-col w-full">
      {/* Playlist Hero Section */}
      <section className="flex flex-col sm:flex-row sm:items-center gap-6 mb-7 group">
        <div className="relative w-44 h-44 rounded-xl overflow-hidden shrink-0 bg-[#18181B] border border-[#27272A] shadow-xl">
          <img
            src={playlist.cover_url}
            alt={playlist.name}
            className="cover-zoom w-full h-full aspect-square object-cover"
          />
        </div>

        <div className="flex flex-col justify-center min-w-0 flex-1">
          <span className="text-xs font-medium text-[#A1A1AA] mb-1.5 whitespace-nowrap">
            {playlist.source === 'smart'
              ? 'Smart Mix • Auto-updated'
              : playlist.source === 'ytm'
                ? 'YouTube Music Playlist'
                : 'Local Playlist'}
          </span>

          {editingName ? (
            <form
              onSubmit={(e) => {
                e.preventDefault();
                if (draftName.trim()) {
                  onRenamePlaylist(playlist.id, draftName.trim());
                }
                setEditingName(false);
              }}
              className="flex items-center gap-2 mb-1"
            >
              <input
                ref={renameInputRef}
                id="playlist-rename-input"
                name="playlistName"
                type="text"
                aria-label="Playlist name"
                value={draftName}
                onChange={(e) => setDraftName(e.target.value)}
                className="bg-[var(--bg-elevated)] border border-[var(--border-subtle)] focus:border-[var(--accent-coral)] rounded-lg px-3 py-1 text-2xl font-bold text-[var(--text-primary)] outline-none transition-colors"
              />
              <button
                type="submit"
                className="px-3 py-1.5 rounded-lg bg-white text-black text-xs font-semibold whitespace-nowrap"
              >
                Save
              </button>
              <button
                type="button"
                onClick={() => setEditingName(false)}
                className="px-3 py-1.5 rounded-lg bg-[#222226] text-[#A1A1AA] text-xs font-medium whitespace-nowrap"
              >
                Cancel
              </button>
            </form>
          ) : (
            <h1 className="text-4xl font-semibold text-[#EDEDED] tracking-tight truncate">
              {playlist.name}
            </h1>
          )}

          <p className="text-sm text-[#A1A1A6] mt-1.5 line-clamp-1">
            {playlist.description}
          </p>

          <div className="flex items-center gap-2 mt-2 text-xs text-[#EDEDED] flex-wrap">
            <span className="font-medium">Nocturne</span>
            <span className="text-[#85858B]">•</span>
            <span className="text-[var(--accent-coral)] font-medium inline-flex items-center gap-1 whitespace-nowrap">
              <BadgeCheck className="w-3.5 h-3.5" />
              {playlist.source === 'smart'
                ? 'Smart Mix'
                : playlist.source === 'ytm'
                  ? 'YouTube Music'
                  : 'Local Library'}
            </span>
            <span className="text-[#85858B]">•</span>
            <span className="whitespace-nowrap">{tracks.length} songs</span>
            <span className="text-[#85858B]">•</span>
            <span className="text-[#A1A1A6] tabular-nums whitespace-nowrap">
              {durationLabel}
            </span>
          </div>

          <div className="flex items-center gap-3 mt-4 flex-wrap relative">
            <button
              type="button"
              onClick={() => onPlayAll(tracks)}
              className="tactile-press h-9 bg-[#EDEDED] hover:bg-white text-[#0F0F10] px-4 rounded-lg font-medium text-sm inline-flex items-center gap-2 transition-colors whitespace-nowrap"
            >
              <Play className="w-4 h-4 fill-current" />
              <span>Play All</span>
            </button>

            <button
              type="button"
              onClick={() => onShufflePlay(tracks)}
              className="tactile-press h-9 bg-[#19191B] border border-white/[0.07] hover:bg-[#232325] text-[#EDEDED] px-4 rounded-lg font-medium text-sm inline-flex items-center gap-2 transition-colors whitespace-nowrap"
            >
              <Shuffle className="w-4 h-4 text-[#A1A1A6]" />
              <span>{t('playlist.shuffle')}</span>
            </button>

            <button
              type="button"
              onClick={() => void handleDownloadPlaylist()}
              title="Download all for offline playback"
              className="h-9 px-3.5 rounded-lg bg-[#19191B] border border-white/[0.07] hover:bg-[#232325] flex items-center gap-1.5 text-xs font-medium text-[#EDEDED] transition-colors whitespace-nowrap"
            >
              <Download
                className={`w-4 h-4 ${
                  effectiveProgress !== null ? 'text-emerald-400' : 'text-[#A1A1A6]'
                }`}
              />
              <span className="tabular-nums">
                {effectiveProgress === null
                  ? 'Download'
                  : effectiveProgress < 100
                    ? `Downloading ${effectiveProgress}%`
                    : 'Downloaded'}
              </span>
            </button>

            {/* Overflow menu for destructive/secondary playlist actions */}
            {playlist.source !== 'smart' && (
            <div className="relative" data-playlist-menu>
              <button
                type="button"
                onClick={() => {
                  setMenuOpen((o) => !o);
                  setConfirmDelete(false);
                }}
                aria-label="Playlist options"
                title="Playlist options"
                className="w-9 h-9 rounded-lg bg-[var(--bg-surface)] border border-[var(--border-subtle)] hover:bg-[var(--bg-elevated)] flex items-center justify-center text-[var(--text-secondary)] hover:text-[var(--text-primary)] transition-colors"
              >
                <MoreHorizontal className="w-4 h-4" />
              </button>

              {menuOpen && (
                <div className="absolute left-0 mt-1.5 w-48 rounded-xl bg-[var(--bg-surface)] border border-[var(--border-subtle)] p-1.5 shadow-2xl z-30">
                  <button
                    type="button"
                    onClick={() => {
                      setDraftName(playlist.name);
                      setEditingName(true);
                      setMenuOpen(false);
                    }}
                    className="w-full flex items-center gap-2.5 px-3 py-2 rounded-lg text-xs text-[var(--text-primary)] hover:bg-[var(--bg-elevated)] text-left"
                  >
                    <Pencil className="w-3.5 h-3.5 text-[var(--text-secondary)]" />
                    <span>Rename playlist</span>
                  </button>
                  {!confirmDelete ? (
                    <button
                      type="button"
                      onClick={() => setConfirmDelete(true)}
                      className="w-full flex items-center gap-2.5 px-3 py-2 rounded-lg text-xs text-[var(--accent-coral-text)] hover:bg-[var(--bg-elevated)] text-left"
                    >
                      <Trash2 className="w-3.5 h-3.5" />
                      <span>Delete playlist</span>
                    </button>
                  ) : (
                    <div className="p-2 mt-1 rounded-lg bg-[var(--bg-canvas)] border border-[var(--border-subtle)] flex flex-col gap-1.5">
                      <span className="text-[11px] text-[var(--text-primary)] font-medium">
                        Delete &ldquo;{playlist.name}&rdquo;?
                      </span>
                      <div className="flex items-center gap-1.5">
                        <button
                          type="button"
                          onClick={() => {
                            setMenuOpen(false);
                            onDeletePlaylist(playlist.id);
                          }}
                          className="flex-1 py-1 rounded bg-[var(--accent-coral-fill)] text-white text-[11px] font-semibold"
                        >
                          Confirm
                        </button>
                        <button
                          type="button"
                          onClick={() => setConfirmDelete(false)}
                          className="flex-1 py-1 rounded bg-[var(--bg-elevated)] text-[var(--text-secondary)] text-[11px]"
                        >
                          Cancel
                        </button>
                      </div>
                    </div>
                  )}
                </div>
              )}
            </div>
            )}
          </div>
        </div>
      </section>

      {/* Filter & Layout Toolbar */}
      {downloadQueue.length > 0 &&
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

      <div className="flex flex-wrap items-center justify-between gap-3 py-2.5 mb-3 bg-[var(--bg-surface)] border border-[var(--border-subtle)] rounded-xl px-3">
        <div className="flex-1 min-w-[160px] max-w-60 bg-[var(--bg-elevated)] rounded-lg px-3 py-1.5 flex items-center gap-2">
          <Search className="w-4 h-4 text-[#8E8E98] shrink-0" />
          <input
            id="playlist-track-filter"
            name="playlistTrackFilter"
            type="text"
            aria-label={t('playlist.filterPlaceholder')}
            value={filterText}
            onChange={(e) => setFilterText(e.target.value)}
            placeholder={t('playlist.filterPlaceholder')}
            className="bg-transparent border-none outline-none text-xs text-[#FAFAFA] placeholder-[#8E8E98] w-full p-0 focus:ring-0"
          />
        </div>

        <div className="flex items-center gap-3">
          <div className="w-48">
            <InteractiveDropdown
              ariaLabel="Sort playlist tracks"
              size="sm"
              align="right"
              value={sortKey}
              options={SORT_OPTIONS}
              prefixIcon={<ArrowUpDown className="w-3.5 h-3.5" />}
              onChange={setSortKey}
            />
          </div>

          <div className="flex items-center gap-1 bg-[#121212] border border-[#27272A] p-1 rounded-lg">
            <button
              type="button"
              onClick={() => setLayoutMode('list')}
              aria-label="List view"
              className={`w-7 h-7 flex items-center justify-center rounded transition-colors ${
                layoutMode === 'list' ? 'bg-[#27272A] text-white' : 'text-[#8E8E98] hover:text-white'
              }`}
            >
              <List className="w-4 h-4" />
            </button>
            <button
              type="button"
              onClick={() => setLayoutMode('grid')}
              aria-label="Grid view"
              className={`w-7 h-7 flex items-center justify-center rounded transition-colors ${
                layoutMode === 'grid'
                  ? 'bg-[var(--bg-active-row)] text-[var(--text-primary)]'
                  : 'text-[var(--text-muted)] hover:text-[var(--text-primary)]'
              }`}
            >
              <LayoutGrid className="w-4 h-4" />
            </button>
          </div>
        </div>
      </div>

      {filtered.length === 0 ? (
        <div className="rounded-2xl bg-[var(--bg-surface)] border border-[var(--border-subtle)] p-10 text-center flex flex-col items-center gap-3">
          <p className="text-sm font-medium text-[var(--text-primary)]">
            No matching tracks in this playlist
          </p>
          {filterText && (
            <button
              type="button"
              onClick={() => setFilterText('')}
              className="px-4 py-1.5 rounded-full bg-white text-black text-xs font-semibold hover:bg-[#E4E4E7] whitespace-nowrap"
            >
              Clear filter
            </button>
          )}
        </div>
      ) : layoutMode === 'grid' ? (
        <div className="grid grid-cols-2 md:grid-cols-4 gap-4">
          {filtered.map((track) => (
            <button
              key={track.video_id}
              type="button"
              onClick={() => onPlayTrack(track)}
              className="text-left bg-[var(--bg-surface)] border border-[var(--border-subtle)] rounded-xl p-3 hover:bg-[var(--bg-elevated)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent-coral)]/60 cursor-pointer"
            >
              <ArtworkImage
                src={track.thumbnail_url}
                alt={track.title}
                className="w-full aspect-square object-cover rounded-lg mb-2.5"
              />
              <p className="text-sm font-medium text-[var(--text-primary)] truncate">{track.title}</p>
              <p className="text-xs text-[var(--text-secondary)] truncate">{track.artist}</p>
            </button>
          ))}
        </div>
      ) : (
        (() => {
          const renderTrackRow = (
            track: DemoTrack,
            idx: number,
            virtualStyle?: React.CSSProperties,
          ) => {
            const isActive = track.video_id === activeTrackId;
            return (
              <div
                key={track.video_id}
                style={virtualStyle}
                onMouseEnter={() => schedulePrefetchTrack(track.video_id)}
                onMouseLeave={cancelPrefetchTrack}
                onContextMenu={(e) => {
                  if (onTrackContextMenu) {
                    e.preventDefault();
                    onTrackContextMenu(e, track);
                  }
                }}
                className={`track-row-perf h-13 rounded-lg transition-colors px-3 flex items-center group ${
                  isActive
                    ? 'bg-[var(--bg-active-row)] shadow-[inset_0_1px_0_rgba(255,255,255,0.06)]'
                    : 'hover:bg-[var(--bg-elevated)]/60'
                }`}
              >
                <div className="w-10 flex items-center justify-center shrink-0">
                  <button
                    type="button"
                    onClick={() => onPlayTrack(track)}
                    aria-label={`Play ${track.title}`}
                    className="p-1.5 rounded-md focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent-coral-text)]"
                  >
                    {isActive ? (
                      <div
                        className="flex items-end gap-0.5 h-3.5 w-3.5"
                        aria-label={isPlaying ? 'Playing' : 'Paused'}
                      >
                        <span
                          className={`w-1 bg-[var(--accent-coral)] rounded-full ${isPlaying ? 'h-full animate-eq-1' : 'h-1.5 opacity-60'}`}
                        />
                        <span
                          className={`w-1 bg-[var(--accent-coral)] rounded-full ${isPlaying ? 'h-full animate-eq-2' : 'h-1.5 opacity-60'}`}
                        />
                        <span
                          className={`w-1 bg-[var(--accent-coral)] rounded-full ${isPlaying ? 'h-full animate-eq-3' : 'h-1.5 opacity-60'}`}
                        />
                      </div>
                    ) : (
                      <>
                        <span className="text-xs text-[var(--text-muted)] tabular-nums group-hover:hidden">
                          {idx + 1}
                        </span>
                        <Play className="w-4 h-4 text-white fill-current hidden group-hover:block" />
                      </>
                    )}
                  </button>
                </div>

                <div className="flex-1 flex items-center gap-3 px-3 min-w-0">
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
                      className="w-9 h-9 rounded-md aspect-square object-cover"
                    />
                  </button>
                  <button
                    type="button"
                    onClick={() => onPlayTrack(track)}
                    className="flex flex-col min-w-0 text-left focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent-coral-text)] rounded"
                  >
                    <span
                      className={`text-sm font-medium truncate ${
                        isActive ? 'text-[var(--accent-coral-text)]' : 'text-[var(--text-primary)]'
                      }`}
                    >
                      {track.title}
                    </span>
                    <span className="text-xs text-[var(--text-secondary)] truncate">
                      {track.artist}
                    </span>
                  </button>
                </div>

                <div className="hidden md:block w-52 px-3 truncate text-sm text-[var(--text-secondary)]">
                  {track.album}
                </div>

                <div className="hidden lg:block w-36 px-3 whitespace-nowrap text-xs text-[var(--text-muted)]">
                  {track.date_added}
                </div>

                <div className="w-20 flex items-center justify-center gap-1 shrink-0">
                  <button
                    type="button"
                    onClick={() => onToggleLike(track.video_id)}
                    aria-label={`Like ${track.title}`}
                    className={`tactile-press p-1.5 rounded transition-colors ${
                      track.liked
                        ? 'text-[var(--accent-coral-text)]'
                        : 'text-[var(--text-muted)] hover:text-white opacity-60 group-hover:opacity-100 group-focus-within:opacity-100 focus:opacity-100'
                    }`}
                  >
                    <Heart
                      className={`w-4 h-4 ${track.liked ? 'fill-[var(--accent-coral)] animate-like-pop' : ''}`}
                    />
                  </button>
                  {onInspectTrack && (
                    <button
                      type="button"
                      onClick={() => onInspectTrack(track)}
                      aria-label={`Details for ${track.title}`}
                      title="Track details"
                      className="tactile-press p-1.5 rounded text-[var(--text-muted)] hover:text-white opacity-60 group-hover:opacity-100 group-focus-within:opacity-100 focus:opacity-100 transition-colors"
                    >
                      <Info className="w-4 h-4" />
                    </button>
                  )}
                  {onRemoveTrack && playlist.source !== 'smart' && (
                    <button
                      type="button"
                      onClick={() => onRemoveTrack(playlist.id, track.video_id)}
                      aria-label={`Remove ${track.title} from playlist`}
                      title="Remove from playlist"
                      className="tactile-press p-1.5 rounded text-[var(--text-muted)] hover:text-[var(--accent-coral-text)] opacity-60 group-hover:opacity-100 group-focus-within:opacity-100 focus:opacity-100 transition-colors"
                    >
                      <Trash2 className="w-4 h-4" />
                    </button>
                  )}
                </div>

                <div
                  className={`w-16 text-right pr-2 text-xs font-mono tabular-nums ${
                    isActive ? 'text-[var(--accent-coral-text)] font-medium' : 'text-[var(--text-muted)]'
                  }`}
                >
                  {formatTimeSec(track.duration_sec)}
                </div>
              </div>
            );
          };

          return (
            <div className="flex flex-col w-full">
              <div className="flex items-center text-xs font-medium text-[var(--text-muted)] px-3 pb-2 border-b border-[var(--border-subtle)] select-none">
                <div className="w-10 text-center">#</div>
                <div className="flex-1 px-3 whitespace-nowrap">Title</div>
                <div className="hidden md:block w-52 px-3 whitespace-nowrap">Album</div>
                <div className="hidden lg:block w-36 px-3 whitespace-nowrap">Date added</div>
                <div className="w-20 text-center" />
                <div
                  className="w-16 text-right flex items-center justify-end pr-2"
                  title="Duration"
                  aria-label="Duration"
                >
                  <Clock className="w-4 h-4" />
                </div>
              </div>

              <div
                ref={listParentRef}
                className={
                  shouldVirtualize
                    ? 'mt-1 max-h-[62vh] overflow-y-auto relative'
                    : 'flex flex-col gap-0.5 mt-1'
                }
              >
                {shouldVirtualize ? (
                  <div
                    style={{
                      height: `${rowVirtualizer.getTotalSize()}px`,
                      width: '100%',
                      position: 'relative',
                    }}
                  >
                    {rowVirtualizer.getVirtualItems().map((virtualRow) => {
                      const idx = virtualRow.index;
                      const track = filtered[idx];
                      return renderTrackRow(track, idx, {
                        position: 'absolute',
                        top: 0,
                        left: 0,
                        width: '100%',
                        transform: `translateY(${virtualRow.start}px)`,
                      });
                    })}
                  </div>
                ) : (
                  filtered.map((track, idx) => renderTrackRow(track, idx))
                )}
              </div>
            </div>
          );
        })()
      )}
    </div>
  );
};

export const PlaylistDetailView = React.memo(PlaylistDetailViewInner);
