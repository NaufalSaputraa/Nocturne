import React, { useMemo, useRef, useState } from 'react';
import { Download, Flame, Sparkles, X } from 'lucide-react';
import { useModalFocusTrap } from '../../hooks/useModalFocusTrap';
import type { ListeningStatsSummary, ListeningStreakSummary } from '../../types/nocturne';

export interface RecapCardModalProps {
  open: boolean;
  summary: ListeningStatsSummary;
  streak: ListeningStreakSummary;
  onClose: () => void;
}

const RECAP_THEMES = [
  { id: 'rose', label: 'Nocturne Rose', bgTop: '#2A121C', bgBottom: '#0B0B0E', accent: '#F43F5E', accentSoft: 'rgba(244, 63, 94, 0.25)' },
  { id: 'solar', label: 'Solar Flame', bgTop: '#2D170B', bgBottom: '#0B0908', accent: '#FB923C', accentSoft: 'rgba(251, 146, 60, 0.28)' },
  { id: 'indigo', label: 'Midnight Indigo', bgTop: '#161B33', bgBottom: '#090B14', accent: '#818CF8', accentSoft: 'rgba(129, 140, 248, 0.25)' },
  { id: 'obsidian', label: 'Pure Obsidian', bgTop: '#1E1E24', bgBottom: '#09090B', accent: '#E4E4E7', accentSoft: 'rgba(228, 228, 231, 0.2)' },
] as const;

function drawRoundedRect(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  r: number,
) {
  ctx.beginPath();
  ctx.roundRect(x, y, w, h, r);
  ctx.closePath();
}

export const RecapCardModal: React.FC<RecapCardModalProps> = ({
  open,
  summary,
  streak,
  onClose,
}) => {
  const [themeId, setThemeId] = useState<(typeof RECAP_THEMES)[number]['id']>('rose');
  const dialogRef = useRef<HTMLDivElement>(null);

  useModalFocusTrap(open, onClose, dialogRef);

  const theme = useMemo(
    () => RECAP_THEMES.find((t) => t.id === themeId) ?? RECAP_THEMES[0],
    [themeId],
  );

  if (!open) return null;

  const topArtist = summary.top_artists[0]?.artist ?? 'Your Sound';
  const topTracks = summary.top_tracks.slice(0, 3);
  const timeFormatted =
    summary.estimated_minutes >= 60
      ? `${(summary.estimated_minutes / 60).toFixed(1)}h`
      : `${summary.estimated_minutes}m`;

  const handleDownloadPng = () => {
    const canvas = document.createElement('canvas');
    canvas.width = 1080;
    canvas.height = 1350;
    const ctx = canvas.getContext('2d');
    if (!ctx) return;

    const grad = ctx.createLinearGradient(0, 0, 0, canvas.height);
    grad.addColorStop(0, theme.bgTop);
    grad.addColorStop(1, theme.bgBottom);
    ctx.fillStyle = grad;
    ctx.fillRect(0, 0, canvas.width, canvas.height);

    // Decorative glow orb
    const rad = ctx.createRadialGradient(840, 210, 20, 840, 210, 380);
    rad.addColorStop(0, theme.accentSoft);
    rad.addColorStop(1, 'transparent');
    ctx.fillStyle = rad;
    ctx.fillRect(420, 0, 660, 640);

    // Header pill
    ctx.fillStyle = theme.accent;
    ctx.font = 'bold 26px system-ui, -apple-system, sans-serif';
    ctx.fillText(`NOCTURNE RECAP • LAST ${summary.days} DAYS`, 80, 120);

    ctx.fillStyle = '#FAFAFA';
    ctx.font = 'bold 58px system-ui, -apple-system, sans-serif';
    ctx.fillText('Your Listening Pulse', 80, 195);

    // Streak Banner
    ctx.fillStyle = 'rgba(255, 255, 255, 0.06)';
    drawRoundedRect(ctx, 80, 245, 920, 150, 28);
    ctx.fill();
    ctx.strokeStyle = 'rgba(255, 255, 255, 0.12)';
    ctx.lineWidth = 2;
    ctx.stroke();

    ctx.fillStyle = theme.accent;
    ctx.font = 'bold 54px system-ui, -apple-system, sans-serif';
    ctx.fillText(`${streak.current_streak} Day Streak`, 125, 325);
    ctx.fillStyle = '#A1A1AA';
    ctx.font = '500 26px system-ui, -apple-system, sans-serif';
    ctx.fillText(
      `Longest streak: ${streak.longest_streak} days • ${streak.total_active_days} active days total`,
      125,
      368,
    );

    // 3 KPI tiles
    const kpis = [
      { label: 'TOTAL PLAYS', val: String(summary.total_plays) },
      { label: 'LISTENING TIME', val: timeFormatted },
      { label: 'ARTISTS HEARD', val: String(summary.unique_artists) },
    ];
    kpis.forEach((kpi, idx) => {
      const x = 80 + idx * 314;
      ctx.fillStyle = 'rgba(255, 255, 255, 0.05)';
      drawRoundedRect(ctx, x, 430, 292, 148, 24);
      ctx.fill();
      ctx.fillStyle = '#A1A1AA';
      ctx.font = '600 20px system-ui, -apple-system, sans-serif';
      ctx.fillText(kpi.label, x + 28, 480);
      ctx.fillStyle = '#FAFAFA';
      ctx.font = 'bold 48px system-ui, -apple-system, sans-serif';
      ctx.fillText(kpi.val, x + 28, 545);
    });

    // Top Artist highlight
    ctx.fillStyle = '#A1A1AA';
    ctx.font = '600 22px system-ui, -apple-system, sans-serif';
    ctx.fillText('TOP ARTIST', 80, 650);
    ctx.fillStyle = '#FAFAFA';
    ctx.font = 'bold 44px system-ui, -apple-system, sans-serif';
    ctx.fillText(topArtist.slice(0, 32), 80, 705);

    // Top 3 Tracks
    ctx.fillStyle = '#A1A1AA';
    ctx.font = '600 22px system-ui, -apple-system, sans-serif';
    ctx.fillText('MOST REPLAYED TRACKS', 80, 785);

    topTracks.forEach((t, idx) => {
      const y = 825 + idx * 102;
      ctx.fillStyle = 'rgba(255, 255, 255, 0.04)';
      drawRoundedRect(ctx, 80, y, 920, 84, 18);
      ctx.fill();
      ctx.fillStyle = theme.accent;
      ctx.font = 'bold 28px monospace';
      ctx.fillText(`0${idx + 1}`, 110, y + 52);
      ctx.fillStyle = '#FAFAFA';
      ctx.font = 'bold 28px system-ui, -apple-system, sans-serif';
      ctx.fillText(t.title.slice(0, 34), 175, y + 40);
      ctx.fillStyle = '#A1A1AA';
      ctx.font = '500 22px system-ui, -apple-system, sans-serif';
      ctx.fillText(`${t.artist.slice(0, 34)} • ${t.play_count}×`, 175, y + 70);
    });

    // Mini activity bar strip
    const bars = summary.daily_counts.slice(-14);
    const maxBar = Math.max(1, ...bars.map((b) => b.play_count));
    bars.forEach((b, idx) => {
      const bw = 54;
      const x = 80 + idx * 66;
      const bh = Math.max(10, Math.round((b.play_count / maxBar) * 90));
      ctx.fillStyle = theme.accent;
      drawRoundedRect(ctx, x, 1230 - bh, bw, bh, 8);
      ctx.fill();
    });

    ctx.fillStyle = '#71717A';
    ctx.font = '600 24px monospace';
    ctx.fillText('NOCTURNE', 80, 1295);

    const link = document.createElement('a');
    link.download = `nocturne-recap-${new Date().toISOString().slice(0, 10)}.png`;
    link.href = canvas.toDataURL('image/png');
    link.click();
  };

  return (
    <dialog
      open
      aria-modal="true"
      aria-label="Share Listening Recap Card"
      className="fixed inset-0 z-50 m-0 h-screen w-screen max-h-none max-w-none border-0 bg-transparent p-4 sm:p-6 flex items-center justify-center"
    >
      <button
        type="button"
        aria-label="Close listening recap"
        tabIndex={-1}
        onClick={onClose}
        className="fixed inset-0 bg-black/75 cursor-default"
      />
      <div
        ref={dialogRef}
        className="relative z-10 w-full max-w-[740px] bg-[var(--bg-surface)] border border-[var(--border-subtle)] rounded-2xl overflow-hidden flex flex-col max-h-[88vh]"
      >
        <div className="px-5 py-4 border-b border-[var(--border-subtle)] flex items-center justify-between">
          <div className="flex items-center gap-2">
            <Sparkles className="w-4 h-4 text-[var(--accent-coral-text)]" />
            <h2 className="text-sm font-semibold text-[var(--text-primary)]">
              Nocturne Recap Card
            </h2>
          </div>
          <button
            type="button"
            onClick={onClose}
            aria-label="Close Recap Modal"
            className="p-2 rounded-lg text-[var(--text-muted)] hover:text-white hover:bg-[var(--bg-elevated)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent-coral)]"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        <div className="flex-1 overflow-y-auto p-5 grid grid-cols-1 md:grid-cols-2 gap-5 items-start">
          <div className="flex flex-col gap-4">
            <p className="text-xs text-[var(--text-secondary)]">
              Choose a visual theme for your shareable 1080×1350 PNG recap card.
            </p>
            <div className="grid grid-cols-2 gap-2">
              {RECAP_THEMES.map((item) => (
                <button
                  key={item.id}
                  type="button"
                  onClick={() => setThemeId(item.id)}
                  className={`p-3 rounded-xl border text-left transition-all ${
                    themeId === item.id
                      ? 'border-[var(--accent-coral)] bg-[var(--bg-elevated)]'
                      : 'border-[var(--border-subtle)] bg-[var(--bg-canvas)] hover:border-[#3F3F46]'
                  }`}
                >
                  <span
                    className="block w-full h-3 rounded-full mb-2"
                    style={{
                      background: `linear-gradient(90deg, ${item.bgTop}, ${item.accent})`,
                    }}
                  />
                  <span className="text-xs font-medium text-[var(--text-primary)]">
                    {item.label}
                  </span>
                </button>
              ))}
            </div>

            <button
              type="button"
              onClick={handleDownloadPng}
              className="tactile-press mt-2 w-full py-2.5 px-4 rounded-xl bg-[var(--accent-coral-fill)] hover:opacity-90 text-white text-xs font-semibold inline-flex items-center justify-center gap-2 transition-opacity"
            >
              <Download className="w-4 h-4" />
              <span>Export PNG (1080×1350)</span>
            </button>
          </div>

          <div
            className="rounded-2xl p-5 border border-white/10 shadow-2xl flex flex-col gap-4"
            style={{
              background: `linear-gradient(180deg, ${theme.bgTop} 0%, ${theme.bgBottom} 100%)`,
            }}
          >
            <div>
              <p className="text-[10px] font-bold tracking-widest uppercase" style={{ color: theme.accent }}>
                NOCTURNE RECAP • {summary.days}D
              </p>
              <p className="text-lg font-bold text-white mt-0.5">Your Listening Pulse</p>
            </div>

            <div className="p-3 rounded-xl bg-white/[0.06] border border-white/10 flex items-center gap-3">
              <div
                className="w-9 h-9 rounded-lg flex items-center justify-center shrink-0"
                style={{ backgroundColor: theme.accentSoft, color: theme.accent }}
              >
                <Flame className="w-5 h-5" />
              </div>
              <div>
                <p className="text-base font-bold text-white tabular-nums">
                  {streak.current_streak} Day Streak
                </p>
                <p className="text-[11px] text-[#A1A1AA] tabular-nums">
                  Best: {streak.longest_streak}d • {streak.total_active_days} active days
                </p>
              </div>
            </div>

            <div className="grid grid-cols-3 gap-2">
              <div className="p-2.5 rounded-lg bg-white/[0.04]">
                <p className="text-[9px] text-[#A1A1AA] uppercase">Plays</p>
                <p className="text-sm font-bold text-white tabular-nums">{summary.total_plays}</p>
              </div>
              <div className="p-2.5 rounded-lg bg-white/[0.04]">
                <p className="text-[9px] text-[#A1A1AA] uppercase">Time</p>
                <p className="text-sm font-bold text-white tabular-nums">{timeFormatted}</p>
              </div>
              <div className="p-2.5 rounded-lg bg-white/[0.04]">
                <p className="text-[9px] text-[#A1A1AA] uppercase">Artists</p>
                <p className="text-sm font-bold text-white tabular-nums">{summary.unique_artists}</p>
              </div>
            </div>

            <div className="space-y-1.5">
              <p className="text-[10px] uppercase tracking-wider text-[#A1A1AA]">Top Tracks</p>
              {topTracks.length === 0 ? (
                <p className="text-xs text-[#71717A]">Play tracks to populate your recap.</p>
              ) : (
                topTracks.map((t, i) => (
                  <div
                    key={t.video_id}
                    className="flex items-center justify-between gap-2 px-2.5 py-1.5 rounded-lg bg-white/[0.04] text-xs"
                  >
                    <span className="truncate text-white font-medium">
                      <span className="font-mono mr-2" style={{ color: theme.accent }}>
                        0{i + 1}
                      </span>
                      {t.title}
                    </span>
                    <span className="text-[11px] text-[#A1A1AA] tabular-nums shrink-0">
                      {t.play_count}×
                    </span>
                  </div>
                ))
              )}
            </div>
          </div>
        </div>
      </div>
    </dialog>
  );
};
