import { useEffect, useRef } from 'react';
import { usePlaybackClock } from '../../hooks/usePlaybackClock';
import { isTauriRuntime, tauriApi } from '../../lib/tauri';
import type { ScrobbleConfig, TrackMetadata } from '../../types/nocturne';

export const SleepTimerEndWatcher: React.FC<{
  active: boolean;
  isPlaying: boolean;
  durationMs: number;
  onTriggerEnd: () => void;
}> = ({ active, isPlaying, durationMs, onTriggerEnd }) => {
  const currentTimeMs = usePlaybackClock();
  const firedRef = useRef(false);

  useEffect(() => {
    if (!active) {
      firedRef.current = false;
      return;
    }
    if (!isPlaying || durationMs <= 0 || firedRef.current) return;
    if (currentTimeMs >= durationMs - 400) {
      firedRef.current = true;
      onTriggerEnd();
    }
  }, [active, currentTimeMs, durationMs, isPlaying, onTriggerEnd]);

  return null;
};

export const SponsorBlockWatcher: React.FC<{
  inTauri: boolean;
  enabled: boolean;
  isPlaying: boolean;
  videoId: string;
  skipSegmentsRef: React.MutableRefObject<{ startMs: number; endMs: number }[]>;
  lastSkippedKeyRef: React.MutableRefObject<string>;
}> = ({ inTauri, enabled, isPlaying, videoId, skipSegmentsRef, lastSkippedKeyRef }) => {
  const currentTimeMs = usePlaybackClock();
  useEffect(() => {
    if (!inTauri || !enabled || !isPlaying || skipSegmentsRef.current.length === 0) return;
    const hit = skipSegmentsRef.current.find(
      (s) => currentTimeMs >= s.startMs && currentTimeMs + 800 < s.endMs,
    );
    if (hit) {
      const key = `${videoId}:${hit.startMs}`;
      if (lastSkippedKeyRef.current !== key) {
        lastSkippedKeyRef.current = key;
        void tauriApi.seekTo(hit.endMs);
      }
    }
  }, [inTauri, enabled, isPlaying, currentTimeMs, videoId, skipSegmentsRef, lastSkippedKeyRef]);
  return null;
};

export const AiTrackFilterWatcher: React.FC<{
  enabled: boolean;
  track: TrackMetadata | null;
  onSkipAiTrack: (track: TrackMetadata) => void;
}> = ({ enabled, track, onSkipAiTrack }) => {
  const checkedRef = useRef<Set<string>>(new Set());

  useEffect(() => {
    if (!enabled || !track || !isTauriRuntime()) return;
    const videoId = track.video_id;
    if (!videoId || checkedRef.current.has(videoId)) return;
    checkedRef.current.add(videoId);

    let cancelled = false;
    void tauriApi.checkTrackAiDisclosure(videoId).then((flagged) => {
      if (!cancelled && flagged) {
        onSkipAiTrack(track);
      }
    });

    return () => {
      cancelled = true;
    };
  }, [enabled, track, onSkipAiTrack]);

  return null;
};

export const ScrobbleWatcher: React.FC<{
  config?: ScrobbleConfig;
  track: TrackMetadata | null;
  isPlaying: boolean;
}> = ({ config, track, isPlaying }) => {
  const currentTimeMs = usePlaybackClock();
  const trackIdRef = useRef<string>('');
  const lastSampleMsRef = useRef<number>(0);
  const accumulatedMsRef = useRef<number>(0);
  const nowPlayingSentRef = useRef<boolean>(false);
  const scrobbledRef = useRef<boolean>(false);
  const startedUnixRef = useRef<number>(0);

  const anyEnabled = Boolean(
    config &&
      (config.listenbrainz_enabled || config.maloja_enabled || config.lastfm_enabled),
  );

  useEffect(() => {
    const vid = track?.video_id ?? '';
    if (trackIdRef.current !== vid) {
      trackIdRef.current = vid;
      lastSampleMsRef.current = 0;
      accumulatedMsRef.current = 0;
      nowPlayingSentRef.current = false;
      scrobbledRef.current = false;
      startedUnixRef.current = Math.floor(Date.now() / 1000);
    }
  }, [track?.video_id]);

  useEffect(() => {
    if (!anyEnabled || !config || !track || !isPlaying || !isTauriRuntime()) return;

    if (!nowPlayingSentRef.current) {
      nowPlayingSentRef.current = true;
      void tauriApi.scrobbleNowPlaying(config, {
        title: track.title,
        artist: track.artist,
        album: track.album ?? null,
        duration_sec: track.duration_sec ?? 0,
        played_at_unix: startedUnixRef.current || Math.floor(Date.now() / 1000),
      });
    }

    const delta = currentTimeMs - lastSampleMsRef.current;
    if (delta > 0 && delta < 3000) {
      accumulatedMsRef.current += delta;
    }
    lastSampleMsRef.current = currentTimeMs;

    const durationSec = track.duration_sec || 0;
    const listenedSec = accumulatedMsRef.current / 1000;
    const earned =
      durationSec >= 30 && (listenedSec >= 240 || listenedSec >= durationSec * 0.5);

    if (earned && !scrobbledRef.current) {
      scrobbledRef.current = true;
      void tauriApi.scrobbleTrack(config, {
        title: track.title,
        artist: track.artist,
        album: track.album ?? null,
        duration_sec: durationSec,
        played_at_unix: startedUnixRef.current || Math.floor(Date.now() / 1000),
      });
    }
  }, [anyEnabled, config, currentTimeMs, isPlaying, track]);

  return null;
};
