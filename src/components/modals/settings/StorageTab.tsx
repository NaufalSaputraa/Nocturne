import React, { useRef, useState } from 'react';
import { useI18n } from '../../../lib/i18n';
import { isTauriRuntime, tauriApi } from '../../../lib/tauri';
import type { LocalBackupPayload, StorageStats } from '../../../types/nocturne';
import type { NocturneSettings } from '../SettingsModal';

interface StorageTabProps {
  draft: NocturneSettings;
  setDraft: React.Dispatch<React.SetStateAction<NocturneSettings>>;
  storageStats: StorageStats | null;
  setStorageStats: React.Dispatch<React.SetStateAction<StorageStats | null>>;
  cacheUsedGb: number;
  setCacheUsedGb: React.Dispatch<React.SetStateAction<number>>;
}

export const StorageTab: React.FC<StorageTabProps> = ({
  draft,
  setDraft,
  storageStats,
  setStorageStats,
  cacheUsedGb,
  setCacheUsedGb,
}) => {
  const { t } = useI18n();
  const [cacheNotice, setCacheNotice] = useState<string | null>(null);
  const [backupNotice, setBackupNotice] = useState<string | null>(null);
  const backupInputRef = useRef<HTMLInputElement | null>(null);

  const usagePct =
    draft.lruLimitGb > 0
      ? Math.min(100, Math.round((cacheUsedGb / draft.lruLimitGb) * 100))
      : 0;

  return (
    <>
      <div className="p-3.5 rounded-xl bg-[var(--bg-canvas)] border border-[var(--border-subtle)] flex flex-col gap-3">
        <div className="flex items-center justify-between">
          <span className="text-xs font-medium text-[var(--text-primary)]">{t('settings.storage.streamCache')}</span>
          <button
            type="button"
            onClick={async () => {
              if (isTauriRuntime()) {
                const freed = await tauriApi.clearLruCache().catch(() => null);
                const stats = await tauriApi.getStorageStats().catch(() => null);
                if (stats) {
                  setStorageStats(stats);
                  setCacheUsedGb(stats.cache_used_bytes / (1024 * 1024 * 1024));
                } else {
                  setCacheUsedGb(0);
                }
                const freedMb = freed ? (freed / (1024 * 1024)).toFixed(1) : '0.0';
                setCacheNotice(`Cleared ${freedMb} MB from stream cache.`);
              } else {
                setCacheUsedGb(0);
                setCacheNotice('Playback cache cleared.');
              }
            }}
            className="text-xs text-[var(--accent-coral-text)] hover:underline whitespace-nowrap"
          >
            {t('settings.storage.clearCache')}
          </button>
        </div>
        <input
          id="settings-lru-cache-path"
          name="lruCachePath"
          type="text"
          value={draft.lruCachePath}
          onChange={(e) => setDraft({ ...draft, lruCachePath: e.target.value })}
          aria-label="Stream cache folder path"
          className="bg-[var(--bg-surface)] border border-[var(--border-subtle)] rounded-lg px-3 py-1.5 text-xs font-mono text-[var(--text-secondary)] outline-none focus:border-[var(--accent-coral)]"
        />
        <div className="flex items-center justify-between text-xs">
          <span className="text-[var(--text-secondary)]">Cache Size Limit</span>
          <span className="font-mono tabular-nums text-[var(--text-primary)]">
            {draft.lruLimitGb.toFixed(1)} GB
          </span>
        </div>
        <input
          id="settings-lru-limit-gb"
          name="lruLimitGb"
          type="range"
          min={1}
          max={20}
          step={0.5}
          value={draft.lruLimitGb}
          onChange={(e) => setDraft({ ...draft, lruLimitGb: Number(e.target.value) })}
          aria-label="Cache Size Limit"
          className="w-full accent-[var(--accent-coral)] cursor-pointer"
        />
        <div className="flex items-center justify-between text-[11px] text-[var(--text-muted)] font-mono tabular-nums">
          <span>
            {cacheUsedGb.toFixed(2)} GB used of {draft.lruLimitGb.toFixed(1)} GB limit
            {storageStats ? ` (${storageStats.cache_file_count} files)` : ''}
          </span>
          <span>{usagePct}%</span>
        </div>
        <div className="w-full h-1.5 bg-[var(--bg-elevated)] rounded-full overflow-hidden">
          <div
            className="h-full bg-[var(--text-primary)] rounded-full transition-[width]"
            style={{ width: `${usagePct}%` }}
          />
        </div>
        {cacheNotice && <p className="text-[11px] text-emerald-400">{cacheNotice}</p>}
      </div>

      <div className="p-3.5 rounded-xl bg-[var(--bg-canvas)] border border-[var(--border-subtle)] flex items-center justify-between gap-3">
        <div>
          <p className="text-sm font-medium text-[var(--text-primary)]">{t('settings.storage.backupTitle')}</p>
          <p className="text-xs text-[var(--text-muted)] mt-0.5">
            {backupNotice ?? t('settings.storage.backupDesc')}
          </p>
        </div>
        <div className="flex items-center gap-2 shrink-0">
          <button
            type="button"
            onClick={async () => {
              if (!isTauriRuntime()) {
                setBackupNotice('Backup export is available in desktop mode.');
                return;
              }
              try {
                const payload = await tauriApi.exportLocalBackup();
                if (!payload) {
                  setBackupNotice('Backup export is unavailable.');
                  return;
                }
                const blob = new Blob([JSON.stringify(payload, null, 2)], {
                  type: 'application/json',
                });
                const url = URL.createObjectURL(blob);
                const a = document.createElement('a');
                a.href = url;
                a.download = `nocturne-backup-${new Date().toISOString().slice(0, 10)}.json`;
                a.click();
                URL.revokeObjectURL(url);
                setBackupNotice(
                  `Exported ${payload.playlists.length} playlists & ${payload.likedSongs.length} liked songs.`,
                );
              } catch (err) {
                setBackupNotice(`Export failed: ${String(err)}`);
              }
            }}
            className="tactile-press px-3 py-1.5 rounded-lg bg-[var(--bg-elevated)] hover:bg-[var(--bg-active-row)] text-xs font-medium text-[var(--text-primary)] whitespace-nowrap"
          >
            {t('settings.storage.exportJson')}
          </button>
          <button
            type="button"
            onClick={() => backupInputRef.current?.click()}
            className="tactile-press px-3 py-1.5 rounded-lg bg-[var(--bg-elevated)] hover:bg-[var(--bg-active-row)] text-xs font-medium text-[var(--text-primary)] whitespace-nowrap"
          >
            {t('settings.storage.importJson')}
          </button>
          <input
            ref={backupInputRef}
            type="file"
            accept="application/json,.json"
            className="hidden"
            aria-label="Import Local Backup JSON"
            onChange={async (e) => {
              const file = e.target.files?.[0];
              e.target.value = '';
              if (!file) return;
              try {
                const parsed = JSON.parse(await file.text()) as LocalBackupPayload;
                if (isTauriRuntime()) {
                  const count = await tauriApi.importLocalBackup(parsed);
                  setBackupNotice(`Imported ${count} library entries successfully.`);
                } else {
                  setBackupNotice('Backup validated (desktop mode required to persist).');
                }
              } catch (err) {
                setBackupNotice(`Import failed: ${String(err)}`);
              }
            }}
          />
        </div>
      </div>

      <div className="p-3.5 rounded-xl bg-[var(--bg-canvas)] border border-[var(--border-subtle)] flex flex-col gap-2">
        <span className="text-xs font-medium text-[var(--text-primary)]">Offline Downloads Folder</span>
        <input
          id="settings-offline-downloads-path"
          name="offlineDownloadsPath"
          type="text"
          value={draft.offlineDownloadsPath}
          onChange={(e) => setDraft({ ...draft, offlineDownloadsPath: e.target.value })}
          aria-label="Offline downloads folder path"
          className="bg-[var(--bg-surface)] border border-[var(--border-subtle)] rounded-lg px-3 py-1.5 text-xs font-mono text-[var(--text-secondary)] outline-none focus:border-[var(--accent-coral)]"
        />
        <p className="text-[11px] text-[var(--text-muted)]">
          Explicitly downloaded tracks stay saved even when the stream cache rotates.
        </p>
      </div>
    </>
  );
};
