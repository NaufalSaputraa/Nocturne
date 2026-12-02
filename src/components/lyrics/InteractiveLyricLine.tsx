import React, { useMemo } from 'react';
import type { LyricLine, LyricWord } from '../../types/nocturne';

/**
 * Finds the most recently started lyric line that is still active (with a small 1.2s grace
 * tail so minor gaps between lines do not flicker, while newly started lines always win).
 */
export function findActiveLyricIndex(
  lyrics: Pick<LyricLine, 'start_time_ms' | 'end_time_ms'>[],
  effectiveTimeMs: number,
): number {
  for (let i = lyrics.length - 1; i >= 0; i--) {
    if (effectiveTimeMs >= lyrics[i].start_time_ms) {
      if (effectiveTimeMs < lyrics[i].end_time_ms + 1200) {
        return i;
      }
      return -1;
    }
  }
  return -1;
}

export interface SweptChar {
  char: string;
  charStart: number;
  charEnd: number;
}

export interface LyricSweepResult {
  activeSweepDuration: number;
  words: SweptChar[][];
}

function charWeight(ch: string): number {
  if (ch === ',' || ch === ';' || ch === '—') return 1.8;
  if (ch === '.' || ch === '!' || ch === '?') return 2.2;
  if (ch === ' ') return 0.55;
  return 1.0;
}

/**
 * Computes per-character karaoke timing. Uses exact Enhanced LRC / TTML word timestamps
 * when available, and falls back to punctuation-weighted interpolation capped at
 * 90ms/char so short lines before long instrumental interludes animate naturally.
 */
export function computeLyricSweep(
  text: string,
  startTimeMs: number,
  endTimeMs: number,
  timedWords?: LyricWord[],
): LyricSweepResult {
  if (timedWords && timedWords.length > 0) {
    const words: SweptChar[][] = [];
    let currentWord: SweptChar[] = [];
    const hasEmbeddedSpaces = timedWords.some((tw) => /\s/.test(tw.text));
    const textWords = text.trim().split(/\s+/).filter(Boolean);
    let textWordIdx = 0;

    const flushWord = () => {
      if (currentWord.length > 0) {
        words.push(currentWord);
        currentWord = [];
        textWordIdx++;
      }
    };

    for (const tw of timedWords) {
      const wordDur = Math.max(tw.end_time_ms - tw.start_time_ms, 40);
      const parts = tw.text.split(' ');
      let cursor = 0;
      const totalLen = Math.max(tw.text.length, 1);
      for (let pIdx = 0; pIdx < parts.length; pIdx++) {
        const part = parts[pIdx];
        if (!part) {
          flushWord();
          cursor++;
          continue;
        }
        for (const char of part) {
          const charStart = tw.start_time_ms + (cursor / totalLen) * wordDur;
          const charEnd = tw.start_time_ms + ((cursor + 1.2) / totalLen) * wordDur;
          cursor++;
          currentWord.push({ char, charStart, charEnd });
        }
        if (pIdx < parts.length - 1) {
          flushWord();
          cursor++;
        }
      }
      if (!hasEmbeddedSpaces && currentWord.length > 0) {
        const accumulated = currentWord.map((c) => c.char).join('');
        const target = textWords[textWordIdx];
        if (
          timedWords.length === textWords.length ||
          (target && accumulated === target)
        ) {
          flushWord();
        }
      }
    }
    flushWord();
    const lastEnd = timedWords[timedWords.length - 1]?.end_time_ms ?? endTimeMs;
    return {
      activeSweepDuration: Math.max(lastEnd - startTimeMs, 1),
      words,
    };
  }

  const totalChars = Math.max(text.length, 1);
  const totalDuration = Math.max(endTimeMs - startTimeMs, 200);
  const activeSweepDuration = Math.min(totalDuration * 0.88, totalChars * 90);

  const rawWords = text.split(' ');
  const totalWeight = Math.max(
    text.split('').reduce((acc, ch) => acc + charWeight(ch), 0),
    1,
  );

  let elapsedWeight = 0;
  const words = rawWords.map((word, wIdx) => {
    const chars = word.split('').map((char) => {
      const w = charWeight(char);
      const charStart = startTimeMs + (elapsedWeight / totalWeight) * activeSweepDuration;
      const charEnd =
        startTimeMs +
        ((elapsedWeight + Math.max(w * 1.5, 1.2)) / totalWeight) * activeSweepDuration;
      elapsedWeight += w;
      return { char, charStart, charEnd };
    });
    if (wIdx < rawWords.length - 1) {
      elapsedWeight += charWeight(' ');
    }
    return chars;
  });

  return { activeSweepDuration, words };
}

export interface InteractiveLyricLineProps {
  text: string;
  startTimeMs: number;
  endTimeMs: number;
  currentTimeMs: number;
  isActive: boolean;
  isPast: boolean;
  words?: LyricWord[];
  voice?: 'lead' | 'counter' | string;
  bgText?: string;
  bgWords?: LyricWord[];
  fontSizeClass?: string;
  tabIndex?: number;
  onClickLine?: (timeMs: number) => void;
}

function renderSweptWords(
  words: SweptChar[][],
  currentTimeMs: number,
  isActive: boolean,
  isPast: boolean,
  isBackgroundLane: boolean,
) {
  return words.map((wordChars, wIdx) => (
    <span key={wIdx} className="inline-flex">
      {wordChars.map((item, cIdx) => {
        let progress = 0;
        if (isPast) {
          progress = 1;
        } else if (isActive) {
          const raw =
            (currentTimeMs - item.charStart) /
            Math.max(item.charEnd - item.charStart, 1);
          progress = Math.min(Math.max(raw, 0), 1);
        }

        const popCurve = Math.sin(progress * Math.PI);
        const scale = isActive && !isBackgroundLane ? 1 + popCurve * 0.12 : 1;
        const translateY = isActive && !isBackgroundLane ? -popCurve * 2.5 : 0;

        let charStyle: React.CSSProperties;
        if (isActive && progress > 0.02 && progress < 0.98) {
          const pct = (progress * 100).toFixed(1);
          const feather = Math.min(100, progress * 100 + 20).toFixed(1);
          charStyle = {
            transform: `translate3d(0, ${translateY.toFixed(2)}px, 0) scale(${scale.toFixed(3)})`,
            backgroundImage: `linear-gradient(90deg, #FFFFFF ${pct}%, rgba(255, 255, 255, 0.36) ${feather}%)`,
            WebkitBackgroundClip: 'text',
            backgroundClip: 'text',
            WebkitTextFillColor: 'transparent',
            color: 'transparent',
            textShadow: isBackgroundLane ? undefined : '0 0 14px var(--accent-coral-glow)',
          };
        } else if (isActive && progress >= 0.98) {
          charStyle = {
            transform: `translate3d(0, ${translateY.toFixed(2)}px, 0) scale(${scale.toFixed(3)})`,
            color: isBackgroundLane ? 'rgba(255, 255, 255, 0.88)' : '#FFFFFF',
            textShadow: isBackgroundLane ? undefined : '0 0 12px var(--accent-coral-glow)',
          };
        } else {
          charStyle = {
            transform: `translate3d(0, ${translateY.toFixed(2)}px, 0) scale(${scale.toFixed(3)})`,
            color: isPast
              ? 'rgba(161, 161, 170, 0.8)'
              : 'rgba(161, 161, 170, 0.45)',
          };
        }

        return (
          <span
            key={cIdx}
            style={charStyle}
            className={`inline-block${isActive ? ' will-change-transform' : ''}`}
          >
            {item.char}
          </span>
        );
      })}
    </span>
  ));
}

export const InteractiveLyricLine: React.FC<InteractiveLyricLineProps> = ({
  text,
  startTimeMs,
  endTimeMs,
  currentTimeMs,
  isActive,
  isPast,
  words: timedWords,
  voice = 'lead',
  bgText,
  bgWords,
  fontSizeClass = 'text-2xl',
  tabIndex = 0,
  onClickLine,
}) => {
  const isCounter = voice === 'counter';

  const { words } = useMemo(
    () => computeLyricSweep(text, startTimeMs, endTimeMs, timedWords),
    [text, startTimeMs, endTimeMs, timedWords],
  );

  const bgSweep = useMemo(() => {
    if (!bgText || !bgText.trim()) return null;
    const bgStart = bgWords?.[0]?.start_time_ms ?? startTimeMs;
    const bgEnd = bgWords?.[bgWords.length - 1]?.end_time_ms ?? endTimeMs;
    return computeLyricSweep(bgText, bgStart, bgEnd, bgWords);
  }, [bgText, bgWords, startTimeMs, endTimeMs]);

  const activeAccentBorder = isCounter
    ? 'border-r-2 border-[var(--accent-secondary)] pr-5 -mr-5 text-right'
    : 'border-l-2 border-[var(--accent-coral)] pl-5 -ml-5';

  const moveSiblingFocus = (currentEl: HTMLElement, delta: 1 | -1) => {
    const parent = currentEl.parentElement?.parentElement;
    if (!parent) return;
    const items = Array.from(parent.querySelectorAll<HTMLElement>('[data-voice]'));
    const idx = items.indexOf(currentEl);
    if (idx === -1) return;
    const next = items[idx + delta];
    if (next) next.focus();
  };

  return (
    <button
      type="button"
      tabIndex={tabIndex}
      aria-label={text}
      data-voice={isCounter ? 'counter' : 'lead'}
      onClick={() => onClickLine?.(startTimeMs)}
      onKeyDown={(e) => {
        if (e.key === 'ArrowDown') {
          e.preventDefault();
          moveSiblingFocus(e.currentTarget, 1);
        } else if (e.key === 'ArrowUp') {
          e.preventDefault();
          moveSiblingFocus(e.currentTarget, -1);
        }
      }}
      className={`w-full block text-left cursor-pointer select-none transition-[opacity,transform,border-color] duration-300 ease-out rounded-lg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent-coral)]/60 ${
        isActive
          ? `opacity-100 scale-[1.01] ${isCounter ? 'origin-right' : 'origin-left'} ${activeAccentBorder} py-2`
          : isPast
            ? `opacity-45 hover:opacity-80 py-1.5 ${isCounter ? 'text-right' : ''}`
            : `opacity-40 hover:opacity-75 py-1.5 ${isCounter ? 'text-right' : ''}`
      }`}
    >
      <p
        className={`${fontSizeClass} leading-[1.4] font-semibold flex flex-wrap gap-x-1.5 ${
          isCounter ? 'justify-end' : ''
        }`}
      >
        {renderSweptWords(words, currentTimeMs, isActive, isPast, false)}
      </p>
      {bgSweep && (
        <p
          data-testid="lyric-bg-lane"
          className={`mt-1 text-base leading-[1.35] font-medium italic flex flex-wrap gap-x-1 ${
            isCounter ? 'justify-end' : ''
          }`}
        >
          {renderSweptWords(bgSweep.words, currentTimeMs, isActive, isPast, true)}
        </p>
      )}
    </button>
  );
};
