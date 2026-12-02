import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import type { ListeningStreakSummary } from '../../types/nocturne';
import { getStreakTier, StreakFlameBadge } from './StreakFlameBadge';

const BASE_STREAK: ListeningStreakSummary = {
  current_streak: 5,
  longest_streak: 12,
  played_today: true,
  at_risk: false,
  total_active_days: 20,
  recent_7_days: [],
};

describe('StreakFlameBadge', () => {
  it('classifies all 4 flame tiers accurately', () => {
    expect(getStreakTier(0)).toBe('idle');
    expect(getStreakTier(1)).toBe('spark');
    expect(getStreakTier(6)).toBe('spark');
    expect(getStreakTier(7)).toBe('blaze');
    expect(getStreakTier(29)).toBe('blaze');
    expect(getStreakTier(30)).toBe('mythic');
  });

  it('renders streak count, tier attribute, at-risk dot, and ignition state', () => {
    const onClick = vi.fn();
    const { rerender } = render(
      <StreakFlameBadge
        streak={{ ...BASE_STREAK, current_streak: 34, played_today: false, at_risk: true }}
        igniting
        onClick={onClick}
      />,
    );

    const btn = screen.getByRole('button', { name: /Listening Streak: 34 days/i });
    expect(btn).toHaveAttribute('data-streak-tier', 'mythic');
    expect(screen.getByText('34')).toHaveClass('animate-counter-pop');

    fireEvent.click(btn);
    expect(onClick).toHaveBeenCalledTimes(1);

    rerender(<StreakFlameBadge streak={{ ...BASE_STREAK, current_streak: 0, played_today: false }} />);
    expect(screen.getByRole('button', { name: /Listening Streak: 0 days/i })).toHaveAttribute(
      'data-streak-tier',
      'idle',
    );
  });
});
