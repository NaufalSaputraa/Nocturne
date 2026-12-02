import React, { useEffect, useRef, useState } from 'react';
import {
  ArrowLeft,
  CheckCircle2,
  Crosshair,
  Heart,
  Languages,
  Minus,
  Pause,
  Play,
  Repeat,
  Repeat1,
  RotateCcw,
  Search,
  Share2,
  Shuffle,
  SkipBack,
  SkipForward,
  Sparkles,
  Square,
  Type,
  X,
} from 'lucide-react';
import { formatTimeSec } from '../lib/format';
import { useI18n } from '../lib/i18n';
import { isTauriRuntime, tauriApi } from '../lib/tauri';
import type { DemoTrack, LyricLine } from '../types/nocturne';
import { runWindowAction } from '../lib/windowControls';
import { AudioVisualizer } from '../components/ui/AudioVisualizer';
import {
  InteractiveLyricLine,
  findActiveLyricIndex,
} from '../components/lyrics/InteractiveLyricLine';
import { LyricPosterModal } from '../components/modals/LyricPosterModal';

export interface ZenLyricsViewProps {
  currentTrack: DemoTrack;
  isPlaying: boolean;
  currentTimeMs: number;
  durationMs: number;
  shuffle: boolean;
  repeatMode: 'off' | 'all' | 'one';
  upNext: DemoTrack[];
  lyrics: LyricLine[];
  lyricSource: 'BetterLyrics' | 'LyricsPlus' | 'LRCLIB' | 'YouTube Music' | 'None';
  lyricOffsetMs: number;
  detectedIntroMs?: number | null;
  isSwitchingLyricSource?: boolean;
  ambientBackdrop?: boolean;
  onBack: () => void;
  onOpenFullQueue?: () => void;
  onInspectTrack?: (track: DemoTrack) => void;
  onTogglePlay: () => void;
  onPrev: () => void;
  onNext: () => void;
  onToggleShuffle: () => void;
  onCycleRepeat: () => void;
  onToggleLike: (videoId: string) => void;
  onSeekMs: (timeMs: number) => void;
  onSelectTrack: (track: DemoTrack) => void;
  onAdjustOffsetMs: (deltaMs: number) => void;
  onApplyOffsetMs?: (offsetMs: number) => void;
  onSwitchLyricSource?: (source: 'betterlyrics' | 'lyricsplus' | 'lrclib' | 'ytm') => void;
  onSearchCustomLyrics?: (title: string, artist: string) => void;
}

const HANGUL_INITIALS = [
  'g', 'kk', 'n', 'd', 'tt', 'r', 'm', 'b', 'pp', 's', 'ss', '', 'j', 'jj', 'ch', 'k', 't', 'p', 'h',
];
const HANGUL_MEDIALS = [
  'a', 'ae', 'ya', 'yae', 'eo', 'e', 'yeo', 'ye', 'o', 'wa', 'wae', 'oe', 'yo', 'u', 'wo', 'we', 'wi', 'yu', 'eu', 'ui', 'i',
];
const HANGUL_FINALS = [
  '', 'k', 'k', 'ks', 'n', 'nj', 'nh', 't', 'l', 'lk', 'lm', 'lb', 'ls', 'lt', 'lp', 'lh', 'm', 'p', 'ps', 't', 't', 'ng', 't', 't', 'k', 't', 'p', 't',
];

function romanizeFallback(line: string): string {
  let out = '';
  for (const ch of line) {
    const code = ch.charCodeAt(0);
    if (code >= 0xac00 && code <= 0xd7a3) {
      const idx = code - 0xac00;
      const l = Math.floor(idx / (21 * 28));
      const v = Math.floor((idx % (21 * 28)) / 28);
      const t = idx % 28;
      out += HANGUL_INITIALS[l] + HANGUL_MEDIALS[v] + HANGUL_FINALS[t];
    } else {
      out += ch;
    }
  }
  return out;
}

const RING_RADIUS = 150;
const RING_CIRCUMFERENCE = 2 * Math.PI * RING_RADIUS;

export const ZenLyricsView: React.FC<ZenLyricsViewProps> = ({
  currentTrack,
  isPlaying,
  currentTimeMs,
  durationMs,
  shuffle,
  repeatMode,
  upNext,
  lyrics,
  lyricSource,
  lyricOffsetMs,
  detectedIntroMs = null,
  isSwitchingLyricSource = false,
  ambientBackdrop = true,
  onBack,
  onOpenFullQueue,
  onInspectTrack,
  onTogglePlay,
  onPrev,
  onNext,
  onToggleShuffle,
  onCycleRepeat,
  onToggleLike,
  onSeekMs,
  onSelectTrack,
  onAdjustOffsetMs,
  onApplyOffsetMs,
  onSwitchLyricSource,
  onSearchCustomLyrics,
}) => {
  const { t } = useI18n();
  const [autoScroll, setAutoScroll] = useState(true);
  const [largeText, setLargeText] = useState(false);
  const [showTranslation, setShowTranslation] = useState(false);
  const [translatedLines, setTranslatedLines] = useState<string[]>([]);
  const [translating, setTranslating] = useState(false);
  const [showRomanized, setShowRomanized] = useState(false);
  const [romanizedLines, setRomanizedLines] = useState<string[]>([]);
  const [posterOpen, setPosterOpen] = useState(false);
  const [lyricSearchOpen, setLyricSearchOpen] = useState(false);
  const [customTitle, setCustomTitle] = useState(currentTrack.title);
  const [customArtist, setCustomArtist] = useState(currentTrack.artist);
  const [userScrolled, setUserScrolled] = useState(false);
  const manualScrollTimerRef = useRef<number | null>(null);

  const [prevTrackState, setPrevTrackState] = useState({
    id: currentTrack.video_id,
    title: currentTrack.title,
    artist: currentTrack.artist,
  });
  if (
    prevTrackState.id !== currentTrack.video_id ||
    prevTrackState.title !== currentTrack.title ||
    prevTrackState.artist !== currentTrack.artist
  ) {
    setPrevTrackState({
      id: currentTrack.video_id,
      title: currentTrack.title,
      artist: currentTrack.artist,
    });
    setCustomTitle(currentTrack.title);
    setCustomArtist(currentTrack.artist);
    setLyricSearchOpen(false);
    setUserScrolled(false);
  }

  useEffect(() => {
    return () => {
      if (manualScrollTimerRef.current !== null) {
        window.clearTimeout(manualScrollTimerRef.current);
      }
    };
  }, []);

  const handleManualLyricsScroll = () => {
    if (!autoScroll) return;
    setUserScrolled(true);
    if (manualScrollTimerRef.current !== null) {
      window.clearTimeout(manualScrollTimerRef.current);
    }
    manualScrollTimerRef.current = window.setTimeout(() => {
      setUserScrolled(false);
    }, 4500);
  };

  useEffect(() => {
    if (posterOpen) return;
    const handleEsc = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.preventDefault();
        onBack();
      }
    };
    window.addEventListener('keydown', handleEsc);
    return () => window.removeEventListener('keydown', handleEsc);
  }, [posterOpen, onBack]);
  const activeLineRef = useRef<HTMLDivElement>(null);

  const [prevLyricsKey, setPrevLyricsKey] = useState({ id: currentTrack.video_id, lyrics });
  if (prevLyricsKey.id !== currentTrack.video_id || prevLyricsKey.lyrics !== lyrics) {
    setPrevLyricsKey({ id: currentTrack.video_id, lyrics });
    setTranslatedLines([]);
    setShowTranslation(false);
    setRomanizedLines([]);
    setShowRomanized(false);
  }

  const handleToggleRomanize = async () => {
    if (showRomanized) {
      setShowRomanized(false);
      return;
    }
    setShowRomanized(true);
    if (romanizedLines.length === lyrics.length || lyrics.length === 0) return;
    if (isTauriRuntime()) {
      try {
        const res = await tauriApi.romanizeLyrics(lyrics.map((l) => l.text));
        if (res && res.length > 0) {
          setRomanizedLines(res);
          return;
        }
      } catch {
        // Fallback below
      }
    }
    setRomanizedLines(lyrics.map((l) => romanizeFallback(l.text)));
  };

  const handleToggleTranslation = async () => {
    if (showTranslation) {
      setShowTranslation(false);
      return;
    }
    setShowTranslation(true);
    if (translatedLines.length === lyrics.length || lyrics.length === 0) return;
    setTranslating(true);
    try {
      const targetLang = navigator.language.split('-')[0] || 'en';
      const out = await tauriApi.translateLyrics(
        lyrics.map((l) => l.text),
        targetLang,
      );
      setTranslatedLines(out ?? []);
    } catch {
      // Non-blocking fallback when offline or outside Tauri
    } finally {
      setTranslating(false);
    }
  };

  const progress =
    durationMs > 0 ? Math.min(1, Math.max(0, currentTimeMs / durationMs)) : 0;
  const dashOffset = RING_CIRCUMFERENCE * (1 - progress);
  const angleRad = progress * Math.PI * 2;
  const knobX = 160 + RING_RADIUS * Math.sin(angleRad);
  const knobY = 160 - RING_RADIUS * Math.cos(angleRad);

  const effectiveTimeMs = currentTimeMs + lyricOffsetMs;
  const activeIdx = findActiveLyricIndex(lyrics, effectiveTimeMs);

  useEffect(() => {
    if (autoScroll && !userScrolled && activeLineRef.current?.scrollIntoView) {
      activeLineRef.current.scrollIntoView({ behavior: 'smooth', block: 'center' });
    }
  }, [activeIdx, autoScroll, userScrolled]);

  const handleRingClick = (e: React.MouseEvent<SVGSVGElement>) => {
    const rect = e.currentTarget.getBoundingClientRect();
    const cx = rect.left + rect.width / 2;
    const cy = rect.top + rect.height / 2;
    const dx = e.clientX - cx;
    const dy = e.clientY - cy;
    let theta = Math.atan2(dx, -dy);
    if (theta < 0) theta += Math.PI * 2;
    onSeekMs(Math.round((theta / (Math.PI * 2)) * durationMs));
  };

  return (
    <div className="h-screen w-screen bg-[var(--bg-canvas)] text-[#FAFAFA] flex flex-col overflow-hidden select-none relative">
      {ambientBackdrop && (
        <div
          data-testid="ambient-flowing-backdrop"
          aria-hidden="true"
          className="absolute inset-0 pointer-events-none overflow-hidden z-0"
        >
          <div
            className="absolute -top-1/4 -left-1/4 w-[65%] h-[65%] rounded-full opacity-45 blur-3xl animate-ambient-drift"
            style={{
              background:
                'radial-gradient(circle, var(--ambient-c1) 0%, transparent 70%)',
            }}
          />
          <div
            className="absolute top-1/4 -right-1/4 w-[60%] h-[60%] rounded-full opacity-40 blur-3xl animate-ambient-drift"
            style={{
              animationDelay: '-7s',
              background:
                'radial-gradient(circle, var(--ambient-c2) 0%, var(--ambient-c3) 45%, transparent 72%)',
            }}
          />
          <div
            className="absolute -bottom-1/4 left-1/4 w-[65%] h-[60%] rounded-full opacity-40 blur-3xl animate-ambient-drift"
            style={{
              animationDelay: '-14s',
              background:
                'radial-gradient(circle, var(--ambient-c4) 0%, var(--ambient-c5) 50%, transparent 75%)',
            }}
          />
          <div className="absolute inset-0 bg-[#0B0B0F]/65 backdrop-blur-2xl" />
        </div>
      )}

      {/* Top Window Header */}
      <header
        data-tauri-drag-region
        className="h-14 min-h-[56px] w-full px-6 flex items-center justify-between border-b border-white/[0.08] bg-[var(--bg-canvas)]/70 backdrop-blur-md z-30 relative"
      >
        <div className="flex items-center gap-3">
          <button
            type="button"
            onClick={onBack}
            className="inline-flex items-center gap-2 px-4 py-1.5 rounded-lg bg-[#18181B] border border-[#27272A] text-sm text-[#FAFAFA] hover:bg-[#222226] transition-colors whitespace-nowrap"
          >
            <ArrowLeft className="w-4 h-4 text-[#A1A1AA]" />
            <span className="font-medium">Back to Library</span>
          </button>
        </div>

        <div className="inline-flex items-center gap-2 px-3 py-1 rounded-lg bg-[#18181B] border border-[#27272A]">
          <span className="w-1.5 h-1.5 rounded-full bg-[var(--accent-coral)]" />
          <span className="text-xs font-medium text-[#A1A1AA] whitespace-nowrap">
            Direct stream
          </span>
        </div>

        <div className="flex items-center gap-3">
          {detectedIntroMs && detectedIntroMs > 500 && lyricOffsetMs === 0 && onApplyOffsetMs && (
            <button
              type="button"
              onClick={() => onApplyOffsetMs(-detectedIntroMs)}
              title="Detected MV intro before music starts — apply timing offset"
              className="inline-flex items-center gap-1 px-2.5 py-1 rounded-lg bg-[var(--accent-coral)]/15 border border-[var(--accent-coral)]/40 text-[11px] font-medium text-[var(--accent-coral-text)] hover:bg-[var(--accent-coral)]/25 transition-colors whitespace-nowrap"
            >
              <Sparkles className="w-3 h-3" />
              <span>Sync Intro (-{(detectedIntroMs / 1000).toFixed(1)}s)</span>
            </button>
          )}
          <div className="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-lg glass-overlay text-xs">
            <span className="text-[var(--text-muted)] whitespace-nowrap">Timing</span>
            <button
              type="button"
              onClick={() => onAdjustOffsetMs(-100)}
              className="px-1.5 py-0.5 rounded bg-[var(--bg-elevated)] hover:bg-[#27272A] text-[var(--text-primary)] font-mono tabular-nums whitespace-nowrap"
              title="Show lyrics 100ms earlier"
            >
              -100ms
            </button>
            <span className="font-mono tabular-nums min-w-[54px] px-1.5 py-0.5 rounded bg-[var(--bg-canvas)] border border-[var(--border-subtle)] text-center text-[11px] font-semibold text-[var(--accent-coral-text)]">
              {lyricOffsetMs > 0 ? `+${lyricOffsetMs}ms` : `${lyricOffsetMs}ms`}
            </span>
            <button
              type="button"
              onClick={() => onAdjustOffsetMs(100)}
              className="px-1.5 py-0.5 rounded bg-[var(--bg-elevated)] hover:bg-[#27272A] text-[var(--text-primary)] font-mono tabular-nums whitespace-nowrap"
              title="Show lyrics 100ms later"
            >
              +100ms
            </button>
            {onApplyOffsetMs && lyrics.length > 0 && (
              <button
                type="button"
                onClick={() => {
                  const targetOffset =
                    Math.round((lyrics[0].start_time_ms - currentTimeMs) / 50) * 50;
                  onApplyOffsetMs(targetOffset);
                }}
                title="Align first lyric line to current playback position"
                className="inline-flex items-center gap-1 px-1.5 py-0.5 rounded bg-[var(--bg-elevated)] hover:bg-[#27272A] text-[var(--accent-coral-text)] font-medium whitespace-nowrap"
              >
                <Crosshair className="w-3 h-3" />
                <span>{t('zen.syncHere')}</span>
              </button>
            )}
            {onApplyOffsetMs && lyricOffsetMs !== 0 && (
              <button
                type="button"
                onClick={() => onApplyOffsetMs(0)}
                aria-label="Reset lyric timing offset"
                title="Reset timing to 0ms"
                className="p-1 rounded bg-[var(--bg-elevated)] hover:bg-[#27272A] text-[var(--text-muted)] hover:text-white"
              >
                <RotateCcw className="w-3 h-3" />
              </button>
            )}
          </div>

          <div className="flex items-center border-l border-[#27272A] pl-2">
            <button
              type="button"
              onClick={() => void runWindowAction('minimize')}
              aria-label="Minimize"
              title="Minimize"
              className="w-11 h-8 flex items-center justify-center text-[#A1A1AA] hover:bg-[#27272A] hover:text-white rounded"
            >
              <Minus className="w-3.5 h-3.5" />
            </button>
            <button
              type="button"
              onClick={() => void runWindowAction('toggleMaximize')}
              aria-label="Maximize"
              title="Maximize"
              className="w-11 h-8 flex items-center justify-center text-[#A1A1AA] hover:bg-[#27272A] hover:text-white rounded"
            >
              <Square className="w-3 h-3" />
            </button>
            <button
              type="button"
              onClick={() => void runWindowAction('close')}
              aria-label="Close"
              title="Close"
              className="w-11 h-8 flex items-center justify-center text-[#A1A1AA] hover:bg-[#E81123] hover:text-white rounded"
            >
              <X className="w-3.5 h-3.5" />
            </button>
          </div>
        </div>
      </header>

      {/* Main 2-Column Stage */}
      <main className="flex-1 flex flex-col lg:flex-row w-full min-h-0 overflow-y-auto lg:overflow-hidden relative z-10">
        {/* Left Column (45%): Vinyl Deck & Radial Seek Ring */}
        <section className="w-full lg:w-[45%] lg:max-w-[580px] lg:h-full p-6 lg:p-8 flex flex-col justify-between items-center border-b lg:border-b-0 lg:border-r border-white/[0.08] bg-transparent relative shrink-0">
          <div className="relative flex flex-col items-center justify-center mt-2 z-10">
            <div className="relative w-[260px] h-[260px] sm:w-[300px] sm:h-[300px] lg:w-[320px] lg:h-[320px] flex items-center justify-center">
              <svg
                onClick={handleRingClick}
                onPointerDown={(e) => {
                  e.currentTarget.setPointerCapture?.(e.pointerId);
                  handleRingClick(e);
                }}
                onPointerMove={(e) => {
                  if (e.buttons === 1) handleRingClick(e);
                }}
                onKeyDown={(e) => {
                  if (e.key === 'ArrowRight') {
                    e.preventDefault();
                    onSeekMs(Math.min(durationMs, currentTimeMs + 5_000));
                  } else if (e.key === 'ArrowLeft') {
                    e.preventDefault();
                    onSeekMs(Math.max(0, currentTimeMs - 5_000));
                  }
                }}
                tabIndex={0}
                className="w-full h-full -rotate-90 cursor-pointer rounded-full focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent-coral-text)]"
                viewBox="0 0 320 320"
                // oxlint-disable-next-line jsx-a11y/prefer-tag-over-role -- custom SVG circular radial seek ring
                role="slider"
                aria-label="Radial seek ring"
                aria-valuemin={0}
                aria-valuemax={durationMs}
                aria-valuenow={Math.round(currentTimeMs)}
                aria-valuetext={`${formatTimeSec(currentTimeMs / 1000)} of ${formatTimeSec(durationMs / 1000)}`}
              >
                <circle
                  cx="160"
                  cy="160"
                  r={RING_RADIUS}
                  fill="transparent"
                  stroke="#27272A"
                  strokeWidth="3.5"
                />
                <circle
                  cx="160"
                  cy="160"
                  r={RING_RADIUS}
                  fill="transparent"
                  stroke="var(--accent-coral)"
                  strokeDasharray={RING_CIRCUMFERENCE.toFixed(2)}
                  strokeDashoffset={dashOffset.toFixed(2)}
                  strokeLinecap="round"
                  strokeWidth="3.5"
                />
              </svg>

              <div
                style={{ left: `${knobX - 7}px`, top: `${knobY - 7}px` }}
                className="absolute w-3.5 h-3.5 rounded-full bg-white border border-[#18181B] pointer-events-none"
              />

              <div className="absolute w-[280px] h-[280px] rounded-full overflow-hidden bg-[#09090B] border border-[#27272A] flex items-center justify-center pointer-events-none">
                <div className="absolute inset-0 vinyl-grooves rounded-full z-10" />
                <div
                  className={`w-full h-full rounded-full overflow-hidden ${
                    isPlaying ? 'animate-vinyl-spin' : 'animate-vinyl-paused'
                  }`}
                >
                  <img
                    src={currentTrack.thumbnail_url}
                    alt={currentTrack.title}
                    className="w-full h-full aspect-square object-cover rounded-full"
                  />
                </div>
                <div className="absolute z-20 w-16 h-16 rounded-full bg-[#18181B] border-2 border-[#27272A] flex flex-col items-center justify-center gap-1">
                  <span className="text-[8px] font-mono text-[#A1A1AA] font-semibold">
                    Nocturne
                  </span>
                  <div className="w-2.5 h-2.5 rounded-full bg-[#121212] border border-[#3F3F46]" />
                </div>
              </div>
            </div>

            <div className="w-[260px] flex items-center justify-between mt-3 px-2 font-mono text-xs tabular-nums">
              <span className="text-[#FAFAFA] font-medium">
                {formatTimeSec(currentTimeMs / 1000)}
              </span>
              <span className="text-[#8E8E98]">
                {formatTimeSec(durationMs / 1000)}
              </span>
            </div>

            <div className="flex items-center justify-center gap-7 mt-5">
              <button
                type="button"
                onClick={onToggleShuffle}
                aria-label="Shuffle"
                className={`p-1.5 transition-colors ${
                  shuffle ? 'text-[var(--accent-coral)]' : 'text-[#8E8E98] hover:text-white'
                }`}
              >
                <Shuffle className="w-5 h-5" />
              </button>
              <button
                type="button"
                onClick={onPrev}
                aria-label="Previous"
                className="p-1.5 text-[#A1A1AA] hover:text-white transition-colors"
              >
                <SkipBack className="w-5 h-5 fill-current" />
              </button>
              <button
                type="button"
                onClick={onTogglePlay}
                aria-label={isPlaying ? 'Pause' : 'Play'}
                className="w-12 h-12 rounded-full bg-white text-black flex items-center justify-center hover:bg-[#E4E4E7] transition-colors"
              >
                {isPlaying ? (
                  <Pause className="w-5 h-5 fill-current" />
                ) : (
                  <Play className="w-5 h-5 fill-current ml-0.5" />
                )}
              </button>
              <button
                type="button"
                onClick={onNext}
                aria-label="Next"
                className="p-1.5 text-[#A1A1AA] hover:text-white transition-colors"
              >
                <SkipForward className="w-5 h-5 fill-current" />
              </button>
              <button
                type="button"
                onClick={onCycleRepeat}
                aria-label={`Repeat: ${repeatMode}`}
                className={`p-1.5 relative transition-colors ${
                  repeatMode !== 'off'
                    ? 'text-[var(--accent-coral)]'
                    : 'text-[#8E8E98] hover:text-white'
                }`}
              >
                {repeatMode === 'one' ? (
                  <Repeat1 className="w-5 h-5" />
                ) : (
                  <Repeat className="w-5 h-5" />
                )}
                {repeatMode !== 'off' && (
                  <span className="absolute bottom-0.5 right-1 w-1 h-1 rounded-full bg-[var(--accent-coral)]" />
                )}
              </button>
              <button
                type="button"
                onClick={() => onToggleLike(currentTrack.video_id)}
                aria-label="Like"
                className={`p-1.5 rounded-lg transition-colors ${
                  currentTrack.liked
                    ? 'text-[var(--accent-coral)] hover:bg-[#222226]'
                    : 'text-[#8E8E98] hover:text-white hover:bg-[#222226]'
                }`}
              >
                <Heart
                  className={`w-5 h-5 ${currentTrack.liked ? 'fill-[var(--accent-coral)]' : ''}`}
                />
              </button>
            </div>
          </div>

          <div className="w-full mt-auto pt-5 border-t border-[#27272A]/60 z-10">
            <div className="flex items-center justify-between mb-3 px-1">
              <span className="text-xs text-[#8E8E98] font-medium whitespace-nowrap">
                Up next
              </span>
              <button
                type="button"
                onClick={onOpenFullQueue ?? onBack}
                className="text-xs text-[#A1A1AA] hover:text-white transition-colors font-medium whitespace-nowrap"
              >
                Full Queue
              </button>
            </div>
            <div className="grid grid-cols-3 gap-2.5 w-full">
              {upNext.slice(0, 3).map((track) => (
                <button
                  key={track.video_id}
                  type="button"
                  onClick={() => onSelectTrack(track)}
                  className="bg-[#18181B] border border-[#27272A] rounded-xl p-2.5 flex items-center gap-2.5 hover:bg-[#222226] transition-colors text-left group min-w-0"
                >
                  <img
                    src={track.thumbnail_url}
                    alt={track.title}
                    className="w-9 h-9 rounded-full aspect-square object-cover shrink-0"
                  />
                  <div className="min-w-0 flex-1">
                    <p className="text-xs font-semibold text-[#FAFAFA] truncate">
                      {track.title}
                    </p>
                    <div className="flex items-center justify-between text-[11px] text-[#8E8E98]">
                      <span className="truncate">{track.artist}</span>
                      <span className="font-mono tabular-nums ml-1 shrink-0">
                        {formatTimeSec(track.duration_sec)}
                      </span>
                    </div>
                  </div>
                </button>
              ))}
            </div>
          </div>
        </section>

        {/* Right Column (55%): Character-by-Character Synced Lyrics */}
        <section className="w-full lg:w-[55%] h-full p-6 lg:p-10 flex flex-col justify-between bg-transparent relative overflow-hidden">
          <div className="flex items-start justify-between z-10">
            <div>
              {onInspectTrack ? (
                <button
                  type="button"
                  onClick={() => onInspectTrack(currentTrack)}
                  title="View track details"
                  className="text-left text-3xl font-semibold text-[#FAFAFA] hover:text-[var(--accent-coral)] transition-colors"
                >
                  {currentTrack.title}
                </button>
              ) : (
                <h1 className="text-3xl font-semibold text-[#FAFAFA]">
                  {currentTrack.title}
                </h1>
              )}
              <p className="text-sm font-medium text-[#A1A1AA] mt-1 flex items-center gap-2">
                <span>{currentTrack.artist}</span>
                <span className="text-[#3F3F46]">•</span>
                <span className="text-[#8E8E98]">{currentTrack.album}</span>
                <span className="text-[#3F3F46]">•</span>
                <span className="text-xs text-[#8E8E98] font-mono tabular-nums">
                  {currentTrack.year}
                </span>
                <AudioVisualizer isPlaying={isPlaying} bars={16} className="ml-2" />
              </p>
            </div>

            {lyrics.length > 0 && lyricSource !== 'None' ? (
              <div className="inline-flex items-center gap-1.5 px-3 py-1 rounded-lg bg-[#18181B] border border-[#27272A] text-emerald-400 text-xs font-medium whitespace-nowrap">
                <span className="w-1.5 h-1.5 rounded-full bg-emerald-400" />
                <span>Synced lyrics</span>
              </div>
            ) : (
              <div className="inline-flex items-center gap-1.5 px-3 py-1 rounded-lg bg-[#18181B] border border-[#27272A] text-[var(--text-muted)] text-xs font-medium whitespace-nowrap">
                <span className="w-1.5 h-1.5 rounded-full bg-[var(--text-muted)]" />
                <span>No synced lyrics</span>
              </div>
            )}
          </div>

          <div
            onWheel={handleManualLyricsScroll}
            onTouchMove={handleManualLyricsScroll}
            className="my-auto py-6 px-5 lyrics-mask flex flex-col space-y-5 z-10 max-h-[580px] overflow-y-auto no-scrollbar relative"
          >
            {lyrics.length === 0 ? (
              <div className="py-16 text-center">
                <p className="text-base font-medium text-[#A1A1AA]">
                  Instrumental or no synced lyrics available
                </p>
                <p className="text-xs text-[#8E8E98] mt-1">
                  Enjoy the music in distraction-free mode.
                </p>
              </div>
            ) : (
              lyrics.map((line, idx) => {
                const isActive = idx === activeIdx;
                const isPast = effectiveTimeMs >= line.end_time_ms;
                const distance = activeIdx >= 0 ? Math.abs(idx - activeIdx) : 0;
                const falloffClass =
                  autoScroll && !userScrolled && activeIdx >= 0
                    ? distance === 0
                      ? 'scale-100 opacity-100'
                      : distance === 1
                        ? 'scale-[0.97] opacity-65'
                        : distance === 2
                          ? 'scale-[0.94] opacity-42'
                          : 'scale-[0.92] opacity-26'
                    : 'scale-100 opacity-100';
                return (
                  <div
                    key={`${line.start_time_ms}-${idx}`}
                    ref={isActive ? activeLineRef : undefined}
                    className={`transition-[transform,opacity] duration-300 ease-out ${falloffClass}`}
                    style={{
                      transitionDelay: `${Math.min(distance * 18, 90)}ms`,
                      transformOrigin: line.voice === 'counter' ? 'right center' : 'left center',
                    }}
                  >
                    <InteractiveLyricLine
                      text={line.text}
                      startTimeMs={line.start_time_ms}
                      endTimeMs={line.end_time_ms}
                      currentTimeMs={effectiveTimeMs}
                      isActive={isActive}
                      isPast={isPast}
                      words={line.words}
                      voice={line.voice}
                      bgText={line.bg_text}
                      bgWords={line.bg_words}
                      fontSizeClass={largeText ? 'text-[32px]' : 'text-[28px]'}
                      tabIndex={isActive || (activeIdx === -1 && idx === 0) ? 0 : -1}
                      onClickLine={(t) => onSeekMs(Math.max(0, t - lyricOffsetMs))}
                    />
                    {showRomanized && romanizedLines[idx] && romanizedLines[idx] !== line.text && (
                      <p
                        className={`mt-1 text-xs font-mono transition-colors ${
                          line.voice === 'counter' ? 'text-right' : ''
                        } ${
                          isActive ? 'text-[#EDEDED]/90' : 'text-[#8E8E98]'
                        }`}
                      >
                        {romanizedLines[idx]}
                      </p>
                    )}
                    {showTranslation && translatedLines[idx] && (
                      <p
                        className={`mt-1 text-sm transition-colors ${
                          line.voice === 'counter' ? 'text-right' : ''
                        } ${
                          isActive ? 'text-[var(--accent-coral)]/85' : 'text-[#8E8E98]'
                        }`}
                      >
                        {translatedLines[idx]}
                      </p>
                    )}
                  </div>
                );
              })
            )}

            {autoScroll && userScrolled && lyrics.length > 0 && (
              <div className="sticky bottom-2 flex justify-center pointer-events-none z-20">
                <button
                  type="button"
                  onClick={() => {
                    setUserScrolled(false);
                    if (manualScrollTimerRef.current !== null) {
                      window.clearTimeout(manualScrollTimerRef.current);
                    }
                    activeLineRef.current?.scrollIntoView?.({
                      behavior: 'smooth',
                      block: 'center',
                    });
                  }}
                  className="pointer-events-auto px-3.5 py-1.5 rounded-full bg-[var(--bg-elevated)]/95 border border-[var(--border-subtle)] text-xs font-medium text-[#FAFAFA] shadow-lg hover:bg-[var(--bg-active-row)] transition-colors tactile-press"
                >
                  Resume Auto-Scroll
                </button>
              </div>
            )}
          </div>

          <div className="flex items-center justify-between gap-3 text-xs text-[#8E8E98] pt-4 border-t border-[#27272A]/60 z-10 flex-wrap">
            <div className="flex items-center gap-2.5 flex-wrap">
              <span>Synced via {lyricSource} • Click any line to jump</span>
              {onSwitchLyricSource && (
                <div className="inline-flex items-center gap-1 bg-[#18181B] border border-[#27272A] rounded-md p-0.5">
                  {(
                    [
                      { id: 'betterlyrics', label: 'BetterLyrics' },
                      { id: 'lyricsplus', label: 'LyricsPlus' },
                      { id: 'lrclib', label: 'LRCLIB' },
                      { id: 'ytm', label: 'YTM' },
                    ] as const
                  ).map((opt) => {
                    const active =
                      (opt.id === 'betterlyrics' && lyricSource === 'BetterLyrics') ||
                      (opt.id === 'lyricsplus' && lyricSource === 'LyricsPlus') ||
                      (opt.id === 'lrclib' && lyricSource === 'LRCLIB') ||
                      (opt.id === 'ytm' && lyricSource === 'YouTube Music');
                    return (
                      <button
                        key={opt.id}
                        type="button"
                        disabled={isSwitchingLyricSource}
                        onClick={() => onSwitchLyricSource(opt.id)}
                        className={`px-2 py-0.5 rounded text-[11px] transition-colors whitespace-nowrap ${
                          active
                            ? 'bg-[#27272A] text-[#FAFAFA] font-medium'
                            : 'text-[#8E8E98] hover:text-white'
                        }`}
                      >
                        {opt.label}
                      </button>
                    );
                  })}
                </div>
              )}

              {onSearchCustomLyrics && (
                <div className="relative">
                  <button
                    type="button"
                    onClick={() => setLyricSearchOpen((v) => !v)}
                    title="Search lyrics manually"
                    className="inline-flex items-center gap-1 px-2 py-1 rounded-lg bg-[var(--bg-surface)] border border-[var(--border-subtle)] text-[11px] text-[var(--text-secondary)] hover:text-white transition-colors whitespace-nowrap"
                  >
                    <Search className="w-3 h-3" />
                    <span>Find</span>
                  </button>
                  {lyricSearchOpen && (
                    <form
                      onSubmit={(e) => {
                        e.preventDefault();
                        if (!customTitle.trim()) return;
                        onSearchCustomLyrics(customTitle.trim(), customArtist.trim());
                        setLyricSearchOpen(false);
                      }}
                      className="absolute left-0 bottom-full mb-2 w-64 rounded-xl bg-[var(--bg-surface)] border border-[var(--border-subtle)] p-3 shadow-2xl z-40 flex flex-col gap-2"
                    >
                      <p className="text-[11px] font-semibold text-[var(--text-primary)]">
                        Manual Lyric Search
                      </p>
                      <input
                        type="text"
                        value={customTitle}
                        onChange={(e) => setCustomTitle(e.target.value)}
                        placeholder="Song title"
                        aria-label="Custom lyric song title"
                        className="w-full bg-[var(--bg-canvas)] border border-[var(--border-subtle)] rounded-lg px-2.5 py-1.5 text-xs text-[var(--text-primary)] outline-none focus:border-[var(--accent-coral)]"
                      />
                      <input
                        type="text"
                        value={customArtist}
                        onChange={(e) => setCustomArtist(e.target.value)}
                        placeholder="Artist (optional)"
                        aria-label="Custom lyric artist"
                        className="w-full bg-[var(--bg-canvas)] border border-[var(--border-subtle)] rounded-lg px-2.5 py-1.5 text-xs text-[var(--text-primary)] outline-none focus:border-[var(--accent-coral)]"
                      />
                      <button
                        type="submit"
                        disabled={isSwitchingLyricSource || !customTitle.trim()}
                        className="w-full py-1.5 rounded-lg bg-[var(--accent-coral-fill)] hover:bg-[#BE123C] text-white text-xs font-semibold disabled:opacity-50 transition-colors"
                      >
                        Search Lyrics
                      </button>
                    </form>
                  )}
                </div>
              )}
            </div>

            <div className="flex items-center gap-4 text-[#A1A1AA]">
              {lyrics.length > 0 && (
                <>
                  <button
                    type="button"
                    onClick={() => setPosterOpen(true)}
                    className="hover:text-white transition-colors flex items-center gap-1.5 text-xs whitespace-nowrap"
                  >
                    <Share2 className="w-3.5 h-3.5" />
                    <span>Poster</span>
                  </button>
                  <button
                    type="button"
                    onClick={() => void handleToggleRomanize()}
                    className={`hover:text-white transition-colors flex items-center gap-1.5 text-xs whitespace-nowrap ${
                      showRomanized ? 'text-[var(--accent-coral)]' : ''
                    }`}
                  >
                    <Type className="w-3.5 h-3.5" />
                    <span>Romanize</span>
                  </button>
                  <button
                    type="button"
                    onClick={() => void handleToggleTranslation()}
                    className={`hover:text-white transition-colors flex items-center gap-1.5 text-xs whitespace-nowrap ${
                      showTranslation ? 'text-[var(--accent-coral)]' : ''
                    }`}
                  >
                    <Languages className="w-3.5 h-3.5" />
                    <span>{translating ? 'Translating...' : 'Translate'}</span>
                  </button>
                </>
              )}

              <button
                type="button"
                onClick={() => setLargeText((v) => !v)}
                className="hover:text-white transition-colors flex items-center gap-1.5 font-mono text-xs whitespace-nowrap"
              >
                <span>Text</span>
                <span className="text-xs bg-[#18181B] border border-[#27272A] px-1.5 py-0.5 rounded text-[#FAFAFA]">
                  {largeText ? 'Large' : 'Normal'}
                </span>
              </button>

              <button
                type="button"
                onClick={() => setAutoScroll((v) => !v)}
                className="hover:text-white transition-colors flex items-center gap-1.5 whitespace-nowrap"
              >
                <CheckCircle2
                  className={`w-3.5 h-3.5 ${
                    autoScroll ? 'text-emerald-400' : 'text-[#8E8E98]'
                  }`}
                />
                <span>Auto-scroll {autoScroll ? 'ON' : 'OFF'}</span>
              </button>
            </div>
          </div>
        </section>
      </main>
      <LyricPosterModal
        open={posterOpen}
        track={currentTrack}
        lyrics={lyrics}
        onClose={() => setPosterOpen(false)}
      />
    </div>
  );
};
