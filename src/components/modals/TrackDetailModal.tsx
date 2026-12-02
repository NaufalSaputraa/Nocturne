import React, { useRef, useState } from 'react';
import {
  Activity,
  Check,
  Clock,
  Disc3,
  Download,
  ExternalLink,
  Heart,
  ListPlus,
  Mic2,
  Play,
  X,
} from 'lucide-react';
import { useModalFocusTrap } from '../../hooks/useModalFocusTrap';
import { formatTimeSec } from '../../lib/format';
import { isTauriRuntime, tauriApi } from '../../lib/tauri';
import type { DemoPlaylist, DemoTrack, StreamTelemetry } from '../../types/nocturne';
import { ArtworkImage } from '../ui/ArtworkImage';
import { InteractiveDropdown } from '../ui/InteractiveDropdown';

export interface TrackDetailModalProps {
  track: DemoTrack | null;
  playlists?: DemoPlaylist[];
  onClose: () => void;
  onPlayTrack: (track: DemoTrack) => void;
  onAddToQueue: (track: DemoTrack) => void;
  onAddToPlaylist?: (playlistId: string, track: DemoTrack) => void;
  onToggleLike: (videoId: string) => void;
  onToggleOffline: (videoId: string) => void;
  onOpenLyrics: (track: DemoTrack) => void;
}

export const TrackDetailModal: React.FC<TrackDetailModalProps> = ({
  track,
  playlists = [],
  onClose,
  onPlayTrack,
  onAddToQueue,
  onAddToPlaylist,
  onToggleLike,
  onToggleOffline,
  onOpenLyrics,
}) => {
  const [selectedPlaylistId, setSelectedPlaylistId] = useState<string>(
    () => playlists[0]?.id ?? '',
  );
  const [addedFeedback, setAddedFeedback] = useState<string | null>(null);
  const [showNerds, setShowNerds] = useState(false);
  const [telemetry, setTelemetry] = useState<StreamTelemetry | null>(null);
  const [telemetryLoading, setTelemetryLoading] = useState(false);
  const dialogRef = useRef<HTMLDivElement>(null);

  const effectivePlaylistId = selectedPlaylistId || playlists[0]?.id || '';
  const [prevTrackId, setPrevTrackId] = useState(track?.video_id);
  if (prevTrackId !== track?.video_id) {
    setPrevTrackId(track?.video_id);
    setAddedFeedback(null);
  }

  const handleToggleNerds = async () => {
    const nextOpen = !showNerds;
    setShowNerds(nextOpen);
    if (!nextOpen || !track) return;
    if (!isTauriRuntime()) {
      setTelemetry({
        video_id: track.video_id,
        source_tier: track.offline ? 'disk_cache' : 'rustypipe_preview',
        codec: 'opus (251)',
        bitrate_kbps: 160,
        sample_rate_hz: 48000,
        itag: 251,
        content_length_bytes: (track.duration_sec || 180) * 20_000,
        duration_sec: track.duration_sec,
        stream_host: 'preview.googlevideo.com',
        memory_cached: false,
        disk_cached: Boolean(track.offline),
        primary_circuit_open: false,
        mpv_active: false,
      });
      return;
    }
    setTelemetryLoading(true);
    try {
      const data = await tauriApi.getStreamTelemetry(track.video_id);
      if (data) setTelemetry(data);
    } finally {
      setTelemetryLoading(false);
    }
  };

  useModalFocusTrap(Boolean(track), onClose, dialogRef);

  if (!track) return null;

  const ytmUrl = `https://music.youtube.com/watch?v=${encodeURIComponent(track.video_id)}`;

  return (
    <dialog
      open
      aria-modal="true"
      aria-label={`Track details for ${track.title}`}
      className="fixed inset-0 z-50 m-0 h-screen w-screen max-h-none max-w-none border-0 bg-transparent p-4 flex items-center justify-center"
    >
      <button
        type="button"
        aria-label="Close track details"
        tabIndex={-1}
        onClick={onClose}
        className="fixed inset-0 bg-black/70 backdrop-blur-sm cursor-default"
      />
      <div
        ref={dialogRef}
        className="relative z-10 w-full max-w-lg rounded-2xl bg-[var(--bg-surface)] border border-[var(--border-subtle)] shadow-2xl overflow-hidden flex flex-col"
      >
        <div className="flex items-center justify-between px-6 py-4 border-b border-[var(--border-subtle)]">
          <h2 className="text-sm font-semibold text-[var(--text-primary)] tracking-tight">
            Track Details
          </h2>
          <button
            type="button"
            onClick={onClose}
            aria-label="Close track details"
            className="p-1.5 rounded-lg text-[var(--text-muted)] hover:text-[var(--text-primary)] hover:bg-[var(--bg-elevated)] transition-colors"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        <div className="p-6 flex flex-col gap-5">
          <div className="flex items-start gap-4">
            <ArtworkImage
              src={track.thumbnail_url}
              alt={track.title}
              className="w-24 h-24 rounded-xl aspect-square object-cover shrink-0 border border-[var(--border-subtle)] bg-[var(--bg-elevated)]"
            />
            <div className="flex flex-col min-w-0 flex-1 gap-1">
              <h3 className="text-lg font-bold text-[var(--text-primary)] leading-snug break-words">
                {track.title}
              </h3>
              <p className="text-sm text-[var(--text-secondary)] truncate">{track.artist}</p>
              <div className="flex flex-wrap items-center gap-2 mt-2">
                <span className="inline-flex items-center gap-1 px-2.5 py-0.5 rounded-full bg-[var(--bg-elevated)] border border-[var(--border-subtle)] text-[11px] text-[var(--text-secondary)]">
                  <Clock className="w-3 h-3" />
                  <span className="font-mono tabular-nums">
                    {formatTimeSec(track.duration_sec)}
                  </span>
                </span>
                {track.offline && (
                  <span className="inline-flex items-center gap-1 px-2.5 py-0.5 rounded-full bg-emerald-500/15 border border-emerald-500/30 text-[11px] text-emerald-400">
                    <Check className="w-3 h-3" />
                    <span>Offline</span>
                  </span>
                )}
                {track.liked && (
                  <span className="inline-flex items-center gap-1 px-2.5 py-0.5 rounded-full bg-[var(--accent-coral)]/15 border border-[var(--accent-coral)]/30 text-[11px] text-[var(--accent-coral-text)]">
                    <Heart className="w-3 h-3 fill-[var(--accent-coral)]" />
                    <span>Liked</span>
                  </span>
                )}
              </div>
            </div>
          </div>

          <div className="rounded-xl bg-[var(--bg-canvas)] border border-[var(--border-subtle)] divide-y divide-[var(--border-subtle)]/60 text-xs">
            <div className="flex items-center justify-between px-4 py-2.5 gap-4">
              <span className="text-[#8E8E98] flex items-center gap-1.5">
                <Disc3 className="w-3.5 h-3.5" />
                Album
              </span>
              <span className="text-[#FAFAFA] font-medium truncate">
                {track.album || 'Single'}
              </span>
            </div>
            <div className="flex items-center justify-between px-4 py-2.5 gap-4">
              <span className="text-[#8E8E98]">Video ID</span>
              <code className="text-[#FAFAFA] font-mono bg-[#18181B] px-2 py-0.5 rounded border border-[#27272A]">
                {track.video_id}
              </code>
            </div>
            <div className="flex items-center justify-between px-4 py-2.5 gap-4">
              <span className="text-[#8E8E98]">Source</span>
              <a
                href={ytmUrl}
                target="_blank"
                rel="noreferrer"
                className="text-[var(--accent-coral)] hover:underline inline-flex items-center gap-1 font-medium"
              >
                <span>YouTube Music</span>
                <ExternalLink className="w-3 h-3" />
              </a>
            </div>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            <button
              type="button"
              onClick={() => {
                onPlayTrack(track);
                onClose();
              }}
              className="h-9 px-4 rounded-full bg-white text-black hover:bg-[#E4E4E7] flex items-center gap-2 text-xs font-semibold transition-colors whitespace-nowrap"
            >
              <Play className="w-3.5 h-3.5 fill-current" />
              <span>Play Now</span>
            </button>

            <button
              type="button"
              onClick={() => onAddToQueue(track)}
              className="h-9 px-3.5 rounded-full bg-[#222226] border border-[#27272A] hover:bg-[#27272A] flex items-center gap-1.5 text-xs font-medium text-[#FAFAFA] transition-colors whitespace-nowrap"
            >
              <ListPlus className="w-3.5 h-3.5" />
              <span>Add to Queue</span>
            </button>

            <button
              type="button"
              onClick={() => onToggleLike(track.video_id)}
              className={`h-9 px-3.5 rounded-full border flex items-center gap-1.5 text-xs font-medium transition-colors whitespace-nowrap ${
                track.liked
                  ? 'bg-[var(--accent-coral)]/15 border-[var(--accent-coral)]/40 text-[var(--accent-coral)]'
                  : 'bg-[#222226] border-[#27272A] text-[#FAFAFA] hover:bg-[#27272A]'
              }`}
            >
              <Heart className={`w-3.5 h-3.5 ${track.liked ? 'fill-[var(--accent-coral)]' : ''}`} />
              <span>{track.liked ? 'Liked' : 'Like'}</span>
            </button>

            <button
              type="button"
              onClick={() => onToggleOffline(track.video_id)}
              className={`h-9 px-3.5 rounded-full border flex items-center gap-1.5 text-xs font-medium transition-colors whitespace-nowrap ${
                track.offline
                  ? 'bg-emerald-500/15 border-emerald-500/40 text-emerald-400'
                  : 'bg-[#222226] border-[#27272A] text-[#FAFAFA] hover:bg-[#27272A]'
              }`}
            >
              <Download className="w-3.5 h-3.5" />
              <span>{track.offline ? 'Offline Saved' : 'Download'}</span>
            </button>

            <button
              type="button"
              onClick={() => {
                onOpenLyrics(track);
                onClose();
              }}
              className="h-9 px-3.5 rounded-full bg-[#222226] border border-[#27272A] hover:bg-[#27272A] flex items-center gap-1.5 text-xs font-medium text-[#FAFAFA] transition-colors whitespace-nowrap"
            >
              <Mic2 className="w-3.5 h-3.5" />
              <span>Lyrics</span>
            </button>
          </div>

          {onAddToPlaylist && playlists.length > 0 && (
            <div className="pt-3 border-t border-[#27272A]/80 flex items-center gap-2">
              <div className="flex-1 min-w-0">
                <InteractiveDropdown
                  size="sm"
                  ariaLabel="Target playlist"
                  value={effectivePlaylistId}
                  options={playlists.map((p) => ({
                    value: p.id,
                    label: p.name,
                    badge: p.source === 'ytm' ? 'YTM' : 'Local',
                  }))}
                  onChange={(val) => {
                    setSelectedPlaylistId(val);
                    setAddedFeedback(null);
                  }}
                />
              </div>
              <button
                type="button"
                onClick={() => {
                  const pid = effectivePlaylistId;
                  onAddToPlaylist(pid, track);
                  const targetName = playlists.find((p) => p.id === pid)?.name ?? 'playlist';
                  setAddedFeedback(`Added to ${targetName}`);
                }}
                className="h-8 px-3.5 rounded-lg bg-[#222226] border border-[#27272A] hover:bg-[#27272A] text-xs font-medium text-[#FAFAFA] inline-flex items-center gap-1.5 whitespace-nowrap shrink-0"
              >
                <ListPlus className="w-3.5 h-3.5 text-[var(--accent-coral)]" />
                <span>{addedFeedback ? 'Added' : 'Add to Playlist'}</span>
              </button>
            </div>
          )}
          {addedFeedback && (
            <p className="text-[11px] text-emerald-400">{addedFeedback}</p>
          )}

          <div className="pt-2 border-t border-[var(--border-subtle)] flex flex-col gap-2">
            <button
              type="button"
              onClick={() => void handleToggleNerds()}
              className="self-start inline-flex items-center gap-1.5 text-xs font-medium text-[var(--text-secondary)] hover:text-[var(--text-primary)] transition-colors"
            >
              <Activity className="w-3.5 h-3.5 text-[var(--accent-coral-text)]" />
              <span>{showNerds ? 'Hide Stats for Nerds' : 'Stats for Nerds'}</span>
            </button>

            {showNerds && (
              <div className="p-3 rounded-xl bg-[var(--bg-canvas)] border border-[var(--border-subtle)] text-[11px] font-mono text-[var(--text-secondary)] grid grid-cols-2 gap-x-4 gap-y-1.5">
                {telemetryLoading || !telemetry ? (
                  <span className="col-span-2 text-[#8E8E98]">Inspecting active stream...</span>
                ) : (
                  <>
                    <div>
                      <span className="text-[#8E8E98]">ID: </span>
                      <span>{telemetry.video_id}</span>
                    </div>
                    <div>
                      <span className="text-[#8E8E98]">Source: </span>
                      <span>{telemetry.source_tier}</span>
                    </div>
                    <div>
                      <span className="text-[#8E8E98]">Codec: </span>
                      <span>
                        {telemetry.codec}
                        {telemetry.itag ? ` • itag ${telemetry.itag}` : ''}
                      </span>
                    </div>
                    <div>
                      <span className="text-[#8E8E98]">Rate: </span>
                      <span>
                        {telemetry.bitrate_kbps > 0 ? `${telemetry.bitrate_kbps} kbps` : 'variable'}{' '}
                        • {(telemetry.sample_rate_hz / 1000).toFixed(1)} kHz
                      </span>
                    </div>
                    <div>
                      <span className="text-[#8E8E98]">Size: </span>
                      <span>
                        {telemetry.content_length_bytes
                          ? `${(telemetry.content_length_bytes / (1024 * 1024)).toFixed(2)} MB`
                          : 'streaming'}
                      </span>
                    </div>
                    <div>
                      <span className="text-[#8E8E98]">Cache: </span>
                      <span>
                        {telemetry.memory_cached ? 'RAM' : 'MISS'} /{' '}
                        {telemetry.disk_cached ? 'Disk' : 'No-Disk'}
                      </span>
                    </div>
                    <div>
                      <span className="text-[#8E8E98]">Pipeline: </span>
                      <span>
                        {telemetry.mpv_active ? 'libmpv' : 'WebAudio'} •{' '}
                        {telemetry.primary_circuit_open ? 'yt-dlp failover' : 'rustypipe ok'}
                      </span>
                    </div>
                    <div className="truncate" title={telemetry.stream_host ?? ''}>
                      <span className="text-[#8E8E98]">Host: </span>
                      <span>{telemetry.stream_host ?? 'local / n/a'}</span>
                    </div>
                  </>
                )}
              </div>
            )}
          </div>
        </div>
      </div>
    </dialog>
  );
};
