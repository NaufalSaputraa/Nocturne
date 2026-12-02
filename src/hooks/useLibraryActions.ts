import { useCallback } from 'react';
import { DEMO_ID_SET } from '../lib/appHelpers';
import { isTauriRuntime, tauriApi } from '../lib/tauri';
import { DEFAULT_EQ_GAINS } from '../store/useNocturneStore';
import type { DemoPlaylist, DemoTrack } from '../data/mockLibrary';
import type { NocturneSettings } from '../components/modals/SettingsModal';
import type { DownloadQueueItem, TrackMetadata } from '../types/nocturne';

interface UseLibraryActionsParams {
  tracks: DemoTrack[];
  playlists: DemoPlaylist[];
  settings: NocturneSettings;
  setTracks: React.Dispatch<React.SetStateAction<DemoTrack[]>>;
  setPlaylists: React.Dispatch<React.SetStateAction<DemoPlaylist[]>>;
  setDownloadQueue: React.Dispatch<React.SetStateAction<DownloadQueueItem[]>>;
  setRemovedPlaylistTrackBackup: React.Dispatch<
    React.SetStateAction<{ playlistId: string; track: DemoTrack; index: number } | null>
  >;
  setIsImportingPlaylist: React.Dispatch<React.SetStateAction<boolean>>;
  setSettings: React.Dispatch<React.SetStateAction<NocturneSettings>>;
  setStoreSpeed: (speed: number) => void;
  setStoreEqGains: (gains: number[]) => void;
  upsertTracks: (incoming: DemoTrack[]) => void;
  pushRoute: (next: { kind: 'playlist'; playlistId: string }) => void;
  reportIpcError: (err: unknown) => void;
}

export function useLibraryActions({
  tracks,
  playlists,
  settings,
  setTracks,
  setPlaylists,
  setDownloadQueue,
  setRemovedPlaylistTrackBackup,
  setIsImportingPlaylist,
  setSettings,
  setStoreSpeed,
  setStoreEqGains,
  upsertTracks,
  pushRoute,
  reportIpcError,
}: UseLibraryActionsParams) {
  const refreshYtmLibrary = useCallback(async () => {
    if (!isTauriRuntime()) return;
    const [liked, dbPlaylists] = await Promise.all([
      tauriApi.listLikedSongs().catch(() => null),
      tauriApi.listPlaylists().catch(() => null),
    ]);

    const likedList = (liked ?? []).filter((t) => !DEMO_ID_SET.has(t.video_id));
    const likedIds = new Set(likedList.map((t) => t.video_id));

    let hydratedPlaylists: DemoPlaylist[] | null = null;
    const discoveredPlaylistTracks: DemoTrack[] = [];
    if (dbPlaylists) {
      const playlistTrackLists = await Promise.all(
        dbPlaylists.map((p) =>
          tauriApi.getPlaylistTracks(p.id).catch(() => [] as TrackMetadata[]),
        ),
      );
      const fallbackCover = likedList[0]?.thumbnail_url ?? '';
      hydratedPlaylists = dbPlaylists.map((p, idx) => {
        const pTracks = playlistTrackLists[idx] ?? [];
        for (const pt of pTracks) {
          if (!DEMO_ID_SET.has(pt.video_id)) {
            discoveredPlaylistTracks.push({
              ...pt,
              album: pt.album ?? 'Single',
              year: new Date().getFullYear(),
              date_added: 'Playlist',
              accentColor: '#F43F5E',
              liked: likedIds.has(pt.video_id),
              offline: false,
            });
          }
        }
        return {
          id: String(p.id),
          name: p.name,
          description:
            p.source === 'ytm'
              ? 'Synced with your YouTube Music library'
              : 'Saved in your local library',
          source: p.source === 'ytm' ? 'ytm' : 'local',
          curator: p.source === 'ytm' ? 'YouTube Music' : 'Local Library',
          cover_url: pTracks[0]?.thumbnail_url || fallbackCover,
          tracks: pTracks.map((pt) => pt.video_id),
        };
      });
    }

    const mappedLiked: DemoTrack[] = likedList.map((t) => ({
      ...t,
      album: t.album ?? 'Single',
      year: new Date().getFullYear(),
      date_added: 'Liked',
      accentColor: '#F43F5E',
      liked: true,
      offline: false,
    }));

    setTracks((prev) => {
      const byId = new Map(
        prev.map((t) => [t.video_id, { ...t, liked: t.liked || likedIds.has(t.video_id) }]),
      );
      for (const t of [...mappedLiked, ...discoveredPlaylistTracks]) {
        const existing = byId.get(t.video_id);
        if (existing) {
          byId.set(t.video_id, {
            ...existing,
            liked: existing.liked || likedIds.has(t.video_id),
          });
        } else {
          byId.set(t.video_id, t);
        }
      }
      return Array.from(byId.values());
    });

    if (hydratedPlaylists) {
      setPlaylists(hydratedPlaylists);
    }
  }, [setPlaylists, setTracks]);

  const handleToggleLike = useCallback(
    (videoId: string) => {
      const target = tracks.find((t) => t.video_id === videoId);
      const nextLiked = target ? !target.liked : true;
      setTracks((prev) =>
        prev.map((t) => (t.video_id === videoId ? { ...t, liked: nextLiked } : t)),
      );
      if (target) {
        void tauriApi.toggleLikeSong(target, nextLiked).catch(reportIpcError);
      }
    },
    [reportIpcError, setTracks, tracks],
  );

  const handleToggleOffline = useCallback(
    (videoId: string) => {
      const target = tracks.find((t) => t.video_id === videoId);
      const nextOffline = target ? !target.offline : true;
      if (!target) return;

      if (nextOffline) {
        if (isTauriRuntime()) {
          const quality = settings.audioQuality.toLowerCase().includes('m4a')
            ? 'aac_128'
            : 'opus_160';
          setDownloadQueue((prev) => [
            ...prev.filter((q) => q.video_id !== videoId),
            {
              video_id: target.video_id,
              title: target.title,
              artist: target.artist,
              thumbnail_url: target.thumbnail_url,
              quality,
              downloaded_bytes: 0,
              total_bytes: null,
              status: 'downloading',
              error: null,
            },
          ]);
          void tauriApi
            .downloadTrack(target, quality)
            .then(() => {
              setTracks((prev) =>
                prev.map((t) => (t.video_id === videoId ? { ...t, offline: true } : t)),
              );
            })
            .catch(reportIpcError);
          return;
        }
        setTracks((prev) =>
          prev.map((t) => (t.video_id === videoId ? { ...t, offline: true } : t)),
        );
      } else {
        setTracks((prev) =>
          prev.map((t) => (t.video_id === videoId ? { ...t, offline: false } : t)),
        );
        void tauriApi.removeOfflineTrack(videoId).catch(reportIpcError);
      }
    },
    [reportIpcError, setDownloadQueue, setTracks, settings.audioQuality, tracks],
  );

  const handlePauseDownload = useCallback(
    (videoId: string) => {
      setDownloadQueue((prev) =>
        prev.map((q) => (q.video_id === videoId ? { ...q, status: 'paused' } : q)),
      );
      if (isTauriRuntime()) {
        void tauriApi.pauseDownload(videoId).catch(reportIpcError);
      }
    },
    [reportIpcError, setDownloadQueue],
  );

  const handleResumeDownload = useCallback(
    (videoId: string) => {
      setDownloadQueue((prev) =>
        prev.map((q) =>
          q.video_id === videoId ? { ...q, status: 'downloading', error: null } : q,
        ),
      );
      if (isTauriRuntime()) {
        void tauriApi
          .resumeDownload(videoId)
          .then(() => {
            setTracks((prev) =>
              prev.map((t) => (t.video_id === videoId ? { ...t, offline: true } : t)),
            );
          })
          .catch(reportIpcError);
      }
    },
    [reportIpcError, setDownloadQueue, setTracks],
  );

  const handleRetryDownload = useCallback(
    (videoId: string) => {
      setDownloadQueue((prev) =>
        prev.map((q) =>
          q.video_id === videoId ? { ...q, status: 'downloading', error: null } : q,
        ),
      );
      if (isTauriRuntime()) {
        void tauriApi
          .retryDownload(videoId)
          .then(() => {
            setTracks((prev) =>
              prev.map((t) => (t.video_id === videoId ? { ...t, offline: true } : t)),
            );
          })
          .catch(reportIpcError);
      }
    },
    [reportIpcError, setDownloadQueue, setTracks],
  );

  const handleCancelDownload = useCallback(
    (videoId: string) => {
      setDownloadQueue((prev) =>
        prev.map((q) => (q.video_id === videoId ? { ...q, status: 'cancelled' } : q)),
      );
      if (isTauriRuntime()) {
        void tauriApi.cancelDownload(videoId).catch(reportIpcError);
      }
    },
    [reportIpcError, setDownloadQueue],
  );

  const handleClearFinishedDownloads = useCallback(() => {
    setDownloadQueue((prev) =>
      prev.filter((q) => q.status !== 'completed' && q.status !== 'cancelled'),
    );
    if (isTauriRuntime()) {
      void tauriApi.clearFinishedDownloads().catch(reportIpcError);
    }
  }, [reportIpcError, setDownloadQueue]);

  const handleCreatePlaylist = useCallback(
    (name: string, source: 'local' | 'ytm') => {
      if (isTauriRuntime()) {
        void (async () => {
          try {
            const summary = await tauriApi.createPlaylist(name, source);
            if (!summary) return;
            const created: DemoPlaylist = {
              id: String(summary.id),
              name: summary.name,
              description:
                summary.source === 'ytm'
                  ? 'Synced with your YouTube Music library'
                  : 'Saved in your local library',
              source: summary.source === 'ytm' ? 'ytm' : 'local',
              curator: summary.source === 'ytm' ? 'YouTube Music' : 'Local Library',
              cover_url: '',
              tracks: [],
            };
            setPlaylists((prev) => [...prev, created]);
            pushRoute({ kind: 'playlist', playlistId: created.id });
          } catch (err) {
            reportIpcError(err);
          }
        })();
        return;
      }

      const id = `${name.toLowerCase().replace(/[^a-z0-9]+/g, '-')}-${Date.now()}`;
      const created: DemoPlaylist = {
        id,
        name,
        description:
          source === 'ytm'
            ? 'Synced with your YouTube Music library'
            : 'Saved in your local library',
        source,
        curator: source === 'ytm' ? 'YouTube Music' : 'Local Library',
        cover_url: '',
        tracks: [],
      };
      setPlaylists((prev) => [...prev, created]);
      pushRoute({ kind: 'playlist', playlistId: id });
    },
    [pushRoute, reportIpcError, setPlaylists],
  );

  const handleAddTrackToPlaylist = useCallback(
    (playlistId: string, track: DemoTrack) => {
      upsertTracks([track]);
      setPlaylists((prev) =>
        prev.map((p) => {
          if (p.id !== playlistId) return p;
          if (p.tracks.includes(track.video_id)) return p;
          return {
            ...p,
            cover_url: p.cover_url || track.thumbnail_url,
            tracks: [...p.tracks, track.video_id],
          };
        }),
      );
      const numericId = Number(playlistId);
      if (isTauriRuntime() && Number.isFinite(numericId)) {
        void tauriApi.addTrackToPlaylist(numericId, track).catch(reportIpcError);
      }
    },
    [reportIpcError, setPlaylists, upsertTracks],
  );

  const handleRemoveTrackFromPlaylist = useCallback(
    (playlistId: string, videoId: string) => {
      const targetPlaylist = playlists.find((p) => p.id === playlistId);
      const removedTrack = tracks.find((t) => t.video_id === videoId);
      const removedIdx = targetPlaylist?.tracks.indexOf(videoId) ?? -1;
      if (targetPlaylist && removedTrack && removedIdx >= 0) {
        setRemovedPlaylistTrackBackup({
          playlistId,
          track: removedTrack,
          index: removedIdx,
        });
      }

      setPlaylists((prev) =>
        prev.map((p) =>
          p.id === playlistId
            ? { ...p, tracks: p.tracks.filter((id) => id !== videoId) }
            : p,
        ),
      );
      const numericId = Number(playlistId);
      if (isTauriRuntime() && Number.isFinite(numericId)) {
        void tauriApi
          .removeTrackFromPlaylist(numericId, videoId)
          .catch(reportIpcError);
      }
    },
    [playlists, reportIpcError, setPlaylists, setRemovedPlaylistTrackBackup, tracks],
  );

  const handleImportSpotifyUrl = useCallback(
    async (rawUrl: string) => {
      if (!isTauriRuntime()) {
        reportIpcError('Spotify playlist import requires the Nocturne desktop app.');
        return;
      }
      setIsImportingPlaylist(true);
      try {
        const res = await tauriApi.importSpotifyPlaylist(rawUrl);
        if (!res || res.tracks.length === 0) {
          reportIpcError('No tracks found in that Spotify playlist/album.');
          return;
        }
        const resolved: DemoTrack[] = [];
        const batchSize = 3;
        const targets = res.tracks.slice(0, 30);
        for (let i = 0; i < targets.length; i += batchSize) {
          const slice = targets.slice(i, i + batchSize);
          const searches = await Promise.all(
            slice.map((t) =>
              tauriApi.searchCatalog(`${t.title} ${t.artist}`).catch(() => null),
            ),
          );
          for (const sr of searches) {
            const top = sr?.songs?.[0];
            if (top && !resolved.some((r) => r.video_id === top.video_id)) {
              resolved.push({
                ...top,
                album: top.album ?? 'Single',
                year: new Date().getFullYear(),
                date_added: 'Imported',
                accentColor: '#F43F5E',
                liked: false,
                offline: false,
              });
            }
          }
        }
        const summary = await tauriApi.createPlaylist(res.name, 'local');
        if (summary) {
          upsertTracks(resolved);
          for (const tr of resolved) {
            await tauriApi.addTrackToPlaylist(summary.id, tr).catch(() => null);
          }
          const created: DemoPlaylist = {
            id: String(summary.id),
            name: summary.name,
            description: `Imported from Spotify (${resolved.length} songs)`,
            source: 'local',
            curator: 'Spotify Import',
            cover_url: resolved[0]?.thumbnail_url ?? '',
            tracks: resolved.map((r) => r.video_id),
          };
          setPlaylists((prev) => [...prev, created]);
          pushRoute({ kind: 'playlist', playlistId: created.id });
        }
      } catch (err) {
        reportIpcError(err);
      } finally {
        setIsImportingPlaylist(false);
      }
    },
    [pushRoute, reportIpcError, setIsImportingPlaylist, setPlaylists, upsertTracks],
  );

  const handleSaveSettings = useCallback(
    (next: NocturneSettings) => {
      setSettings(next);
      if (next.playbackSpeed !== undefined) {
        setStoreSpeed(next.playbackSpeed);
      }
      if (next.eqGains && next.eqGains.length === 10) {
        setStoreEqGains(next.eqGains);
      }
      void tauriApi
        .saveSettings({
          audio_quality: next.audioQuality,
          normalize_volume: next.normalizeVolume,
          crossfade_sec: next.crossfadeSec,
          lru_cache_path: next.lruCachePath,
          lru_limit_gb: next.lruLimitGb,
          offline_downloads_path: next.offlineDownloadsPath,
          discord_rpc_enabled: next.discordRpcEnabled,
          prefer_ytdlp: next.preferYtdlp,
          close_to_tray: next.closeToTray,
          playback_speed: next.playbackSpeed ?? 1.0,
          eq_gains: next.eqGains ?? [...DEFAULT_EQ_GAINS],
          audio_engine: next.audioEngine ?? 'native',
        })
        .catch(reportIpcError);
    },
    [reportIpcError, setSettings, setStoreEqGains, setStoreSpeed],
  );

  return {
    refreshYtmLibrary,
    handleToggleLike,
    handleToggleOffline,
    handlePauseDownload,
    handleResumeDownload,
    handleRetryDownload,
    handleCancelDownload,
    handleClearFinishedDownloads,
    handleCreatePlaylist,
    handleAddTrackToPlaylist,
    handleRemoveTrackFromPlaylist,
    handleImportSpotifyUrl,
    handleSaveSettings,
  };
}
