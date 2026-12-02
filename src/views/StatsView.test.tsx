import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { DEMO_TRACKS } from '../data/mockLibrary';
import type { ListeningStreakSummary } from '../types/nocturne';
import { StatsView } from './StatsView';

const TEST_STREAK: ListeningStreakSummary = {
  current_streak: 8,
  longest_streak: 15,
  played_today: true,
  at_risk: false,
  total_active_days: 30,
  recent_7_days: [
    { day: '2026-11-15', played: true, play_count: 3 },
    { day: '2026-11-16', played: true, play_count: 2 },
    { day: '2026-11-17', played: true, play_count: 4 },
    { day: '2026-11-18', played: true, play_count: 1 },
    { day: '2026-11-19', played: true, play_count: 5 },
    { day: '2026-11-20', played: true, play_count: 2 },
    { day: '2026-11-21', played: true, play_count: 3 },
  ],
};

describe('StatsView', () => {
  it('renders streak hero card, 90-day heatmap, KPIs, and opens Share Recap modal', () => {
    render(
      <StatsView
        historyTracks={DEMO_TRACKS.slice(0, 4)}
        streak={TEST_STREAK}
        onPlayTrack={vi.fn()}
      />,
    );

    expect(screen.getByText('8')).toBeInTheDocument();
    expect(screen.getByText(/Best: 15d/i)).toBeInTheDocument();
    expect(screen.getByRole('img', { name: /90-day listening activity heatmap/i })).toBeInTheDocument();
    expect(screen.getByText('Total Plays')).toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: /Share Recap/i }));
    expect(screen.getByRole('dialog', { name: /Share Listening Recap Card/i })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: /Export PNG \(1080×1350\)/i })).toBeInTheDocument();
  });
});
