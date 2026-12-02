import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { LazyMotion, MotionConfig, domAnimation } from 'framer-motion';
import { useGlobalShortcuts } from './hooks/useGlobalShortcuts';
import { useNetworkStatus } from './hooks/useNetworkStatus';
import { useSleepTimer } from './hooks/useSleepTimer';
import { useTauriEventBridge } from './hooks/useTauriEventBridge';
import { usePlaybackActions } from './hooks/usePlaybackActions';
import { useLibraryActions } from './hooks/useLibraryActions';
import { useTrackEffects } from './hooks/useTrackEffects';
import { useAppSideEffects } from './hooks/useAppSideEffects';
import { isTauriRuntime, tauriApi } from './lib/tauri';
import {
  buildDemoSmartPlaylists,
  buildInitialStreak,
  DEMO_ID_SET,
  EMPTY_TRACK,
  extractYoutubeVideoId,
  mapSmartPlaylists,
} from './lib/appHelpers';
import {
  AiTrackFilterWatcher,
  ScrobbleWatcher,
  SleepTimerEndWatcher,
  SponsorBlockWatcher,
} from './components/watchers/PlaybackWatchers';
import { ErrorBoundary } from './components/ui/ErrorBoundary';
import { AppBanners } from './components/layout/AppBanners';
import { AppModalHost } from './components/layout/AppModalHost';
import { MainContentRouter } from './components/layout/MainContentRouter';
import { ZenLyricsShell } from './components/layout/ZenLyricsShell';
import { THEME_PRESETS, type ThemePresetId } from './lib/colorExtract';
import { Titlebar } from './components/layout/Titlebar';
import { Sidebar, type NavSection } from './components/layout/Sidebar';
import { RightPanel } from './components/layout/RightPanel';
import { PlayerDock } from './components/layout/PlayerDock';
import type {
  NocturneSettings,
  SettingsTab,
} from './components/modals/SettingsModal';
import type { ToastItem } from './components/ui/ToastContainer';
import type { TrackContextMenuState } from './components/ui/TrackContextMenu';
import { DEFAULT_EQ_GAINS, useNocturneStore } from './store/useNocturneStore';
import type {
  DownloadQueueItem,
  ErrorDiagnosis,
  ListeningStreakSummary,
  SearchResult,
} from './types/nocturne';
import {
  DEMO_PLAYLISTS,
  DEMO_TRACKS,
  DEMO_ZEN_LYRICS,
  type DemoLyricLine,
  type DemoPlaylist,
  type DemoTrack,
} from './data/mockLibrary';

type ActiveRoute =
  | { kind: 'nav'; section: NavSection }
  | { kind: 'search' }
  | { kind: 'playlist'; playlistId: string }
  | { kind: 'lyrics' };

function routesEqual(a: ActiveRoute, b: ActiveRoute): boolean {
  if (a.kind !== b.kind) return false;
  if (a.kind === 'nav' && b.kind === 'nav') return a.section === b.section;
  if (a.kind === 'playlist' && b.kind === 'playlist')
    return a.playlistId === b.playlistId;
  return true;
}

export function App() {
  const inTauri = isTauriRuntime();
  const [tracks, setTracks] = useState<DemoTrack[]>(() => (inTauri ? [] : DEMO_TRACKS));
  const [playlists, setPlaylists] = useState<DemoPlaylist[]>(() =>
    inTauri ? [] : DEMO_PLAYLISTS,
  );
  const [history, setHistory] = useState<ActiveRoute[]>([
    { kind: 'nav', section: 'home' },
  ]);
  const [historyIdx, setHistoryIdx] = useState(0);
  const [searchQuery, setSearchQuery] = useState('');
  const [showRightPanel, setShowRightPanel] = useState(() =>
    typeof window !== 'undefined' ? window.innerWidth >= 1024 : true,
  );
  const [rightPanelTab, setRightPanelTab] = useState<'queue' | 'lyrics'>('queue');
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [shortcutsOpen, setShortcutsOpen] = useState(false);
  const [commandPaletteOpen, setCommandPaletteOpen] = useState(false);
  const [sidebarCollapsed, setSidebarCollapsed] = useState<boolean>(() => {
    try {
      return localStorage.getItem('nocturne:sidebarCollapsed') === 'true';
    } catch {
      return false;
    }
  });
  const [settingsTab, setSettingsTab] = useState<SettingsTab>('audio');
  const [inspectedTrack, setInspectedTrack] = useState<DemoTrack | null>(null);
  const [remoteSearchResult, setRemoteSearchResult] = useState<SearchResult | null>(null);
  const [isSearching, setIsSearching] = useState(false);
  const [searchError, setSearchError] = useState<string | null>(null);
  const [ipcError, setIpcError] = useState<string | null>(null);
  const [ipcDiagnosis, setIpcDiagnosis] = useState<ErrorDiagnosis | null>(null);
  const [bannerSaved, setBannerSaved] = useState(false);
  const [removedPlaylistTrackBackup, setRemovedPlaylistTrackBackup] = useState<{
    playlistId: string;
    track: DemoTrack;
    index: number;
  } | null>(null);

  const [activeTrackId, setActiveTrackId] = useState<string>(() =>
    inTauri ? '' : DEMO_TRACKS[0].video_id,
  );
  const [trendingTracks, setTrendingTracks] = useState<DemoTrack[]>([]);
  const [exploreTracks, setExploreTracks] = useState<DemoTrack[]>([]);
  const [playHistoryIds, setPlayHistoryIds] = useState<string[]>(() =>
    inTauri ? [] : [DEMO_TRACKS[0].video_id, DEMO_TRACKS[1].video_id],
  );
  const [queueIds, setQueueIds] = useState<string[]>(() =>
    inTauri ? [] : DEMO_TRACKS.slice(1, 7).map((t) => t.video_id),
  );
  const [clearedQueueBackup, setClearedQueueBackup] = useState<string[] | null>(null);
  const [isPlaying, setIsPlaying] = useState(() => !inTauri);
  const [backendDurationMs, setBackendDurationMs] = useState(0);
  const [shuffle, setShuffle] = useState(false);
  const [repeatMode, setRepeatMode] = useState<'off' | 'all' | 'one'>('all');
  const [autoplayEnabled, setAutoplayEnabled] = useState(true);
  const [volume, setVolume] = useState(0.65);
  const [muted, setMuted] = useState(false);
  const [lyricOffsetMs, setLyricOffsetMs] = useState(0);
  const [lyricsLines, setLyricsLines] = useState<DemoLyricLine[]>(() =>
    inTauri ? [] : DEMO_ZEN_LYRICS,
  );
  const [isLoadingLyrics, setIsLoadingLyrics] = useState(false);
  const [lyricSource, setLyricSource] = useState<
    'BetterLyrics' | 'LyricsPlus' | 'LRCLIB' | 'YouTube Music' | 'None'
  >(() => (inTauri ? 'None' : 'LRCLIB'));
  const [detectedIntroMs, setDetectedIntroMs] = useState<number | null>(null);
  const [isSwitchingLyricSource, setIsSwitchingLyricSource] = useState(false);
  const [isBuffering, setIsBuffering] = useState(false);
  const [toasts, setToasts] = useState<ToastItem[]>([]);
  const [streak, setStreak] = useState<ListeningStreakSummary>(() =>
    buildInitialStreak(!inTauri),
  );
  const [streakIgniting, setStreakIgniting] = useState(false);
  const [smartPlaylists, setSmartPlaylists] = useState<DemoPlaylist[]>(() =>
    inTauri ? [] : buildDemoSmartPlaylists(),
  );
  const [contextMenu, setContextMenu] = useState<TrackContextMenuState | null>(null);
  const [isImportingPlaylist, setIsImportingPlaylist] = useState(false);
  const [playlistDlProgress, setPlaylistDlProgress] = useState<{
    completed: number;
    total: number;
  } | null>(null);
  const [downloadQueue, setDownloadQueue] = useState<DownloadQueueItem[]>([]);

  const setStoreSpeed = useNocturneStore((s) => s.setPlaybackSpeed);
  const setStoreEqGains = useNocturneStore((s) => s.setEqGains);

  const [settings, setSettings] = useState<NocturneSettings>({
    audioQuality: 'auto',
    normalizeVolume: true,
    crossfadeSec: 4,
    lruCachePath: '',
    lruLimitGb: 2.0,
    offlineDownloadsPath: '',
    discordRpcEnabled: true,
    preferYtdlp: false,
    closeToTray: false,
    ytmConnected: !inTauri,
    playbackSpeed: 1.0,
    eqGains: [...DEFAULT_EQ_GAINS],
    audioEngine: 'native',
    adaptiveAccent: (() => {
      try {
        const v = localStorage.getItem('nocturne:adaptiveAccent');
        return v === null ? true : v === 'true';
      } catch {
        return true;
      }
    })(),
    themePreset: (() => {
      try {
        const v = localStorage.getItem('nocturne:themePreset') as ThemePresetId | null;
        return v && v in THEME_PRESETS ? v : 'adaptive-tonal';
      } catch {
        return 'adaptive-tonal';
      }
    })(),
    ambientBackdrop: (() => {
      try {
        const v = localStorage.getItem('nocturne:ambientBackdrop');
        return v === null ? true : v === 'true';
      } catch {
        return true;
      }
    })(),
    dynamicGlass: (() => {
      try {
        const v = localStorage.getItem('nocturne:dynamicGlass');
        return v === null ? true : v === 'true';
      } catch {
        return true;
      }
    })(),
    excludeAiGenerated: (() => {
      try {
        return localStorage.getItem('nocturne:excludeAiGenerated') === 'true';
      } catch {
        return false;
      }
    })(),
    sponsorBlockAutoSkip: (() => {
      try {
        return localStorage.getItem('nocturne:sponsorBlockAutoSkip') === 'true';
      } catch {
        return false;
      }
    })(),
    scrobbleConfig: (() => {
      try {
        const raw = localStorage.getItem('nocturne:scrobbleConfig');
        return raw ? (JSON.parse(raw) as NocturneSettings['scrobbleConfig']) : undefined;
      } catch {
        return undefined;
      }
    })(),
    layoutDensity: (() => {
      try {
        return localStorage.getItem('nocturne:layoutDensity') === 'compact'
          ? 'compact'
          : 'comfortable';
      } catch {
        return 'comfortable';
      }
    })(),
  });

  const showToast = useCallback((message: string, kind: 'success' | 'info' = 'success') => {
    const id = Date.now() + Math.floor(Math.random() * 1000);
    setToasts((prev) => [...prev.slice(-2), { id, message, kind }]);
    window.setTimeout(() => {
      setToasts((prev) => prev.filter((t) => t.id !== id));
    }, 2600);
  }, []);

  const reportIpcError = useCallback((err: unknown) => {
    const raw = String(err);
    setIpcError(raw);
    setIpcDiagnosis(null);
    if (isTauriRuntime()) {
      void tauriApi.diagnoseErrorMessage(raw).then((diag) => {
        if (diag) setIpcDiagnosis(diag);
      });
    }
  }, []);

  const route = history[historyIdx];
  const isOnline = useNetworkStatus();

  const pauseFromSleepTimer = useCallback(() => {
    setIsPlaying(false);
    void tauriApi.togglePlayback().catch(reportIpcError);
  }, [reportIpcError]);

  const {
    sleepTimerChoice,
    setSleepTimerChoice,
    sleepTimerLabel,
    applySleepTimer,
  } = useSleepTimer({
    onPausePlayback: pauseFromSleepTimer,
    onError: reportIpcError,
    showToast,
  });

  useEffect(() => {
    const handleResize = () => {
      if (window.innerWidth < 1024) {
        setShowRightPanel(false);
      }
    };
    window.addEventListener('resize', handleResize);
    return () => window.removeEventListener('resize', handleResize);
  }, []);

  const currentTrack =
    tracks.find((t) => t.video_id === activeTrackId) ?? tracks[0] ?? EMPTY_TRACK;
  const durationMs =
    backendDurationMs > 0 ? backendDurationMs : currentTrack.duration_sec * 1000;

  const updateLyricOffsetMs = useCallback(
    (nextOffset: number) => {
      setLyricOffsetMs(nextOffset);
      if (!currentTrack.video_id) return;
      try {
        const raw = localStorage.getItem('nocturne_lyric_offsets_v1');
        const map = raw ? (JSON.parse(raw) as Record<string, number>) : {};
        if (nextOffset === 0) {
          delete map[currentTrack.video_id];
        } else {
          map[currentTrack.video_id] = nextOffset;
        }
        localStorage.setItem('nocturne_lyric_offsets_v1', JSON.stringify(map));
      } catch {
        // ignore storage quota errors
      }
    },
    [currentTrack.video_id],
  );

  const likedIdSet = useMemo(
    () => new Set(tracks.filter((t) => t.liked).map((t) => t.video_id)),
    [tracks],
  );
  const offlineIdSet = useMemo(
    () => new Set(tracks.filter((t) => t.offline).map((t) => t.video_id)),
    [tracks],
  );
  const liveInspectedTrack = inspectedTrack
    ? tracks.find((t) => t.video_id === inspectedTrack.video_id) ?? inspectedTrack
    : null;

  const skipSegmentsRef = useRef<{ startMs: number; endMs: number }[]>([]);
  const lastSkippedKeyRef = useRef<string>('');

  const upsertTracks = useCallback((incoming: DemoTrack[]) => {
    setTracks((prev) => {
      const existingIds = new Set(prev.map((t) => t.video_id));
      const additions = incoming.filter(
        (t) =>
          !existingIds.has(t.video_id) &&
          (!inTauri || !DEMO_ID_SET.has(t.video_id)),
      );
      return additions.length > 0 ? [...prev, ...additions] : prev;
    });
  }, [inTauri]);

  useTrackEffects({
    inTauri,
    isPlaying,
    currentTrack,
    route,
    trendingCount: trendingTracks.length,
    exploreCount: exploreTracks.length,
    playHistoryCount: playHistoryIds.length,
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
  });

  const queueTracks = useMemo(
    () =>
      queueIds
        .map((id) => tracks.find((t) => t.video_id === id))
        .filter((t): t is DemoTrack => Boolean(t)),
    [queueIds, tracks],
  );

  const pushRoute = useCallback(
    (nextRoute: ActiveRoute) => {
      if (routesEqual(history[historyIdx], nextRoute)) return;
      const sliced = history.slice(0, historyIdx + 1);
      setHistory([...sliced, nextRoute]);
      setHistoryIdx(sliced.length);
    },
    [history, historyIdx],
  );

  useTauriEventBridge({
    inTauri,
    tracks,
    audioQuality: settings.audioQuality,
    setTracks,
    setPlaylists,
    setSmartPlaylists,
    setStreak,
    setPlayHistoryIds,
    setActiveTrackId,
    setQueueIds,
    setShuffle,
    setRepeatMode,
    setAutoplayEnabled,
    setVolume,
    setIsPlaying,
    setBackendDurationMs,
    setSettings,
    setStoreSpeed,
    setStoreEqGains,
    setDownloadQueue,
    setPlaylistDlProgress,
    setIpcError,
    setIpcDiagnosis,
    upsertTracks,
  });

  const triggerStreakIgnition = useCallback(
    (nextDays: number) => {
      setStreakIgniting(true);
      showToast(`Streak ${nextDays} days active!`);
      window.setTimeout(() => setStreakIgniting(false), 1600);
    },
    [showToast],
  );

  const refreshStreakAndSmart = useCallback(async () => {
    if (!isTauriRuntime()) return;
    const [nextStreak, nextSmart] = await Promise.all([
      tauriApi.getListeningStreak().catch(() => null),
      tauriApi.getSmartPlaylists().catch(() => null),
    ]);
    if (nextStreak) {
      setStreak((prev) => {
        if (!prev.played_today && nextStreak.played_today && nextStreak.current_streak > 0) {
          triggerStreakIgnition(nextStreak.current_streak);
        }
        return nextStreak;
      });
    }
    if (nextSmart) {
      setSmartPlaylists(mapSmartPlaylists(nextSmart, ''));
    }
  }, [triggerStreakIgnition]);

  const recordTrackPlay = useCallback(
    (videoId: string) => {
      setPlayHistoryIds((prev) => [videoId, ...prev.filter((id) => id !== videoId)]);
      if (!isTauriRuntime()) {
        setStreak((prev) => {
          if (prev.played_today) return prev;
          const nextCount = prev.current_streak + 1;
          const updated7 = prev.recent_7_days.map((d, idx) =>
            idx === prev.recent_7_days.length - 1
              ? { ...d, played: true, play_count: d.play_count + 1 }
              : d,
          );
          triggerStreakIgnition(nextCount);
          return {
            ...prev,
            current_streak: nextCount,
            longest_streak: Math.max(prev.longest_streak, nextCount),
            played_today: true,
            at_risk: false,
            total_active_days: prev.total_active_days + 1,
            recent_7_days: updated7,
          };
        });
      }
    },
    [triggerStreakIgnition],
  );

  const {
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
  } = usePlaybackActions({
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
  });

  const {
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
  } = useLibraryActions({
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
  });

  const handleNextRef = useRef<() => void>(handleNext);
  const handlePrevRef = useRef<() => void>(handlePrev);
  useEffect(() => {
    handleNextRef.current = handleNext;
    handlePrevRef.current = handlePrev;
  }, [handleNext, handlePrev]);

  useAppSideEffects({
    searchQuery,
    settings,
    sidebarCollapsed,
    currentTrack,
    queueTracks,
    isPlaying,
    handleNextRef,
    handlePrevRef,
    setIsSearching,
    setSearchError,
    setRemoteSearchResult,
    setIsPlaying,
    reportIpcError,
  });

  const handleToggleCommandPalette = useCallback(
    () => setCommandPaletteOpen((v) => !v),
    [],
  );
  const handleToggleSidebar = useCallback(
    () => setSidebarCollapsed((v) => !v),
    [],
  );
  const handleGoBack = useCallback(
    () => setHistoryIdx((idx) => (idx > 0 ? idx - 1 : idx)),
    [],
  );
  const handleOpenLyrics = useCallback(
    () => pushRoute({ kind: 'lyrics' }),
    [pushRoute],
  );
  const handleOpenShortcuts = useCallback(
    () => setShortcutsOpen(true),
    [],
  );

  useGlobalShortcuts({
    durationMs,
    volume,
    isLyricsRoute: route.kind === 'lyrics',
    canGoBack: historyIdx > 0,
    modalOpen:
      settingsOpen || shortcutsOpen || commandPaletteOpen || Boolean(inspectedTrack),
    onToggleCommandPalette: handleToggleCommandPalette,
    onToggleSidebar: handleToggleSidebar,
    onTogglePlayState: setIsPlaying,
    onToggleMutedState: setMuted,
    onGoBack: handleGoBack,
    onOpenLyrics: handleOpenLyrics,
    onOpenShortcuts: handleOpenShortcuts,
    onNextRef: handleNextRef,
    onPrevRef: handlePrevRef,
    onError: reportIpcError,
  });

  const handleSearchSubmit = useCallback(async () => {
    const trimmed = searchQuery.trim();
    if (
      trimmed.includes('open.spotify.com/playlist/') ||
      trimmed.includes('open.spotify.com/album/')
    ) {
      await handleImportSpotifyUrl(trimmed);
      return;
    }
    const ytId = extractYoutubeVideoId(trimmed);
    if (ytId && isTauriRuntime()) {
      try {
        const res = await tauriApi.searchCatalog(ytId);
        if (res) {
          setRemoteSearchResult(res);
          const match = res.songs.find((s) => s.video_id === ytId) ?? res.songs[0];
          if (match) {
            handlePlayTrack({
              ...match,
              album: match.album ?? 'Single',
              year: new Date().getFullYear(),
              date_added: 'Today',
              accentColor: '#F43F5E',
              liked: false,
              offline: false,
            });
            return;
          }
        }
      } catch (err) {
        reportIpcError(err);
      }
    }
    pushRoute({ kind: 'search' });
  }, [handleImportSpotifyUrl, handlePlayTrack, pushRoute, reportIpcError, searchQuery]);

  if (route.kind === 'lyrics') {
    return (
      <ZenLyricsShell
        currentTrack={currentTrack}
        isPlaying={isPlaying}
        durationMs={durationMs}
        shuffle={shuffle}
        repeatMode={repeatMode}
        queueTracks={queueTracks}
        lyricsLines={lyricsLines}
        lyricOffsetMs={lyricOffsetMs}
        lyricSource={lyricSource}
        detectedIntroMs={detectedIntroMs}
        isSwitchingLyricSource={isSwitchingLyricSource}
        settings={settings}
        settingsOpen={settingsOpen}
        settingsTab={settingsTab}
        liveInspectedTrack={liveInspectedTrack}
        playlists={playlists}
        onBack={() => setHistoryIdx((idx) => (idx > 0 ? idx - 1 : 0))}
        onTogglePlay={handleTogglePlay}
        onPrev={handlePrev}
        onNext={handleNext}
        onToggleShuffle={() => {
          setShuffle((s) => {
            const next = !s;
            void tauriApi.setShuffle(next);
            return next;
          });
        }}
        onCycleRepeat={() =>
          setRepeatMode((r) => {
            const next = r === 'off' ? 'all' : r === 'all' ? 'one' : 'off';
            void tauriApi.setRepeatMode(next);
            return next;
          })
        }
        onToggleLike={handleToggleLike}
        onToggleOffline={handleToggleOffline}
        onSeekMs={handleSeek}
        onSelectTrack={handlePlayTrack}
        onAdjustOffsetMs={(deltaMs) => updateLyricOffsetMs(lyricOffsetMs + deltaMs)}
        onApplyOffsetMs={(nextOffset) => updateLyricOffsetMs(nextOffset)}
        onSwitchLyricSource={handleSwitchLyricSource}
        onSetLyricsLines={setLyricsLines}
        onSetLyricOffsetMs={setLyricOffsetMs}
        onSetLyricSource={setLyricSource}
        onSetIsSwitchingLyricSource={setIsSwitchingLyricSource}
        onCloseSettings={() => setSettingsOpen(false)}
        onYtmStatusChanged={(ytmConnected) =>
          setSettings((prev) => ({ ...prev, ytmConnected }))
        }
        onYtmAccountChanged={() => void refreshYtmLibrary()}
        onSaveSettings={handleSaveSettings}
        onCloseInspectedTrack={() => setInspectedTrack(null)}
        onAddToQueue={handleAddToQueue}
        onAddToPlaylist={handleAddTrackToPlaylist}
        onUpsertTracks={upsertTracks}
        onOpenLyricsForTrack={(track) => {
          handlePlayTrack(track);
          pushRoute({ kind: 'lyrics' });
        }}
        showToast={showToast}
        reportIpcError={reportIpcError}
      />
    );
  }

  const activeNav =
    route.kind === 'nav'
      ? route.section
      : route.kind === 'playlist'
        ? 'playlist'
        : 'search';

  const activePlaylist =
    route.kind === 'playlist'
      ? [...smartPlaylists, ...playlists].find((p) => p.id === route.playlistId) ?? playlists[0]
      : null;

  const getSectionTracks = (section: NavSection): DemoTrack[] => {
    if (section === 'liked') return tracks.filter((t) => t.liked);
    if (section === 'offline') return tracks.filter((t) => t.offline);
    if (section === 'history') {
      return playHistoryIds
        .map((id) => tracks.find((t) => t.video_id === id))
        .filter((t): t is DemoTrack => Boolean(t));
    }
    if (section === 'explore') {
      return exploreTracks.length > 0 ? exploreTracks : tracks.length > 4 ? tracks.slice(4) : tracks;
    }
    if (section === 'trending') {
      return trendingTracks.length > 0 ? trendingTracks : [...tracks].reverse();
    }
    return tracks;
  };

  return (
    <MotionConfig reducedMotion="user">
    <LazyMotion features={domAnimation}>
      <div
        data-density={settings.layoutDensity ?? 'comfortable'}
        className="h-screen w-screen bg-[var(--bg-canvas)] text-[var(--text-primary)] flex flex-col overflow-hidden"
      >
      <SponsorBlockWatcher
        inTauri={inTauri}
        enabled={Boolean(settings.sponsorBlockAutoSkip)}
        isPlaying={isPlaying}
        videoId={currentTrack.video_id}
        skipSegmentsRef={skipSegmentsRef}
        lastSkippedKeyRef={lastSkippedKeyRef}
      />
      <AiTrackFilterWatcher
        enabled={Boolean(settings.excludeAiGenerated)}
        track={currentTrack.video_id ? currentTrack : null}
        onSkipAiTrack={(skipped) => {
          showToast(`Skipped AI-flagged track: ${skipped.title}`, 'info');
          handleNext();
        }}
      />
      <ScrobbleWatcher
        config={settings.scrobbleConfig}
        track={currentTrack.video_id ? currentTrack : null}
        isPlaying={isPlaying}
      />
      <SleepTimerEndWatcher
        active={sleepTimerChoice === 'end'}
        isPlaying={isPlaying}
        durationMs={durationMs}
        onTriggerEnd={() => {
          setSleepTimerChoice('off');
          setIsPlaying(false);
          void tauriApi.togglePlayback().catch(reportIpcError);
          showToast('Sleep timer ended — playback paused', 'info');
        }}
      />
      <Titlebar
        searchQuery={searchQuery}
        onSearchChange={(q) => {
          setSearchQuery(q);
          if (route.kind !== 'search' && q.trim().length > 0) {
            pushRoute({ kind: 'search' });
          }
        }}
        onSearchSubmit={() => void handleSearchSubmit()}
        onSearchFocus={() => pushRoute({ kind: 'search' })}
        canGoBack={historyIdx > 0}
        canGoForward={historyIdx < history.length - 1}
        onBack={() => setHistoryIdx((i) => Math.max(0, i - 1))}
        onForward={() => setHistoryIdx((i) => Math.min(history.length - 1, i + 1))}
        onOpenSettings={() => {
          setSettingsTab('audio');
          setSettingsOpen(true);
        }}
        onOpenShortcuts={() => setShortcutsOpen(true)}
        ytmConnected={settings.ytmConnected}
        streak={streak}
        streakIgniting={streakIgniting}
        onOpenStats={() => pushRoute({ kind: 'nav', section: 'stats' })}
        onToggleYtmProfile={() => {
          setSettingsTab('account');
          setSettingsOpen(true);
        }}
      />

      <AppBanners
        ipcError={ipcError}
        ipcDiagnosis={ipcDiagnosis}
        isOnline={isOnline}
        currentTrack={currentTrack}
        isPlaying={isPlaying}
        removedPlaylistTrackBackup={removedPlaylistTrackBackup}
        onDismissIpcError={() => {
          setIpcError(null);
          setIpcDiagnosis(null);
        }}
        onSetPlaylists={setPlaylists}
        onDismissRemovedBackup={() => setRemovedPlaylistTrackBackup(null)}
        reportIpcError={reportIpcError}
      />

      <div className="flex-1 flex min-h-0 overflow-hidden">
        <ErrorBoundary panelName="Sidebar">
          <Sidebar
            activeNav={activeNav}
            activePlaylistId={route.kind === 'playlist' ? route.playlistId : null}
            playlists={playlists}
            smartPlaylists={smartPlaylists}
            offlineCount={tracks.filter((t) => t.offline).length}
            ytmConnected={settings.ytmConnected}
            isImportingPlaylist={isImportingPlaylist}
            collapsed={sidebarCollapsed}
            onToggleCollapse={() => setSidebarCollapsed((v) => !v)}
            onSelectNav={(section) => pushRoute({ kind: 'nav', section })}
            onSelectPlaylist={(playlistId) => pushRoute({ kind: 'playlist', playlistId })}
            onCreatePlaylist={handleCreatePlaylist}
            onImportSpotifyUrl={handleImportSpotifyUrl}
          />
        </ErrorBoundary>

        <main
          className="flex-1 overflow-y-auto px-7 py-6 bg-[var(--bg-canvas)] transition-[background-image,background-color] duration-700"
          style={{
            backgroundImage:
              settings.ambientBackdrop !== false
                ? 'radial-gradient(ellipse 80% 45% at 22% 0%, color-mix(in srgb, var(--ambient-c1) 34%, transparent), transparent 70%), radial-gradient(ellipse 75% 40% at 82% 0%, color-mix(in srgb, var(--ambient-c3) 26%, transparent), transparent 72%), radial-gradient(ellipse 85% 42% at 50% 0%, var(--accent-coral-glow), transparent 72%)'
                : 'radial-gradient(ellipse 85% 42% at 50% 0%, var(--accent-coral-glow), transparent 72%)',
          }}
        >
          <ErrorBoundary panelName="Main Content">
            <MainContentRouter
              route={route}
              inTauri={inTauri}
              searchQuery={searchQuery}
              tracks={tracks}
              playlists={playlists}
              activePlaylist={activePlaylist}
              activeTrackId={activeTrackId}
              currentTrack={currentTrack}
              isPlaying={isPlaying}
              settings={settings}
              remoteSearchResult={remoteSearchResult}
              isSearching={isSearching}
              searchError={searchError}
              likedIdSet={likedIdSet}
              offlineIdSet={offlineIdSet}
              playlistDlProgress={playlistDlProgress}
              bannerSaved={bannerSaved}
              streak={streak}
              streakIgniting={streakIgniting}
              downloadQueue={downloadQueue}
              getSectionTracks={getSectionTracks}
              onPushRoute={pushRoute}
              onSetSearchQuery={setSearchQuery}
              onPlayTrack={handlePlayTrack}
              onPlayAll={handlePlayAll}
              onToggleLike={handleToggleLike}
              onToggleOffline={handleToggleOffline}
              onAddTrackToPlaylist={handleAddTrackToPlaylist}
              onRemoveTrackFromPlaylist={handleRemoveTrackFromPlaylist}
              onUpsertTracks={upsertTracks}
              onInspectTrack={(track) => setInspectedTrack(track)}
              onOpenContextMenu={(track, x, y) => setContextMenu({ track, x, y })}
              onSetShuffle={setShuffle}
              onSetPlaylistDlProgress={setPlaylistDlProgress}
              onSetTracks={setTracks}
              onSetPlaylists={setPlaylists}
              onSetBannerSaved={setBannerSaved}
              onSetPlayHistoryIds={setPlayHistoryIds}
              onSetStreak={setStreak}
              onSetSmartPlaylists={setSmartPlaylists}
              onRefreshStreakAndSmart={refreshStreakAndSmart}
              onPauseDownload={handlePauseDownload}
              onResumeDownload={handleResumeDownload}
              onRetryDownload={handleRetryDownload}
              onCancelDownload={handleCancelDownload}
              onClearFinishedDownloads={handleClearFinishedDownloads}
              showToast={showToast}
              reportIpcError={reportIpcError}
            />
          </ErrorBoundary>
        </main>

        {showRightPanel && (
          <ErrorBoundary panelName="Queue & Lyrics Panel">
            <RightPanel
            currentTrack={currentTrack}
            queue={queueTracks}
            canUndoClear={clearedQueueBackup !== null}
            autoplayEnabled={autoplayEnabled}
            lyrics={lyricsLines}
            isLoadingLyrics={isLoadingLyrics}
            lyricOffsetMs={lyricOffsetMs}
            activeTab={rightPanelTab}
            onTabChange={setRightPanelTab}
            onToggleAutoplay={() =>
              setAutoplayEnabled((v) => {
                const next = !v;
                void tauriApi.setAutoplay(next).catch(reportIpcError);
                return next;
              })
            }
            onClearQueue={() => {
              setClearedQueueBackup(queueIds);
              setQueueIds([]);
              syncQueueToBackend([], currentTrack);
            }}
            onUndoClearQueue={() => {
              if (clearedQueueBackup) {
                setQueueIds(clearedQueueBackup);
                syncQueueToBackend(clearedQueueBackup, currentTrack);
                setClearedQueueBackup(null);
              }
            }}
            onSelectTrack={handlePlayTrack}
            onToggleLike={handleToggleLike}
            onSeekMs={handleSeek}
            onOpenLyricsView={() => pushRoute({ kind: 'lyrics' })}
            onInspectTrack={(track) => setInspectedTrack(track)}
            onReorderQueue={handleReorderQueue}
            onRemoveFromQueue={handleRemoveFromQueue}
            onCloseDrawer={() => setShowRightPanel(false)}
          />
          </ErrorBoundary>
        )}
      </div>

      <ErrorBoundary panelName="Player Dock" compact>
        <PlayerDock
        currentTrack={currentTrack}
        isPlaying={isPlaying}
        isBuffering={isBuffering}
        durationMs={durationMs}
        shuffle={shuffle}
        repeatMode={repeatMode}
        volume={volume}
        muted={muted}
        showRightPanel={showRightPanel}
        sleepTimerLabel={sleepTimerLabel}
        onSetSleepTimer={applySleepTimer}
        onTogglePlay={handleTogglePlay}
        onPrev={handlePrev}
        onNext={handleNext}
        onToggleShuffle={() => {
          setShuffle((s) => {
            const next = !s;
            void tauriApi.setShuffle(next);
            return next;
          });
        }}
        onCycleRepeat={() =>
          setRepeatMode((r) => {
            const next = r === 'off' ? 'all' : r === 'all' ? 'one' : 'off';
            void tauriApi.setRepeatMode(next);
            return next;
          })
        }
        onSeekMs={handleSeek}
        onVolumeChange={(v) => {
          setVolume(v);
          if (v > 0 && muted) setMuted(false);
          void tauriApi.setVolume(v);
        }}
        onToggleMute={() =>
          setMuted((m) => {
            const next = !m;
            void tauriApi.setVolume(next ? 0 : volume);
            return next;
          })
        }
        onToggleLike={handleToggleLike}
        onOpenZenMode={() => pushRoute({ kind: 'lyrics' })}
        onOpenMiniPlayer={() => {
          if (isTauriRuntime()) {
            void tauriApi.openMiniPlayer().catch(reportIpcError);
          } else {
            showToast('Floating Mini Player is available in the desktop app', 'info');
          }
        }}
        onToggleRightPanel={() => setShowRightPanel((v) => !v)}
        onInspectTrack={(track) => setInspectedTrack(track)}
      />
      </ErrorBoundary>

      <AppModalHost
        liveInspectedTrack={liveInspectedTrack}
        playlists={playlists}
        tracks={tracks}
        settingsOpen={settingsOpen}
        settingsTab={settingsTab}
        settings={settings}
        commandPaletteOpen={commandPaletteOpen}
        shortcutsOpen={shortcutsOpen}
        isPlaying={isPlaying}
        sidebarCollapsed={sidebarCollapsed}
        contextMenu={contextMenu}
        toasts={toasts}
        setInspectedTrack={setInspectedTrack}
        setSettingsOpen={setSettingsOpen}
        setSettingsTab={setSettingsTab}
        setSettings={setSettings}
        setCommandPaletteOpen={setCommandPaletteOpen}
        setShortcutsOpen={setShortcutsOpen}
        setSidebarCollapsed={setSidebarCollapsed}
        setContextMenu={setContextMenu}
        onPlayTrack={handlePlayTrack}
        onAddToQueue={handleAddToQueue}
        onPlayNext={handlePlayNext}
        onAddTrackToPlaylist={handleAddTrackToPlaylist}
        onToggleLike={handleToggleLike}
        onToggleOffline={handleToggleOffline}
        onTogglePlay={handleTogglePlay}
        onNext={handleNext}
        onPrev={handlePrev}
        onOpenLyrics={() => pushRoute({ kind: 'lyrics' })}
        onGoHome={() => pushRoute({ kind: 'nav', section: 'home' })}
        onSaveSettings={handleSaveSettings}
        onRefreshYtmLibrary={refreshYtmLibrary}
        upsertTracks={upsertTracks}
        showToast={showToast}
      />
    </div>
    </LazyMotion>
    </MotionConfig>
  );
}

export default App;
