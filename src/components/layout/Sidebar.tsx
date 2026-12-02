import React, { useEffect, useRef, useState } from 'react';
import {
  BarChart3,
  Clock,
  Compass,
  Download,
  Flame,
  Heart,
  History,
  Home,
  Link2,
  ListMusic,
  Moon,
  PanelLeftClose,
  PanelLeftOpen,
  Plus,
  Sparkles,
  TrendingUp,
} from 'lucide-react';
import type { DemoPlaylist } from '../../types/nocturne';
import { useI18n } from '../../lib/i18n';

export type NavSection =
  | 'home'
  | 'explore'
  | 'trending'
  | 'liked'
  | 'history'
  | 'stats'
  | 'offline';

export interface SidebarProps {
  activeNav: NavSection | 'playlist' | 'search';
  activePlaylistId: string | null;
  playlists: DemoPlaylist[];
  smartPlaylists?: DemoPlaylist[];
  offlineCount: number;
  ytmConnected: boolean;
  isImportingPlaylist?: boolean;
  collapsed?: boolean;
  onToggleCollapse?: () => void;
  onSelectNav: (nav: NavSection) => void;
  onSelectPlaylist: (id: string) => void;
  onCreatePlaylist: (name: string, source: 'local' | 'ytm') => void;
  onImportSpotifyUrl?: (url: string) => void | Promise<void>;
}

const SidebarInner: React.FC<SidebarProps> = ({
  activeNav,
  activePlaylistId,
  playlists,
  smartPlaylists = [],
  offlineCount,
  ytmConnected,
  isImportingPlaylist = false,
  collapsed = false,
  onToggleCollapse,
  onSelectNav,
  onSelectPlaylist,
  onCreatePlaylist,
  onImportSpotifyUrl,
}) => {
  const { t } = useI18n();
  const [creating, setCreating] = useState(false);
  const [importing, setImporting] = useState(false);
  const [importUrl, setImportUrl] = useState('');
  const [importError, setImportError] = useState<string | null>(null);
  const [newPlaylistName, setNewPlaylistName] = useState('');
  const [nameError, setNameError] = useState<string | null>(null);
  const [newPlaylistSource, setNewPlaylistSource] = useState<'local' | 'ytm'>('local');
  const importInputRef = useRef<HTMLInputElement | null>(null);
  const createInputRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    if (importing) importInputRef.current?.focus();
  }, [importing]);

  useEffect(() => {
    if (creating) createInputRef.current?.focus();
  }, [creating]);

  const ytmPlaylists = playlists.filter((p) => p.source === 'ytm');
  const localPlaylists = playlists.filter((p) => p.source === 'local');

  const navClass = (selected: boolean) =>
    `tactile-press group relative overflow-hidden w-full h-9 rounded-lg flex items-center ${collapsed ? 'justify-center px-0' : 'justify-between px-3'
    } text-sm transition-colors text-left focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent-coral-text)]/60 ${selected
      ? 'nav-pill-active bg-[var(--bg-active-row)] text-[var(--text-primary)] font-medium shadow-[inset_0_1px_0_rgba(255,255,255,0.08)]'
      : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:bg-[var(--bg-elevated)]/70'
    }`;

  const handleCreateSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    const trimmed = newPlaylistName.trim();
    if (!trimmed) {
      setNameError('Enter a playlist name');
      return;
    }
    setNameError(null);
    onCreatePlaylist(trimmed, ytmConnected ? newPlaylistSource : 'local');
    setNewPlaylistName('');
    setCreating(false);
  };

  return (
    <aside
      className={`${collapsed ? 'w-[68px] p-2.5' : 'w-[236px] p-4'
        } shrink-0 bg-[var(--bg-panel)] border-r border-white/[0.07] flex flex-col gap-5 overflow-y-auto overflow-x-hidden select-none transition-[width,background-color] duration-200`}
    >
      {/* Menu Section */}
      <div>
        <div
          className={`flex items-center mb-2 ${collapsed ? 'justify-center' : 'justify-between px-3'
            }`}
        >
          {!collapsed && (
            <span className="text-xs font-medium text-[#85858B] whitespace-nowrap">
              Menu
            </span>
          )}
          {onToggleCollapse && (
            <button
              type="button"
              onClick={onToggleCollapse}
              aria-label={collapsed ? t('sidebar.expand') : t('sidebar.collapse')}
              title={collapsed ? `${t('sidebar.expand')} (Ctrl+B)` : `${t('sidebar.collapse')} (Ctrl+B)`}
              className="p-1 rounded-md text-[#85858B] hover:text-[#EDEDED] hover:bg-[#19191B] transition-colors"
            >
              {collapsed ? (
                <PanelLeftOpen className="w-4 h-4" />
              ) : (
                <PanelLeftClose className="w-4 h-4" />
              )}
            </button>
          )}
        </div>
        <nav className="flex flex-col gap-1">
          <button
            type="button"
            title="Home"
            aria-label={collapsed ? 'Home' : undefined}
            onClick={() => onSelectNav('home')}
            className={navClass(activeNav === 'home')}
          >
            <span className="flex items-center gap-2.5 whitespace-nowrap">
              <Home className="w-4 h-4 shrink-0" />
              {!collapsed && <span>{t('nav.home')}</span>}
            </span>
          </button>
          <button
            type="button"
            title={t('nav.explore')}
            aria-label={collapsed ? t('nav.explore') : undefined}
            onClick={() => onSelectNav('explore')}
            className={navClass(activeNav === 'explore')}
          >
            <span className="flex items-center gap-2.5 whitespace-nowrap">
              <Compass className="w-4 h-4 shrink-0" />
              {!collapsed && <span>{t('nav.explore')}</span>}
            </span>
          </button>
          <button
            type="button"
            title={t('nav.trending')}
            aria-label={collapsed ? t('nav.trending') : undefined}
            onClick={() => onSelectNav('trending')}
            className={navClass(activeNav === 'trending')}
          >
            <span className="flex items-center gap-2.5 whitespace-nowrap">
              <TrendingUp className="w-4 h-4 shrink-0" />
              {!collapsed && <span>{t('nav.trending')}</span>}
            </span>
          </button>
        </nav>
      </div>

      {/* Library Section */}
      <div>
        {!collapsed && (
          <div className="text-xs font-medium text-[var(--text-muted)] mb-2 px-3 whitespace-nowrap">
            {t('nav.library')}
          </div>
        )}
        <nav className="flex flex-col gap-1">
          <button
            type="button"
            title={t('nav.liked')}
            aria-label={collapsed ? 'Liked Songs' : undefined}
            onClick={() => onSelectNav('liked')}
            className={navClass(activeNav === 'liked')}
          >
            <span className="flex items-center gap-2.5 whitespace-nowrap">
              <Heart
                className={`w-4 h-4 shrink-0 ${activeNav === 'liked' ? 'text-[var(--accent-coral)] fill-[var(--accent-coral)]' : ''
                  }`}
              />
              {!collapsed && <span>{t('nav.liked')}</span>}
            </span>
          </button>
          <button
            type="button"
            title={t('nav.history')}
            aria-label={collapsed ? 'History' : undefined}
            onClick={() => onSelectNav('history')}
            className={navClass(activeNav === 'history')}
          >
            <span className="flex items-center gap-2.5 whitespace-nowrap">
              <Clock className="w-4 h-4 shrink-0" />
              {!collapsed && <span>{t('nav.history')}</span>}
            </span>
          </button>
          <button
            type="button"
            title={t('nav.stats')}
            aria-label={collapsed ? 'Stats' : undefined}
            onClick={() => onSelectNav('stats')}
            className={navClass(activeNav === 'stats')}
          >
            <span className="flex items-center gap-2.5 whitespace-nowrap">
              <BarChart3 className="w-4 h-4 shrink-0" />
              {!collapsed && <span>{t('nav.stats')}</span>}
            </span>
          </button>
          <button
            type="button"
            title={`Offline (${offlineCount})`}
            aria-label={collapsed ? 'Offline' : undefined}
            onClick={() => onSelectNav('offline')}
            className={navClass(activeNav === 'offline')}
          >
            <span className="flex items-center gap-2.5 whitespace-nowrap">
              <Download className="w-4 h-4 shrink-0" />
              {!collapsed && <span>{t('nav.offline')}</span>}
            </span>
            {!collapsed && (
              <span className="text-[11px] font-mono tabular-nums text-[var(--text-muted)] bg-[var(--bg-surface)] border border-[var(--border-subtle)] px-1.5 py-0.5 rounded">
                {offlineCount}
              </span>
            )}
          </button>
        </nav>
      </div>

      {/* Playlists Section (Local & YTM separated per hybrid design) */}
      <div className="flex-1 flex flex-col gap-4">
        <div>
          {!collapsed && (
            <div className="flex items-center justify-between px-3 mb-2">
              <span className="text-xs font-medium text-[var(--text-muted)] whitespace-nowrap">
                {t('nav.playlists')}
              </span>
              <div className="flex items-center gap-1">
                {onImportSpotifyUrl && (
                  <button
                    type="button"
                    onClick={() => {
                      setImporting((prev) => !prev);
                      setCreating(false);
                    }}
                    aria-label="Import Spotify Playlist"
                    title="Import Spotify Playlist URL"
                    className="text-[#8E8E98] hover:text-white transition-colors p-0.5 rounded hover:bg-[#222226]"
                  >
                    <Link2 className="w-3.5 h-3.5" />
                  </button>
                )}
                <button
                  type="button"
                  onClick={() => {
                    setCreating((prev) => !prev);
                    setImporting(false);
                  }}
                  aria-label="Create Playlist"
                  title="Create Playlist"
                  className="text-[#8E8E98] hover:text-white transition-colors p-0.5 rounded hover:bg-[#222226]"
                >
                  <Plus className="w-4 h-4" />
                </button>
              </div>
            </div>
          )}

          {!collapsed && importing && onImportSpotifyUrl && (
            <form
              onSubmit={async (e) => {
                e.preventDefault();
                const trimmed = importUrl.trim();
                let isValidSpotifyUrl = false;
                try {
                  const parsed = new URL(trimmed);
                  isValidSpotifyUrl = parsed.hostname === 'open.spotify.com';
                } catch {
                  isValidSpotifyUrl = false;
                }
                if (!isValidSpotifyUrl) {
                  setImportError('Paste a valid open.spotify.com playlist/album URL');
                  return;
                }
                setImportError(null);
                await onImportSpotifyUrl(trimmed);
                setImportUrl('');
                setImporting(false);
              }}
              className="mb-3 p-2.5 rounded-lg bg-[var(--bg-surface)] border border-[var(--border-subtle)] flex flex-col gap-2"
            >
              <input
                ref={importInputRef}
                id="sidebar-import-spotify-url"
                name="importSpotifyUrl"
                type="text"
                aria-label="Spotify playlist URL"
                value={importUrl}
                onChange={(e) => {
                  setImportUrl(e.target.value);
                  if (importError) setImportError(null);
                }}
                placeholder="https://open.spotify.com/playlist/..."
                className="w-full bg-[var(--bg-canvas)] border border-[var(--border-subtle)] rounded px-2 py-1 text-xs text-[var(--text-primary)] placeholder-[var(--text-muted)] outline-none focus:border-[var(--accent-coral)]"
              />
              {importError && (
                <p className="text-[11px] text-[var(--accent-coral-text)]">{importError}</p>
              )}
              <button
                type="submit"
                disabled={isImportingPlaylist}
                className="tactile-press w-full py-1 rounded bg-[var(--accent-coral-fill)] text-white text-xs font-semibold hover:opacity-90 disabled:opacity-50 transition-all whitespace-nowrap"
              >
                {isImportingPlaylist ? 'Importing...' : 'Import Spotify'}
              </button>
            </form>
          )}

          {!collapsed && creating && (
            <form
              onSubmit={handleCreateSubmit}
              className="mb-3 p-2.5 rounded-lg bg-[var(--bg-surface)] border border-[var(--border-subtle)] flex flex-col gap-2"
            >
              <input
                ref={createInputRef}
                id="sidebar-new-playlist-name"
                name="newPlaylistName"
                type="text"
                aria-label="Playlist name"
                value={newPlaylistName}
                onChange={(e) => {
                  setNewPlaylistName(e.target.value);
                  if (nameError) setNameError(null);
                }}
                placeholder="Playlist name"
                className="w-full bg-[var(--bg-canvas)] border border-[var(--border-subtle)] rounded px-2 py-1 text-xs text-[var(--text-primary)] placeholder-[var(--text-muted)] outline-none focus:border-[var(--accent-coral)]"
              />
              {nameError && (
                <p className="text-[11px] text-[var(--accent-coral-text)]">{nameError}</p>
              )}
              {ytmConnected && (
                <div className="flex items-center gap-1.5 text-[11px]">
                  <button
                    type="button"
                    onClick={() => setNewPlaylistSource('local')}
                    className={`flex-1 py-1 rounded whitespace-nowrap ${newPlaylistSource === 'local'
                      ? 'bg-[#27272A] text-white'
                      : 'text-[#8E8E98] hover:text-white'
                      }`}
                  >
                    Local
                  </button>
                  <button
                    type="button"
                    onClick={() => setNewPlaylistSource('ytm')}
                    className={`flex-1 py-1 rounded whitespace-nowrap ${newPlaylistSource === 'ytm'
                      ? 'bg-[#27272A] text-white'
                      : 'text-[#8E8E98] hover:text-white'
                      }`}
                  >
                    YTM Sync
                  </button>
                </div>
              )}
              <button
                type="submit"
                className="w-full py-1 rounded bg-white text-black text-xs font-semibold hover:bg-[#E4E4E7] transition-colors whitespace-nowrap"
              >
                Create
              </button>
            </form>
          )}

          {smartPlaylists.length > 0 && (
            <div className="mb-3">
              {!collapsed && (
                <div className="px-3 mb-1 flex items-center gap-1.5 text-[11px] font-medium text-[var(--accent-coral-text)]">
                  <Sparkles className="w-3 h-3" />
                  <span className="whitespace-nowrap">{t('nav.smartMixes')}</span>
                </div>
              )}
              <nav className="flex flex-col gap-0.5">
                {smartPlaylists.map((playlist) => {
                  const Icon = playlist.id.includes('late-night')
                    ? Moon
                    : playlist.id.includes('forgotten')
                      ? History
                      : Flame;
                  return (
                    <button
                      key={playlist.id}
                      type="button"
                      title={playlist.name}
                      onClick={() => onSelectPlaylist(playlist.id)}
                      className={navClass(
                        activeNav === 'playlist' && activePlaylistId === playlist.id,
                      )}
                    >
                      <span className="flex items-center gap-2.5 min-w-0">
                        <Icon className="w-4 h-4 shrink-0 text-[var(--accent-coral-text)]" />
                        {!collapsed && <span className="truncate">{playlist.name}</span>}
                      </span>
                    </button>
                  );
                })}
              </nav>
            </div>
          )}

          {ytmConnected && ytmPlaylists.length > 0 && (
            <div className="mb-3">
              {!collapsed && (
                <div className="px-3 mb-1 flex items-center gap-1.5 text-[11px] font-medium text-emerald-400/90">
                  <span className="w-1.5 h-1.5 rounded-full bg-emerald-400" />
                  <span className="whitespace-nowrap">YouTube Music</span>
                </div>
              )}
              <nav className="flex flex-col gap-0.5">
                {ytmPlaylists.map((playlist) => (
                  <button
                    key={playlist.id}
                    type="button"
                    title={playlist.name}
                    onClick={() => onSelectPlaylist(playlist.id)}
                    className={navClass(
                      activeNav === 'playlist' && activePlaylistId === playlist.id,
                    )}
                  >
                    <span className="flex items-center gap-2.5 min-w-0">
                      <ListMusic className="w-4 h-4 shrink-0 text-emerald-400/80" />
                      {!collapsed && <span className="truncate">{playlist.name}</span>}
                    </span>
                  </button>
                ))}
              </nav>
            </div>
          )}

          <div>
            {!collapsed && (
              <div className="px-3 mb-1 text-[11px] font-medium text-[#8E8E98] whitespace-nowrap">
                Local Library
              </div>
            )}
            <nav className="flex flex-col gap-0.5">
              {localPlaylists.map((playlist) => (
                <button
                  key={playlist.id}
                  type="button"
                  title={playlist.name}
                  onClick={() => onSelectPlaylist(playlist.id)}
                  className={navClass(
                    activeNav === 'playlist' && activePlaylistId === playlist.id,
                  )}
                >
                  <span className="flex items-center gap-2.5 min-w-0">
                    <ListMusic className="w-4 h-4 shrink-0 text-[#8E8E98]" />
                    {!collapsed && <span className="truncate">{playlist.name}</span>}
                  </span>
                </button>
              ))}
            </nav>
          </div>
        </div>
      </div>
    </aside>
  );
};

export const Sidebar = React.memo(SidebarInner);
