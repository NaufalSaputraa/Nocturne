import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { DEMO_ALBUMS, DEMO_ARTISTS, DEMO_PLAYLISTS, DEMO_TRACKS } from '../data/mockLibrary';
import { SearchView } from './SearchView';

describe('SearchView', () => {
  it('renders matching tracks and calls onPlayTrack on click', () => {
    const onPlayTrack = vi.fn();
    render(
      <SearchView
        query={DEMO_TRACKS[0].title}
        tracks={DEMO_TRACKS}
        albums={DEMO_ALBUMS}
        artists={DEMO_ARTISTS}
        playlists={DEMO_PLAYLISTS}
        onPlayTrack={onPlayTrack}
        onPlayAll={vi.fn()}
        onToggleLike={vi.fn()}
        onSelectPlaylist={vi.fn()}
        onClearSearch={vi.fn()}
      />,
    );

    const matches = screen.getAllByText(DEMO_TRACKS[0].title);
    expect(matches.length).toBeGreaterThan(0);

    fireEvent.click(matches[0]);
    expect(onPlayTrack).toHaveBeenCalled();
  });

  it('shows empty state and triggers onClearSearch when no results match', () => {
    const onClearSearch = vi.fn();
    render(
      <SearchView
        query="xyznonexistentquery12345"
        tracks={DEMO_TRACKS}
        albums={DEMO_ALBUMS}
        artists={DEMO_ARTISTS}
        playlists={DEMO_PLAYLISTS}
        onPlayTrack={vi.fn()}
        onPlayAll={vi.fn()}
        onToggleLike={vi.fn()}
        onSelectPlaylist={vi.fn()}
        onClearSearch={onClearSearch}
      />,
    );

    const clearBtn = screen.getByRole('button', { name: /clear search/i });
    fireEvent.click(clearBtn);
    expect(onClearSearch).toHaveBeenCalledTimes(1);
  });
});
