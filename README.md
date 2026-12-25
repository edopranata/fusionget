# FusionGet

A fast, open-source download manager for the desktop, built with Rust, Tauri 2 and Vue 3.

[Website](https://edopranata.github.io/fusionget/) · [Architecture (Indonesian)](blueprint_arsitektur_fusion_download_manager.md)

> **Early version (0.2).** Tested by hand on macOS only; the Windows and Linux packages pass the automated tests. See the [platform test status](docs/PLATFORM_TEST_STATUS.md) for what has been checked and what still needs a tester.

## Install

Download the package for your system from the [latest release](https://github.com/edopranata/fusionget/releases/latest). FusionGet updates itself after that.

The packages have no Apple or Microsoft certificate yet, so the system warns you the first time:

- **macOS:** open FusionGet once, then choose *Open Anyway* in System Settings › Privacy & Security.
- **Windows:** choose *More info › Run anyway* in the SmartScreen window.

## Features

- Downloads one file over up to 32 connections, and re-splits the largest remaining part when a connection runs out of work.
- Pause and resume, also after the app is closed or crashes.
- Refuses to resume when the file on the server has changed, instead of producing a corrupt file.
- Uses fewer connections when a server rejects parallel requests.
- Chrome, Edge, Chromium and Brave extension that hands downloads over, including ones that need a login.
- Detects videos on web pages and saves HLS and DASH streams as MP4 in the quality you choose, without re-encoding.
- Queue, global speed limit, per-segment progress and system tray.
- List, table and card views, a detail panel with a speed graph, and a mini window that stays on top.
- Light and dark themes. Interface in English and Indonesian.

Not supported: live streams, DRM-protected video, and sites that block downloading.

## Build

Requires stable Rust, Node 22+ and the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/). The first build also compiles a small FFmpeg, which needs `make` and a C compiler. On Windows, run `npm run ffmpeg` once from an MSYS2 MINGW64 shell.

```bash
npm install
npm run tauri dev      # development
npm test               # engine and native host tests
npm run tauri build    # installer for the current OS
```

## Browser extension

The extension is not in the Chrome Web Store yet.

1. Open FusionGet once. It registers itself with the browsers installed for your user account.
2. Open `chrome://extensions`, turn on **Developer mode**, choose **Load unpacked** and select the unzipped `fusionget-extension` folder from the release (or `extension` in this repository).

FusionGet checks that the server will serve the file before the browser's own download is cancelled. If that check fails, the browser carries on. Small files (under 1 MB by default) and form results stay in the browser.

To save a video, play it, then use the button on the video or the extension's icon and pick a quality. Only download what you have the right to keep.

To make logged-in downloads work, the extension sends the cookies for the download's address to the app on your computer. They are kept in memory only. After restarting FusionGet, click the download in the browser again to continue it.

Browsers installed as Snap or Flatpak may block the connection to the app.

## Layout

- `crates/core`: download engine, queue and SQLite storage, independent of Tauri
- `native-host`, `crates/ipc`: bridge between the browser and the app
- `extension`: browser extension (Manifest V3)
- `src-tauri`: window, tray, browser registration and the commands that connect the engine to the UI
- `src`: Vue 3 interface

## License

[GPL-3.0-or-later](LICENSE). FusionGet includes a build of FFmpeg under the LGPL; see [licenses](licenses/README.md).
