import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { DEMO_PLAYLISTS, DEMO_TRACKS } from '../data/mockLibrary';
import { PlaylistDetailView } from './PlaylistDetailView';

describe('PlaylistDetailView', () => {
  it('renders playlist header, tracks, and triggers Play All / Shuffle', () => {
    const onPlayAll = vi.fn();
    const onShufflePlay = vi.fn();
    const playlist = DEMO_PLAYLISTS[0];
    const tracks = DEMO_TRACKS.slice(0, 4);

    render(
      <PlaylistDetailView
        playlist={playlist}
        tracks={tracks}
        activeTrackId={tracks[0].video_id}
        onPlayTrack={vi.fn()}
        onPlayAll={onPlayAll}
        onShufflePlay={onShufflePlay}
        onToggleLike={vi.fn()}
        onDownloadAll={vi.fn()}
        onRenamePlaylist={vi.fn()}
        onDeletePlaylist={vi.fn()}
      />,
    );

    expect(screen.getByText(playlist.name)).toBeInTheDocument();
    expect(screen.getByText(tracks[0].title)).toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: /Play All/i }));
    expect(onPlayAll).toHaveBeenCalledWith(tracks);

    fireEvent.click(screen.getByRole('button', { name: /Shuffle/i }));
    expect(onShufflePlay).toHaveBeenCalledWith(tracks);
  });
});
