import React, { useMemo, useRef, useState } from 'react';
import { Download, Sparkles, X } from 'lucide-react';
import { useModalFocusTrap } from '../../hooks/useModalFocusTrap';
import type { DemoTrack, LyricLine } from '../../types/nocturne';

export interface LyricPosterModalProps {
  open: boolean;
  track: DemoTrack;
  lyrics: LyricLine[];
  onClose: () => void;
}

const POSTER_THEMES = [
  { id: 'rose', label: 'Nocturne Rose', bgTop: '#2A121C', bgBottom: '#0B0B0E', accent: '#F43F5E' },
  { id: 'indigo', label: 'Midnight Indigo', bgTop: '#161B33', bgBottom: '#090B14', accent: '#818CF8' },
  { id: 'amber', label: 'Warm Amber', bgTop: '#2A1E10', bgBottom: '#0C0A08', accent: '#F59E0B' },
  { id: 'obsidian', label: 'Pure Obsidian', bgTop: '#1E1E24', bgBottom: '#09090B', accent: '#E4E4E7' },
] as const;

export const LyricPosterModal: React.FC<LyricPosterModalProps> = ({
  open,
  track,
  lyrics,
  onClose,
}) => {
  const [selectedIndices, setSelectedIndices] = useState<number[]>(() =>
    lyrics.slice(0, 2).map((_, i) => i),
  );
  const [themeId, setThemeId] = useState<(typeof POSTER_THEMES)[number]['id']>('rose');
  const dialogRef = useRef<HTMLDivElement>(null);

  useModalFocusTrap(open, onClose, dialogRef);

  const [wasOpen, setWasOpen] = useState(open);
  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) {
      setSelectedIndices(lyrics.slice(0, 2).map((_, i) => i));
    }
  }

  const theme = useMemo(
    () => POSTER_THEMES.find((t) => t.id === themeId) ?? POSTER_THEMES[0],
    [themeId],
  );

  if (!open) return null;

  const selectedLines = selectedIndices
    .slice()
    .sort((a, b) => a - b)
    .map((i) => lyrics[i]?.text)
    .filter(Boolean);

  const toggleIndex = (idx: number) => {
    setSelectedIndices((prev) => {
      if (prev.includes(idx)) return prev.filter((x) => x !== idx);
      if (prev.length >= 4) return [...prev.slice(1), idx];
      return [...prev, idx];
    });
  };

  const handleExportPng = () => {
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

    // Header
    ctx.fillStyle = '#FAFAFA';
    ctx.font = 'bold 42px system-ui, -apple-system, sans-serif';
    ctx.fillText(track.title.slice(0, 38), 80, 140);

    ctx.fillStyle = '#A1A1AA';
    ctx.font = '500 28px system-ui, -apple-system, sans-serif';
    ctx.fillText(track.artist.slice(0, 48), 80, 190);

    // Divider
    ctx.fillStyle = theme.accent;
    ctx.fillRect(80, 230, 96, 5);

    // Lyrics
    ctx.fillStyle = '#FAFAFA';
    ctx.font = 'bold 54px system-ui, -apple-system, sans-serif';
    let y = 360;
    for (const line of selectedLines) {
      const words = line.split(' ');
      let current = '';
      for (const word of words) {
        const test = current ? `${current} ${word}` : word;
        if (ctx.measureText(test).width > 920) {
          ctx.fillText(current, 80, y);
          y += 74;
          current = word;
        } else {
          current = test;
        }
      }
      if (current) {
        ctx.fillText(current, 80, y);
        y += 96;
      }
    }

    // Footer watermark
    ctx.fillStyle = '#71717A';
    ctx.font = '600 24px monospace';
    ctx.fillText('NOCTURNE', 80, 1260);

    const link = document.createElement('a');
    link.download = `${track.title.replace(/[^a-z0-9]/gi, '_')}_lyrics.png`;
    link.href = canvas.toDataURL('image/png');
    link.click();
  };

  return (
    <dialog
      open
      aria-modal="true"
      aria-label="Share Lyric Poster"
      className="fixed inset-0 z-50 m-0 h-screen w-screen max-h-none max-w-none border-0 bg-transparent p-4 sm:p-6 flex items-center justify-center"
    >
      <button
        type="button"
        aria-label="Close lyric poster"
        tabIndex={-1}
        onClick={onClose}
        className="fixed inset-0 bg-black/75 cursor-default"
      />
      <div
        ref={dialogRef}
        className="relative z-10 w-full max-w-[780px] bg-[var(--bg-surface)] border border-[var(--border-subtle)] rounded-2xl overflow-hidden flex flex-col max-h-[85vh]"
      >
        <div className="px-5 py-4 border-b border-[var(--border-subtle)] flex items-center justify-between">
          <div className="flex items-center gap-2">
            <Sparkles className="w-4 h-4 text-[var(--accent-coral-text)]" />
            <h2 className="text-sm font-semibold text-[var(--text-primary)]">
              Shareable Lyric Poster
            </h2>
          </div>
          <button
            type="button"
            onClick={onClose}
            aria-label="Close Poster Modal"
            className="p-2 rounded-lg text-[var(--text-muted)] hover:text-white hover:bg-[var(--bg-elevated)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent-coral)]"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        <div className="flex-1 overflow-y-auto p-5 grid grid-cols-1 md:grid-cols-2 gap-5">
          <div className="flex flex-col gap-3">
            <p className="text-xs font-medium text-[#A1A1AA]">
              Select up to 4 lines ({selectedIndices.length}/4)
            </p>
            <div className="max-h-[300px] overflow-y-auto space-y-1.5 pr-1">
              {lyrics.map((l, idx) => {
                const picked = selectedIndices.includes(idx);
                return (
                  <button
                    key={`${l.start_time_ms}-${idx}`}
                    type="button"
                    onClick={() => toggleIndex(idx)}
                    className={`w-full text-left px-3 py-2 rounded-lg text-xs transition-colors border ${
                      picked
                        ? 'bg-[var(--accent-coral)]/15 border-[var(--accent-coral)] text-[#FAFAFA]'
                        : 'bg-[#121212] border-[#27272A] text-[#A1A1AA] hover:text-white'
                    }`}
                  >
                    {l.text}
                  </button>
                );
              })}
            </div>

            <div className="pt-2">
              <p className="text-xs font-medium text-[#A1A1AA] mb-2">Card Theme</p>
              <div className="grid grid-cols-2 gap-2">
                {POSTER_THEMES.map((t) => (
                  <button
                    key={t.id}
                    type="button"
                    onClick={() => setThemeId(t.id)}
                    className={`px-3 py-2 rounded-lg text-xs border text-left transition-colors ${
                      themeId === t.id
                        ? 'border-white text-white bg-[#222226]'
                        : 'border-[#27272A] text-[#A1A1AA] bg-[#121212]'
                    }`}
                  >
                    {t.label}
                  </button>
                ))}
              </div>
            </div>
          </div>

          <div
            className="rounded-xl p-6 flex flex-col justify-between border border-[#27272A] min-h-[360px]"
            style={{
              background: `linear-gradient(180deg, ${theme.bgTop} 0%, ${theme.bgBottom} 100%)`,
            }}
          >
            <div>
              <p className="text-sm font-semibold text-[#FAFAFA] truncate">
                {track.title}
              </p>
              <p className="text-xs text-[#A1A1AA] truncate">{track.artist}</p>
              <div
                className="w-8 h-1 rounded mt-3"
                style={{ backgroundColor: theme.accent }}
              />
            </div>

            <div className="my-auto py-4 space-y-2.5">
              {selectedLines.length === 0 ? (
                <p className="text-sm text-[#8E8E98]">Pick lyric lines on the left...</p>
              ) : (
                selectedLines.map((line, i) => (
                  <p key={i} className="text-lg font-bold text-[#FAFAFA] leading-snug">
                    {line}
                  </p>
                ))
              )}
            </div>

            <span className="text-[10px] font-mono tracking-widest text-[#9E9EA9]">
              NOCTURNE
            </span>
          </div>
        </div>

        <div className="px-5 py-3.5 border-t border-[var(--border-subtle)] flex items-center justify-end gap-3">
          <button
            type="button"
            onClick={onClose}
            className="px-4 py-2 rounded-lg text-xs text-[var(--text-secondary)] hover:text-white focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent-coral)]"
          >
            Cancel
          </button>
          <button
            type="button"
            disabled={selectedLines.length === 0}
            onClick={handleExportPng}
            className="px-4 py-2 rounded-lg text-xs font-semibold bg-[var(--accent-coral-fill)] text-white hover:bg-[#BE123C] disabled:opacity-40 flex items-center gap-1.5 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white"
          >
            <Download className="w-3.5 h-3.5" />
            <span>Export PNG</span>
          </button>
        </div>
      </div>
    </dialog>
  );
};
