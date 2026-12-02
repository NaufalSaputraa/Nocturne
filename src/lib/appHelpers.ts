import {
  DEMO_TRACKS,
  type DemoPlaylist,
  type DemoTrack,
} from '../data/mockLibrary';
import type {
  ListeningStreakSummary,
  SmartPlaylistSummary,
} from '../types/nocturne';

export const DEMO_ID_SET = new Set(DEMO_TRACKS.map((t) => t.video_id));

export const EMPTY_TRACK: DemoTrack = {
  video_id: '',
  title: 'No track selected',
  artist: 'Nocturne',
  album: '',
  duration_sec: 0,
  year: 2026,
  date_added: '',
  thumbnail_url: '',
  liked: false,
  offline: false,
  accentColor: '#F43F5E',
};

export function extractYoutubeVideoId(raw: string): string | null {
  const trimmed = raw.trim();
  const shortMatch = trimmed.match(/youtu\.be\/([a-zA-Z0-9_-]{11})/);
  if (shortMatch) return shortMatch[1];
  const watchMatch = trimmed.match(/[?&]v=([a-zA-Z0-9_-]{11})/);
  if (watchMatch) return watchMatch[1];
  return null;
}

export function buildInitialStreak(isDemo: boolean): ListeningStreakSummary {
  const now = new Date();
  const toYmd = (d: Date) =>
    `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
  const recent_7_days = Array.from({ length: 7 }, (_, i) => {
    const d = new Date(now);
    d.setDate(now.getDate() - (6 - i));
    const played = isDemo ? i >= 2 && i < 6 : false;
    return { day: toYmd(d), played, play_count: played ? 2 : 0 };
  });
  return {
    current_streak: isDemo ? 4 : 0,
    longest_streak: isDemo ? 9 : 0,
    played_today: false,
    at_risk: isDemo,
    total_active_days: isDemo ? 16 : 0,
    recent_7_days,
  };
}

export function mapSmartPlaylists(
  items: SmartPlaylistSummary[],
  fallbackCover: string,
): DemoPlaylist[] {
  return items
    .filter((s) => s.tracks.length > 0)
    .map((s) => ({
      id: s.id,
      name: s.name,
      description: s.description,
      source: 'smart' as const,
      curator: 'Smart Mix',
      cover_url: s.tracks[0]?.thumbnail_url || fallbackCover,
      tracks: s.tracks.map((t) => t.video_id),
    }));
}

export function buildDemoSmartPlaylists(): DemoPlaylist[] {
  return [
    {
      id: 'smart:on-repeat',
      name: 'On Repeat',
      description: 'Most replayed tracks from the past 14 days',
      source: 'smart',
      curator: 'Smart Mix',
      cover_url: DEMO_TRACKS[0]?.thumbnail_url ?? '',
      tracks: DEMO_TRACKS.slice(0, 5).map((t) => t.video_id),
    },
    {
      id: 'smart:late-night',
      name: 'Late Night Mix',
      description: 'Your go-to tracks between 10 PM and 4 AM',
      source: 'smart',
      curator: 'Smart Mix',
      cover_url: DEMO_TRACKS[3]?.thumbnail_url ?? '',
      tracks: DEMO_TRACKS.slice(2, 7).map((t) => t.video_id),
    },
  ];
}
