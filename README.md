<div align="center">

# Nocturne

**Lightweight, ad-free desktop YouTube Music player built with Tauri v2, Rust, and React.**

[![Release](https://img.shields.io/badge/Release-v1.0.0-F43F5E?style=flat-square)](https://github.com/NaufalSaputraa/Nocturne/releases)
[![Tauri v2](https://img.shields.io/badge/Tauri-v2-24C8D8?style=flat-square&logo=tauri&logoColor=white)](https://tauri.app/)
[![Rust](https://img.shields.io/badge/Rust-2021-DEA584?style=flat-square&logo=rust&logoColor=black)](https://www.rust-lang.org/)
[![React](https://img.shields.io/badge/React-19-61DAFB?style=flat-square&logo=react&logoColor=black)](https://react.dev/)
[![TypeScript](https://img.shields.io/badge/TypeScript-7-3178C6?style=flat-square&logo=typescript&logoColor=white)](https://www.typescriptlang.org/)
[![Tailwind CSS](https://img.shields.io/badge/Tailwind_CSS-v4-06B6D4?style=flat-square&logo=tailwindcss&logoColor=white)](https://tailwindcss.com/)

</div>

---

## Overview

**Nocturne** is a fast, distraction-free desktop music player for YouTube Music. It pairs a **Hybrid Native Rust Audio Engine** (`rodio` + `symphonia` + `cpal` by default, with automatic `libmpv-2.dll` fallback), dual-tier stream extraction (`rustypipe` + `rustypipe-botguard` + `yt-dlp`), and SQLite persistence with a **Quiet Obsidian + Dynamic Frosted Glass** React interface.

## Key Features

- **Hybrid Native Rust Audio Engine** — Low-latency `NativeAudioEngine` (`rodio` + `symphonia` + `cpal`) with progressive 256 KB spooling and DASH instant seek, plus automatic `libmpv-2.dll` fallback for `.webm`/Opus and non-`1.0x` playback speeds.
- **Dual-Tier YouTube Music Extraction** — Primary extraction via `rustypipe` (+ `rustypipe-botguard` PO Token warm-up) with automatic `yt-dlp` circuit-breaker failover.
- **Audiophile DSP & Playback Controls** — 10-band Parametric Equalizer with Equalizer APO `.txt` import/export, loudness normalization, crossfade, playback speed (`0.5x–2.0x`), Sleep Timer, SponsorBlock auto-skip, and AI-track filtering.
- **Multi-Provider Word/Syllable-Synced Lyrics** — Parallel lyric aggregation (**BetterLyrics**, **LyricsPlus**, **LRCLIB**, **YouTube Music**), Japanese/Korean romanization, translation, MV intro sync, manual timing offset controls, Shareable Lyric Poster PNG export, and full-screen Zen Lyrics with a radial seek ring.
- **Quiet Obsidian + Dynamic Frosted Glass UI** — Artwork-driven adaptive themes, selective Dynamic Frosted Glass on floating foreground chrome (with Settings toggle & `prefers-reduced-transparency` support), full English/Indonesian (`en`/`id`) localization, Command Palette (`Ctrl+K`), and floating Mini-Player.
- **Offline Download Queue Manager & Library** — Pause/Resume (HTTP `Range` `206`), Retry, and Cancel download queue, disk-backed LRU cache, Local & Smart Playlists, Spotify playlist/album importer, Listening Stats with 90-day heatmap, Streak Flame, and Shareable Recap Card.
- **OS & Ecosystem Integrations** — Windows SMTC (`souvlaki`), Discord Rich Presence, Last.fm & ListenBrainz scrobbling, System Tray (`closeToTray`), OS Keyring credential storage + browser sign-in, and signed Tauri Auto-Updater.

## Keyboard Shortcuts

| Key | Action |
| :--- | :--- |
| `Space` | Play / Pause |
| `ArrowRight` / `ArrowLeft` | Seek forward / backward 5 seconds |
| `ArrowUp` / `ArrowDown` | Volume up / down |
| `M` | Mute / Unmute audio |
| `L` | Toggle Zen Lyrics view |
| `Ctrl+K` | Open Command Palette |
| `Ctrl+B` | Toggle Sidebar |
| `?` | Show Keyboard Shortcuts modal |
| `Escape` | Close active modal / exit Zen Lyrics |

## Tech Stack

| Layer | Technologies |
| :--- | :--- |
| **Desktop & IPC** | Tauri v2, `tauri-plugin-shell`, `tauri-plugin-updater`, System Tray |
| **Audio & DSP (Rust)** | `rodio`, `symphonia`, `cpal`, `rusty_aac`, `ardftsrc`, `libloading` (`libmpv-2.dll`) |
| **Backend & OS (Rust)** | `tokio`, `sqlx` (SQLite), `reqwest`, `rustypipe`, `ytmusic`, `souvlaki`, `discord-rich-presence`, `keyring`, `kakasi` |
| **Frontend** | React 19, TypeScript, Vite, Tailwind CSS v4, Framer Motion, Zustand, `@tanstack/react-virtual`, Lucide React |
| **Quality & Testing** | `tsc`, `oxlint` (`--deny-warnings`), Vitest, Testing Library (`jsdom`), `cargo fmt`, `cargo clippy`, `cargo test` |

## Project Structure

```text
Nocturne/
├── .github/workflows/     # Multi-OS CI & automated signed Windows Release workflows
├── docs/                  # PRD, architecture blueprint, and UI/UX specs
├── src/                   # React + TypeScript frontend
│   ├── components/        # Layout (Titlebar, Sidebar, PlayerDock, RightPanel, AppModalHost), modals, lyrics, UI
│   ├── hooks/             # Playback clock (rAF), shortcuts, event bridge, playback/library actions
│   ├── lib/               # Tauri IPC bindings, i18n (en/id), adaptive color extraction, Equalizer APO
│   ├── store/             # Zustand player store
│   └── views/             # Home, Search, Playlist Detail, Stats, Zen Lyrics, and Mini-Player views
└── src-tauri/             # Rust backend & Tauri configuration
    ├── binaries/          # Runtime binaries (libmpv-2.dll, yt-dlp, rustypipe-botguard — gitignored)
    └── src/
        ├── audio/         # NativeAudioEngine, libmpv fallback, hybrid router, DSP, spool, worker
        ├── commands/      # Tauri IPC command modules (audio, library, lyrics, account, system)
        ├── db/            # SQLite persistence & session state
        ├── extractor/     # Stream extraction, LRU cache, pause/resume downloader, yt-dlp fallback
        ├── metadata/      # Search, multi-provider lyrics, sync, Spotify import, SponsorBlock, AI filter
        └── os/            # SMTC media controls, Discord RPC, Last.fm/ListenBrainz scrobbling, power
```

## Getting Started

### Prerequisites

- **Node.js** (v22+ recommended) and **npm**
- **Rust** toolchain (`rustup`, `cargo`)
- **Tauri v2 prerequisites** for Windows (WebView2, MSVC Build Tools)
- Runtime binaries placed in `src-tauri/binaries/` (see [`src-tauri/binaries/README.md`](./src-tauri/binaries/README.md)):
  - `libmpv-2.dll`
  - `yt-dlp-x86_64-pc-windows-msvc.exe`
  - `rustypipe-botguard-x86_64-pc-windows-msvc.exe`

### Installation & Development

```bash
# Install frontend dependencies
npm install

# Run the full Tauri desktop app in development mode
npm run tauri dev
```

### Verification & Build Scripts

```bash
# Run frontend dev server only (uses demo library outside Tauri)
npm run dev

# Run TypeScript check, oxlint (--deny-warnings), and Vitest suite
npm run check

# Type-check and build frontend bundle
npm run build

# Run Rust checks & tests
cd src-tauri && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test

# Build production Tauri installer & updater artifacts
npm run tauri build
```

## Documentation

Additional design and architecture documents are available in [`docs/`](./docs):

- [Product Requirements Document (PRD)](./docs/product_requirements_document_prd.md)
- [System Architecture & Rust Backend Blueprint](./docs/system_architecture_rust_backend_blueprint.md)
- [UI/UX Design System & Interactive Lyrics Spec](./docs/ui_ux_design_system_interactive_lyrics_spec.md)
