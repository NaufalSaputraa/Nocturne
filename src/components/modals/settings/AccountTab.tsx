import React, { useState } from 'react';
import { Eye, EyeOff, HelpCircle, Lock } from 'lucide-react';
import { useI18n } from '../../../lib/i18n';
import { isTauriRuntime, tauriApi } from '../../../lib/tauri';
import type { YtmAccountStatus } from '../../../types/nocturne';
import type { NocturneSettings } from '../SettingsModal';

interface AccountTabProps {
  draft: NocturneSettings;
  setDraft: React.Dispatch<React.SetStateAction<NocturneSettings>>;
  ytmStatus: YtmAccountStatus | null;
  setYtmStatus: React.Dispatch<React.SetStateAction<YtmAccountStatus | null>>;
  onYtmStatusChanged?: (connected: boolean) => void;
  onYtmAccountChanged?: () => void;
}

export const AccountTab: React.FC<AccountTabProps> = ({
  draft,
  setDraft,
  ytmStatus,
  setYtmStatus,
  onYtmStatusChanged,
  onYtmAccountChanged,
}) => {
  const { t } = useI18n();
  const [ytmCookieInput, setYtmCookieInput] = useState('');
  const [showCookie, setShowCookie] = useState(false);
  const [ytmBusy, setYtmBusy] = useState(false);
  const [ytmNotice, setYtmNotice] = useState<{
    kind: 'error' | 'success' | 'info';
    text: string;
  } | null>(null);

  return (
    <>
      <div className="p-4 rounded-xl bg-[#121212] border border-[#27272A] flex flex-col gap-3">
        <div className="flex items-center justify-between gap-4">
          <div>
            <p className="text-sm font-medium text-[#FAFAFA]">YouTube Music Account</p>
            <p className="text-xs text-[#8E8E98] mt-0.5">
              {draft.ytmConnected
                ? `Connected — Likes & playlists sync with YTM${
                    ytmStatus && ytmStatus.pending_sync_count > 0
                      ? ` (${ytmStatus.pending_sync_count} pending)`
                      : ''
                  }.`
                : 'Local-only mode. Sign in automatically via popup browser or paste your Cookie header.'}
            </p>
          </div>
          <div className="flex items-center gap-2 shrink-0">
            {draft.ytmConnected && (
              <>
                {isTauriRuntime() && (
                  <button
                    type="button"
                    disabled={ytmBusy}
                    onClick={async () => {
                      setYtmBusy(true);
                      setYtmNotice(null);
                      try {
                        await tauriApi.reconcileYtmSync();
                        const st = await tauriApi.getYtmAccountStatus().catch(() => null);
                        if (st) setYtmStatus(st);
                        onYtmAccountChanged?.();
                        setYtmNotice({
                          kind: 'success',
                          text: 'YouTube Music library synced.',
                        });
                      } catch (err) {
                        setYtmNotice({
                          kind: 'error',
                          text: `Sync failed: ${String(err)}`,
                        });
                      } finally {
                        setYtmBusy(false);
                      }
                    }}
                    className="px-3 py-1.5 rounded-full bg-[#222226] hover:bg-[#27272A] text-xs font-medium text-[#FAFAFA] whitespace-nowrap"
                  >
                    {ytmBusy ? 'Syncing...' : 'Sync Now'}
                  </button>
                )}
                <button
                  type="button"
                  disabled={ytmBusy}
                  onClick={async () => {
                    if (isTauriRuntime()) {
                      setYtmBusy(true);
                      try {
                        await tauriApi.disconnectYtmAccount();
                        setYtmNotice({
                          kind: 'info',
                          text: 'Disconnected. Local library preserved.',
                        });
                      } catch (err) {
                        setYtmNotice({
                          kind: 'error',
                          text: `Disconnect failed: ${String(err)}`,
                        });
                        setYtmBusy(false);
                        return;
                      } finally {
                        setYtmBusy(false);
                      }
                    }
                    setDraft({ ...draft, ytmConnected: false });
                    onYtmStatusChanged?.(false);
                  }}
                  className="px-3.5 py-1.5 rounded-full text-xs font-semibold whitespace-nowrap bg-[#222226] text-[#FAFAFA] border border-[#3F3F46]"
                >
                  Disconnect
                </button>
              </>
            )}
          </div>
        </div>

        {draft.ytmConnected && (ytmStatus?.account_name || (ytmStatus?.channels?.length ?? 0) > 0) && (
          <div className="flex flex-wrap items-center justify-between gap-3 pt-2 border-t border-[#27272A]/60">
            <div className="flex items-center gap-2.5 min-w-0">
              {ytmStatus?.account_photo ? (
                <img
                  src={ytmStatus.account_photo}
                  alt={ytmStatus.account_name ?? 'Account avatar'}
                  className="w-8 h-8 rounded-full object-cover border border-[#27272A] shrink-0"
                />
              ) : (
                <div className="w-8 h-8 rounded-full bg-[var(--accent-coral)]/20 border border-[var(--accent-coral)]/40 flex items-center justify-center text-xs font-semibold text-[var(--accent-coral-text)] shrink-0">
                  {(ytmStatus?.account_name ?? 'Y').slice(0, 1).toUpperCase()}
                </div>
              )}
              <div className="min-w-0">
                <p className="text-xs font-semibold text-[#FAFAFA] truncate">
                  {ytmStatus?.account_name ?? 'YouTube Music Account'}
                </p>
                {ytmStatus?.account_email && (
                  <p className="text-[11px] text-[#8E8E98] truncate">
                    {ytmStatus.account_email}
                  </p>
                )}
              </div>
            </div>
            {(ytmStatus?.channels?.length ?? 0) > 1 && (
              <div className="flex items-center gap-2">
                <label
                  htmlFor="ytm-channel-select"
                  className="text-[11px] text-[#8E8E98] whitespace-nowrap"
                >
                  Channel
                </label>
                <select
                  id="ytm-channel-select"
                  disabled={ytmBusy}
                  value={(() => {
                    const selected =
                      ytmStatus?.channels?.find((c) => c.is_selected) ??
                      ytmStatus?.channels?.[0];
                    return selected
                      ? `${selected.account_index}:${selected.page_id ?? ''}`
                      : '0:';
                  })()}
                  onChange={async (e) => {
                    const [idxRaw, ...rest] = e.target.value.split(':');
                    const accountIndex = Number.parseInt(idxRaw, 10) || 0;
                    const pageId = rest.join(':') || null;
                    setYtmBusy(true);
                    setYtmNotice(null);
                    try {
                      const updated = await tauriApi.selectYtmAccount(accountIndex, pageId);
                      if (updated) setYtmStatus(updated);
                      onYtmAccountChanged?.();
                      setYtmNotice({
                        kind: 'success',
                        text: 'Switched YouTube Music channel & synced library.',
                      });
                    } catch (err) {
                      setYtmNotice({
                        kind: 'error',
                        text: `Channel switch failed: ${String(err)}`,
                      });
                    } finally {
                      setYtmBusy(false);
                    }
                  }}
                  className="bg-[#18181B] border border-[#27272A] rounded-lg px-2.5 py-1 text-xs text-[#FAFAFA] outline-none focus:border-[#52525B]"
                >
                  {ytmStatus?.channels?.map((ch) => (
                    <option
                      key={`${ch.account_index}:${ch.page_id ?? ch.account_name}`}
                      value={`${ch.account_index}:${ch.page_id ?? ''}`}
                    >
                      {ch.account_name}
                      {ch.channel_handle ? ` (${ch.channel_handle})` : ''}
                    </option>
                  ))}
                </select>
              </div>
            )}
          </div>
        )}

        {!draft.ytmConnected && (
          <div className="flex flex-col gap-3 pt-2 border-t border-[#27272A]/60">
            <div className="grid grid-cols-1 sm:grid-cols-2 gap-2">
              <button
                type="button"
                disabled={ytmBusy}
                onClick={async () => {
                  if (!isTauriRuntime()) {
                    setDraft({ ...draft, ytmConnected: true });
                    onYtmStatusChanged?.(true);
                    onYtmAccountChanged?.();
                    return;
                  }
                  setYtmBusy(true);
                  setYtmNotice({
                    kind: 'info',
                    text: 'Waiting for sign-in in system Chromium browser...',
                  });
                  try {
                    const st = await tauriApi.loginYtmSystemBrowser();
                    if (st) setYtmStatus(st);
                    setYtmCookieInput('');
                    setYtmNotice({
                      kind: 'success',
                      text: 'Connected via system browser & synced with YouTube Music.',
                    });
                    setDraft((prev) => ({ ...prev, ytmConnected: true }));
                    onYtmStatusChanged?.(true);
                    onYtmAccountChanged?.();
                  } catch (err) {
                    setYtmNotice({
                      kind: 'error',
                      text: `System browser sign-in failed: ${String(err)}`,
                    });
                  } finally {
                    setYtmBusy(false);
                  }
                }}
                className="tactile-press w-full py-2 px-3 rounded-xl text-xs font-semibold bg-[var(--accent-coral-fill)] hover:opacity-90 text-white disabled:opacity-50 transition-all"
              >
                {ytmBusy
                  ? 'Waiting for browser sign-in...'
                  : 'Sign in with System Browser (Anti-Block)'}
              </button>

              <button
                type="button"
                disabled={ytmBusy}
                onClick={async () => {
                  if (!isTauriRuntime()) {
                    setDraft({ ...draft, ytmConnected: true });
                    onYtmStatusChanged?.(true);
                    onYtmAccountChanged?.();
                    return;
                  }
                  setYtmBusy(true);
                  setYtmNotice({
                    kind: 'info',
                    text: 'Waiting for sign-in in popup window...',
                  });
                  try {
                    const st = await tauriApi.loginYtmWebview();
                    if (st) setYtmStatus(st);
                    setYtmCookieInput('');
                    setYtmNotice({
                      kind: 'success',
                      text: 'Connected via browser login & synced with YouTube Music.',
                    });
                    setDraft((prev) => ({ ...prev, ytmConnected: true }));
                    onYtmStatusChanged?.(true);
                    onYtmAccountChanged?.();
                  } catch (err) {
                    setYtmNotice({
                      kind: 'error',
                      text: `Browser sign-in failed: ${String(err)}`,
                    });
                  } finally {
                    setYtmBusy(false);
                  }
                }}
                className="tactile-press w-full py-2 px-3 rounded-xl text-xs font-semibold bg-white hover:bg-[#E4E4E7] text-black disabled:opacity-50 transition-colors"
              >
                {ytmBusy
                  ? 'Waiting for sign-in in popup window...'
                  : 'Sign in with Browser Window (Auto)'}
              </button>
            </div>

            <div className="flex items-center gap-2 text-[10px] uppercase tracking-wider text-[var(--text-muted)]">
              <span className="flex-1 h-px bg-[var(--border-subtle)]" />
              <span>OR PASTE COOKIE MANUALLY</span>
              <span className="flex-1 h-px bg-[var(--border-subtle)]" />
            </div>

            <div className="flex flex-col gap-2.5">
              <div className="rounded-xl bg-[var(--bg-surface)] border border-[var(--border-subtle)] p-3 space-y-2">
                <div className="flex items-center gap-1.5 text-xs font-medium text-[var(--text-primary)]">
                  <HelpCircle className="w-3.5 h-3.5 text-[var(--accent-coral)] shrink-0" />
                  <span>{t('ytm.cookie.guideTitle')}</span>
                </div>
                <ol className="list-decimal list-inside space-y-1 text-[11px] leading-relaxed text-[var(--text-secondary)]">
                  <li>{t('ytm.cookie.step1')}</li>
                  <li>{t('ytm.cookie.step2')}</li>
                  <li>{t('ytm.cookie.step3')}</li>
                  <li>{t('ytm.cookie.step4')}</li>
                </ol>
                <div className="flex items-center gap-1.5 pt-1 text-[10px] text-[var(--text-muted)]">
                  <Lock className="w-3 h-3 text-emerald-400 shrink-0" />
                  <span>{t('ytm.cookie.securityNote')}</span>
                </div>
              </div>

              <label className="sr-only" htmlFor="ytm-cookie-input">
                YouTube Music Cookie Header
              </label>
              <div className="flex items-center gap-2">
                <div className="relative flex-1 flex items-center">
                  <input
                    id="ytm-cookie-input"
                    name="ytmCookie"
                    type={showCookie ? 'text' : 'password'}
                    value={ytmCookieInput}
                    onChange={(e) => setYtmCookieInput(e.target.value)}
                    placeholder="SAPISID=...; __Secure-3PAPISID=...; SID=..."
                    className="w-full bg-[var(--bg-surface)] border border-[var(--border-subtle)] rounded-lg pl-3 pr-8 py-1.5 text-xs font-mono text-[var(--text-primary)] outline-none focus:border-[var(--accent-coral)]"
                  />
                  <button
                    type="button"
                    onClick={() => setShowCookie((v) => !v)}
                    aria-label={showCookie ? 'Hide cookie' : 'Show cookie'}
                    title={showCookie ? 'Hide cookie' : 'Show cookie'}
                    className="absolute right-2 text-[var(--text-muted)] hover:text-[var(--text-primary)] transition-colors"
                  >
                    {showCookie ? <EyeOff className="w-3.5 h-3.5" /> : <Eye className="w-3.5 h-3.5" />}
                  </button>
                </div>
                <button
                  type="button"
                  disabled={ytmBusy || (isTauriRuntime() && ytmCookieInput.trim().length < 8)}
                  onClick={async () => {
                    if (isTauriRuntime()) {
                      setYtmBusy(true);
                      setYtmNotice(null);
                      try {
                        await tauriApi.connectYtmAccount(ytmCookieInput.trim());
                        const st = await tauriApi.getYtmAccountStatus().catch(() => null);
                        if (st) setYtmStatus(st);
                        setYtmCookieInput('');
                        setYtmNotice({
                          kind: 'success',
                          text: 'Connected & merged with YouTube Music.',
                        });
                        setDraft((prev) => ({ ...prev, ytmConnected: true }));
                        onYtmStatusChanged?.(true);
                        onYtmAccountChanged?.();
                      } catch (err) {
                        setYtmNotice({
                          kind: 'error',
                          text: `Connection failed: ${String(err)}`,
                        });
                      } finally {
                        setYtmBusy(false);
                      }
                    } else {
                      setDraft({ ...draft, ytmConnected: true });
                      onYtmStatusChanged?.(true);
                      onYtmAccountChanged?.();
                    }
                  }}
                  className="px-3.5 py-1.5 rounded-lg text-xs font-semibold whitespace-nowrap bg-[#222226] hover:bg-[#27272A] text-[#FAFAFA] border border-[#3F3F46] disabled:opacity-50"
                >
                  {ytmBusy ? 'Connecting...' : 'Connect Cookie'}
                </button>
              </div>
            </div>
          </div>
        )}

        {ytmNotice && (
          <p
            className={`text-[11px] ${
              ytmNotice.kind === 'error'
                ? 'text-[var(--accent-coral-text)]'
                : ytmNotice.kind === 'info'
                  ? 'text-[var(--text-secondary)]'
                  : 'text-emerald-400'
            }`}
          >
            {ytmNotice.text}
          </p>
        )}
      </div>

      <div className="flex items-center justify-between p-3.5 rounded-xl bg-[var(--bg-canvas)] border border-[var(--border-subtle)]">
        <div className="pr-4">
          <p className="text-sm font-medium text-[var(--text-primary)]">Close to System Tray</p>
          <p className="text-xs text-[var(--text-muted)]">
            Keep music playing in the background when closing the window
          </p>
        </div>
        <button
          type="button"
          role="switch"
          aria-label="Close to System Tray"
          aria-checked={draft.closeToTray}
          onClick={() => setDraft({ ...draft, closeToTray: !draft.closeToTray })}
          className={`w-10 h-5 rounded-full p-0.5 transition-colors shrink-0 ${
            draft.closeToTray ? 'bg-[var(--accent-coral-fill)]' : 'bg-[var(--bg-elevated)]'
          }`}
        >
          <span
            className={`block w-4 h-4 rounded-full bg-white transition-transform ${
              draft.closeToTray ? 'translate-x-5' : 'translate-x-0'
            }`}
          />
        </button>
      </div>

      <div className="p-4 rounded-xl bg-[var(--bg-canvas)] border border-[var(--border-subtle)] flex flex-col gap-3">
        <div>
          <p className="text-sm font-medium text-[#FAFAFA]">
            Music Scrobbling (ListenBrainz / Maloja / Last.fm)
          </p>
          <p className="text-xs text-[#8E8E98] mt-0.5">
            Automatically scrobbles tracks after 50% or 4 minutes, queuing offline if unreachable.
          </p>
        </div>

        {(() => {
          const scrobble = draft.scrobbleConfig ?? {
            listenbrainz_enabled: false,
            listenbrainz_url: 'https://api.listenbrainz.org',
            listenbrainz_token: '',
            maloja_enabled: false,
            maloja_url: '',
            maloja_key: '',
            lastfm_enabled: false,
            lastfm_api_key: '',
            lastfm_api_secret: '',
            lastfm_session_key: '',
          };
          const patchScrobble = (patch: Partial<typeof scrobble>) =>
            setDraft((prev) => ({
              ...prev,
              scrobbleConfig: {
                ...(prev.scrobbleConfig ?? scrobble),
                ...patch,
              },
            }));

          return (
            <div className="flex flex-col gap-3 pt-1">
              <div className="flex flex-col gap-1.5 p-2.5 rounded-lg bg-[#18181B]/70 border border-[#27272A]/80">
                <label className="flex items-center justify-between text-xs font-medium text-[#FAFAFA] cursor-pointer">
                  <span>ListenBrainz</span>
                  <input
                    type="checkbox"
                    checked={scrobble.listenbrainz_enabled}
                    onChange={(e) => patchScrobble({ listenbrainz_enabled: e.target.checked })}
                    className="accent-[var(--accent-coral)]"
                  />
                </label>
                {scrobble.listenbrainz_enabled && (
                  <div className="grid grid-cols-1 sm:grid-cols-2 gap-2 pt-1">
                    <input
                      type="url"
                      value={scrobble.listenbrainz_url}
                      onChange={(e) => patchScrobble({ listenbrainz_url: e.target.value })}
                      placeholder="https://api.listenbrainz.org"
                      aria-label="ListenBrainz URL"
                      className="bg-[#121212] border border-[#27272A] rounded-lg px-2.5 py-1.5 text-xs text-[#FAFAFA]"
                    />
                    <input
                      type="password"
                      value={scrobble.listenbrainz_token}
                      onChange={(e) => patchScrobble({ listenbrainz_token: e.target.value })}
                      placeholder="User Token"
                      aria-label="ListenBrainz Token"
                      className="bg-[#121212] border border-[#27272A] rounded-lg px-2.5 py-1.5 text-xs text-[#FAFAFA]"
                    />
                  </div>
                )}
              </div>

              <div className="flex flex-col gap-1.5 p-2.5 rounded-lg bg-[#18181B]/70 border border-[#27272A]/80">
                <label className="flex items-center justify-between text-xs font-medium text-[#FAFAFA] cursor-pointer">
                  <span>Maloja (Self-Hosted)</span>
                  <input
                    type="checkbox"
                    checked={scrobble.maloja_enabled}
                    onChange={(e) => patchScrobble({ maloja_enabled: e.target.checked })}
                    className="accent-[var(--accent-coral)]"
                  />
                </label>
                {scrobble.maloja_enabled && (
                  <div className="grid grid-cols-1 sm:grid-cols-2 gap-2 pt-1">
                    <input
                      type="url"
                      value={scrobble.maloja_url}
                      onChange={(e) => patchScrobble({ maloja_url: e.target.value })}
                      placeholder="https://maloja.example.com"
                      aria-label="Maloja URL"
                      className="bg-[#121212] border border-[#27272A] rounded-lg px-2.5 py-1.5 text-xs text-[#FAFAFA]"
                    />
                    <input
                      type="password"
                      value={scrobble.maloja_key}
                      onChange={(e) => patchScrobble({ maloja_key: e.target.value })}
                      placeholder="API Key"
                      aria-label="Maloja API Key"
                      className="bg-[#121212] border border-[#27272A] rounded-lg px-2.5 py-1.5 text-xs text-[#FAFAFA]"
                    />
                  </div>
                )}
              </div>

              <div className="flex flex-col gap-1.5 p-2.5 rounded-lg bg-[#18181B]/70 border border-[#27272A]/80">
                <label className="flex items-center justify-between text-xs font-medium text-[#FAFAFA] cursor-pointer">
                  <span>Last.fm</span>
                  <input
                    type="checkbox"
                    checked={scrobble.lastfm_enabled}
                    onChange={(e) => patchScrobble({ lastfm_enabled: e.target.checked })}
                    className="accent-[var(--accent-coral)]"
                  />
                </label>
                {scrobble.lastfm_enabled && (
                  <div className="grid grid-cols-1 sm:grid-cols-3 gap-2 pt-1">
                    <input
                      type="text"
                      value={scrobble.lastfm_api_key}
                      onChange={(e) => patchScrobble({ lastfm_api_key: e.target.value })}
                      placeholder="API Key"
                      aria-label="Last.fm API Key"
                      className="bg-[#121212] border border-[#27272A] rounded-lg px-2.5 py-1.5 text-xs text-[#FAFAFA]"
                    />
                    <input
                      type="password"
                      value={scrobble.lastfm_api_secret}
                      onChange={(e) => patchScrobble({ lastfm_api_secret: e.target.value })}
                      placeholder="API Secret"
                      aria-label="Last.fm API Secret"
                      className="bg-[#121212] border border-[#27272A] rounded-lg px-2.5 py-1.5 text-xs text-[#FAFAFA]"
                    />
                    <input
                      type="password"
                      value={scrobble.lastfm_session_key}
                      onChange={(e) => patchScrobble({ lastfm_session_key: e.target.value })}
                      placeholder="Session Key (sk)"
                      aria-label="Last.fm Session Key"
                      className="bg-[#121212] border border-[#27272A] rounded-lg px-2.5 py-1.5 text-xs text-[#FAFAFA]"
                    />
                  </div>
                )}
              </div>
            </div>
          );
        })()}
      </div>

      <div className="p-4 rounded-xl bg-[var(--bg-canvas)] border border-[var(--border-subtle)]">
        <p className="text-sm font-medium text-[var(--text-primary)] mb-2.5">Keyboard Shortcuts</p>
        <div className="grid grid-cols-2 gap-2 text-xs">
          <div className="flex items-center justify-between text-[var(--text-secondary)]">
            <span>Command Palette</span>
            <kbd className="px-1.5 py-0.5 rounded bg-[var(--bg-elevated)] text-[var(--text-primary)] font-mono text-[11px]">
              Ctrl K
            </kbd>
          </div>
          <div className="flex items-center justify-between text-[var(--text-secondary)]">
            <span>Focus Search</span>
            <kbd className="px-1.5 py-0.5 rounded bg-[var(--bg-elevated)] text-[var(--text-primary)] font-mono text-[11px]">
              /
            </kbd>
          </div>
          <div className="flex items-center justify-between text-[var(--text-secondary)]">
            <span>Play / Pause</span>
            <kbd className="px-1.5 py-0.5 rounded bg-[var(--bg-elevated)] text-[var(--text-primary)] font-mono text-[11px]">
              Space
            </kbd>
          </div>
          <div className="flex items-center justify-between text-[var(--text-secondary)]">
            <span>Seek ±5s</span>
            <kbd className="px-1.5 py-0.5 rounded bg-[var(--bg-elevated)] text-[var(--text-primary)] font-mono text-[11px]">
              ← / →
            </kbd>
          </div>
          <div className="flex items-center justify-between text-[var(--text-secondary)]">
            <span>Toggle Sidebar</span>
            <kbd className="px-1.5 py-0.5 rounded bg-[var(--bg-elevated)] text-[var(--text-primary)] font-mono text-[11px]">
              Ctrl B
            </kbd>
          </div>
          <div className="flex items-center justify-between text-[var(--text-secondary)]">
            <span>Reorder Queue</span>
            <kbd className="px-1.5 py-0.5 rounded bg-[var(--bg-elevated)] text-[var(--text-primary)] font-mono text-[11px]">
              Alt ↑/↓
            </kbd>
          </div>
          <div className="flex items-center justify-between text-[var(--text-secondary)]">
            <span>Toggle Lyrics</span>
            <kbd className="px-1.5 py-0.5 rounded bg-[var(--bg-elevated)] text-[var(--text-primary)] font-mono text-[11px]">
              L
            </kbd>
          </div>
          <div className="flex items-center justify-between text-[var(--text-secondary)]">
            <span>Mute</span>
            <kbd className="px-1.5 py-0.5 rounded bg-[var(--bg-elevated)] text-[var(--text-primary)] font-mono text-[11px]">
              M
            </kbd>
          </div>
        </div>
      </div>
    </>
  );
};
