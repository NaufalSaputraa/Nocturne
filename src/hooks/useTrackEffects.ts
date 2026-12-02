import { useEffect, useRef } from 'react';
import { tauriApi } from '../lib/tauri';
import type { DemoLyricLine, DemoTrack } from '../data/mockLibrary';
import type { NavSection } from '../components/layout/Sidebar';
import type { TrackMetadata } from '../types/nocturne';

interface UseTrackEffectsParams {
  inTauri: boolean;
  isPlaying: boolean;
  currentTrack: DemoTrack;
  route: { kind: string; section?: NavSection };
  trendingCount: number;
  exploreCount: number;
  playHistoryCount: number;
  skipSegmentsRef: React.MutableRefObject<{ startMs: number; endMs: number }[]>;
  lastSkippedKeyRef: React.MutableRefObject<string>;
  setLyricsLines: React.Dispatch<React.SetStateAction<DemoLyricLine[]>>;
  setLyricOffsetMs: React.Dispatch<React.SetStateAction<number>>;
  setLyricSource: React.Dispatch<
    React.SetStateAction<
      'BetterLyrics' | 'LyricsPlus' | 'LRCLIB' | 'YouTube Music' | 'None'
    >
  >;
  setIsLoadingLyrics: React.Dispatch<React.SetStateAction<boolean>>;
  setDetectedIntroMs: React.Dispatch<React.SetStateAction<number | null>>;
  setTrendingTracks: React.Dispatch<React.SetStateAction<DemoTrack[]>>;
  setExploreTracks: React.Dispatch<React.SetStateAction<DemoTrack[]>>;
  upsertTracks: (incoming: DemoTrack[]) => void;
}

export function useTrackEffects({
  inTauri,
  isPlaying,
  currentTrack,
  route,
  trendingCount,
  exploreCount,
  playHistoryCount,
  skipSegmentsRef,
  lastSkippedKeyRef,
  setLyricsLines,
  setLyricOffsetMs,
  setLyricSource,
  setIsLoadingLyrics,
  setDetectedIntroMs,
  setTrendingTracks,
  setExploreTracks,
  upsertTracks,
}: UseTrackEffectsParams): void {
  useEffect(() => {
    if (!currentTrack.video_id) return;
    try {
      const raw = localStorage.getItem('nocturne_lyric_offsets_v1');
      if (!raw) {
        setLyricOffsetMs(0);
        return;
      }
      const map = JSON.parse(raw) as Record<string, number>;
      setLyricOffsetMs(
        typeof map[currentTrack.video_id] === 'number' ? map[currentTrack.video_id] : 0,
      );
    } catch {
      setLyricOffsetMs(0);
    }
  }, [currentTrack.video_id, setLyricOffsetMs]);

  useEffect(() => {
    if (!inTauri || !currentTrack.video_id) {
      if (inTauri) {
        setLyricsLines([]);
        setLyricSource('None');
      }
      return;
    }

    let cancelled = false;
    setLyricsLines([]);
    setIsLoadingLyrics(true);
    void tauriApi
      .getSyncedLyrics(
        currentTrack.video_id,
        currentTrack.title,
        currentTrack.artist,
        currentTrack.duration_sec,
      )
      .then((payload) => {
        if (cancelled || !payload) return;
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
      })
      .catch(() => {
        if (cancelled) return;
        setLyricsLines([]);
        setLyricSource('None');
      })
      .finally(() => {
        if (!cancelled) setIsLoadingLyrics(false);
      });

    return () => {
      cancelled = true;
    };
  }, [
    inTauri,
    currentTrack.video_id,
    currentTrack.title,
    currentTrack.artist,
    currentTrack.duration_sec,
    setIsLoadingLyrics,
    setLyricOffsetMs,
    setLyricSource,
    setLyricsLines,
  ]);

  useEffect(() => {
    if (!inTauri || !currentTrack.video_id) {
      skipSegmentsRef.current = [];
      setDetectedIntroMs(null);
      return;
    }
    let cancelled = false;
    lastSkippedKeyRef.current = '';
    setDetectedIntroMs(null);
    void tauriApi
      .getSponsorblockSegments(currentTrack.video_id)
      .then((segs) => {
        if (cancelled) return;
        const list = segs ?? [];
        skipSegmentsRef.current = list;
        const leading = list.find(
          (s) =>
            (s.category === 'music_offtopic' || s.category === 'intro') &&
            s.startMs <= 1500 &&
            s.endMs - s.startMs > 500,
        );
        setDetectedIntroMs(leading ? leading.endMs : null);
      })
      .catch(() => {
        if (!cancelled) {
          skipSegmentsRef.current = [];
          setDetectedIntroMs(null);
        }
      });
    return () => {
      cancelled = true;
    };
  }, [inTauri, currentTrack.video_id, lastSkippedKeyRef, setDetectedIntroMs, skipSegmentsRef]);

  useEffect(() => {
    if (!inTauri) return;
    void tauriApi.setKeepAwakeEnabled(isPlaying);
  }, [inTauri, isPlaying]);

  const lastExploreHistoryCountRef = useRef<number>(-1);

  useEffect(() => {
    if (!inTauri || route.kind !== 'nav') return;
    const mapRemote = (items: TrackMetadata[]): DemoTrack[] =>
      items.map((t) => ({
        ...t,
        album: t.album ?? 'Single',
        year: new Date().getFullYear(),
        date_added: 'Today',
        accentColor: '#F43F5E',
        liked: false,
        offline: false,
      }));
    if (route.section === 'trending' && trendingCount === 0) {
      void tauriApi.getTrendingFeed().then((items) => {
        if (items && items.length > 0) {
          const mapped = mapRemote(items);
          setTrendingTracks(mapped);
          upsertTracks(mapped);
        }
      });
    } else if (
      route.section === 'explore' &&
      (exploreCount === 0 || lastExploreHistoryCountRef.current !== playHistoryCount)
    ) {
      lastExploreHistoryCountRef.current = playHistoryCount;
      void tauriApi.getExploreFeed().then((items) => {
        if (items && items.length > 0) {
          const mapped = mapRemote(items);
          setExploreTracks(mapped);
          upsertTracks(mapped);
        }
      });
    }
  }, [
    inTauri,
    route,
    trendingCount,
    exploreCount,
    playHistoryCount,
    setExploreTracks,
    setTrendingTracks,
    upsertTracks,
  ]);
}
