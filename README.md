# FusionGet

A fast, open-source download manager for the desktop, built with Rust, Tauri 2 and Vue 3.

[Website](https://edopranata.github.io/fusionget/) · [Architecture (Indonesian)](blueprint_arsitektur_fusion_download_manager.md)

> **Status: early development (0.1).** Tested on macOS. There is no signed release yet. The interface is in Indonesian.

## Features

- Downloads one file over up to 32 connections, and re-splits the largest remaining part when a connection runs out of work.
- Pause and resume, also after the app is closed or crashes.
- Refuses to resume when the file on the server has changed, instead of producing a corrupt file.
- Uses fewer connections when a server rejects parallel requests.
- Queue, global speed limit, per-segment progress and system tray.

Planned: browser extension, then HLS/DASH. DRM-protected content and a YouTube extractor are out of scope.

## Build

Requires stable Rust, Node 22+ and the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/).

```bash
npm install
npm run tauri dev      # development
npm test               # engine tests
npm run tauri build    # installer for the current OS
```

## Layout

- `crates/core`: download engine, queue and SQLite storage, independent of Tauri
- `src-tauri`: window, tray and the commands that connect the engine to the UI
- `src`: Vue 3 interface

## License

[GPL-3.0-or-later](LICENSE)
