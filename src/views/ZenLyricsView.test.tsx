import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { DEMO_TRACKS, DEMO_ZEN_LYRICS } from '../data/mockLibrary';
import { ZenLyricsView } from './ZenLyricsView';

describe('ZenLyricsView', () => {
  it('renders radial seek ring, 3 Up next cards, and lyric offset controls', () => {
    const onAdjustOffsetMs = vi.fn();
    render(
      <ZenLyricsView
        currentTrack={DEMO_TRACKS[0]}
        isPlaying={true}
        currentTimeMs={60_000}
        durationMs={200_000}
        shuffle={false}
        repeatMode="all"
        upNext={DEMO_TRACKS.slice(1, 5)}
        lyrics={DEMO_ZEN_LYRICS}
        lyricSource="LRCLIB"
        lyricOffsetMs={0}
        onBack={vi.fn()}
        onTogglePlay={vi.fn()}
        onPrev={vi.fn()}
        onNext={vi.fn()}
        onToggleShuffle={vi.fn()}
        onCycleRepeat={vi.fn()}
        onToggleLike={vi.fn()}
        onSeekMs={vi.fn()}
        onSelectTrack={vi.fn()}
        onAdjustOffsetMs={onAdjustOffsetMs}
      />,
    );

    expect(screen.getByRole('slider', { name: 'Radial seek ring' })).toBeInTheDocument();
    expect(screen.getByText('Up next')).toBeInTheDocument();
    expect(screen.getByText(DEMO_TRACKS[1].title)).toBeInTheDocument();
    expect(screen.getByText(DEMO_TRACKS[2].title)).toBeInTheDocument();
    expect(screen.getByText(DEMO_TRACKS[3].title)).toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: '-100ms' }));
    expect(onAdjustOffsetMs).toHaveBeenCalledWith(-100);
    fireEvent.click(screen.getByRole('button', { name: '+100ms' }));
    expect(onAdjustOffsetMs).toHaveBeenCalledWith(100);
  });

  it('supports MV intro sync, lyric source switching, and Korean Hangul romanization', () => {
    const onApplyOffsetMs = vi.fn();
    const onSwitchLyricSource = vi.fn();
    const koreanLyrics = [
      {
        start_time_ms: 10_000,
        end_time_ms: 15_000,
        text: '사랑해',
      },
    ];
    render(
      <ZenLyricsView
        currentTrack={DEMO_TRACKS[0]}
        isPlaying={true}
        currentTimeMs={12_000}
        durationMs={200_000}
        shuffle={false}
        repeatMode="off"
        upNext={[]}
        lyrics={koreanLyrics}
        lyricSource="LRCLIB"
        lyricOffsetMs={0}
        detectedIntroMs={8_500}
        onBack={vi.fn()}
        onTogglePlay={vi.fn()}
        onPrev={vi.fn()}
        onNext={vi.fn()}
        onToggleShuffle={vi.fn()}
        onCycleRepeat={vi.fn()}
        onToggleLike={vi.fn()}
        onSeekMs={vi.fn()}
        onSelectTrack={vi.fn()}
        onAdjustOffsetMs={vi.fn()}
        onApplyOffsetMs={onApplyOffsetMs}
        onSwitchLyricSource={onSwitchLyricSource}
      />,
    );

    fireEvent.click(screen.getByRole('button', { name: /Sync Intro \(-8\.5s\)/i }));
    expect(onApplyOffsetMs).toHaveBeenCalledWith(-8_500);

    fireEvent.click(screen.getByRole('button', { name: 'BetterLyrics' }));
    expect(onSwitchLyricSource).toHaveBeenCalledWith('betterlyrics');

    fireEvent.click(screen.getByRole('button', { name: 'LyricsPlus' }));
    expect(onSwitchLyricSource).toHaveBeenCalledWith('lyricsplus');

    fireEvent.click(screen.getByRole('button', { name: 'Romanize' }));
    expect(screen.getByText('saranghae')).toBeInTheDocument();
  });

  it('renders ambient flowing backdrop and shows Resume Auto-Scroll after manual wheel scroll', () => {
    render(
      <ZenLyricsView
        currentTrack={DEMO_TRACKS[0]}
        isPlaying={true}
        currentTimeMs={20_000}
        durationMs={200_000}
        shuffle={false}
        repeatMode="off"
        upNext={[]}
        lyrics={DEMO_ZEN_LYRICS}
        lyricSource="BetterLyrics"
        lyricOffsetMs={0}
        ambientBackdrop={true}
        onBack={vi.fn()}
        onTogglePlay={vi.fn()}
        onPrev={vi.fn()}
        onNext={vi.fn()}
        onToggleShuffle={vi.fn()}
        onCycleRepeat={vi.fn()}
        onToggleLike={vi.fn()}
        onSeekMs={vi.fn()}
        onSelectTrack={vi.fn()}
        onAdjustOffsetMs={vi.fn()}
      />,
    );

    expect(screen.getByTestId('ambient-flowing-backdrop')).toBeInTheDocument();
    const firstLine = screen.getByRole('button', { name: DEMO_ZEN_LYRICS[0].text });
    fireEvent.wheel(firstLine);
    expect(screen.getByRole('button', { name: 'Resume Auto-Scroll' })).toBeInTheDocument();
  });
});
