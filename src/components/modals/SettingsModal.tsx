import React, { useEffect, useRef, useState } from 'react';
import { Folder, Palette, SlidersHorizontal, Terminal, User, X } from 'lucide-react';
import { useI18n } from '../../lib/i18n';
import type { ThemePresetId } from '../../lib/colorExtract';
import { isTauriRuntime, tauriApi } from '../../lib/tauri';
import { DEFAULT_EQ_GAINS, useNocturneStore } from '../../store/useNocturneStore';
import type {
  AudioDeviceInfo,
  EngineDiagnostics,
  StorageStats,
  YtmAccountStatus,
} from '../../types/nocturne';
import { AccountTab } from './settings/AccountTab';
import { AppearanceTab } from './settings/AppearanceTab';
import { AudioTab } from './settings/AudioTab';
import { EngineTab } from './settings/EngineTab';
import { StorageTab } from './settings/StorageTab';

export type SettingsTab = 'audio' | 'appearance' | 'storage' | 'engine' | 'account';

export interface NocturneSettings {
  audioQuality: string;
  normalizeVolume: boolean;
  crossfadeSec: number;
  lruCachePath: string;
  lruLimitGb: number;
  offlineDownloadsPath: string;
  discordRpcEnabled: boolean;
  preferYtdlp: boolean;
  closeToTray: boolean;
  ytmConnected: boolean;
  playbackSpeed?: number;
  eqGains?: number[];
  audioEngine?: 'native' | 'mpv';
  audioDevice?: string;
  adaptiveAccent?: boolean;
  themePreset?: ThemePresetId;
  ambientBackdrop?: boolean;
  dynamicGlass?: boolean;
  excludeAiGenerated?: boolean;
  sponsorBlockAutoSkip?: boolean;
  scrobbleConfig?: import('../../types/nocturne').ScrobbleConfig;
  layoutDensity?: 'comfortable' | 'compact';
  language?: 'en' | 'id';
}

export interface SettingsModalProps {
  open: boolean;
  initialTab?: SettingsTab;
  settings: NocturneSettings;
  onClose: () => void;
  onSave: (next: NocturneSettings) => void;
  onYtmStatusChanged?: (connected: boolean) => void;
  onYtmAccountChanged?: () => void;
}

export const SettingsModal: React.FC<SettingsModalProps> = ({
  open,
  initialTab = 'audio',
  settings,
  onClose,
  onSave,
  onYtmStatusChanged,
  onYtmAccountChanged,
}) => {
  const { t } = useI18n();
  const [tab, setTab] = useState<SettingsTab>(initialTab);
  const [draft, setDraft] = useState<NocturneSettings>(settings);
  const storePlaybackSpeed = useNocturneStore((s) => s.playbackSpeed);
  const storeEqGains = useNocturneStore((s) => s.eqGains);
  const setStorePlaybackSpeed = useNocturneStore((s) => s.setPlaybackSpeed);
  const setStoreEqGains = useNocturneStore((s) => s.setEqGains);
  const playbackSpeed = draft.playbackSpeed ?? storePlaybackSpeed ?? 1.0;
  const eqGains =
    draft.eqGains && draft.eqGains.length === 10
      ? draft.eqGains
      : storeEqGains.length === 10
        ? storeEqGains
        : DEFAULT_EQ_GAINS;

  const [storageStats, setStorageStats] = useState<StorageStats | null>(null);
  const [cacheUsedGb, setCacheUsedGb] = useState(0);
  const [ytdlpStatus, setYtdlpStatus] = useState('Checking yt-dlp...');
  const [diagnostics, setDiagnostics] = useState<EngineDiagnostics | null>(null);
  const [ytmStatus, setYtmStatus] = useState<YtmAccountStatus | null>(null);
  const [confirmDiscard, setConfirmDiscard] = useState(false);
  const [audioDevices, setAudioDevices] = useState<AudioDeviceInfo[]>([
    { name: 'auto', description: 'Default System Output (Auto)' },
  ]);
  const dialogRef = useRef<HTMLDivElement>(null);

  const isDirty = JSON.stringify(draft) !== JSON.stringify(settings);

  const requestClose = () => {
    if (isDirty) {
      setConfirmDiscard(true);
    } else {
      onClose();
    }
  };

  const [prevSync, setPrevSync] = useState({ open, settings, initialTab });
  if (
    prevSync.open !== open ||
    prevSync.settings !== settings ||
    prevSync.initialTab !== initialTab
  ) {
    setPrevSync({ open, settings, initialTab });
    setDraft(settings);
    setConfirmDiscard(false);
    if (open) setTab(initialTab);
  }

  useEffect(() => {
    if (!open || !isTauriRuntime()) return;
    let cancelled = false;
    void (async () => {
      const [stats, diag, ytm, devices] = await Promise.all([
        tauriApi.getStorageStats().catch(() => null),
        tauriApi.getEngineDiagnostics().catch(() => null),
        tauriApi.getYtmAccountStatus().catch(() => null),
        tauriApi.listAudioDevices().catch(() => null),
      ]);
      if (cancelled) return;
      if (devices && devices.length > 0) setAudioDevices(devices);
      if (stats) {
        setStorageStats(stats);
        setCacheUsedGb(stats.cache_used_bytes / (1024 * 1024 * 1024));
      }
      if (diag) {
        setDiagnostics(diag);
        setYtdlpStatus(
          diag.ytdlp_available
            ? `Ready • v${diag.ytdlp_version}`
            : 'yt-dlp binary not found',
        );
      }
      if (ytm) {
        setYtmStatus(ytm);
        setDraft((prev) => ({ ...prev, ytmConnected: ytm.connected }));
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [open]);

  useEffect(() => {
    if (!open) return;
    const prevFocused = document.activeElement as HTMLElement | null;
    const dialog = dialogRef.current;
    const focusables = dialog?.querySelectorAll<HTMLElement>(
      'button:not([disabled]), input:not([disabled]), [tabindex]:not([tabindex="-1"])',
    );
    focusables?.[0]?.focus();

    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        if (isDirty) setConfirmDiscard(true);
        else onClose();
        return;
      }
      if (e.key === 'Tab' && dialog) {
        const list = Array.from(
          dialog.querySelectorAll<HTMLElement>(
            'button:not([disabled]), input:not([disabled]), [tabindex]:not([tabindex="-1"])',
          ),
        );
        if (list.length === 0) return;
        const first = list[0];
        const last = list[list.length - 1];
        if (e.shiftKey && document.activeElement === first) {
          e.preventDefault();
          last.focus();
        } else if (!e.shiftKey && document.activeElement === last) {
          e.preventDefault();
          first.focus();
        }
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => {
      window.removeEventListener('keydown', onKeyDown);
      prevFocused?.focus?.();
    };
  }, [open, isDirty, onClose]);

  if (!open) return null;

  const navBtn = (id: SettingsTab, label: string, Icon: React.ElementType) => (
    <button
      key={id}
      type="button"
      onClick={() => setTab(id)}
      className={`w-full text-left px-3 py-2 rounded-lg text-xs flex items-center gap-2.5 transition-colors whitespace-nowrap ${
        tab === id
          ? 'bg-[#222226] text-[#FAFAFA] font-semibold'
          : 'text-[#A1A1AA] hover:text-[#FAFAFA] hover:bg-[#222226]/60'
      }`}
    >
      <Icon
        className={`w-4 h-4 shrink-0 ${
          tab === id ? 'text-[var(--accent-coral)]' : 'text-[#8E8E98]'
        }`}
      />
      <span>{label}</span>
    </button>
  );

  return (
    <dialog
      open
      aria-modal="true"
      aria-label="Nocturne Settings"
      className="fixed inset-0 z-50 m-0 h-screen w-screen max-h-none max-w-none border-0 bg-transparent p-4 flex items-center justify-center"
    >
      <button
        type="button"
        aria-label="Close settings"
        tabIndex={-1}
        onClick={requestClose}
        className="fixed inset-0 bg-black/75 cursor-default"
      />
      <div
        ref={dialogRef}
        className="relative z-10 w-[704px] max-w-full h-[584px] max-h-[85vh] bg-[var(--bg-surface)] border border-[var(--border-subtle)] rounded-2xl flex overflow-hidden select-none"
      >
        <aside className="w-48 shrink-0 bg-[var(--bg-panel)] border-r border-[var(--border-subtle)] p-4 flex flex-col justify-between">
          <div className="flex flex-col gap-5">
            <div className="flex items-center gap-2 px-1">
              <SlidersHorizontal className="w-4 h-4 text-[var(--accent-coral-text)]" />
              <h2 className="text-sm font-semibold text-[var(--text-primary)] tracking-tight">
                {t('settings.title')}
              </h2>
            </div>

            <nav className="flex flex-col gap-1">
              {navBtn('audio', t('settings.tab.audio'), SlidersHorizontal)}
              {navBtn('appearance', t('settings.tab.appearance'), Palette)}
              {navBtn('storage', t('settings.tab.storage'), Folder)}
              {navBtn('engine', t('settings.tab.engine'), Terminal)}
              {navBtn('account', t('settings.tab.account'), User)}
            </nav>
          </div>

          <div className="flex flex-col gap-1 text-[11px] text-[var(--text-muted)] px-1">
            <div className="flex items-center gap-1.5">
              <span className="w-1.5 h-1.5 rounded-full bg-emerald-400" />
              <span className="font-medium text-[var(--text-secondary)]">Nocturne Client</span>
            </div>
            <span>v1.0.0 • Windows x64</span>
          </div>
        </aside>

        <section className="flex-1 p-6 flex flex-col justify-between overflow-hidden bg-[var(--bg-surface)]">
          <div className="flex items-center justify-between pb-4 border-b border-[var(--border-subtle)] shrink-0">
            <div>
              <h3 className="text-base font-semibold text-[var(--text-primary)]">
                {tab === 'audio' && 'Audio & Playback'}
                {tab === 'appearance' && 'Appearance & Theme'}
                {tab === 'storage' && 'Storage, Cache & Offline'}
                {tab === 'engine' && 'Playback Engine & Discord'}
                {tab === 'account' && 'YouTube Music & Shortcuts'}
              </h3>
              <p className="text-xs text-[var(--text-muted)]">
                Configure audio, themes, caching, account sync, and shortcuts
              </p>
            </div>
            <button
              type="button"
              onClick={requestClose}
              aria-label="Close Settings"
              className="w-8 h-8 rounded-full flex items-center justify-center text-[var(--text-muted)] hover:text-[var(--text-primary)] hover:bg-[var(--bg-elevated)] transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent-coral-text)]"
            >
              <X className="w-4 h-4" />
            </button>
          </div>

          <div className="flex-1 overflow-y-auto py-4 pr-1 space-y-4">
            {tab === 'audio' && (
              <AudioTab
                draft={draft}
                setDraft={setDraft}
                audioDevices={audioDevices}
                playbackSpeed={playbackSpeed}
                eqGains={eqGains}
                onSpeedChange={(spd) => {
                  setStorePlaybackSpeed(spd);
                  setDraft((prev) => ({ ...prev, playbackSpeed: spd }));
                  void tauriApi.setPlaybackSpeed(spd);
                }}
                onEqChange={(gains) => {
                  setStoreEqGains(gains);
                  setDraft((prev) => ({ ...prev, eqGains: [...gains] }));
                  void tauriApi.setEqualizer(gains);
                }}
              />
            )}

            {tab === 'appearance' && <AppearanceTab draft={draft} setDraft={setDraft} />}

            {tab === 'storage' && (
              <StorageTab
                draft={draft}
                setDraft={setDraft}
                storageStats={storageStats}
                setStorageStats={setStorageStats}
                cacheUsedGb={cacheUsedGb}
                setCacheUsedGb={setCacheUsedGb}
              />
            )}

            {tab === 'engine' && (
              <EngineTab
                open={open}
                draft={draft}
                setDraft={setDraft}
                diagnostics={diagnostics}
                setDiagnostics={setDiagnostics}
                ytdlpStatus={ytdlpStatus}
                setYtdlpStatus={setYtdlpStatus}
              />
            )}

            {tab === 'account' && (
              <AccountTab
                draft={draft}
                setDraft={setDraft}
                ytmStatus={ytmStatus}
                setYtmStatus={setYtmStatus}
                onYtmStatusChanged={onYtmStatusChanged}
                onYtmAccountChanged={onYtmAccountChanged}
              />
            )}
          </div>

          <div className="pt-4 border-t border-[var(--border-subtle)] flex items-center justify-between gap-2.5 shrink-0">
            <div className="text-xs">
              {confirmDiscard && (
                <span className="text-[var(--accent-coral-text)] font-medium">
                  Unsaved changes — discard them?
                </span>
              )}
            </div>
            <div className="flex items-center gap-2.5">
              {confirmDiscard ? (
                <>
                  <button
                    type="button"
                    onClick={() => setConfirmDiscard(false)}
                    className="tactile-press px-3.5 py-1.5 rounded-lg bg-[var(--bg-elevated)] hover:bg-[var(--bg-active-row)] text-[var(--text-primary)] text-xs font-medium transition-colors whitespace-nowrap"
                  >
                    Keep Editing
                  </button>
                  <button
                    type="button"
                    onClick={() => {
                      const prevSpeed = settings.playbackSpeed ?? 1.0;
                      const prevEq = settings.eqGains ?? Array<number>(10).fill(0);
                      setStorePlaybackSpeed(prevSpeed);
                      setStoreEqGains(prevEq);
                      void tauriApi.setPlaybackSpeed(prevSpeed);
                      void tauriApi.setEqualizer(prevEq);
                      setConfirmDiscard(false);
                      onClose();
                    }}
                    className="tactile-press px-3.5 py-1.5 rounded-lg bg-[var(--accent-coral-fill)] hover:opacity-90 text-white text-xs font-semibold transition-all whitespace-nowrap"
                  >
                    Discard
                  </button>
                </>
              ) : (
                <>
                  <button
                    type="button"
                    onClick={requestClose}
                    className="tactile-press px-4 py-1.5 rounded-lg bg-[var(--bg-elevated)] hover:bg-[var(--bg-active-row)] text-[var(--text-primary)] text-xs font-medium transition-colors whitespace-nowrap"
                  >
                    {t('settings.cancel')}
                  </button>
                  <button
                    type="button"
                    onClick={() => {
                      onSave(draft);
                      onClose();
                    }}
                    className="tactile-press px-4 py-1.5 rounded-lg bg-white hover:bg-[#E4E4E7] text-black text-xs font-semibold transition-colors whitespace-nowrap"
                  >
                    {t('settings.save')}
                  </button>
                </>
              )}
            </div>
          </div>
        </section>
      </div>
    </dialog>
  );
};
