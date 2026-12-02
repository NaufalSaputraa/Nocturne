import { useEffect, useMemo, useRef, useState } from 'react';
import { Command, Music, Play, Search, Settings, Sliders, Sparkles } from 'lucide-react';
import { useModalFocusTrap } from '../../hooks/useModalFocusTrap';
import { useI18n } from '../../lib/i18n';
import type { DemoTrack } from '../../data/mockLibrary';

export interface CommandPaletteAction {
  id: string;
  label: string;
  hint?: string;
  category: 'Playback' | 'Navigation' | 'Appearance' | 'Track';
  onSelect: () => void;
}

interface CommandPaletteModalProps {
  open: boolean;
  tracks: DemoTrack[];
  actions: CommandPaletteAction[];
  onPlayTrack: (track: DemoTrack) => void;
  onClose: () => void;
}

export const CommandPaletteModal: React.FC<CommandPaletteModalProps> = ({
  open,
  tracks,
  actions,
  onPlayTrack,
  onClose,
}) => {
  const { t } = useI18n();
  const [query, setQuery] = useState('');
  const [activeIndex, setActiveIndex] = useState(0);
  const dialogRef = useRef<HTMLDivElement | null>(null);
  const inputRef = useRef<HTMLInputElement | null>(null);

  useModalFocusTrap(open, onClose, dialogRef);

  const [prevOpen, setPrevOpen] = useState(open);
  if (open !== prevOpen) {
    setPrevOpen(open);
    if (open) {
      setQuery('');
      setActiveIndex(0);
    }
  }

  useEffect(() => {
    if (!open) return;
    const id = requestAnimationFrame(() => inputRef.current?.focus());
    return () => cancelAnimationFrame(id);
  }, [open]);

  const items = useMemo(() => {
    const q = query.trim().toLowerCase();
    const matchedActions = actions.filter(
      (a) =>
        !q ||
        a.label.toLowerCase().includes(q) ||
        a.category.toLowerCase().includes(q) ||
        (a.hint?.toLowerCase().includes(q) ?? false),
    );
    const matchedTracks: CommandPaletteAction[] = tracks
      .filter(
        (t) =>
          q.length > 0 &&
          (t.title.toLowerCase().includes(q) || t.artist.toLowerCase().includes(q)),
      )
      .slice(0, 8)
      .map((t) => ({
        id: `track:${t.video_id}`,
        label: t.title,
        hint: t.artist,
        category: 'Track',
        onSelect: () => onPlayTrack(t),
      }));

    return [...matchedActions, ...matchedTracks];
  }, [actions, tracks, query, onPlayTrack]);

  if (!open) return null;

  const safeIdx = items.length > 0 ? Math.min(activeIndex, items.length - 1) : -1;

  const renderIcon = (cat: CommandPaletteAction['category']) => {
    switch (cat) {
      case 'Playback':
        return <Play className="w-3.5 h-3.5 text-[var(--accent-coral)]" />;
      case 'Navigation':
        return <Settings className="w-3.5 h-3.5 text-[#A1A1AA]" />;
      case 'Appearance':
        return <Sparkles className="w-3.5 h-3.5 text-[var(--accent-coral-text)]" />;
      case 'Track':
        return <Music className="w-3.5 h-3.5 text-[#A1A1AA]" />;
      default:
        return <Sliders className="w-3.5 h-3.5 text-[#A1A1AA]" />;
    }
  };

  return (
    <dialog
      open
      aria-modal="true"
      aria-label="Command Palette"
      className="fixed inset-0 z-50 m-0 pt-20 px-4 pb-4 w-screen h-screen max-w-none max-h-none bg-transparent border-0 flex items-start justify-center"
    >
      <button
        type="button"
        aria-label={t('modals.close')}
        tabIndex={-1}
        onClick={onClose}
        className="fixed inset-0 bg-black/70 backdrop-blur-sm border-0 cursor-default"
      />
      <div
        ref={dialogRef}
        className="relative z-10 w-full max-w-xl rounded-2xl glass-overlay overflow-hidden"
      >
        <div className="flex items-center gap-3 px-4 py-3 border-b border-[var(--border-subtle)]">
          <Search className="w-4 h-4 text-[#A1A1AA] shrink-0" />
          <input
            ref={inputRef}
            type="text"
            value={query}
            onChange={(e) => {
              setQuery(e.target.value);
              setActiveIndex(0);
            }}
            onKeyDown={(e) => {
              if (e.key === 'ArrowDown') {
                e.preventDefault();
                setActiveIndex((i) => (items.length ? (i + 1) % items.length : 0));
              } else if (e.key === 'ArrowUp') {
                e.preventDefault();
                setActiveIndex((i) =>
                  items.length ? (i - 1 + items.length) % items.length : 0,
                );
              } else if (e.key === 'Enter' && safeIdx >= 0) {
                e.preventDefault();
                items[safeIdx].onSelect();
                onClose();
              }
            }}
            placeholder={t('modals.commandPalette.placeholder')}
            aria-label="Command Palette search"
            className="flex-1 bg-transparent text-sm text-[var(--text-primary)] placeholder-[#8E8E98] outline-none"
          />
          <kbd className="inline-flex items-center gap-1 px-1.5 py-0.5 text-[10px] font-mono rounded bg-[var(--bg-elevated)] text-[#A1A1AA] border border-[var(--border-subtle)]">
            <Command className="w-2.5 h-2.5" />K
          </kbd>
        </div>

        <ul
          aria-label="Command results"
          className="max-h-80 overflow-y-auto p-2 space-y-0.5"
        >
          {items.length === 0 ? (
            <li className="px-3 py-6 text-center text-xs text-[#A1A1AA]">
              {t('modals.commandPalette.empty')}
            </li>
          ) : (
            items.map((item, idx) => {
              const selected = idx === safeIdx;
              return (
                <li key={item.id}>
                  <button
                    type="button"
                    aria-current={selected ? 'true' : undefined}
                    onMouseEnter={() => setActiveIndex(idx)}
                    onClick={() => {
                      item.onSelect();
                      onClose();
                    }}
                    className={`w-full flex items-center justify-between gap-3 px-3 py-2 rounded-lg text-left transition-colors ${
                      selected
                        ? 'bg-[var(--bg-elevated)] text-[var(--text-primary)]'
                        : 'text-[#A1A1AA] hover:text-[var(--text-primary)]'
                    }`}
                  >
                    <span className="flex items-center gap-2.5 min-w-0">
                      {renderIcon(item.category)}
                      <span className="text-xs font-medium truncate">
                        {item.label}
                      </span>
                      {item.hint && (
                        <span className="text-[11px] text-[#71717A] truncate">
                          {item.hint}
                        </span>
                      )}
                    </span>
                    <span className="text-[10px] uppercase tracking-wider text-[#71717A] shrink-0">
                      {item.category}
                    </span>
                  </button>
                </li>
              );
            })
          )}
        </ul>
      </div>
    </dialog>
  );
};
