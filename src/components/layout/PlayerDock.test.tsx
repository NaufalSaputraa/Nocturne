import { fireEvent, render, screen } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { DEMO_TRACKS } from '../../data/mockLibrary';
import { useNocturneStore } from '../../store/useNocturneStore';
import { PlayerDock } from './PlayerDock';

describe('PlayerDock', () => {
  beforeEach(() => {
    useNocturneStore.setState({ playbackSpeed: 1.0 });
  });

  it('cycles playback speed and triggers transport controls', () => {
    const onTogglePlay = vi.fn();
    const onNext = vi.fn();
    const onPrev = vi.fn();

    render(
      <PlayerDock
        currentTrack={DEMO_TRACKS[0]}
        isPlaying={false}
        currentTimeMs={0}
        durationMs={180_000}
        shuffle={false}
        repeatMode="off"
        volume={0.8}
        muted={false}
        showRightPanel={false}
        onTogglePlay={onTogglePlay}
        onPrev={onPrev}
        onNext={onNext}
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

    const speedBtn = screen.getByRole('button', { name: 'Playback Speed' });
    expect(speedBtn).toHaveTextContent('1x');

    fireEvent.click(speedBtn);
    expect(speedBtn).toHaveTextContent('1.25x');
    expect(useNocturneStore.getState().playbackSpeed).toBe(1.25);

    fireEvent.click(screen.getByRole('button', { name: 'Play' }));
    expect(onTogglePlay).toHaveBeenCalledTimes(1);

    fireEvent.click(screen.getByRole('button', { name: 'Next' }));
    expect(onNext).toHaveBeenCalledTimes(1);

    fireEvent.click(screen.getByRole('button', { name: 'Previous' }));
    expect(onPrev).toHaveBeenCalledTimes(1);
  });

  it('shows hover timestamp preview tooltip when hovering over seek bar', () => {
    render(
      <PlayerDock
        currentTrack={DEMO_TRACKS[0]}
        isPlaying={true}
        currentTimeMs={30_000}
        durationMs={200_000}
        shuffle={false}
        repeatMode="off"
        volume={0.8}
        muted={false}
        showRightPanel={false}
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

    const slider = screen.getByRole('slider', { name: 'Seek position' });
    vi.spyOn(slider, 'getBoundingClientRect').mockReturnValue({
      left: 0,
      top: 0,
      width: 200,
      height: 20,
      right: 200,
      bottom: 20,
      x: 0,
      y: 0,
      toJSON: () => {},
    });

    fireEvent.mouseMove(slider, { clientX: 100 });
    expect(screen.getByTestId('seek-preview-tooltip')).toHaveTextContent('1:40');

    fireEvent.mouseLeave(slider);
    expect(screen.queryByTestId('seek-preview-tooltip')).not.toBeInTheDocument();
  });
});
