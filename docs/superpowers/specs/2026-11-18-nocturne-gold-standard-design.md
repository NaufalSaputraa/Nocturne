# Nocturne Gold Standard UI/UX & Interactive Upgrade Design

**Date:** 2026-11-18
**Status:** Approved

## 1. Intent & Why
Elevate Nocturne from a solid desktop music player to a "gold standard" listening experience: smooth, tactile, interactive, and visually cohesive from the Home shell to Zen Lyrics Mode, while remaining lightweight and responsive on desktop WebView2.

## 2. Approaches Considered
- **Approach A (Pure CSS/DOM Zero-Dependency):** Minimal bundle, but lacks physical spring feel on queue drag-reorder and drawer/modal transitions.
- **Approach B (Full `framer-motion` + `@tanstack/react-virtual`):** Maximum animation expressiveness, but heavier bundle and higher complexity across large track tables.
- **Approach C (Hybrid GPU CSS + `content-visibility: auto`):** Very light, but static list reordering.
- **Selected — Combined B + C (Smart Hybrid):** Use `framer-motion` (`LazyMotion` + `domAnimation`) selectively for high-value interactive moments (drag-to-reorder queue, slide-over drawer, context menu, toast stack), while keeping high-frequency track rows and playback clocks on GPU-only CSS (`transform`, `opacity`) and native `content-visibility: auto`.

## 3. Architecture & Scope
1. **Nocturne Midnight Palette (`src/index.css`):**
   - Midnight obsidian surfaces (`--bg-canvas: #0E0E12`, `--bg-panel: #111116`, `--bg-surface: #16161B`, `--bg-elevated: #1F1F26`, `--bg-active-row: #22222A`).
   - Role-separated coral tokens (`--accent-coral-fill: #E11D48` for white-text buttons, `--accent-coral-text: #FB7185` for text/icons on dark, `--accent-coral-glow: rgba(244, 63, 94, 0.14)`).
   - Dynamic cover-art ambient wash (`currentTrack.accentColor` at subtle opacity) behind Home hero and Zen Lyrics stage.
   - `.track-row-perf` with `content-visibility: auto` for lightweight scrolling.
2. **Smooth Queue & Responsive Drawer (`RightPanel.tsx`):**
   - Drag-to-reorder queue via `Reorder.Group` / `Reorder.Item` + per-item remove button.
   - Responsive slide-over drawer below `1024px` (`lg:static fixed inset-y-0 right-0 z-40`) so narrow windows retain full Queue/Lyrics access.
3. **Daily Playback & Context Interactions (`App.tsx`, `TrackContextMenu.tsx`, `PlayerDock.tsx`, `SearchView.tsx`):**
   - Right-click context menu on track rows (*Play Now*, *Play Next*, *Add to Queue*, *Open Zen Lyrics*, *Toggle Like*, *Add to Playlist*, *Track Details*).
   - `PlayerDock` buffering/loading spinner state + Sleep Timer (15m / 30m / 45m / 60m / End of Track / Off).
   - `navigator.mediaSession` metadata and hardware media key integration.
   - Non-intrusive toast micro-feedback above `PlayerDock`.
   - Skeleton shimmer loading state in `SearchView`.
4. **Lyric Precision (`ZenLyricsView.tsx`):**
   - **Tap-to-Sync ("Sync Here")** and **Reset (`0ms`)** controls.
   - Per-track `lyricOffsetMs` persistence in `localStorage`.
