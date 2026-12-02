import { render, screen } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import {
  InteractiveLyricLine,
  computeLyricSweep,
  findActiveLyricIndex,
} from './InteractiveLyricLine';

describe('InteractiveLyricLine', () => {
  it('caps sweep duration at 90ms per character before long interlude', () => {
    const res = computeLyricSweep('Wait', 10_000, 26_000);
    expect(res.activeSweepDuration).toBe(360);
    expect(res.words.length).toBe(1);
    expect(res.words[0].length).toBe(4);
  });

  it('uses exact Enhanced LRC word timestamps when timedWords are provided', () => {
    const res = computeLyricSweep('Hello world', 1_000, 5_000, [
      { start_time_ms: 1_000, end_time_ms: 1_500, text: 'Hello ' },
      { start_time_ms: 2_000, end_time_ms: 2_800, text: 'world' },
    ]);
    expect(res.words.length).toBe(2);
    expect(res.words[0][0].charStart).toBe(1_000);
    expect(res.words[1][0].charStart).toBe(2_000);
  });

  it('merges syllable-level timedWords without trailing spaces into whole words', () => {
    const res = computeLyricSweep('Berulang kali', 1_000, 4_000, [
      { start_time_ms: 1_000, end_time_ms: 1_200, text: 'Be' },
      { start_time_ms: 1_200, end_time_ms: 1_500, text: 'ru' },
      { start_time_ms: 1_500, end_time_ms: 1_900, text: 'lang ' },
      { start_time_ms: 1_900, end_time_ms: 2_200, text: 'ka' },
      { start_time_ms: 2_200, end_time_ms: 2_600, text: 'li' },
    ]);
    expect(res.words.length).toBe(2);
    expect(res.words[0].map((c) => c.char).join('')).toBe('Berulang');
    expect(res.words[1].map((c) => c.char).join('')).toBe('kali');
  });

  it('keeps separate word boundaries when word-level timedWords omit spaces', () => {
    const res = computeLyricSweep('Hello world', 1_000, 3_000, [
      { start_time_ms: 1_000, end_time_ms: 1_500, text: 'Hello' },
      { start_time_ms: 1_500, end_time_ms: 2_000, text: 'world' },
    ]);
    expect(res.words.length).toBe(2);
    expect(res.words[0].map((c) => c.char).join('')).toBe('Hello');
    expect(res.words[1].map((c) => c.char).join('')).toBe('world');
  });

  it('prefers the newly started line when line end_time_ms overlaps next line', () => {
    const lines = [
      { start_time_ms: 10_000, end_time_ms: 15_000 },
      { start_time_ms: 12_500, end_time_ms: 16_000 },
    ];
    expect(findActiveLyricIndex(lines, 11_000)).toBe(0);
    expect(findActiveLyricIndex(lines, 13_000)).toBe(1);
    expect(findActiveLyricIndex(lines, 18_000)).toBe(-1);
  });

  it('renders continuous gradient sweep, counter-voice duet alignment, and background vocal lane', () => {
    render(
      <InteractiveLyricLine
        text="Hold on"
        startTimeMs={1_000}
        endTimeMs={3_000}
        currentTimeMs={1_500}
        isActive={true}
        isPast={false}
        voice="counter"
        bgText="(yeah ooh)"
        words={[
          { start_time_ms: 1_000, end_time_ms: 2_000, text: 'Hold ' },
          { start_time_ms: 2_000, end_time_ms: 3_000, text: 'on' },
        ]}
        bgWords={[
          { start_time_ms: 1_200, end_time_ms: 1_800, text: '(yeah ' },
          { start_time_ms: 1_800, end_time_ms: 2_400, text: 'ooh)' },
        ]}
      />,
    );

    const container = screen.getByRole('button');
    expect(container).toHaveAttribute('data-voice', 'counter');
    expect(container.className).toContain('border-r-2');
    expect(screen.getByTestId('lyric-bg-lane')).toBeInTheDocument();
  });
});
