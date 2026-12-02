import React, { useEffect, useRef } from 'react';
import {
  ChevronLeft,
  ChevronRight,
  Keyboard,
  Minus,
  Search,
  Settings,
  Square,
  User,
  X,
} from 'lucide-react';
import { useI18n } from '../../lib/i18n';
import { runWindowAction } from '../../lib/windowControls';
import type { ListeningStreakSummary } from '../../types/nocturne';
import { StreakFlameBadge } from '../ui/StreakFlameBadge';

export interface TitlebarProps {
  searchQuery: string;
  onSearchChange: (q: string) => void;
  onSearchSubmit: () => void;
  onSearchFocus?: () => void;
  canGoBack: boolean;
  canGoForward: boolean;
  onBack: () => void;
  onForward: () => void;
  onOpenSettings: () => void;
  onOpenShortcuts?: () => void;
  ytmConnected: boolean;
  onToggleYtmProfile: () => void;
  streak?: ListeningStreakSummary | null;
  streakIgniting?: boolean;
  onOpenStats?: () => void;
}

export const Titlebar: React.FC<TitlebarProps> = ({
  searchQuery,
  onSearchChange,
  onSearchSubmit,
  onSearchFocus,
  canGoBack,
  canGoForward,
  onBack,
  onForward,
  onOpenSettings,
  onOpenShortcuts,
  ytmConnected,
  onToggleYtmProfile,
  streak = null,
  streakIgniting = false,
  onOpenStats,
}) => {
  const { t } = useI18n();
  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key !== '/' || e.ctrlKey || e.metaKey || e.altKey) return;
      const target = e.target as HTMLElement | null;
      const tag = target?.tagName?.toLowerCase();
      const inputType = tag === 'input' ? (target as HTMLInputElement).type : '';
      const isTextInput =
        (tag === 'input' && inputType !== 'range' && inputType !== 'button') ||
        tag === 'textarea' ||
        tag === 'select' ||
        Boolean(target?.isContentEditable);
      if (isTextInput || document.querySelector('[role="dialog"]')) return;
      e.preventDefault();
      inputRef.current?.focus();
      inputRef.current?.select();
    };
    window.addEventListener('keydown', handleKeyDown);
    return () => window.removeEventListener('keydown', handleKeyDown);
  }, []);

  return (
    <header
      data-tauri-drag-region
      className="h-14 w-full bg-[var(--bg-panel)] border-b border-[var(--border-subtle)] shrink-0 px-6 flex items-center justify-between select-none z-40 transition-colors"
    >
      {/* Left: Nocturne Brand & Navigation */}
      <div className="flex items-center gap-5 shrink-0">
        <div className="flex items-center gap-2.5 group">
          <div className="w-7 h-7 rounded-lg bg-[var(--bg-surface)] border border-[var(--border-subtle)] flex items-center justify-center shrink-0 transition-transform duration-300 group-hover:scale-105">
            <svg className="w-4 h-4 transition-transform duration-500 group-hover:rotate-45" viewBox="0 0 24 24" fill="none" aria-hidden="true">
              <circle cx="12" cy="12" r="8" stroke="#EDEDED" strokeWidth="1.75" />
              <circle cx="12" cy="12" r="2.75" fill="var(--accent-coral)" />
            </svg>
          </div>
          <span className="text-sm font-semibold tracking-tight text-[var(--text-primary)] whitespace-nowrap">
            Nocturne
          </span>
        </div>

        <div className="flex items-center gap-1 pl-3 border-l border-[var(--border-subtle)]">
          <button
            type="button"
            onClick={onBack}
            disabled={!canGoBack}
            aria-label={t('titlebar.back')}
            title={t('titlebar.back')}
            className={`tactile-press w-7 h-7 rounded-lg flex items-center justify-center transition-colors ${
              canGoBack
                ? 'text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:bg-[var(--bg-surface)]'
                : 'text-[#52525B] cursor-not-allowed'
            }`}
          >
            <ChevronLeft className="w-4 h-4" />
          </button>
          <button
            type="button"
            onClick={onForward}
            disabled={!canGoForward}
            aria-label={t('titlebar.forward')}
            title={t('titlebar.forward')}
            className={`tactile-press w-7 h-7 rounded-lg flex items-center justify-center transition-colors ${
              canGoForward
                ? 'text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:bg-[var(--bg-surface)]'
                : 'text-[#52525B] cursor-not-allowed'
            }`}
          >
            <ChevronRight className="w-4 h-4" />
          </button>
        </div>
      </div>

      {/* Center: Search Field */}
      <form
        onSubmit={(e) => {
          e.preventDefault();
          onSearchSubmit();
        }}
        className="w-[460px] max-w-[44vw] h-9 bg-[var(--bg-surface)] rounded-lg px-3.5 flex items-center gap-2.5 border border-[var(--border-subtle)] focus-within:border-[var(--accent-coral)]/50 focus-within:bg-[var(--bg-elevated)] transition-colors"
      >
        <Search className="w-4 h-4 text-[var(--text-secondary)] shrink-0" />
        <input
          ref={inputRef}
          id="nocturne-global-search"
          name="searchQuery"
          type="text"
          aria-label={t('titlebar.searchPlaceholder')}
          value={searchQuery}
          onChange={(e) => onSearchChange(e.target.value)}
          onFocus={() => {
            if (searchQuery.trim().length > 0) {
              (onSearchFocus ?? onSearchSubmit)();
            }
          }}
          placeholder={t('titlebar.searchPlaceholder')}
          className="bg-transparent border-none outline-none text-xs text-[var(--text-primary)] placeholder-[var(--text-muted)] flex-1 min-w-0 p-0 focus:ring-0"
        />
        {searchQuery.length > 0 && (
          <button
            type="button"
            onClick={() => onSearchChange('')}
            aria-label={t('titlebar.clearSearch')}
            title={t('titlebar.clearSearch')}
            className="w-6 h-6 rounded-full bg-[var(--bg-elevated)] hover:bg-[var(--bg-active-row)] text-[var(--text-primary)] flex items-center justify-center shrink-0 transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent-coral-text)]"
          >
            <X className="w-3 h-3" />
          </button>
        )}
        <kbd
          title="Press / to focus search"
          className="text-[10px] font-medium text-[var(--text-secondary)] bg-[var(--bg-canvas)] border border-[var(--border-subtle)] px-2 py-0.5 rounded whitespace-nowrap shrink-0"
        >
          /
        </kbd>
      </form>

      {/* Right: Streak, Shortcuts, Settings, YTM Profile Status & Windows 11 Caption Controls */}
      <div className="flex items-center gap-2 shrink-0">
        {streak && (
          <StreakFlameBadge
            streak={streak}
            igniting={streakIgniting}
            onClick={onOpenStats}
          />
        )}
        {onOpenShortcuts && (
          <button
            type="button"
            onClick={onOpenShortcuts}
            aria-label="Keyboard shortcuts"
            title="Keyboard shortcuts (?)"
            className="tactile-press w-8 h-8 rounded-lg flex items-center justify-center text-[#A1A1AA] hover:text-white hover:bg-[#222226] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent-coral-text)] transition-colors"
          >
            <Keyboard className="w-4 h-4" />
          </button>
        )}
        <button
          type="button"
          onClick={onOpenSettings}
          aria-label="Settings"
          title="Settings"
          className="tactile-press icon-spin-hover w-8 h-8 rounded-lg flex items-center justify-center text-[#A1A1AA] hover:text-white hover:bg-[#222226] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent-coral-text)] transition-colors"
        >
          <Settings className="w-4 h-4" />
        </button>

        <button
          type="button"
          onClick={onToggleYtmProfile}
          aria-label={
            ytmConnected
              ? 'YouTube Music Connected (Two-Way Sync Active)'
              : 'Local Mode Only — Click to Connect YTM Account'
          }
          title={
            ytmConnected
              ? 'YouTube Music Connected (Two-Way Sync Active)'
              : 'Local Mode Only — Click to Connect YTM Account'
          }
          className="tactile-press relative cursor-pointer group rounded-full focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent-coral-text)]"
        >
          <div className="w-8 h-8 rounded-full bg-[#27272A] p-0.5 group-hover:bg-[#3F3F46] transition-colors">
            <div className="w-full h-full rounded-full bg-[#18181B] flex items-center justify-center">
              <User className="w-4 h-4 text-[#FAFAFA]" />
            </div>
          </div>
          <span
            className={`absolute bottom-0 right-0 w-2.5 h-2.5 rounded-full border-2 border-[#121212] ${
              ytmConnected ? 'bg-emerald-400' : 'bg-[#8E8E98]'
            }`}
          />
        </button>

        <div className="flex items-center ml-2 border-l border-[#27272A] pl-2 h-8 -mr-3">
          <button
            type="button"
            onClick={() => void runWindowAction('minimize')}
            aria-label="Minimize"
            title="Minimize"
            className="w-11 h-8 flex items-center justify-center text-[#A1A1AA] hover:text-white hover:bg-[#27272A] transition-colors"
          >
            <Minus className="w-3.5 h-3.5" />
          </button>
          <button
            type="button"
            onClick={() => void runWindowAction('toggleMaximize')}
            aria-label="Maximize"
            title="Maximize"
            className="w-11 h-8 flex items-center justify-center text-[#A1A1AA] hover:text-white hover:bg-[#27272A] transition-colors"
          >
            <Square className="w-3 h-3" />
          </button>
          <button
            type="button"
            onClick={() => void runWindowAction('close')}
            aria-label="Close"
            title="Close"
            className="w-11 h-8 flex items-center justify-center text-[#A1A1AA] hover:text-white hover:bg-[#E81123] transition-colors"
          >
            <X className="w-4 h-4" />
          </button>
        </div>
      </div>
    </header>
  );
};
