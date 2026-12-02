import { useEffect, useRef } from 'react';
import { setClockAnchor } from './usePlaybackClock';
import { startSpectrumListener } from '../lib/audioSpectrum';
import { DEMO_ID_SET, mapSmartPlaylists } from '../lib/appHelpers';
import { isTauriRuntime, subscribeTauriEvents, tauriApi } from '../lib/tauri';
import { DEFAULT_EQ_GAINS } from '../store/useNocturneStore';
import type { DemoPlaylist, DemoTrack } from '../data/mockLibrary';
import type { NocturneSettings } from '../components/modals/SettingsModal';
import type {
  DownloadQueueItem,
  ErrorDiagnosis,
  ListeningStreakSummary,
  TrackMetadata,
} from '../types/nocturne';

interface UseTauriEventBridgeParams {
  inTauri: boolean;
  tracks: DemoTrack[];
  audioQuality: string;
  setTracks: React.Dispatch<React.SetStateAction<DemoTrack[]>>;
  setPlaylists: React.Dispatch<React.SetStateAction<DemoPlaylist[]>>;
  setSmartPlaylists: React.Dispatch<React.SetStateAction<DemoPlaylist[]>>;
  setStreak: React.Dispatch<React.SetStateAction<ListeningStreakSummary>>;
  setPlayHistoryIds: React.Dispatch<React.SetStateAction<string[]>>;
  setActiveTrackId: React.Dispatch<React.SetStateAction<string>>;
  setQueueIds: React.Dispatch<React.SetStateAction<string[]>>;
  setShuffle: React.Dispatch<React.SetStateAction<boolean>>;
  setRepeatMode: React.Dispatch<React.SetStateAction<'off' | 'all' | 'one'>>;
  setAutoplayEnabled: React.Dispatch<React.SetStateAction<boolean>>;
  setVolume: React.Dispatch<React.SetStateAction<number>>;
  setIsPlaying: React.Dispatch<React.SetStateAction<boolean>>;
  setBackendDurationMs: React.Dispatch<React.SetStateAction<number>>;
  setSettings: React.Dispatch<React.SetStateAction<NocturneSettings>>;
  setStoreSpeed: (speed: number) => void;
  setStoreEqGains: (gains: number[]) => void;
  setDownloadQueue: React.Dispatch<React.SetStateAction<DownloadQueueItem[]>>;
  setPlaylistDlProgress: React.Dispatch<
    React.SetStateAction<{ completed: number; total: number } | null>
  >;
  setIpcError: React.Dispatch<React.SetStateAction<string | null>>;
  setIpcDiagnosis: React.Dispatch<React.SetStateAction<ErrorDiagnosis | null>>;
  upsertTracks: (incoming: DemoTrack[]) => void;
}

export function useTauriEventBridge(params: UseTauriEventBridgeParams): void {
  const paramsRef = useRef(params);
  useEffect(() => {
    paramsRef.current = params;
  }, [params]);

  const { setStoreSpeed, setStoreEqGains } = params;

  useEffect(() => {
    if (!isTauriRuntime()) return;
    let unlisten: (() => void) | undefined;
    let unlistenSpectrum: (() => void) | undefined;

    void startSpectrumListener().then((fn) => {
      unlistenSpectrum = fn;
    });

    void (async () => {
      const p = paramsRef.current;
      const [
        session,
        feed,
        liked,
        offline,
        dbPlaylists,
        persistedSettings,
        ytmStatus,
        historyRows,
        streakData,
        smartData,
        dlQueue,
      ] = await Promise.all([
        tauriApi.restoreSession().catch(() => null),
        tauriApi.getHomeFeed().catch(() => null),
        tauriApi.listLikedSongs().catch(() => null),
        tauriApi.listOfflineTracks().catch(() => null),
        tauriApi.listPlaylists().catch(() => null),
        tauriApi.getSettings().catch(() => null),
        tauriApi.getYtmAccountStatus().catch(() => null),
        tauriApi.listPlayHistory().catch(() => null),
        tauriApi.getListeningStreak().catch(() => null),
        tauriApi.getSmartPlaylists().catch(() => null),
        tauriApi.listDownloadQueue().catch(() => null),
      ]);
      if (dlQueue && dlQueue.length > 0) {
        p.setDownloadQueue(dlQueue);
      }

      if (persistedSettings || ytmStatus) {
        const speed = persistedSettings?.playback_speed ?? 1.0;
        const eq =
          persistedSettings?.eq_gains && persistedSettings.eq_gains.length === 10
            ? persistedSettings.eq_gains
            : [...DEFAULT_EQ_GAINS];
        setStoreSpeed(speed);
        setStoreEqGains(eq);
        p.setSettings((prev) => ({
          ...prev,
          ...(persistedSettings
            ? {
                audioQuality: persistedSettings.audio_quality,
                normalizeVolume: persistedSettings.normalize_volume,
                crossfadeSec: persistedSettings.crossfade_sec,
                lruCachePath: persistedSettings.lru_cache_path,
                lruLimitGb: persistedSettings.lru_limit_gb,
                offlineDownloadsPath: persistedSettings.offline_downloads_path,
                discordRpcEnabled: persistedSettings.discord_rpc_enabled,
                preferYtdlp: persistedSettings.prefer_ytdlp,
                closeToTray: persistedSettings.close_to_tray,
                playbackSpeed: speed,
                eqGains: eq,
                audioEngine: persistedSettings.audio_engine === 'mpv' ? 'mpv' : 'native',
              }
            : {}),
          ytmConnected: ytmStatus?.connected ?? prev.ytmConnected,
        }));
      }

      const likedSet = new Set(
        (liked ?? []).filter((t) => !DEMO_ID_SET.has(t.video_id)).map((t) => t.video_id),
      );
      const offlineSet = new Set(
        (offline ?? []).filter((t) => !DEMO_ID_SET.has(t.video_id)).map((t) => t.video_id),
      );

      const mergedMap = new Map<string, DemoTrack>();
      const addTrack = (t: TrackMetadata, dateAdded = 'Today') => {
        if (!t.video_id || DEMO_ID_SET.has(t.video_id) || mergedMap.has(t.video_id)) return;
        mergedMap.set(t.video_id, {
          ...t,
          album: t.album ?? 'Single',
          year: new Date().getFullYear(),
          date_added: dateAdded,
          accentColor: '#F43F5E',
          liked: likedSet.has(t.video_id),
          offline: offlineSet.has(t.video_id),
        });
      };

      for (const t of feed ?? []) addTrack(t, 'YouTube Music');
      for (const t of liked ?? []) addTrack(t, 'Liked');
      for (const t of offline ?? []) addTrack(t, 'Offline');
      for (const t of historyRows ?? []) addTrack(t, 'History');
      if (session?.current_track && !DEMO_ID_SET.has(session.current_track.video_id)) {
        addTrack(session.current_track, 'Session');
      }
      for (const t of session?.queue ?? []) addTrack(t, 'Queue');

      if (historyRows && historyRows.length > 0) {
        p.setPlayHistoryIds(historyRows.map((t) => t.video_id));
      }

      if (dbPlaylists && dbPlaylists.length > 0) {
        const playlistTrackLists = await Promise.all(
          dbPlaylists.map((pl) =>
            tauriApi.getPlaylistTracks(pl.id).catch(() => [] as TrackMetadata[]),
          ),
        );
        const fallbackCover = (feed?.[0] ?? liked?.[0])?.thumbnail_url ?? '';
        p.setPlaylists(
          dbPlaylists.map((pl, idx) => {
            const pTracks = playlistTrackLists[idx] ?? [];
            for (const pt of pTracks) {
              addTrack(pt, 'Playlist');
            }
            return {
              id: String(pl.id),
              name: pl.name,
              description:
                pl.source === 'ytm'
                  ? 'Synced with your YouTube Music library'
                  : 'Saved in your local library',
              source: pl.source === 'ytm' ? 'ytm' : 'local',
              curator: pl.source === 'ytm' ? 'YouTube Music' : 'Local Library',
              cover_url: pTracks[0]?.thumbnail_url || fallbackCover,
              tracks: pTracks.map((pt) => pt.video_id),
            };
          }),
        );
      }

      if (smartData && smartData.length > 0) {
        for (const sp of smartData) {
          for (const st of sp.tracks) {
            addTrack(st, 'Smart Mix');
          }
        }
        p.setSmartPlaylists(
          mapSmartPlaylists(smartData, (feed?.[0] ?? liked?.[0])?.thumbnail_url ?? ''),
        );
      }

      if (streakData) {
        p.setStreak(streakData);
      }

      if (mergedMap.size > 0) {
        p.setTracks(Array.from(mergedMap.values()));
      }

      if (session) {
        if (session.current_track && !DEMO_ID_SET.has(session.current_track.video_id)) {
          p.setActiveTrackId(session.current_track.video_id);
        }
        const cleanQueue = (session.queue ?? []).filter((t) => !DEMO_ID_SET.has(t.video_id));
        if (cleanQueue.length > 0) {
          const curIdx = session.current_track
            ? cleanQueue.findIndex((t) => t.video_id === session.current_track?.video_id)
            : -1;
          const upcoming =
            curIdx >= 0
              ? cleanQueue.slice(curIdx + 1).map((t) => t.video_id)
              : cleanQueue.map((t) => t.video_id);
          p.setQueueIds(upcoming);
        }
        p.setShuffle(session.shuffle);
        p.setRepeatMode(
          session.repeat_mode === 'all' || session.repeat_mode === 'one'
            ? session.repeat_mode
            : 'off',
        );
        p.setAutoplayEnabled(session.autoplay_enabled);
        p.setVolume(session.volume);
        p.setIsPlaying(false);
        setClockAnchor({
          position_ms: session.position_ms,
          duration_ms: (session.current_track?.duration_sec ?? 0) * 1000,
          is_playing: false,
          is_buffering: false,
          server_ts_ms: Date.now(),
        });
      }

      unlisten = await subscribeTauriEvents({
        onPlaybackSync: (payload) => {
          setClockAnchor(payload);
          paramsRef.current.setIsPlaying(payload.is_playing);
          if (payload.duration_ms > 0) {
            paramsRef.current.setBackendDurationMs(payload.duration_ms);
          }
        },
        onTrackChanged: (track) => {
          if (!track) return;
          const cur = paramsRef.current;
          cur.setActiveTrackId(track.video_id);
          cur.setBackendDurationMs(track.duration_sec * 1000);
          cur.setPlayHistoryIds((prev) => [
            track.video_id,
            ...prev.filter((id) => id !== track.video_id),
          ]);
          cur.setTracks((prev) =>
            prev.some((t) => t.video_id === track.video_id)
              ? prev
              : [
                  {
                    ...track,
                    album: track.album ?? 'Single',
                    year: new Date().getFullYear(),
                    date_added: 'Today',
                    accentColor: '#F43F5E',
                    liked: false,
                    offline: false,
                  },
                  ...prev,
                ],
          );
        },
        onQueueUpdated: ({ queue, current_index }) => {
          const cur = paramsRef.current;
          const cleanQueue = cur.inTauri
            ? queue.filter((t) => !DEMO_ID_SET.has(t.video_id))
            : queue;
          if (cleanQueue.length > 0) {
            cur.upsertTracks(
              cleanQueue.map((t) => ({
                ...t,
                album: t.album ?? 'Single',
                year: new Date().getFullYear(),
                date_added: 'Today',
                accentColor: '#F43F5E',
                liked: false,
                offline: false,
              })),
            );
          }
          const upcoming = cleanQueue.slice(current_index + 1).map((t) => t.video_id);
          cur.setQueueIds(upcoming);
        },
        onDownloadProgress: (payload) => {
          const cur = paramsRef.current;
          cur.setDownloadQueue((prev) => {
            const existing = prev.find((q) => q.video_id === payload.video_id);
            if (existing) {
              return prev.map((q) =>
                q.video_id === payload.video_id
                  ? {
                      ...q,
                      downloaded_bytes: payload.downloaded_bytes,
                      total_bytes: payload.total_bytes,
                      status: payload.status,
                      error:
                        payload.status === 'downloading' || payload.status === 'completed'
                          ? null
                          : q.error,
                    }
                  : q,
              );
            }
            const meta = cur.tracks.find((t) => t.video_id === payload.video_id);
            return [
              ...prev,
              {
                video_id: payload.video_id,
                title: meta?.title ?? payload.video_id,
                artist: meta?.artist ?? '',
                thumbnail_url: meta?.thumbnail_url ?? '',
                quality: cur.audioQuality,
                downloaded_bytes: payload.downloaded_bytes,
                total_bytes: payload.total_bytes,
                status: payload.status,
                error: null,
              },
            ];
          });
          if (payload.status === 'completed') {
            cur.setTracks((prev) =>
              prev.map((t) =>
                t.video_id === payload.video_id ? { ...t, offline: true } : t,
              ),
            );
            cur.setPlaylistDlProgress((prev) =>
              prev ? { ...prev, completed: Math.min(prev.total, prev.completed + 1) } : null,
            );
          }
        },
        onSyncStatus: (payload) => {
          if (payload.state === 'warning' && payload.message) {
            paramsRef.current.setIpcError(payload.message);
            paramsRef.current.setIpcDiagnosis(null);
          }
        },
      });
    })();

    return () => {
      unlisten?.();
      unlistenSpectrum?.();
    };
  }, [setStoreSpeed, setStoreEqGains]);
}
