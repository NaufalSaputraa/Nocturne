import React from 'react';
import { Pause, Play, RotateCcw, Trash2, X } from 'lucide-react';
import { useI18n } from '../../lib/i18n';
import type { DownloadQueueItem } from '../../types/nocturne';

export interface DownloadQueuePanelProps {
  items: DownloadQueueItem[];
  onPause: (videoId: string) => void;
  onResume: (videoId: string) => void;
  onRetry: (videoId: string) => void;
  onCancel: (videoId: string) => void;
  onClearFinished: () => void;
}

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  const kb = bytes / 1024;
  if (kb < 1024) return `${kb.toFixed(1)} KB`;
  return `${(kb / 1024).toFixed(1)} MB`;
}

export const DownloadQueuePanel: React.FC<DownloadQueuePanelProps> = ({
  items,
  onPause,
  onResume,
  onRetry,
  onCancel,
  onClearFinished,
}) => {
  const { t } = useI18n();

  if (items.length === 0) {
    return null;
  }

  const hasFinished = items.some(
    (item) => item.status === 'completed' || item.status === 'cancelled',
  );
  const activeCount = items.filter(
    (item) =>
      item.status === 'downloading' ||
      item.status === 'queued' ||
      item.status === 'paused',
  ).length;

  const statusLabel = (status: DownloadQueueItem['status']): string => {
    switch (status) {
      case 'queued':
        return t('downloads.status.queued');
      case 'downloading':
        return t('downloads.status.downloading');
      case 'paused':
        return t('downloads.status.paused');
      case 'completed':
        return t('downloads.status.completed');
      case 'failed':
        return t('downloads.status.failed');
      case 'cancelled':
        return t('downloads.status.cancelled');
      default:
        return status;
    }
  };

  return (
    <section
      aria-label={t('downloads.title')}
      className="mb-6 rounded-xl bg-[var(--bg-surface)] border border-[var(--border-subtle)] p-4"
    >
      <div className="flex items-center justify-between gap-3 mb-3">
        <div className="flex items-center gap-2">
          <h2 className="text-sm font-semibold text-[var(--text-primary)]">
            {t('downloads.title')}
          </h2>
          <span className="text-xs font-mono tabular-nums text-[var(--text-muted)]">
            {activeCount}/{items.length}
          </span>
        </div>
        {hasFinished && (
          <button
            type="button"
            onClick={onClearFinished}
            className="tactile-press inline-flex items-center gap-1.5 px-2.5 py-1 rounded-lg bg-[var(--bg-elevated)] hover:bg-[var(--bg-active-row)] text-xs font-medium text-[var(--text-secondary)] hover:text-[var(--text-primary)] transition-colors"
          >
            <Trash2 className="w-3.5 h-3.5" />
            <span>{t('downloads.clearFinished')}</span>
          </button>
        )}
      </div>

      <ul className="flex flex-col gap-2">
        {items.map((item) => {
          const pct =
            item.total_bytes && item.total_bytes > 0
              ? Math.min(100, Math.round((item.downloaded_bytes / item.total_bytes) * 100))
              : item.status === 'completed'
                ? 100
                : 0;

          return (
            <li
              key={item.video_id}
              className="rounded-lg bg-[var(--bg-canvas)] border border-[var(--border-subtle)] px-3 py-2.5 flex flex-col gap-2"
            >
              <div className="flex items-center justify-between gap-3">
                <div className="min-w-0 flex-1">
                  <p className="text-xs font-medium text-[var(--text-primary)] truncate">
                    {item.title}
                  </p>
                  <p className="text-[11px] text-[var(--text-muted)] truncate">
                    {item.artist}
                    {item.error ? ` — ${item.error}` : ''}
                  </p>
                </div>

                <div className="flex items-center gap-2 shrink-0">
                  <span className="text-[11px] font-mono tabular-nums text-[var(--text-secondary)]">
                    {item.total_bytes
                      ? `${formatBytes(item.downloaded_bytes)} / ${formatBytes(item.total_bytes)} (${pct}%)`
                      : formatBytes(item.downloaded_bytes)}
                  </span>
                  <span className="text-[11px] font-medium px-2 py-0.5 rounded-md bg-[var(--bg-elevated)] text-[var(--text-secondary)]">
                    {statusLabel(item.status)}
                  </span>

                  {item.status === 'downloading' && (
                    <button
                      type="button"
                      aria-label={`${t('downloads.pause')} ${item.title}`}
                      onClick={() => onPause(item.video_id)}
                      className="tactile-press p-1.5 rounded-md bg-[var(--bg-elevated)] hover:bg-[var(--bg-active-row)] text-[var(--text-primary)] transition-colors"
                    >
                      <Pause className="w-3.5 h-3.5" />
                    </button>
                  )}

                  {item.status === 'paused' && (
                    <button
                      type="button"
                      aria-label={`${t('downloads.resume')} ${item.title}`}
                      onClick={() => onResume(item.video_id)}
                      className="tactile-press p-1.5 rounded-md bg-[var(--accent-coral-fill)] text-white transition-colors"
                    >
                      <Play className="w-3.5 h-3.5" />
                    </button>
                  )}

                  {item.status === 'failed' && (
                    <button
                      type="button"
                      aria-label={`${t('downloads.retry')} ${item.title}`}
                      onClick={() => onRetry(item.video_id)}
                      className="tactile-press p-1.5 rounded-md bg-[var(--accent-coral-fill)] text-white transition-colors"
                    >
                      <RotateCcw className="w-3.5 h-3.5" />
                    </button>
                  )}

                  {(item.status === 'downloading' ||
                    item.status === 'paused' ||
                    item.status === 'queued' ||
                    item.status === 'failed') && (
                    <button
                      type="button"
                      aria-label={`${t('downloads.cancel')} ${item.title}`}
                      onClick={() => onCancel(item.video_id)}
                      className="tactile-press p-1.5 rounded-md bg-[var(--bg-elevated)] hover:bg-rose-500/20 text-[var(--text-secondary)] hover:text-rose-300 transition-colors"
                    >
                      <X className="w-3.5 h-3.5" />
                    </button>
                  )}
                </div>
              </div>

              {(item.status === 'downloading' || item.status === 'paused') && (
                <div className="w-full h-1 rounded-full bg-[var(--bg-elevated)] overflow-hidden">
                  <div
                    className="h-full bg-[var(--accent-coral)] transition-[width] duration-200"
                    style={{ width: `${pct}%` }}
                  />
                </div>
              )}
            </li>
          );
        })}
      </ul>
    </section>
  );
};
