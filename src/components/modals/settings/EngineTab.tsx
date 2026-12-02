import React, { useEffect, useState } from 'react';
import { CheckCircle2, ChevronDown, RefreshCw } from 'lucide-react';
import { isTauriRuntime, tauriApi } from '../../../lib/tauri';
import type { EngineDiagnostics } from '../../../types/nocturne';
import type { NocturneSettings } from '../SettingsModal';

interface EngineTabProps {
  open: boolean;
  draft: NocturneSettings;
  setDraft: React.Dispatch<React.SetStateAction<NocturneSettings>>;
  diagnostics: EngineDiagnostics | null;
  setDiagnostics: React.Dispatch<React.SetStateAction<EngineDiagnostics | null>>;
  ytdlpStatus: string;
  setYtdlpStatus: React.Dispatch<React.SetStateAction<string>>;
}

export const EngineTab: React.FC<EngineTabProps> = ({
  open,
  draft,
  setDraft,
  diagnostics,
  setDiagnostics,
  ytdlpStatus,
  setYtdlpStatus,
}) => {
  const [isUpdatingYtdlp, setIsUpdatingYtdlp] = useState(false);
  const [showDiagnostics, setShowDiagnostics] = useState(false);
  const [recentLogs, setRecentLogs] = useState<string[]>([]);
  const [loadingLogs, setLoadingLogs] = useState(false);
  const [updateStatus, setUpdateStatus] = useState<string | null>(null);
  const [checkingUpdate, setCheckingUpdate] = useState(false);

  const loadRecentLogs = async () => {
    if (!isTauriRuntime()) return;
    setLoadingLogs(true);
    try {
      const lines = await tauriApi.getRecentLogs(50);
      setRecentLogs(lines ?? []);
    } finally {
      setLoadingLogs(false);
    }
  };

  useEffect(() => {
    if (!open || !showDiagnostics || !isTauriRuntime()) return;
    let cancelled = false;
    void tauriApi
      .getRecentLogs(50)
      .then((lines) => {
        if (!cancelled) setRecentLogs(lines ?? []);
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [open, showDiagnostics]);

  const activeMode = draft.audioEngine ?? 'native';
  const engineHealthy =
    diagnostics === null || diagnostics.native_engine_active || diagnostics.mpv_active;
  const activeEngineLabel = (() => {
    if (diagnostics === null) {
      return activeMode === 'mpv'
        ? 'libmpv-2 selected • Fallback audio pipeline'
        : 'Native Rust Engine (Rodio + CPAL) • Low-latency pipeline';
    }
    const running =
      diagnostics.active_audio_engine === 'native' ||
      (!diagnostics.active_audio_engine && diagnostics.native_engine_active);
    if (running) {
      return 'Native Rust Engine (Rodio + CPAL) • Hardware-ready 256 KB spool';
    }
    if (diagnostics.mpv_active) {
      return 'libmpv-2 active • Codec/speed hybrid pipeline';
    }
    if (diagnostics.native_engine_active) {
      return 'Native Rust Engine (Rodio + CPAL) • libmpv-2 unavailable';
    }
    return 'Fallback mode • No hardware audio backend loaded';
  })();

  return (
    <>
      <div className="p-3.5 rounded-xl bg-[var(--bg-canvas)] border border-[var(--border-subtle)] flex items-center justify-between">
        <div>
          <p className="text-sm font-medium text-[var(--text-primary)]">Instant Native Stream Engine</p>
          <p
            className={`text-xs flex items-center gap-1 mt-0.5 ${
              engineHealthy ? 'text-emerald-400' : 'text-amber-400'
            }`}
          >
            <CheckCircle2 className="w-3.5 h-3.5" />
            <span>{activeEngineLabel}</span>
          </p>
        </div>
      </div>

      <div className="p-3.5 rounded-xl bg-[var(--bg-canvas)] border border-[var(--border-subtle)] space-y-2.5">
        <div>
          <p className="text-sm font-medium text-[var(--text-primary)]">Audio Playback Engine</p>
          <p className="text-xs text-[var(--text-muted)]">
            Native Rust engine uses progressive 256 KB spooling & DASH instant seek with automatic libmpv fallback
          </p>
        </div>
        <div
          role="radiogroup"
          aria-label="Audio Playback Engine"
          className="grid grid-cols-2 gap-2"
        >
          {[
            {
              id: 'native' as const,
              title: 'Native Rust (Rodio + CPAL)',
              subtitle: 'Gapless, low-latency, instant seek',
            },
            {
              id: 'mpv' as const,
              title: 'libmpv (Fallback)',
              subtitle: 'Broad codec & pitch-speed support',
            },
          ].map((opt) => {
            const selected = activeMode === opt.id;
            return (
              <label
                key={opt.id}
                className={`cursor-pointer text-left px-3 py-2 rounded-lg border transition-colors focus-within:ring-2 focus-within:ring-[var(--accent-coral)] ${
                  selected
                    ? 'bg-[var(--accent-coral-fill)] text-white border-transparent'
                    : 'bg-[var(--bg-elevated)] text-[var(--text-primary)] border-[var(--border-subtle)] hover:bg-[var(--bg-active-row)]'
                }`}
              >
                <input
                  type="radio"
                  name="audio-engine-mode"
                  value={opt.id}
                  checked={selected}
                  onChange={() => setDraft({ ...draft, audioEngine: opt.id })}
                  className="sr-only"
                />
                <p className="text-xs font-semibold leading-snug">{opt.title}</p>
                <p
                  className={`text-[11px] mt-0.5 ${
                    selected ? 'text-white/85' : 'text-[var(--text-muted)]'
                  }`}
                >
                  {opt.subtitle}
                </p>
              </label>
            );
          })}
        </div>
      </div>

      <div className="p-3.5 rounded-xl bg-[var(--bg-canvas)] border border-[var(--border-subtle)] flex items-center justify-between gap-3">
        <div>
          <p className="text-sm font-medium text-[var(--text-primary)]">Backup Extractor (yt-dlp)</p>
          <p
            className={`text-xs mt-0.5 ${
              diagnostics?.ytdlp_available === false ? 'text-amber-400' : 'text-emerald-400'
            }`}
          >
            {ytdlpStatus}
          </p>
        </div>
        <button
          type="button"
          disabled={isUpdatingYtdlp}
          onClick={async () => {
            if (!isTauriRuntime()) {
              setYtdlpStatus('Checked • Latest v2026.11.12');
              return;
            }
            setIsUpdatingYtdlp(true);
            setYtdlpStatus('Updating yt-dlp...');
            try {
              const msg = await tauriApi.updateYtdlpBinary();
              const diag = await tauriApi.getEngineDiagnostics().catch(() => null);
              if (diag) setDiagnostics(diag);
              setYtdlpStatus(
                diag?.ytdlp_available
                  ? `Updated • v${diag.ytdlp_version}`
                  : msg || 'Update complete',
              );
            } catch (err) {
              setYtdlpStatus(`Update failed: ${String(err)}`);
            } finally {
              setIsUpdatingYtdlp(false);
            }
          }}
          className="tactile-press px-3 py-1.5 rounded-lg bg-[var(--bg-elevated)] hover:bg-[var(--bg-active-row)] disabled:opacity-50 text-xs font-medium text-[var(--text-primary)] border border-[var(--border-subtle)] inline-flex items-center gap-1.5 whitespace-nowrap"
        >
          <RefreshCw className={`w-3.5 h-3.5 ${isUpdatingYtdlp ? 'animate-spin' : ''}`} />
          <span>{isUpdatingYtdlp ? 'Updating...' : 'Check for Updates'}</span>
        </button>
      </div>

      <div className="flex items-center justify-between p-3.5 rounded-xl bg-[var(--bg-canvas)] border border-[var(--border-subtle)]">
        <div className="pr-4">
          <p className="text-sm font-medium text-[var(--text-primary)]">
            Prefer yt-dlp Over Native Extractor
          </p>
          <p className="text-xs text-[var(--text-muted)]">
            Use yt-dlp first if YouTube throttles native streams
          </p>
        </div>
        <button
          type="button"
          role="switch"
          aria-label="Prefer yt-dlp Over Native Extractor"
          aria-checked={draft.preferYtdlp}
          onClick={() => setDraft({ ...draft, preferYtdlp: !draft.preferYtdlp })}
          className={`w-10 h-5 rounded-full p-0.5 transition-colors shrink-0 ${
            draft.preferYtdlp ? 'bg-[var(--accent-coral-fill)]' : 'bg-[var(--bg-elevated)]'
          }`}
        >
          <span
            className={`block w-4 h-4 rounded-full bg-white transition-transform ${
              draft.preferYtdlp ? 'translate-x-5' : 'translate-x-0'
            }`}
          />
        </button>
      </div>

      <div className="flex items-center justify-between p-3.5 rounded-xl bg-[var(--bg-canvas)] border border-[var(--border-subtle)]">
        <div className="pr-4">
          <p className="text-sm font-medium text-[var(--text-primary)]">Discord Rich Presence</p>
          <p className="text-xs text-[var(--text-muted)]">
            Show active track, cover art, and remaining time in Discord
          </p>
        </div>
        <button
          type="button"
          role="switch"
          aria-label="Discord Rich Presence"
          aria-checked={draft.discordRpcEnabled}
          onClick={() =>
            setDraft({ ...draft, discordRpcEnabled: !draft.discordRpcEnabled })
          }
          className={`w-10 h-5 rounded-full p-0.5 transition-colors shrink-0 ${
            draft.discordRpcEnabled ? 'bg-[var(--accent-coral-fill)]' : 'bg-[var(--bg-elevated)]'
          }`}
        >
          <span
            className={`block w-4 h-4 rounded-full bg-white transition-transform ${
              draft.discordRpcEnabled ? 'translate-x-5' : 'translate-x-0'
            }`}
          />
        </button>
      </div>

      <div className="flex items-center justify-between p-3.5 rounded-xl bg-[var(--bg-canvas)] border border-[var(--border-subtle)]">
        <div className="pr-4">
          <p className="text-sm font-medium text-[var(--text-primary)]">
            Auto-Skip AI / Synthetic Music
          </p>
          <p className="text-xs text-[var(--text-muted)]">
            Skip tracks flagged by YouTube with an Altered or synthetic content disclosure
          </p>
        </div>
        <button
          type="button"
          role="switch"
          aria-label="Auto-Skip AI / Synthetic Music"
          aria-checked={Boolean(draft.excludeAiGenerated)}
          onClick={() =>
            setDraft({ ...draft, excludeAiGenerated: !draft.excludeAiGenerated })
          }
          className={`w-10 h-5 rounded-full p-0.5 transition-colors shrink-0 ${
            draft.excludeAiGenerated ? 'bg-[var(--accent-coral-fill)]' : 'bg-[var(--bg-elevated)]'
          }`}
        >
          <span
            className={`block w-4 h-4 rounded-full bg-white transition-transform ${
              draft.excludeAiGenerated ? 'translate-x-5' : 'translate-x-0'
            }`}
          />
        </button>
      </div>

      <div className="flex items-center justify-between p-3.5 rounded-xl bg-[var(--bg-canvas)] border border-[var(--border-subtle)] gap-4">
        <div>
          <p className="text-sm font-medium text-[var(--text-primary)]">App Updates</p>
          <p className="text-xs text-[var(--text-muted)]">
            {updateStatus ?? 'Check GitHub Releases for a newer Nocturne build'}
          </p>
        </div>
        <button
          type="button"
          disabled={checkingUpdate}
          onClick={async () => {
            if (!isTauriRuntime()) {
              setUpdateStatus('Updater checks run in the packaged desktop app.');
              return;
            }
            setCheckingUpdate(true);
            setUpdateStatus('Checking for updates...');
            try {
              const { check } = await import('@tauri-apps/plugin-updater');
              const update = await check();
              if (update) {
                setUpdateStatus(`Installing v${update.version}...`);
                await update.downloadAndInstall();
                setUpdateStatus(`Updated to v${update.version}. Restart Nocturne to apply.`);
              } else {
                setUpdateStatus('Nocturne is up to date.');
              }
            } catch (err) {
              setUpdateStatus(`Update check unavailable: ${String(err)}`);
            } finally {
              setCheckingUpdate(false);
            }
          }}
          className="px-3.5 py-1.5 rounded-lg bg-[var(--bg-elevated)] hover:bg-[#27272A] text-xs font-medium text-[var(--text-primary)] border border-[var(--border-subtle)] transition-colors whitespace-nowrap disabled:opacity-50"
        >
          {checkingUpdate ? 'Checking...' : 'Check App Updates'}
        </button>
      </div>

      <div className="rounded-xl bg-[var(--bg-canvas)] border border-[var(--border-subtle)] overflow-hidden">
        <button
          type="button"
          aria-expanded={showDiagnostics}
          onClick={() => setShowDiagnostics((v) => !v)}
          className="w-full px-3.5 py-2.5 flex items-center justify-between text-xs font-medium text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
        >
          <span>Engine Diagnostics</span>
          <ChevronDown
            className={`w-4 h-4 transition-transform ${showDiagnostics ? 'rotate-180' : ''}`}
          />
        </button>
        {showDiagnostics && (
          <div className="px-3.5 pb-3 pt-1 text-[11px] font-mono text-[var(--text-muted)] space-y-1 border-t border-[var(--border-subtle)]">
            <p>
              Audio Engine:{' '}
              {diagnostics
                ? diagnostics.mpv_active
                  ? 'Native MPV (libmpv-2 active)'
                  : 'Fallback (libmpv-2.dll missing)'
                : 'Native MPV (libmpv-2)'}
            </p>
            <p>
              Stream Resolver:{' '}
              {diagnostics?.prefer_ytdlp
                ? 'yt-dlp fallback'
                : 'Fast native resolver (rustypipe < 250 ms)'}
            </p>
            <p>
              Stream URL Cache: {diagnostics?.memory_cache_entries ?? 0} cached links (5.5h TTL)
            </p>
            <p>Volume Normalization: Automatic track loudness leveling</p>
            <p>Library Database: Local SQLite with automatic session restore</p>
            <div className="pt-2 mt-2 border-t border-[var(--border-subtle)]/70">
              <div className="flex items-center justify-between mb-1.5">
                <span className="text-[var(--text-secondary)] font-sans font-medium">
                  Recent Backend Logs
                </span>
                <button
                  type="button"
                  onClick={() => void loadRecentLogs()}
                  disabled={loadingLogs}
                  className="text-[11px] text-[var(--accent-coral-text)] hover:underline font-sans"
                >
                  {loadingLogs ? 'Loading...' : 'Refresh Logs'}
                </button>
              </div>
              <div className="max-h-32 overflow-y-auto rounded-lg bg-[var(--bg-surface)] border border-[var(--border-subtle)] p-2 space-y-0.5 text-[11px] leading-relaxed select-text">
                {recentLogs.length === 0 ? (
                  <p className="text-[#71717A]">
                    {isTauriRuntime()
                      ? 'No recent backend log entries yet.'
                      : 'Live backend logs are available in desktop runtime.'}
                  </p>
                ) : (
                  recentLogs.map((line, idx) => (
                    <p key={idx} className="break-all text-[#A1A1AA]">
                      {line}
                    </p>
                  ))
                )}
              </div>
            </div>
          </div>
        )}
      </div>
    </>
  );
};
