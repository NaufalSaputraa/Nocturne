import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import type {
  AudioDeviceInfo,
  DownloadProgressPayload,
  EngineDiagnostics,
  ErrorDiagnosis,
  LocalBackupPayload,
  LyricsPayload,
  OfflineTrackEntry,
  PersistedSettings,
  PlaybackSession,
  PlaybackSyncPayload,
  PlaylistSummary,
  SearchResult,
  SkipSegment,
  SpotifyImportResult,
  StorageStats,
  SyncStatusPayload,
  TrackMetadata,
  YtmAccountStatus,
} from '../types/nocturne';

export function isTauriRuntime(): boolean {
  return (
    typeof window !== 'undefined' &&
    '__TAURI_INTERNALS__' in (window as unknown as Record<string, unknown>)
  );
}

async function safeInvoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T | null> {
  if (!isTauriRuntime()) {
    return null;
  }
  return invoke<T>(cmd, args);
}

export const tauriApi = {
  searchCatalog: (query: string) =>
    safeInvoke<SearchResult>('search_catalog', { query }),
  getHomeFeed: () => safeInvoke<TrackMetadata[]>('get_home_feed'),
  getTrendingFeed: () => safeInvoke<TrackMetadata[]>('get_trending_feed'),
  getExploreFeed: () => safeInvoke<TrackMetadata[]>('get_explore_feed'),
  getArtistTracks: (artistId: string) =>
    safeInvoke<TrackMetadata[]>('get_artist_tracks', { artistId }),
  getAlbumTracks: (albumId: string) =>
    safeInvoke<TrackMetadata[]>('get_album_tracks', { albumId }),
  prefetchTrack: (videoId: string) =>
    safeInvoke<void>('prefetch_track', { videoId }),
  playTrack: (track: TrackMetadata) => safeInvoke<void>('play_track', { track }),
  togglePlayback: () => safeInvoke<void>('toggle_playback'),
  seekTo: (positionMs: number) => safeInvoke<void>('seek_to', { positionMs }),
  setVolume: (volume: number) => safeInvoke<void>('set_volume', { volume }),
  setQueue: (queue: TrackMetadata[], currentIndex: number) =>
    safeInvoke<void>('set_queue', { queue, currentIndex }),
  nextTrack: () => safeInvoke<void>('next_track'),
  prevTrack: () => safeInvoke<void>('prev_track'),
  setShuffle: (enabled: boolean) => safeInvoke<void>('set_shuffle', { enabled }),
  setRepeatMode: (mode: string) => safeInvoke<void>('set_repeat_mode', { mode }),
  setAutoplay: (enabled: boolean) => safeInvoke<void>('set_autoplay', { enabled }),
  setNormalization: (enabled: boolean) =>
    safeInvoke<void>('set_normalization', { enabled }),
  setCrossfadeMs: (crossfadeMs: number) =>
    safeInvoke<void>('set_crossfade_ms', { crossfadeMs }),
  setAudioQuality: (quality: string) =>
    safeInvoke<void>('set_audio_quality', { quality }),
  getSettings: () => safeInvoke<PersistedSettings>('get_settings'),
  saveSettings: (settings: PersistedSettings) =>
    safeInvoke<void>('save_settings', { settings }),
  getStorageStats: () => safeInvoke<StorageStats>('get_storage_stats'),
  getEngineDiagnostics: () => safeInvoke<EngineDiagnostics>('get_engine_diagnostics'),
  getYtmAccountStatus: () => safeInvoke<YtmAccountStatus>('get_ytm_account_status'),
  restoreSession: () => safeInvoke<PlaybackSession>('restore_session'),
  getSyncedLyrics: (
    videoId: string,
    title: string,
    artist: string,
    durationSec: number,
  ) =>
    safeInvoke<LyricsPayload>('get_synced_lyrics', {
      videoId,
      title,
      artist,
      durationSec,
    }),
  fetchLyricsFromSource: (
    videoId: string,
    title: string,
    artist: string,
    durationSec: number,
    source: string,
  ) =>
    safeInvoke<LyricsPayload>('fetch_lyrics_from_source', {
      videoId,
      title,
      artist,
      durationSec,
      source,
    }),
  setLyricOffset: (videoId: string, offsetMs: number) =>
    safeInvoke<void>('set_lyric_offset', { videoId, offsetMs }),
  downloadTrack: (track: TrackMetadata, quality: string) =>
    safeInvoke<OfflineTrackEntry>('download_track', { track, quality }),
  downloadPlaylist: (tracks: TrackMetadata[], quality: string) =>
    safeInvoke<OfflineTrackEntry[]>('download_playlist', { tracks, quality }),
  listOfflineTracks: () => safeInvoke<OfflineTrackEntry[]>('list_offline_tracks'),
  removeOfflineTrack: (videoId: string) =>
    safeInvoke<void>('remove_offline_track', { videoId }),
  pauseDownload: (videoId: string) =>
    safeInvoke<void>('pause_download', { videoId }),
  resumeDownload: (videoId: string) =>
    safeInvoke<OfflineTrackEntry>('resume_download', { videoId }),
  cancelDownload: (videoId: string) =>
    safeInvoke<void>('cancel_download', { videoId }),
  retryDownload: (videoId: string) =>
    safeInvoke<OfflineTrackEntry>('retry_download', { videoId }),
  listDownloadQueue: () =>
    safeInvoke<import('../types/nocturne').DownloadQueueItem[]>('list_download_queue'),
  clearFinishedDownloads: () => safeInvoke<void>('clear_finished_downloads'),
  clearLruCache: () => safeInvoke<number>('clear_lru_cache'),
  updateYtdlpBinary: () => safeInvoke<string>('update_ytdlp_binary'),
  setDiscordRpcEnabled: (enabled: boolean) =>
    safeInvoke<void>('set_discord_rpc_enabled', { enabled }),
  connectYtmAccount: (credential: string) =>
    safeInvoke<void>('connect_ytm_account', { credential }),
  loginYtmWebview: () => safeInvoke<YtmAccountStatus>('login_ytm_webview'),
  loginYtmSystemBrowser: () => safeInvoke<YtmAccountStatus>('login_ytm_system_browser'),
  selectYtmAccount: (accountIndex: number, pageId?: string | null) =>
    safeInvoke<YtmAccountStatus>('select_ytm_account', {
      accountIndex,
      pageId: pageId ?? null,
    }),
  disconnectYtmAccount: () => safeInvoke<void>('disconnect_ytm_account'),
  toggleLikeSong: (track: TrackMetadata, liked: boolean) =>
    safeInvoke<void>('toggle_like_song', { track, liked }),
  listLikedSongs: () => safeInvoke<TrackMetadata[]>('list_liked_songs'),
  listPlaylists: () => safeInvoke<PlaylistSummary[]>('list_playlists'),
  createPlaylist: (name: string, source: string) =>
    safeInvoke<PlaylistSummary>('create_playlist', { name, source }),
  renamePlaylist: (playlistId: number, newName: string) =>
    safeInvoke<void>('rename_playlist', { playlistId, newName }),
  deletePlaylist: (playlistId: number) =>
    safeInvoke<void>('delete_playlist', { playlistId }),
  addTrackToPlaylist: (playlistId: number, track: TrackMetadata) =>
    safeInvoke<void>('add_track_to_playlist', { playlistId, track }),
  removeTrackFromPlaylist: (playlistId: number, videoId: string) =>
    safeInvoke<void>('remove_track_from_playlist', { playlistId, videoId }),
  getPlaylistTracks: (playlistId: number) =>
    safeInvoke<TrackMetadata[]>('get_playlist_tracks', { playlistId }),
  listPlayHistory: () => safeInvoke<TrackMetadata[]>('list_play_history'),
  reconcileYtmSync: () => safeInvoke<void>('reconcile_ytm_sync'),
  translateLyrics: (lines: string[], targetLang: string) =>
    safeInvoke<string[]>('translate_lyrics', { lines, targetLang }),
  romanizeLyrics: (lines: string[]) =>
    safeInvoke<string[]>('romanize_lyrics', { lines }),
  getRecentLogs: (maxLines?: number) =>
    safeInvoke<string[]>('get_recent_logs', { maxLines }),
  diagnoseErrorMessage: (rawError: string) =>
    safeInvoke<ErrorDiagnosis>('diagnose_error_message', { rawError }),
  setPlaybackSpeed: (speed: number) =>
    safeInvoke<void>('set_playback_speed', { speed }),
  setEqualizer: (gainsDb: number[]) =>
    safeInvoke<void>('set_equalizer', { gainsDb }),
  getSponsorblockSegments: (videoId: string) =>
    safeInvoke<SkipSegment[]>('get_sponsorblock_segments', { videoId }),
  importSpotifyPlaylist: (url: string) =>
    safeInvoke<SpotifyImportResult>('import_spotify_playlist', { url }),
  setKeepAwakeEnabled: (enabled: boolean) =>
    safeInvoke<void>('set_keep_awake_enabled', { enabled }),
  openMiniPlayer: () => safeInvoke<void>('open_mini_player'),
  closeMiniPlayer: () => safeInvoke<void>('close_mini_player'),
  exportLocalBackup: () => safeInvoke<LocalBackupPayload>('export_local_backup'),
  importLocalBackup: (payload: LocalBackupPayload) =>
    safeInvoke<number>('import_local_backup', { payload }),
  listAudioDevices: () => safeInvoke<AudioDeviceInfo[]>('list_audio_devices'),
  setAudioDevice: (deviceName: string) =>
    safeInvoke<void>('set_audio_device', { deviceName }),
  getStreamTelemetry: (videoId: string) =>
    safeInvoke<import('../types/nocturne').StreamTelemetry>('get_stream_telemetry', {
      videoId,
    }),
  getListeningStats: (days: number) =>
    safeInvoke<import('../types/nocturne').ListeningStatsSummary>('get_listening_stats', {
      days,
    }),
  getListeningStreak: () =>
    safeInvoke<import('../types/nocturne').ListeningStreakSummary>('get_listening_streak'),
  getSmartPlaylists: () =>
    safeInvoke<import('../types/nocturne').SmartPlaylistSummary[]>('get_smart_playlists'),
  clearPlayHistory: () => safeInvoke<void>('clear_play_history'),
  checkTrackAiDisclosure: (videoId: string) =>
    safeInvoke<boolean>('check_track_ai_disclosure', { videoId }),
  scrobbleNowPlaying: (
    config: import('../types/nocturne').ScrobbleConfig,
    payload: import('../types/nocturne').ScrobblePayload,
  ) => safeInvoke<void>('scrobble_now_playing', { config, payload }),
  scrobbleTrack: (
    config: import('../types/nocturne').ScrobbleConfig,
    payload: import('../types/nocturne').ScrobblePayload,
  ) => safeInvoke<number>('scrobble_track', { config, payload }),
};

let hoverPrefetchTimer: ReturnType<typeof setTimeout> | null = null;
let lastPrefetchedId = '';

export function schedulePrefetchTrack(videoId: string): void {
  if (!videoId || videoId === lastPrefetchedId || !isTauriRuntime()) return;
  if (hoverPrefetchTimer) clearTimeout(hoverPrefetchTimer);
  hoverPrefetchTimer = setTimeout(() => {
    hoverPrefetchTimer = null;
    lastPrefetchedId = videoId;
    void tauriApi.prefetchTrack(videoId);
  }, 150);
}

export function cancelPrefetchTrack(): void {
  if (hoverPrefetchTimer) {
    clearTimeout(hoverPrefetchTimer);
    hoverPrefetchTimer = null;
  }
}

export async function subscribeTauriEvents(handlers: {
  onPlaybackSync?: (payload: PlaybackSyncPayload) => void;
  onTrackChanged?: (track: TrackMetadata | null) => void;
  onQueueUpdated?: (payload: { queue: TrackMetadata[]; current_index: number }) => void;
  onDownloadProgress?: (payload: DownloadProgressPayload) => void;
  onSyncStatus?: (payload: SyncStatusPayload) => void;
}): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    return () => {};
  }

  const unlisteners: UnlistenFn[] = [];
  if (handlers.onPlaybackSync) {
    unlisteners.push(
      await listen<PlaybackSyncPayload>('playback-sync', (e) =>
        handlers.onPlaybackSync?.(e.payload),
      ),
    );
  }
  if (handlers.onTrackChanged) {
    unlisteners.push(
      await listen<TrackMetadata | null>('track-changed', (e) =>
        handlers.onTrackChanged?.(e.payload),
      ),
    );
  }
  if (handlers.onQueueUpdated) {
    unlisteners.push(
      await listen<{ queue: TrackMetadata[]; current_index: number }>(
        'queue-updated',
        (e) => handlers.onQueueUpdated?.(e.payload),
      ),
    );
  }
  if (handlers.onDownloadProgress) {
    unlisteners.push(
      await listen<DownloadProgressPayload>('download-progress', (e) =>
        handlers.onDownloadProgress?.(e.payload),
      ),
    );
  }
  if (handlers.onSyncStatus) {
    unlisteners.push(
      await listen<SyncStatusPayload>('sync-status', (e) =>
        handlers.onSyncStatus?.(e.payload),
      ),
    );
  }

  return () => {
    for (const unlisten of unlisteners) {
      unlisten();
    }
  };
}
