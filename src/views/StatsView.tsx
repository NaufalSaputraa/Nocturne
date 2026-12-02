import React, { useCallback, useEffect, useMemo, useState } from 'react';
import { BarChart3, Clock, Disc3, Play, Share2, Trash2, Trophy, Users } from 'lucide-react';
import { ArtworkImage } from '../components/ui/ArtworkImage';
import { StreakFlameIcon } from '../components/ui/StreakFlameBadge';
import { RecapCardModal } from '../components/modals/RecapCardModal';
import { DEMO_TRACKS } from '../data/mockLibrary';
import { useI18n } from '../lib/i18n';
import { isTauriRuntime, tauriApi } from '../lib/tauri';
import type {
  DemoTrack,
  ListeningStatsSummary,
  ListeningStreakSummary,
} from '../types/nocturne';

interface StatsViewProps {
  historyTracks: DemoTrack[];
  streak?: ListeningStreakSummary | null;
  streakIgniting?: boolean;
  onPlayTrack: (track: DemoTrack, queue?: DemoTrack[]) => void;
  onHistoryCleared?: () => void;
}

function toLocalYmd(date: Date): string {
  const y = date.getFullYear();
  const m = String(date.getMonth() + 1).padStart(2, '0');
  const d = String(date.getDate()).padStart(2, '0');
  return `${y}-${m}-${d}`;
}

function buildFallbackStreak(hasHistory: boolean): ListeningStreakSummary {
  const now = new Date();
  const recent_7_days = Array.from({ length: 7 }, (_, i) => {
    const d = new Date(now);
    d.setDate(now.getDate() - (6 - i));
    const played = hasHistory ? i >= 2 : false;
    return {
      day: toLocalYmd(d),
      played,
      play_count: played ? ((i + 2) % 4) + 1 : 0,
    };
  });
  return {
    current_streak: hasHistory ? 5 : 0,
    longest_streak: hasHistory ? 9 : 0,
    played_today: hasHistory,
    at_risk: false,
    total_active_days: hasHistory ? 18 : 0,
    recent_7_days,
  };
}

function buildFallbackSummary(
  days: number,
  historyTracks: DemoTrack[],
): ListeningStatsSummary {
  const source = historyTracks.length > 0 ? historyTracks : DEMO_TRACKS.slice(0, 6);
  const trackCounts = new Map<string, { track: DemoTrack; count: number }>();
  const artistCounts = new Map<string, { artist: string; thumb: string; count: number }>();
  let totalSec = 0;

  source.forEach((t, idx) => {
    const weight = Math.max(1, source.length - idx);
    totalSec += (t.duration_sec || 180) * weight;
    const prevT = trackCounts.get(t.video_id);
    trackCounts.set(t.video_id, {
      track: t,
      count: (prevT?.count ?? 0) + weight,
    });
    const prevA = artistCounts.get(t.artist);
    artistCounts.set(t.artist, {
      artist: t.artist,
      thumb: prevA?.thumb || t.thumbnail_url,
      count: (prevA?.count ?? 0) + weight,
    });
  });

  const now = new Date();
  const daily_counts = Array.from({ length: Math.min(days, 14) }, (_, idx) => {
    const d = new Date(now);
    d.setDate(now.getDate() - (Math.min(days, 14) - 1 - idx));
    return {
      day: toLocalYmd(d),
      play_count: source.length > 0 ? ((idx * 3 + 2) % 9) + 1 : 0,
    };
  });

  const heatmap_days = Array.from({ length: 91 }, (_, idx) => {
    const d = new Date(now);
    d.setDate(now.getDate() - (90 - idx));
    const wave = (idx * 7 + 3) % 11;
    const play_count = source.length > 0 && wave > 3 ? (wave % 6) + 1 : 0;
    return {
      day: toLocalYmd(d),
      play_count,
    };
  });

  const top_tracks = Array.from(trackCounts.values())
    .sort((a, b) => b.count - a.count)
    .slice(0, 8)
    .map((x) => ({
      video_id: x.track.video_id,
      title: x.track.title,
      artist: x.track.artist,
      thumbnail_url: x.track.thumbnail_url,
      play_count: x.count,
    }));

  const top_artists = Array.from(artistCounts.values())
    .sort((a, b) => b.count - a.count)
    .slice(0, 8)
    .map((x) => ({
      artist: x.artist,
      thumbnail_url: x.thumb,
      play_count: x.count,
    }));

  return {
    days,
    total_plays: Array.from(trackCounts.values()).reduce((acc, v) => acc + v.count, 0),
    unique_tracks: trackCounts.size,
    unique_artists: artistCounts.size,
    estimated_minutes: Math.round(totalSec / 60),
    daily_counts,
    heatmap_days,
    top_tracks,
    top_artists,
  };
}

export const StatsView: React.FC<StatsViewProps> = ({
  historyTracks,
  streak: externalStreak = null,
  streakIgniting = false,
  onPlayTrack,
  onHistoryCleared,
}) => {
  const { t } = useI18n();
  const [days, setDays] = useState<7 | 14 | 30>(7);
  const [stats, setStats] = useState<ListeningStatsSummary | null>(null);
  const [loading, setLoading] = useState(false);
  const [clearing, setClearing] = useState(false);
  const [confirmClear, setConfirmClear] = useState(false);
  const [recapOpen, setRecapOpen] = useState(false);

  const [today] = useState(() => new Date());

  const loadStats = useCallback(async () => {
    if (!isTauriRuntime()) {
      setStats(buildFallbackSummary(days, historyTracks));
      return;
    }
    setLoading(true);
    try {
      const res = await tauriApi.getListeningStats(days);
      setStats(res ?? buildFallbackSummary(days, historyTracks));
    } catch {
      setStats(buildFallbackSummary(days, historyTracks));
    } finally {
      setLoading(false);
    }
  }, [days, historyTracks]);

  useEffect(() => {
    if (!isTauriRuntime()) return;
    let cancelled = false;
    void tauriApi
      .getListeningStats(days)
      .then((res) => {
        if (!cancelled) {
          setStats(res ?? buildFallbackSummary(days, historyTracks));
        }
      })
      .catch(() => {
        if (!cancelled) {
          setStats(buildFallbackSummary(days, historyTracks));
        }
      });
    return () => {
      cancelled = true;
    };
  }, [days, historyTracks]);

  const summary = useMemo(
    () => stats ?? buildFallbackSummary(days, historyTracks),
    [stats, days, historyTracks],
  );

  const resolvedStreak = useMemo(
    () => externalStreak ?? buildFallbackStreak(historyTracks.length > 0 || summary.total_plays > 0),
    [externalStreak, historyTracks.length, summary.total_plays],
  );

  const maxDaily = useMemo(
    () => Math.max(1, ...summary.daily_counts.map((d) => d.play_count)),
    [summary.daily_counts],
  );

  const heatmapGrid = useMemo(() => {
    const map = new Map<string, number>();
    for (const item of summary.heatmap_days ?? []) {
      map.set(item.day, item.play_count);
    }
    const maxCount = Math.max(1, ...Array.from(map.values()));
    const cells: Array<{ day: string; count: number; level: 0 | 1 | 2 | 3 | 4 }> = [];
    for (let offset = 90; offset >= 0; offset -= 1) {
      const d = new Date(today);
      d.setDate(today.getDate() - offset);
      const day = toLocalYmd(d);
      const count = map.get(day) ?? 0;
      let level: 0 | 1 | 2 | 3 | 4 = 0;
      if (count > 0) {
        const ratio = count / maxCount;
        level = ratio >= 0.75 ? 4 : ratio >= 0.5 ? 3 : ratio >= 0.25 ? 2 : 1;
      }
      cells.push({ day, count, level });
    }
    const weeks: Array<typeof cells> = [];
    for (let i = 0; i < cells.length; i += 7) {
      weeks.push(cells.slice(i, i + 7));
    }
    return weeks;
  }, [summary.heatmap_days, today]);

  const handleClear = async () => {
    if (!isTauriRuntime()) {
      onHistoryCleared?.();
      setStats({
        days,
        total_plays: 0,
        unique_tracks: 0,
        unique_artists: 0,
        estimated_minutes: 0,
        daily_counts: [],
        heatmap_days: [],
        top_tracks: [],
        top_artists: [],
      });
      return;
    }
    setClearing(true);
    try {
      await tauriApi.clearPlayHistory();
      onHistoryCleared?.();
      await loadStats();
    } finally {
      setClearing(false);
    }
  };

  return (
    <div className="px-6 py-6 max-w-6xl mx-auto flex flex-col gap-6">
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div>
          <h1 className="text-2xl font-bold tracking-tight text-[var(--text-primary)]">
            Listening Stats
          </h1>
          <p className="text-xs text-[var(--text-muted)] mt-1">
            Private on-device listening analytics aggregated from your play history.
          </p>
        </div>

        <div className="flex items-center gap-2 flex-wrap">
          <div className="inline-flex rounded-xl bg-[var(--bg-surface)] border border-[var(--border-subtle)] p-1">
            {([7, 14, 30] as const).map((windowDays) => (
              <button
                key={windowDays}
                type="button"
                onClick={() => setDays(windowDays)}
                className={`tactile-press px-3 py-1.5 rounded-lg text-xs font-medium transition-colors whitespace-nowrap ${
                  days === windowDays
                    ? 'bg-[var(--accent-coral-fill)] text-white shadow-sm'
                    : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
                }`}
              >
                {windowDays}D
              </button>
            ))}
          </div>

          <button
            type="button"
            onClick={() => setRecapOpen(true)}
            className="tactile-press inline-flex items-center gap-1.5 px-3 py-2 rounded-xl bg-[var(--accent-coral-fill)] hover:opacity-90 text-xs font-semibold text-white transition-opacity whitespace-nowrap"
          >
            <Share2 className="w-3.5 h-3.5" />
            <span>{t('stats.shareRecap')}</span>
          </button>

          {!confirmClear ? (
            <button
              type="button"
              disabled={clearing || loading}
              onClick={() => setConfirmClear(true)}
              className="tactile-press inline-flex items-center gap-1.5 px-3 py-2 rounded-xl bg-[var(--bg-surface)] hover:bg-[var(--bg-elevated)] border border-[var(--border-subtle)] text-xs font-medium text-[var(--text-secondary)] hover:text-[var(--accent-coral-text)] transition-colors whitespace-nowrap"
            >
              <Trash2 className="w-3.5 h-3.5" />
              <span>Clear History</span>
            </button>
          ) : (
            <div className="inline-flex items-center gap-1.5 rounded-xl bg-[var(--bg-surface)] border border-[var(--accent-coral)]/50 p-1">
              <button
                type="button"
                disabled={clearing}
                onClick={async () => {
                  setConfirmClear(false);
                  await handleClear();
                }}
                className="tactile-press px-2.5 py-1 rounded-lg bg-[var(--accent-coral-fill)] text-white text-xs font-semibold whitespace-nowrap"
              >
                {clearing ? 'Clearing...' : 'Confirm Clear?'}
              </button>
              <button
                type="button"
                disabled={clearing}
                onClick={() => setConfirmClear(false)}
                className="tactile-press px-2.5 py-1 rounded-lg text-xs text-[var(--text-secondary)] hover:text-[var(--text-primary)] whitespace-nowrap"
              >
                Cancel
              </button>
            </div>
          )}
        </div>
      </div>

      {/* Hero Listening Streak Card */}
      <div className="p-5 rounded-2xl bg-gradient-to-r from-[var(--bg-panel)] via-[var(--bg-surface)] to-[var(--bg-panel)] border border-[var(--border-subtle)] flex flex-col md:flex-row md:items-center justify-between gap-5">
        <div className="flex items-center gap-4">
          <div className="w-16 h-16 rounded-2xl bg-[var(--bg-canvas)] border border-[var(--border-subtle)] flex items-center justify-center shrink-0">
            <StreakFlameIcon
              days={resolvedStreak.current_streak}
              playedToday={resolvedStreak.played_today}
              igniting={streakIgniting}
              size="lg"
            />
          </div>
          <div>
            <div className="flex items-center gap-2.5 flex-wrap">
              <span className="text-3xl font-bold text-[var(--text-primary)] tabular-nums">
                {resolvedStreak.current_streak}
              </span>
              <span className="text-sm font-medium text-[var(--text-secondary)]">
                {t('streak.days')} • {t('streak.title')}
              </span>
              <span className="inline-flex items-center gap-1 px-2 py-0.5 rounded-full bg-[var(--bg-canvas)] border border-[var(--border-subtle)] text-[11px] font-medium text-[var(--text-secondary)] tabular-nums">
                <Trophy className="w-3 h-3 text-amber-400" />
                {t('streak.best')}: {resolvedStreak.longest_streak}d
              </span>
            </div>
            <p
              className={`text-xs mt-1 ${
                resolvedStreak.at_risk
                  ? 'text-amber-300 font-medium'
                  : resolvedStreak.played_today
                    ? 'text-emerald-400'
                    : 'text-[var(--text-muted)]'
              }`}
            >
              {resolvedStreak.at_risk
                ? t('streak.atRisk')
                : resolvedStreak.played_today
                  ? t('streak.activeToday')
                  : t('streak.startToday')}
            </p>
          </div>
        </div>

        <div className="flex items-center gap-2">
          {resolvedStreak.recent_7_days.map((d) => {
            const label = new Date(`${d.day}T12:00:00`).toLocaleDateString('en-US', {
              weekday: 'narrow',
            });
            return (
              <div
                key={d.day}
                title={`${d.day}: ${d.play_count} plays`}
                className="flex flex-col items-center gap-1"
              >
                <div
                  className={`w-7 h-7 rounded-lg border flex items-center justify-center text-[11px] font-semibold transition-colors ${
                    d.played
                      ? 'bg-[var(--accent-coral)]/20 border-[var(--accent-coral)]/50 text-[var(--accent-coral-text)]'
                      : 'bg-[var(--bg-canvas)] border-[var(--border-subtle)] text-[var(--text-muted)]'
                  }`}
                >
                  {d.played ? '🔥' : label}
                </div>
                <span className="text-[10px] text-[var(--text-muted)]">{label}</span>
              </div>
            );
          })}
        </div>
      </div>

      {/* Summary KPI Cards */}
      <div className="grid grid-cols-2 lg:grid-cols-4 gap-3">
        <div className="card-hover-lift p-4 rounded-2xl bg-[var(--bg-panel)] border border-[var(--border-subtle)] flex items-center gap-3">
          <div className="w-10 h-10 rounded-xl bg-[var(--accent-coral)]/15 text-[var(--accent-coral-text)] flex items-center justify-center shrink-0">
            <BarChart3 className="w-5 h-5" />
          </div>
          <div>
            <p className="text-[11px] text-[var(--text-muted)] uppercase tracking-wider">
              Total Plays
            </p>
            <p className="text-xl font-bold text-[var(--text-primary)] tabular-nums">
              {summary.total_plays}
            </p>
          </div>
        </div>

        <div className="card-hover-lift p-4 rounded-2xl bg-[var(--bg-panel)] border border-[var(--border-subtle)] flex items-center gap-3">
          <div className="w-10 h-10 rounded-xl bg-[var(--accent-secondary)]/15 text-[var(--accent-secondary)] flex items-center justify-center shrink-0">
            <Disc3 className="w-5 h-5" />
          </div>
          <div>
            <p className="text-[11px] text-[var(--text-muted)] uppercase tracking-wider">
              Unique Tracks
            </p>
            <p className="text-xl font-bold text-[var(--text-primary)] tabular-nums">
              {summary.unique_tracks}
            </p>
          </div>
        </div>

        <div className="card-hover-lift p-4 rounded-2xl bg-[var(--bg-panel)] border border-[var(--border-subtle)] flex items-center gap-3">
          <div className="w-10 h-10 rounded-xl bg-emerald-500/15 text-emerald-400 flex items-center justify-center shrink-0">
            <Users className="w-5 h-5" />
          </div>
          <div>
            <p className="text-[11px] text-[var(--text-muted)] uppercase tracking-wider">
              Artists Heard
            </p>
            <p className="text-xl font-bold text-[var(--text-primary)] tabular-nums">
              {summary.unique_artists}
            </p>
          </div>
        </div>

        <div className="card-hover-lift p-4 rounded-2xl bg-[var(--bg-panel)] border border-[var(--border-subtle)] flex items-center gap-3">
          <div className="w-10 h-10 rounded-xl bg-amber-500/15 text-amber-400 flex items-center justify-center shrink-0">
            <Clock className="w-5 h-5" />
          </div>
          <div>
            <p className="text-[11px] text-[var(--text-muted)] uppercase tracking-wider">
              Est. Time
            </p>
            <p className="text-xl font-bold text-[var(--text-primary)] tabular-nums">
              {summary.estimated_minutes >= 60
                ? `${(summary.estimated_minutes / 60).toFixed(1)} hrs`
                : `${summary.estimated_minutes} min`}
            </p>
          </div>
        </div>
      </div>

      {/* 90-Day Listening Activity Heatmap */}
      <div className="p-5 rounded-2xl bg-[var(--bg-panel)] border border-[var(--border-subtle)] flex flex-col gap-3">
        <div className="flex items-center justify-between gap-3 flex-wrap">
          <h2 className="text-sm font-semibold text-[var(--text-primary)]">
            {t('stats.heatmap')}
          </h2>
          <div className="flex items-center gap-1.5 text-[10px] text-[var(--text-muted)]">
            <span>Less</span>
            {[0, 1, 2, 3, 4].map((lvl) => (
              <span
                key={lvl}
                className="w-2.5 h-2.5 rounded-[3px] border border-[var(--border-subtle)]"
                style={{
                  backgroundColor:
                    lvl === 0
                      ? 'var(--bg-surface)'
                      : `color-mix(in srgb, var(--accent-coral) ${lvl * 22 + 12}%, var(--bg-surface))`,
                }}
              />
            ))}
            <span>More</span>
          </div>
        </div>

        <div
          // oxlint-disable-next-line jsx-a11y/prefer-tag-over-role -- multi-cell CSS grid heatmap exposed as single accessible img
          role="img"
          aria-label="90-day listening activity heatmap"
          className="grid grid-flow-col auto-cols-fr gap-1.5 overflow-x-auto py-1"
        >
          {heatmapGrid.map((week, wIdx) => (
            <div key={wIdx} className="grid grid-rows-7 gap-1.5">
              {week.map((cell) => (
                <div
                  key={cell.day}
                  title={`${cell.day}: ${cell.count} plays`}
                  className="w-full min-w-[11px] aspect-square rounded-[3px] border border-[var(--border-subtle)] transition-transform hover:scale-110"
                  style={{
                    backgroundColor:
                      cell.level === 0
                        ? 'var(--bg-surface)'
                        : `color-mix(in srgb, var(--accent-coral) ${cell.level * 22 + 12}%, var(--bg-surface))`,
                  }}
                />
              ))}
            </div>
          ))}
        </div>
      </div>

      {/* Daily Activity Bar Chart */}
      <div className="p-5 rounded-2xl bg-[var(--bg-panel)] border border-[var(--border-subtle)] flex flex-col gap-3">
        <div className="flex items-center justify-between">
          <h2 className="text-sm font-semibold text-[var(--text-primary)]">
            Daily Activity ({days} Days)
          </h2>
          <span className="text-[11px] text-[var(--text-muted)] tabular-nums">
            Peak: {maxDaily} plays/day
          </span>
        </div>

        {summary.daily_counts.length === 0 ? (
          <div className="py-10 text-center text-xs text-[var(--text-muted)]">
            Play some tracks to populate your local activity timeline.
          </div>
        ) : (
          <div className="h-36 flex items-end gap-1.5 pt-4">
            {summary.daily_counts.map((item) => {
              const pct = Math.max(6, Math.round((item.play_count / maxDaily) * 100));
              return (
                <div
                  key={item.day}
                  title={`${item.day}: ${item.play_count} plays`}
                  className="flex-1 h-full flex flex-col items-center justify-end gap-1.5 min-w-[10px]"
                >
                  <div className="w-full flex-1 flex items-end">
                    <div
                      className="w-full rounded-t-md bg-gradient-to-t from-[var(--accent-coral-fill)] to-[var(--accent-coral-text)] transition-all duration-300"
                      style={{ height: `${pct}%` }}
                    />
                  </div>
                  <span className="text-[10px] text-[var(--text-muted)] tabular-nums truncate max-w-full">
                    {item.day.slice(5)}
                  </span>
                </div>
              );
            })}
          </div>
        )}
      </div>

      {/* Top Tracks & Top Artists */}
      <div className="grid grid-cols-1 lg:grid-cols-2 gap-4">
        <div className="p-5 rounded-2xl bg-[var(--bg-panel)] border border-[var(--border-subtle)] flex flex-col gap-3">
          <h2 className="text-sm font-semibold text-[var(--text-primary)]">Most Played Tracks</h2>
          {summary.top_tracks.length === 0 ? (
            <p className="text-xs text-[var(--text-muted)] py-4">No track history yet.</p>
          ) : (
            <div className="flex flex-col gap-2">
              {summary.top_tracks.map((item, idx) => (
                <button
                  key={item.video_id}
                  type="button"
                  onClick={() => {
                    const existing = historyTracks.find((h) => h.video_id === item.video_id);
                    onPlayTrack(
                      existing ?? {
                        video_id: item.video_id,
                        title: item.title,
                        artist: item.artist,
                        album: '',
                        duration_sec: 180,
                        thumbnail_url: item.thumbnail_url,
                        year: new Date().getFullYear(),
                        date_added: 'Recently played',
                        liked: false,
                        offline: false,
                        accentColor: '#F43F5E',
                      },
                    );
                  }}
                  className="tactile-press group flex items-center gap-3 p-2 rounded-xl hover:bg-[var(--bg-elevated)] transition-colors text-left"
                >
                  <span className="w-5 text-xs font-mono text-[var(--text-muted)] text-center">
                    {idx + 1}
                  </span>
                  <div className="relative w-10 h-10 rounded-lg overflow-hidden shrink-0">
                    <ArtworkImage
                      src={item.thumbnail_url}
                      alt={item.title}
                      className="w-full h-full object-cover"
                    />
                    <span className="absolute inset-0 bg-black/50 opacity-0 group-hover:opacity-100 flex items-center justify-center transition-opacity">
                      <Play className="w-4 h-4 text-white fill-white" />
                    </span>
                  </div>
                  <div className="min-w-0 flex-1">
                    <p className="text-xs font-medium text-[var(--text-primary)] truncate">
                      {item.title}
                    </p>
                    <p className="text-[11px] text-[var(--text-muted)] truncate">{item.artist}</p>
                  </div>
                  <span className="text-xs font-semibold tabular-nums text-[var(--accent-coral-text)]">
                    {item.play_count}×
                  </span>
                </button>
              ))}
            </div>
          )}
        </div>

        <div className="p-5 rounded-2xl bg-[var(--bg-panel)] border border-[var(--border-subtle)] flex flex-col gap-3">
          <h2 className="text-sm font-semibold text-[var(--text-primary)]">Top Artists</h2>
          {summary.top_artists.length === 0 ? (
            <p className="text-xs text-[var(--text-muted)] py-4">No artist history yet.</p>
          ) : (
            <div className="flex flex-col gap-2.5">
              {summary.top_artists.map((artist, idx) => {
                const topArtistCount = summary.top_artists[0]?.play_count || 1;
                const pct = Math.max(8, Math.round((artist.play_count / topArtistCount) * 100));
                return (
                  <div key={artist.artist} className="flex flex-col gap-1">
                    <div className="flex items-center justify-between text-xs">
                      <span className="font-medium text-[var(--text-primary)] truncate">
                        {idx + 1}. {artist.artist}
                      </span>
                      <span className="text-[var(--text-muted)] tabular-nums ml-2 shrink-0">
                        {artist.play_count} plays
                      </span>
                    </div>
                    <div className="h-1.5 w-full rounded-full bg-[var(--bg-surface)] overflow-hidden">
                      <div
                        className="h-full rounded-full bg-gradient-to-r from-[var(--accent-coral-fill)] to-[var(--accent-coral-text)]"
                        style={{ width: `${pct}%` }}
                      />
                    </div>
                  </div>
                );
              })}
            </div>
          )}
        </div>
      </div>

      <RecapCardModal
        open={recapOpen}
        summary={summary}
        streak={resolvedStreak}
        onClose={() => setRecapOpen(false)}
      />
    </div>
  );
};
