export interface TrackMetadata {
  video_id: string;
  title: string;
  artist: string;
  album: string | null;
  duration_sec: number;
  thumbnail_url: string;
}

export interface PlaybackSyncPayload {
  position_ms: number;
  duration_ms: number;
  is_playing: boolean;
  is_buffering: boolean;
  server_ts_ms: number;
}

export interface PlaybackSession {
  current_track: TrackMetadata | null;
  position_ms: number;
  queue: TrackMetadata[];
  shuffle: boolean;
  repeat_mode: 'off' | 'all' | 'one' | string;
  autoplay_enabled: boolean;
  volume: number;
}

export interface LyricWord {
  start_time_ms: number;
  end_time_ms: number;
  text: string;
}

export interface LyricLine {
  start_time_ms: number;
  end_time_ms: number;
  text: string;
  words?: LyricWord[];
  voice?: 'lead' | 'counter' | string;
  bg_text?: string;
  bg_words?: LyricWord[];
}

export interface PersistedSettings {
  audio_quality: string;
  normalize_volume: boolean;
  crossfade_sec: number;
  lru_cache_path: string;
  lru_limit_gb: number;
  offline_downloads_path: string;
  discord_rpc_enabled: boolean;
  prefer_ytdlp: boolean;
  close_to_tray: boolean;
  playback_speed?: number;
  eq_gains?: number[];
  audio_engine?: 'native' | 'mpv';
}

export interface StorageStats {
  cache_used_bytes: number;
  cache_limit_bytes: number;
  cache_file_count: number;
  cache_path: string;
  downloads_path: string;
  offline_track_count: number;
  offline_total_bytes: number;
}

export interface EngineDiagnostics {
  mpv_active: boolean;
  native_engine_active?: boolean;
  active_audio_engine?: string;
  ytdlp_available: boolean;
  ytdlp_version: string;
  prefer_ytdlp: boolean;
  memory_cache_entries: number;
}

export interface ErrorDiagnosis {
  category: string;
  summary: string;
  hint: string;
  retryable: boolean;
}

export interface YtmAccountChannel {
  account_index: number;
  account_name: string;
  account_photo: string;
  channel_handle: string;
  email: string;
  page_id?: string | null;
  is_selected: boolean;
}

export interface YtmAccountStatus {
  connected: boolean;
  pending_sync_count: number;
  account_name?: string | null;
  account_email?: string | null;
  account_photo?: string | null;
  active_auth_user?: number;
  channels?: YtmAccountChannel[];
}

export interface StreamTelemetry {
  video_id: string;
  source_tier: string;
  codec: string;
  bitrate_kbps: number;
  sample_rate_hz: number;
  itag?: number | null;
  content_length_bytes?: number | null;
  duration_sec?: number | null;
  stream_host?: string | null;
  memory_cached: boolean;
  disk_cached: boolean;
  primary_circuit_open: boolean;
  mpv_active: boolean;
}

export interface DayPlayCount {
  day: string;
  play_count: number;
}

export interface TrackPlayStat {
  video_id: string;
  title: string;
  artist: string;
  thumbnail_url: string;
  play_count: number;
}

export interface ArtistPlayStat {
  artist: string;
  thumbnail_url: string;
  play_count: number;
}

export interface ListeningStatsSummary {
  days: number;
  total_plays: number;
  unique_tracks: number;
  unique_artists: number;
  estimated_minutes: number;
  daily_counts: DayPlayCount[];
  heatmap_days: DayPlayCount[];
  top_tracks: TrackPlayStat[];
  top_artists: ArtistPlayStat[];
}

export interface StreakDayActivity {
  day: string;
  played: boolean;
  play_count: number;
}

export interface ListeningStreakSummary {
  current_streak: number;
  longest_streak: number;
  played_today: boolean;
  at_risk: boolean;
  total_active_days: number;
  recent_7_days: StreakDayActivity[];
}

export interface SmartPlaylistSummary {
  id: string;
  name: string;
  description: string;
  tracks: TrackMetadata[];
}

export interface ScrobbleConfig {
  listenbrainz_enabled: boolean;
  listenbrainz_url: string;
  listenbrainz_token: string;
  maloja_enabled: boolean;
  maloja_url: string;
  maloja_key: string;
  lastfm_enabled: boolean;
  lastfm_api_key: string;
  lastfm_api_secret: string;
  lastfm_session_key: string;
}

export interface ScrobblePayload {
  title: string;
  artist: string;
  album?: string | null;
  duration_sec: number;
  played_at_unix: number;
}

export interface LyricsPayload {
  lines: LyricLine[];
  source: 'betterlyrics' | 'lyricsplus' | 'lrclib' | 'ytm' | 'none' | string;
  offset_ms: number;
}

export interface SkipSegment {
  startMs: number;
  endMs: number;
  category: string;
}

export interface SpotifyImportTrack {
  title: string;
  artist: string;
  durationMs: number;
}

export interface SpotifyImportResult {
  name: string;
  tracks: SpotifyImportTrack[];
}

export interface DownloadProgressPayload {
  video_id: string;
  downloaded_bytes: number;
  total_bytes: number | null;
  status: 'downloading' | 'completed' | 'failed' | string;
}

export interface SyncStatusPayload {
  state: 'idle' | 'syncing' | 'synced' | 'warning' | 'error' | string;
  message: string | null;
}

export interface PlaylistSummary {
  id: number;
  name: string;
  source: 'local' | 'ytm' | string;
  ytm_playlist_id: string | null;
  sync_status: string;
  track_count: number;
}

export interface AlbumSummary {
  id: string;
  title: string;
  artist: string;
  year: number | null;
  thumbnail_url: string;
}

export interface ArtistSummary {
  id: string;
  name: string;
  subscribers: string | null;
  thumbnail_url: string;
}

export interface TopResultItem {
  id: string;
  kind: string;
  title: string;
  subtitle: string;
  thumbnail_url: string;
  track: TrackMetadata | null;
}

export interface SearchResult {
  top_result: TopResultItem | null;
  songs: TrackMetadata[];
  albums: AlbumSummary[];
  artists: ArtistSummary[];
}

export interface OfflineTrackEntry {
  video_id: string;
  title: string;
  artist: string;
  album: string | null;
  duration_sec: number;
  thumbnail_url: string;
  file_path: string;
  file_size_bytes: number;
  quality: string;
}

export interface AppSettings {
  audioQuality: 'opus_160' | 'aac_128' | 'auto';
  loudnessNormalization: boolean;
  crossfadeMs: number;
  lruCacheLimitGb: number;
  offlineDownloadsDir: string;
  discordRpcEnabled: boolean;
  ytmConnected: boolean;
}

export interface DemoTrack {
  video_id: string;
  title: string;
  artist: string;
  album: string;
  year: number;
  duration_sec: number;
  date_added: string;
  thumbnail_url: string;
  liked: boolean;
  offline: boolean;
  accentColor: string;
}

export interface DemoPlaylist {
  id: string;
  name: string;
  description: string;
  source: 'local' | 'ytm' | 'smart';
  curator: string;
  cover_url: string;
  tracks: string[];
}

export interface DemoAlbum {
  id: string;
  title: string;
  artist: string;
  year: number;
  kind: string;
  cover_url: string;
}

export interface DemoArtist {
  id: string;
  name: string;
  listeners: string;
  verified: boolean;
  avatar_url: string;
}

export interface DemoLyricLine {
  start_time_ms: number;
  end_time_ms: number;
  text: string;
}

export interface BackupTrack {
  videoId: string;
  title: string;
  artist: string;
  album: string | null;
  durationSec: number;
  thumbnailUrl: string;
}

export interface BackupPlaylistTrack extends BackupTrack {
  position: number;
}

export interface BackupPlaylist {
  name: string;
  description: string | null;
  coverUrl: string | null;
  source: string;
  ytmPlaylistId: string | null;
  tracks: BackupPlaylistTrack[];
}

export interface BackupLyricOffset {
  videoId: string;
  offsetMs: number;
}

export interface AudioDeviceInfo {
  name: string;
  description: string;
}

export interface LocalBackupPayload {
  version: number;
  exportedAt: string;
  likedSongs: BackupTrack[];
  playlists: BackupPlaylist[];
  lyricOffsets: BackupLyricOffset[];
  settingsJson: string | null;
}

export interface DownloadQueueItem {
  video_id: string;
  title: string;
  artist: string;
  thumbnail_url: string;
  quality: string;
  downloaded_bytes: number;
  total_bytes: number | null;
  status: 'queued' | 'downloading' | 'paused' | 'completed' | 'failed' | 'cancelled' | string;
  error: string | null;
}
