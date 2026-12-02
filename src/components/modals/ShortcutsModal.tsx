import React, { useRef } from 'react';
import { Keyboard, X } from 'lucide-react';
import { useModalFocusTrap } from '../../hooks/useModalFocusTrap';
import { useI18n } from '../../lib/i18n';

export interface ShortcutsModalProps {
  open: boolean;
  onClose: () => void;
}

const SHORTCUTS: { keys: string; description: string }[] = [
  { keys: 'Space', description: 'Play / Pause current track' },
  { keys: '← / →', description: 'Seek backward / forward 5 seconds' },
  { keys: 'N / P', description: 'Next / Previous track' },
  { keys: 'Ctrl + K', description: 'Open Command Palette' },
  { keys: '/', description: 'Focus YouTube Music search bar' },
  { keys: 'Ctrl + B', description: 'Collapse / expand left sidebar' },
  { keys: 'Alt + ↑ / ↓', description: 'Reorder focused track in queue' },
  { keys: 'L', description: 'Toggle Zen Lyrics Mode' },
  { keys: 'M', description: 'Mute / Unmute audio' },
  { keys: 'Esc', description: 'Exit Zen Mode or close active dialog' },
  { keys: '?', description: 'Open this keyboard shortcuts guide' },
];

export const ShortcutsModal: React.FC<ShortcutsModalProps> = ({ open, onClose }) => {
  const { t } = useI18n();
  const dialogRef = useRef<HTMLDivElement>(null);
  useModalFocusTrap(open, onClose, dialogRef);

  if (!open) return null;

  return (
    <dialog
      open
      aria-modal="true"
      aria-label={t('modals.shortcuts.title')}
      className="fixed inset-0 z-50 m-0 p-4 w-screen h-screen max-w-none max-h-none bg-transparent border-0 flex items-center justify-center"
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
        className="relative z-10 w-full max-w-md rounded-2xl bg-[var(--bg-surface)] border border-[var(--border-subtle)] shadow-2xl overflow-hidden"
      >
        <div className="flex items-center justify-between px-5 py-4 border-b border-[var(--border-subtle)]">
          <div className="flex items-center gap-2">
            <Keyboard className="w-4 h-4 text-[var(--accent-coral-text)]" />
            <h2 className="text-sm font-semibold text-[var(--text-primary)]">
              {t('modals.shortcuts.title')}
            </h2>
          </div>
          <button
            type="button"
            onClick={onClose}
            aria-label="Close Keyboard Shortcuts"
            className="p-2 rounded-lg text-[var(--text-muted)] hover:text-white hover:bg-[var(--bg-elevated)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent-coral)]"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        <div className="p-5 divide-y divide-[var(--border-subtle)]/60">
          {SHORTCUTS.map((item) => (
            <div key={item.keys} className="flex items-center justify-between py-2.5 first:pt-0 last:pb-0">
              <span className="text-xs text-[var(--text-secondary)]">{item.description}</span>
              <kbd className="text-[11px] font-mono font-medium text-[var(--text-primary)] bg-[var(--bg-canvas)] border border-[var(--border-subtle)] px-2 py-0.5 rounded">
                {item.keys}
              </kbd>
            </div>
          ))}
        </div>
      </div>
    </dialog>
  );
};
