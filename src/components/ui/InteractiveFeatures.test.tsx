import { fireEvent, render, screen } from '@testing-library/react';
import { LazyMotion, domAnimation } from 'framer-motion';
import { describe, expect, it, vi } from 'vitest';
import { DEMO_TRACKS, DEMO_ZEN_LYRICS } from '../../data/mockLibrary';
import { PlayerDock } from '../layout/PlayerDock';
import { ShortcutsModal } from '../modals/ShortcutsModal';
import { ZenLyricsView } from '../../views/ZenLyricsView';
import { TrackContextMenu } from './TrackContextMenu';

describe('Interactive UI Features', () => {
  it('ShortcutsModal renders shortcuts and closes on Escape', () => {
    const onClose = vi.fn();
    render(<ShortcutsModal open onClose={onClose} />);

    expect(screen.getByText('Keyboard Shortcuts')).toBeInTheDocument();
    expect(screen.getByText('Play / Pause current track')).toBeInTheDocument();

    fireEvent.keyDown(window, { key: 'Escape' });
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it('TrackContextMenu triggers Play Next, Add to Queue, and closes on Escape', () => {
    const onClose = vi.fn();
    const onPlayNext = vi.fn();
    const onAddToQueue = vi.fn();

    render(
      <LazyMotion features={domAnimation}>
        <TrackContextMenu
          menu={{ track: DEMO_TRACKS[0], x: 100, y: 120 }}
          playlists={[]}
          onClose={onClose}
          onPlayNow={vi.fn()}
          onPlayNext={onPlayNext}
          onAddToQueue={onAddToQueue}
          onOpenLyrics={vi.fn()}
          onToggleLike={vi.fn()}
          onAddToPlaylist={vi.fn()}
          onInspectTrack={vi.fn()}
        />
      </LazyMotion>,
    );

    fireEvent.click(screen.getByRole('menuitem', { name: 'Play Next' }));
    expect(onPlayNext).toHaveBeenCalledWith(DEMO_TRACKS[0]);
    expect(onClose).toHaveBeenCalledTimes(1);

    fireEvent.keyDown(window, { key: 'Escape' });
    expect(onClose).toHaveBeenCalledTimes(2);
  });

  it('PlayerDock shows buffering indicator and Sleep Timer options', () => {
    const onSetSleepTimer = vi.fn();
    render(
      <PlayerDock
        currentTrack={DEMO_TRACKS[0]}
        isPlaying={false}
        isBuffering
        currentTimeMs={10_000}
        durationMs={200_000}
        shuffle={false}
        repeatMode="off"
        volume={0.7}
        muted={false}
        showRightPanel={false}
        onSetSleepTimer={onSetSleepTimer}
        onTogglePlay={vi.fn()}
        onPrev={vi.fn()}
        onNext={vi.fn()}
        onToggleShuffle={vi.fn()}
        onCycleRepeat={vi.fn()}
        onSeekMs={vi.fn()}
        onVolumeChange={vi.fn()}
        onToggleMute={vi.fn()}
        onToggleLike={vi.fn()}
        onOpenZenMode={vi.fn()}
        onToggleRightPanel={vi.fn()}
      />,
    );

    expect(screen.getByRole('button', { name: 'Buffering' })).toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: 'Sleep Timer' }));
    fireEvent.click(screen.getByText('15 minutes'));
    expect(onSetSleepTimer).toHaveBeenCalledWith(15);

    fireEvent.click(screen.getByRole('button', { name: 'Sleep Timer' }));
    fireEvent.click(screen.getByText('End of current track'));
    expect(onSetSleepTimer).toHaveBeenCalledWith('end');
  });

  it('ZenLyricsView Sync Here aligns first lyric line and Reset restores 0ms', () => {
    const onApplyOffsetMs = vi.fn();
    render(
      <ZenLyricsView
        currentTrack={DEMO_TRACKS[0]}
        isPlaying
        currentTimeMs={2_000}
        durationMs={200_000}
        shuffle={false}
        repeatMode="off"
        upNext={[]}
        lyrics={DEMO_ZEN_LYRICS}
        lyricSource="LRCLIB"
        lyricOffsetMs={500}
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
      />,
    );

    fireEvent.click(screen.getByRole('button', { name: /Sync Here/i }));
    const expected = Math.round((DEMO_ZEN_LYRICS[0].start_time_ms - 2_000) / 50) * 50;
    expect(onApplyOffsetMs).toHaveBeenCalledWith(expected);

    fireEvent.click(screen.getByRole('button', { name: 'Reset lyric timing offset' }));
    expect(onApplyOffsetMs).toHaveBeenCalledWith(0);
  });
});
