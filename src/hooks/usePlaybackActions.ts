import { useCallback } from 'react';
import {
  computeClockTimeMs,
  getClockAnchor,
  resetClockAnchorForSeek,
  setClockAnchor,
} from './usePlaybackClock';
import { isTauriRuntime, tauriApi } from '../lib/tauri';
import type { DemoLyricLine, DemoTrack } from '../data/mockLibrary';
import type { TrackMetadata } from '../types/nocturne';

interface UsePlaybackActionsParams {
  inTauri: boolean;
  tracks: DemoTrack[];
  currentTrack: DemoTrack;
  activeTrackId: string;
  queueTracks: DemoTrack[];
  durationMs: number;
  setActiveTrackId: React.Dispatch<React.SetStateAction<string>>;
  setQueueIds: React.Dispatch<React.SetStateAction<string[]>>;
  setClearedQueueBackup: React.Dispatch<React.SetStateAction<string[] | null>>;
  setBackendDurationMs: React.Dispatch<React.SetStateAction<number>>;
  setIsPlaying: React.Dispatch<React.SetStateAction<boolean>>;
  setIsBuffering: React.Dispatch<React.SetStateAction<boolean>>;
  setLyricsLines: React.Dispatch<React.SetStateAction<DemoLyricLine[]>>;
  setLyricOffsetMs: React.Dispatch<React.SetStateAction<number>>;
  setLyricSource: React.Dispatch<
    React.SetStateAction<
      'BetterLyrics' | 'LyricsPlus' | 'LRCLIB' | 'YouTube Music' | 'None'
    >
  >;
  setIsSwitchingLyricSource: React.Dispatch<React.SetStateAction<boolean>>;
  upsertTracks: (incoming: DemoTrack[]) => void;
  recordTrackPlay: (videoId: string) => void;
  refreshStreakAndSmart: () => Promise<void>;
  reportIpcError: (err: unknown) => void;
  showToast: (message: string, kind?: 'success' | 'info') => void;
}

export function usePlaybackActions({
  inTauri,
  tracks,
  currentTrack,
  activeTrackId,
  queueTracks,
  durationMs,
  setActiveTrackId,
  setQueueIds,
  setClearedQueueBackup,
  setBackendDurationMs,
  setIsPlaying,
  setIsBuffering,
  setLyricsLines,
  setLyricOffsetMs,
  setLyricSource,
  setIsSwitchingLyricSource,
  upsertTracks,
  recordTrackPlay,
  refreshStreakAndSmart,
  reportIpcError,
  showToast,
}: UsePlaybackActionsParams) {
  const syncQueueToBackend = useCallback(
    (nextQueueIds: string[], anchorTrack: DemoTrack) => {
      if (!isTauriRuntime()) return;
      const trackMap = new Map(tracks.map((t) => [t.video_id, t]));
      const queueList: TrackMetadata[] = [];
      if (anchorTrack.video_id) queueList.push(anchorTrack);
      for (const id of nextQueueIds) {
        if (id === anchorTrack.video_id) continue;
        const found = trackMap.get(id);
        if (found) queueList.push(found);
      }
      if (queueList.length > 0) {
        void tauriApi.setQueue(queueList, 0).catch(reportIpcError);
      }
    },
    [tracks, reportIpcError],
  );

  const handlePlayTrack = useCallback(
    (track: DemoTrack) => {
      upsertTracks([track]);
      setActiveTrackId(track.video_id);
      recordTrackPlay(track.video_id);
      setBackendDurationMs(track.duration_sec * 1000);
      setIsPlaying(!inTauri);
      if (isTauriRuntime()) {
        resetClockAnchorForSeek(0);
      } else {
        setClockAnchor({
          position_ms: 0,
          duration_ms: track.duration_sec * 1000,
          is_playing: true,
          is_buffering: false,
          server_ts_ms: Date.now(),
        });
      }
      if (isTauriRuntime()) {
        setIsBuffering(true);
      }
      void tauriApi
        .playTrack(track)
        .then(() => {
          void refreshStreakAndSmart();
        })
        .catch(reportIpcError)
        .finally(() => {
          setIsBuffering(false);
        });
    },
    [
      inTauri,
      recordTrackPlay,
      refreshStreakAndSmart,
      reportIpcError,
      setActiveTrackId,
      setBackendDurationMs,
      setIsBuffering,
      setIsPlaying,
      upsertTracks,
    ],
  );

  const handlePlayAll = useCallback(
    (list: DemoTrack[]) => {
      if (list.length === 0) return;
      upsertTracks(list);
      setActiveTrackId(list[0].video_id);
      recordTrackPlay(list[0].video_id);
      setQueueIds(list.slice(1).map((t) => t.video_id));
      setClearedQueueBackup(null);
      setBackendDurationMs(list[0].duration_sec * 1000);
      setIsPlaying(!inTauri);
      if (isTauriRuntime()) {
        resetClockAnchorForSeek(0);
      } else {
        setClockAnchor({
          position_ms: 0,
          duration_ms: list[0].duration_sec * 1000,
          is_playing: true,
          is_buffering: false,
          server_ts_ms: Date.now(),
        });
      }
      void tauriApi.setQueue(list, 0).catch(reportIpcError);
      if (isTauriRuntime()) {
        setIsBuffering(true);
      }
      void tauriApi
        .playTrack(list[0])
        .then(() => {
          void refreshStreakAndSmart();
        })
        .catch(reportIpcError)
        .finally(() => {
          setIsBuffering(false);
        });
    },
    [
      inTauri,
      recordTrackPlay,
      refreshStreakAndSmart,
      reportIpcError,
      setActiveTrackId,
      setBackendDurationMs,
      setClearedQueueBackup,
      setIsBuffering,
      setIsPlaying,
      setQueueIds,
      upsertTracks,
    ],
  );

  const handleAddToQueue = useCallback(
    (track: DemoTrack) => {
      upsertTracks([track]);
      setQueueIds((prev) => {
        if (prev.includes(track.video_id)) return prev;
        const next = [...prev, track.video_id];
        if (isTauriRuntime()) {
          const trackMap = new Map(tracks.map((t) => [t.video_id, t]));
          trackMap.set(track.video_id, track);
          const queueList: TrackMetadata[] = [];
          if (currentTrack.video_id) queueList.push(currentTrack);
          for (const id of next) {
            if (id === currentTrack.video_id) continue;
            const found = trackMap.get(id);
            if (found) queueList.push(found);
          }
          if (queueList.length > 0) {
            void tauriApi.setQueue(queueList, 0).catch(reportIpcError);
          }
        }
        return next;
      });
    },
    [currentTrack, reportIpcError, setQueueIds, tracks, upsertTracks],
  );

  const handlePlayNext = useCallback(
    (track: DemoTrack) => {
      upsertTracks([track]);
      setQueueIds((prev) => {
        const filtered = prev.filter((id) => id !== track.video_id);
        const next = [track.video_id, ...filtered];
        syncQueueToBackend(next, currentTrack);
        return next;
      });
      showToast(`Playing "${track.title}" next`);
    },
    [currentTrack, setQueueIds, showToast, syncQueueToBackend, upsertTracks],
  );

  const handleReorderQueue = useCallback(
    (nextIds: string[]) => {
      setQueueIds(nextIds);
      syncQueueToBackend(nextIds, currentTrack);
    },
    [currentTrack, setQueueIds, syncQueueToBackend],
  );

  const handleRemoveFromQueue = useCallback(
    (videoId: string) => {
      setQueueIds((prev) => {
        const next = prev.filter((id) => id !== videoId);
        syncQueueToBackend(next, currentTrack);
        return next;
      });
    },
    [currentTrack, setQueueIds, syncQueueToBackend],
  );

  const handleSeek = useCallback(
    (posMs: number) => {
      resetClockAnchorForSeek(posMs);
      void tauriApi.seekTo(posMs).catch(reportIpcError);
    },
    [reportIpcError],
  );

  const handleTogglePlay = useCallback(() => {
    setIsPlaying((prev) => {
      const next = !prev;
      if (!isTauriRuntime()) {
        const curPos = computeClockTimeMs(getClockAnchor(), performance.now());
        setClockAnchor({
          position_ms: curPos,
          duration_ms: durationMs,
          is_playing: next,
          is_buffering: false,
          server_ts_ms: Date.now(),
        });
      }
      return next;
    });
    void tauriApi.togglePlayback().catch(reportIpcError);
  }, [durationMs, reportIpcError, setIsPlaying]);

  const handleNext = useCallback(() => {
    if (inTauri) {
      if (queueTracks.length > 0) {
        const [nextTrack, ...rest] = queueTracks;
        setActiveTrackId(nextTrack.video_id);
        recordTrackPlay(nextTrack.video_id);
        setQueueIds(rest.map((t) => t.video_id));
        setBackendDurationMs(nextTrack.duration_sec * 1000);
        setIsPlaying(false);
        resetClockAnchorForSeek(0);
        void tauriApi.nextTrack().catch(reportIpcError);
        return;
      }
      if (tracks.length > 0) {
        const idx = tracks.findIndex((t) => t.video_id === activeTrackId);
        const next = tracks[(idx + 1) % tracks.length];
        handlePlayTrack(next);
      }
      return;
    }

    if (queueTracks.length > 0) {
      const [nextTrack, ...rest] = queueTracks;
      setActiveTrackId(nextTrack.video_id);
      recordTrackPlay(nextTrack.video_id);
      setQueueIds(rest.map((t) => t.video_id));
      setIsPlaying(true);
      setClockAnchor({
        position_ms: 0,
        duration_ms: nextTrack.duration_sec * 1000,
        is_playing: true,
        is_buffering: false,
        server_ts_ms: Date.now(),
      });
      return;
    }
    const idx = tracks.findIndex((t) => t.video_id === activeTrackId);
    const next = tracks[(idx + 1) % tracks.length];
    handlePlayTrack(next);
  }, [
    activeTrackId,
    handlePlayTrack,
    inTauri,
    queueTracks,
    recordTrackPlay,
    reportIpcError,
    setActiveTrackId,
    setBackendDurationMs,
    setIsPlaying,
    setQueueIds,
    tracks,
  ]);

  const handlePrev = useCallback(() => {
    const livePos = computeClockTimeMs(getClockAnchor(), performance.now());
    if (livePos > 3000) {
      handleSeek(0);
      return;
    }
    if (inTauri) {
      void tauriApi.prevTrack().catch(reportIpcError);
      return;
    }
    const idx = tracks.findIndex((t) => t.video_id === activeTrackId);
    const prev = tracks[(idx - 1 + tracks.length) % tracks.length];
    handlePlayTrack(prev);
  }, [activeTrackId, handlePlayTrack, handleSeek, inTauri, reportIpcError, tracks]);

  const handleSwitchLyricSource = useCallback(
    async (source: 'betterlyrics' | 'lyricsplus' | 'lrclib' | 'ytm') => {
      if (!isTauriRuntime() || !currentTrack.video_id) return;
      setIsSwitchingLyricSource(true);
      try {
        const payload = await tauriApi.fetchLyricsFromSource(
          currentTrack.video_id,
          currentTrack.title,
          currentTrack.artist,
          currentTrack.duration_sec,
          source,
        );
        if (payload) {
          setLyricsLines(payload.lines);
          setLyricOffsetMs(payload.offset_ms);
          setLyricSource(
            payload.source === 'betterlyrics'
              ? 'BetterLyrics'
              : payload.source === 'lyricsplus'
                ? 'LyricsPlus'
                : payload.source === 'lrclib'
                  ? 'LRCLIB'
                  : payload.source === 'ytm'
                    ? 'YouTube Music'
                    : 'None',
          );
        }
      } catch (err) {
        reportIpcError(err);
      } finally {
        setIsSwitchingLyricSource(false);
      }
    },
    [
      currentTrack.artist,
      currentTrack.duration_sec,
      currentTrack.title,
      currentTrack.video_id,
      reportIpcError,
      setIsSwitchingLyricSource,
      setLyricOffsetMs,
      setLyricSource,
      setLyricsLines,
    ],
  );

  return {
    syncQueueToBackend,
    handlePlayTrack,
    handlePlayAll,
    handleAddToQueue,
    handlePlayNext,
    handleReorderQueue,
    handleRemoveFromQueue,
    handleSeek,
    handleTogglePlay,
    handleNext,
    handlePrev,
    handleSwitchLyricSource,
  };
}
