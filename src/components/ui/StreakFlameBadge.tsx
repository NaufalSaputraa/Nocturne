import React, { useId } from 'react';
import { useI18n } from '../../lib/i18n';
import type { ListeningStreakSummary } from '../../types/nocturne';

export type StreakTier = 'idle' | 'spark' | 'blaze' | 'mythic';

export function getStreakTier(days: number): StreakTier {
  if (days <= 0) return 'idle';
  if (days <= 6) return 'spark';
  if (days <= 29) return 'blaze';
  return 'mythic';
}

const TIER_GRADIENTS: Record<
  StreakTier,
  { outerStart: string; outerEnd: string; inner: string; glow: string; badgeBorder: string }
> = {
  idle: {
    outerStart: '#71717A',
    outerEnd: '#52525B',
    inner: '#A1A1AA',
    glow: 'transparent',
    badgeBorder: 'border-[var(--border-subtle)]',
  },
  spark: {
    outerStart: '#F97316',
    outerEnd: '#F43F5E',
    inner: '#FDE047',
    glow: 'rgba(249, 115, 22, 0.25)',
    badgeBorder: 'border-orange-500/35',
  },
  blaze: {
    outerStart: '#FB923C',
    outerEnd: '#EA580C',
    inner: '#FEF08A',
    glow: 'rgba(251, 146, 60, 0.38)',
    badgeBorder: 'border-amber-400/45',
  },
  mythic: {
    outerStart: '#38BDF8',
    outerEnd: '#A855F7',
    inner: '#E0F2FE',
    glow: 'rgba(56, 189, 248, 0.42)',
    badgeBorder: 'border-sky-400/50',
  },
};

export interface StreakFlameIconProps {
  days: number;
  playedToday: boolean;
  igniting?: boolean;
  size?: 'sm' | 'lg';
}

export const StreakFlameIcon: React.FC<StreakFlameIconProps> = ({
  days,
  playedToday,
  igniting = false,
  size = 'sm',
}) => {
  const gradId = useId();
  const tier = getStreakTier(days);
  const palette = TIER_GRADIENTS[tier];
  const dim = size === 'lg' ? 'w-11 h-11' : 'w-4 h-4';
  const showEmbers = tier === 'blaze' || tier === 'mythic' || igniting;
  const muted = tier === 'idle' || (!playedToday && days === 0);

  return (
    <span
      data-streak-tier={tier}
      className={`relative inline-flex items-center justify-center shrink-0 ${dim} ${
        igniting ? 'animate-streak-ignite' : ''
      }`}
      style={{
        filter:
          tier !== 'idle'
            ? `drop-shadow(0 0 ${size === 'lg' ? '10px' : '5px'} ${palette.glow})`
            : undefined,
      }}
    >
      <svg
        viewBox="0 0 24 24"
        fill="none"
        aria-hidden="true"
        className={`w-full h-full ${
          muted ? 'opacity-65' : 'animate-flame-flicker'
        }`}
      >
        <defs>
          <linearGradient id={gradId} x1="12" y1="2" x2="12" y2="22" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stopColor={palette.outerStart} />
            <stop offset="100%" stopColor={palette.outerEnd} />
          </linearGradient>
        </defs>
        <path
          d="M12.7 2.2c.3 2.5-.6 4.4-2.1 5.9-1.1 1.1-1.9 2.1-2.1 3.4-.5-.5-.8-1.3-.8-2.2-2.2 1.8-3.4 4.3-3.4 6.9 0 3.7 3.1 6.6 7.4 6.6 4.4 0 7.6-2.9 7.6-6.9 0-3.2-1.8-5.9-3.9-8-.5 1.1-1.4 1.8-2.4 2.1.6-2.2.8-5.1-.3-7.8Z"
          fill={`url(#${gradId})`}
        />
        {tier !== 'idle' && (
          <path
            d="M12.2 11.4c.1 1.4-.5 2.4-1.3 3.2-.6.6-1 1.4-1 2.2 0 1.4 1.1 2.5 2.5 2.5 1.5 0 2.6-1.1 2.6-2.6 0-1.5-1-2.8-2.8-5.3Z"
            fill={palette.inner}
            opacity={playedToday ? 0.92 : 0.6}
          />
        )}
        {showEmbers && (
          <>
            <circle
              cx="7.5"
              cy="7.5"
              r="1.1"
              fill={palette.inner}
              className="animate-ember-rise"
            />
            <circle
              cx="16.5"
              cy="6.2"
              r="0.9"
              fill={palette.outerStart}
              className="animate-ember-rise"
              style={{ animationDelay: '0.55s' }}
            />
          </>
        )}
      </svg>
    </span>
  );
};

export interface StreakFlameBadgeProps {
  streak: ListeningStreakSummary;
  igniting?: boolean;
  onClick?: () => void;
}

/**
 * Compact animated fire streak pill displayed in the Titlebar.
 */
export const StreakFlameBadge: React.FC<StreakFlameBadgeProps> = ({
  streak,
  igniting = false,
  onClick,
}) => {
  const { t } = useI18n();
  const tier = getStreakTier(streak.current_streak);
  const palette = TIER_GRADIENTS[tier];
  const statusText = streak.at_risk
    ? t('streak.atRisk')
    : streak.played_today
      ? t('streak.activeToday')
      : t('streak.startToday');

  return (
    <button
      type="button"
      onClick={onClick}
      data-streak-tier={tier}
      aria-label={`${t('streak.title')}: ${streak.current_streak} ${t('streak.days')}. ${statusText}`}
      title={`${t('streak.title')}: ${streak.current_streak} ${t('streak.days')} (${t('streak.best')}: ${streak.longest_streak}) — ${statusText}`}
      className={`tactile-press relative h-8 px-2.5 rounded-lg bg-[var(--bg-surface)] hover:bg-[var(--bg-elevated)] border ${palette.badgeBorder} inline-flex items-center gap-1.5 text-xs font-semibold text-[var(--text-primary)] transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent-coral-text)]`}
    >
      <StreakFlameIcon
        days={streak.current_streak}
        playedToday={streak.played_today}
        igniting={igniting}
        size="sm"
      />
      <span
        className={`tabular-nums leading-none ${
          igniting ? 'animate-counter-pop text-amber-300' : ''
        }`}
      >
        {streak.current_streak}
      </span>
      {streak.at_risk && (
        <span
          aria-hidden="true"
          title={t('streak.atRisk')}
          className="w-1.5 h-1.5 rounded-full bg-amber-400 animate-pulse"
        />
      )}
    </button>
  );
};
