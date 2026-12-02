import { describe, expect, it, vi } from 'vitest';
import { fireEvent, render, screen } from '@testing-library/react';
import { CommandPaletteModal } from './CommandPaletteModal';
import { DEMO_TRACKS } from '../../data/mockLibrary';

describe('CommandPaletteModal', () => {
  it('filters actions and tracks and executes selected item on Enter', () => {
    const onPlayPause = vi.fn();
    const onPlayTrack = vi.fn();
    const onClose = vi.fn();

    render(
      <CommandPaletteModal
        open
        tracks={DEMO_TRACKS}
        actions={[
          {
            id: 'play-pause',
            label: 'Toggle Play / Pause',
            category: 'Playback',
            onSelect: onPlayPause,
          },
          {
            id: 'settings',
            label: 'Open Settings',
            category: 'Navigation',
            onSelect: vi.fn(),
          },
        ]}
        onPlayTrack={onPlayTrack}
        onClose={onClose}
      />,
    );

    const input = screen.getByLabelText('Command Palette search');
    fireEvent.change(input, { target: { value: 'Toggle Play' } });
    fireEvent.keyDown(input, { key: 'Enter' });

    expect(onPlayPause).toHaveBeenCalledTimes(1);
    expect(onClose).toHaveBeenCalledTimes(1);
  });
});
