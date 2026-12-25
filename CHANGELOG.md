# Changelog

## [Unreleased]

## [0.2.1] - 2026-12-25

### Fixes

- Long HLS and DASH videos no longer fail with "Too many open files" once every part is downloaded. Retrying a failed download reuses the parts already on disk.

### Good to know

- FusionGet 0.1.0 and 0.2.0 offer this update when you open them. The extension itself has not changed since 0.2.0.
- To rescue a video that failed this way, update and choose *Try again*. If its address has expired, start the download again from the page.
- The packages have no Apple or Microsoft certificate, so the system warns you the first time:
  - **macOS:** open FusionGet once, then go to System Settings › Privacy & Security and choose *Open Anyway*.
  - **Windows:** in the SmartScreen window choose *More info › Run anyway*.

## [0.2.0] - 2026-12-25

### Features

- The app is now in English and Indonesian. It follows your system's language; you can choose another one in Settings.
- Downloads can be shown as a list, a sortable table or cards. The app remembers your choice.
- Select a download to see its details: address, folder, every segment and a graph of its speed.
- Choose a light or dark theme in Settings, or follow the system.
- Mini mode: a small window that stays on top and shows the downloads in progress.
- New icons throughout the app.

### Fixes

- The extension shows errors from the app in the browser's language instead of always in Indonesian.

### Good to know

- FusionGet 0.1.0 offers this update when you open it. The extension does not update itself: unzip `fusionget-extension-0.2.0.zip` over the old folder and reload it in `chrome://extensions`.
- Tested by hand on macOS only. The Windows and Linux packages pass the automated tests but have not been tried on real computers. On Linux with Wayland, the mini window may not stay on top.
- The packages have no Apple or Microsoft certificate, so the system warns you the first time:
  - **macOS:** open FusionGet once, then go to System Settings › Privacy & Security and choose *Open Anyway*.
  - **Windows:** in the SmartScreen window choose *More info › Run anyway*.

## [0.1.0] - 2026-12-25

First public release. This is an early version: please report problems.

### Features

- Downloads over up to 32 connections, with pause and resume, also after a crash.
- Queue, global speed limit, per-segment progress and system tray.
- Extension for Chrome, Edge, Chromium and Brave that hands downloads over, including ones that need a login.
- Finds videos on web pages and saves HLS and DASH streams in the quality you choose, without re-encoding.
- Updates itself. Every update is checked against FusionGet's signing key before it is installed.

### Good to know

- The interface is in Indonesian; the extension is in English and Indonesian.
- Tested by hand on macOS only. The Windows and Linux packages pass the automated tests but have not been tried on real computers.
- The packages have no Apple or Microsoft certificate, so the system warns you the first time:
  - **macOS:** open FusionGet once, then go to System Settings › Privacy & Security and choose *Open Anyway*.
  - **Windows:** in the SmartScreen window choose *More info › Run anyway*.
- The extension is not in the Chrome Web Store yet. Unzip `fusionget-extension-0.1.0.zip`, open `chrome://extensions`, turn on *Developer mode* and choose *Load unpacked*.
- Not supported: live streams, DRM-protected video and sites that block downloading.
