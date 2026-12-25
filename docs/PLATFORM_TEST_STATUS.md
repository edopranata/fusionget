# Platform Test Status

Last updated: 2026-12-25 (FusionGet 0.2.1)

What a person has tried on a real computer, per platform, and what only automated tests cover so far. The tests
(`npm test`) run in CI on macOS, Windows and Linux. This page is about the checks they cannot make, with the steps
for each one.

## Legend

| Icon | Meaning |
|---|---|
| 🟢 | Works: tried by a person on a real computer |
| 🟡 | Not tried yet by a person: built, and automated tests pass (or no test can check it); needs a check |
| 🔴 | Problem found on this platform: open, or a fix waits for a check (see the note) |
| ⚪ | Not applicable on this platform |

"Scripted" in a note means that a script operated the real app or extension on a Mac. That is not a check by a person.

Windows and Linux: the packages are built and the engine is tested in CI, but no person has started them yet.

## Before you start

| What | Where |
|---|---|
| App | [Latest release](https://github.com/edopranata/fusionget/releases/latest); [0.1.0](https://github.com/edopranata/fusionget/releases/tag/v0.1.0) for the update check (P4) |
| Extension | `fusionget-extension-<version>.zip` from the same release |
| Large test file | [Linux AppImage of 0.2.1](https://github.com/edopranata/fusionget/releases/download/v0.2.1/FusionGet-0.2.1-linux-x64.AppImage), 89 MB. It is only a file to download, on any system |
| Short test video | [hls.js demo page](https://hlsjs.video-dev.org/demo/): HLS, 64 parts, several qualities |

On a new computer, start with P4: install 0.1.0, then update. The rest is then checked on the updated app. Do P7 last.

## Package and start

| ID | Feature | How to check | Mac | Windows | Linux | Note |
|---|---|---|---|---|---|---|
| P1 | Package installs and the app starts | Install and open it. On Windows, no black console window appears | 🟢 | 🟡 | 🟡 | Mac (2026-12-25): a locally built disk image, Apple Silicon. The Intel package has not been tried |
| P2 | System warning on the first start | Mac: *Open Anyway* in Privacy & Security. Windows: *More info › Run anyway* in SmartScreen | 🟡 | 🟡 | ⚪ | The packages have no Apple or Microsoft certificate |
| P3 | Update from the previous version | Accept the offered update. The app reopens by itself in the new version | 🟢 | 🟡 | 🟡 | Mac (2026-12-25): 0.2.0 to 0.2.1 |
| P4 | Update from 0.1.0 straight to the latest version | Install 0.1.0, complete one download, then update. The download is still in the list | 🟡 | 🟡 | 🟡 | A test covers the database upgrade |
| P5 | Close button and tray | The close button only hides the window. *Show FusionGet* in the tray menu brings it back, *Quit* ends the app | 🟡 | 🟡 | 🟡 | Windows: the icon may be behind the `^` in the taskbar |
| P6 | Only one FusionGet runs | Start the app again while it is running. The existing window appears | 🟡 | 🟡 | 🟡 | |
| P7 | Uninstall | Remove the app. Downloaded files stay. After reloading the extension, its popup shows *Not connected* | ⚪ | 🟡 | ⚪ | Only the Windows uninstaller removes the browser registration |

## Browser extension

| ID | Feature | How to check | Mac | Windows | Linux | Note |
|---|---|---|---|---|---|---|
| E1 | Extension connects in Chrome | Open the app once, load the unzipped folder in `chrome://extensions`, open the popup: *Connected to FusionGet* and the version | 🟢 | 🟡 | 🟡 | Mac (2026-12-25) |
| E2 | Extension connects in Edge, Brave and Chromium | The same as E1 in each browser | 🟡 | 🟡 | 🟡 | Linux: browsers installed as Snap or Flatpak may block the connection |
| E3 | A browser download is taken over | Click the large test file. It appears in FusionGet, not in the browser's downloads | 🟡 | 🟡 | 🟡 | Mac: scripted. Files under 1 MB stay in the browser |
| E4 | The browser opens FusionGet | Quit the app from the tray, then click a download. FusionGet opens and takes it over, with no console window on Windows | 🟡 | 🟡 | 🟡 | |
| E5 | Download that needs a login | Download a file that is only available after signing in | 🟡 | 🟡 | 🟡 | Tests cover the cookies |

## Downloads

| ID | Feature | How to check | Mac | Windows | Linux | Note |
|---|---|---|---|---|---|---|
| D1 | Pause and resume | Pause the large test file, then resume. Progress does not go back to zero | 🟡 | 🟡 | 🟡 | |
| D2 | Continue after the app was closed | Quit from the tray during a download, open the app again. The download completes | 🟡 | 🟡 | 🟡 | If it is too fast to catch, set a speed limit first |
| D3 | Open the file and its folder | Use *Open* and *Show in folder* on a completed download | 🟡 | 🟡 | 🟡 | |
| D4 | Existing files are kept | Download the same file twice. The second one gets another name | 🟡 | 🟡 | 🟡 | |
| D5 | Speed limit and simultaneous downloads | Set both in Settings, then start several downloads | 🟡 | 🟡 | 🟡 | |

## Video

| ID | Feature | How to check | Mac | Windows | Linux | Note |
|---|---|---|---|---|---|---|
| V1 | Video on a page is found and saved | Play the short test video, pick a quality in the popup. The file has picture and sound | 🟢 | 🟡 | 🟡 | Mac (2026-12-25): with another HLS video |
| V2 | Long video with hundreds of parts | Save an HLS or DASH video with more than 500 parts (*Parts* in the detail panel), from a site that allows it | 🟢 | 🟡 | 🟡 | Mac (2026-12-25): 316 parts. It failed in 0.2.0 with "Too many open files" and was merged after the fix in 0.2.1 |
| V3 | Merging runs in the background | Watch the screen during *Merging*. No console window flashes | ⚪ | 🟡 | ⚪ | |

## Interface

| ID | Feature | How to check | Mac | Windows | Linux | Note |
|---|---|---|---|---|---|---|
| I1 | Table view and detail panel | Select a download in the table | 🟢 | 🟡 | 🟡 | Mac (2026-12-25) |
| I2 | List and card views | Switch views. The choice is kept after a restart | 🟡 | 🟡 | 🟡 | |
| I3 | Fields in Settings | Dropdowns are as high as the text fields | 🟢 | 🟡 | 🟡 | Mac (2026-12-25): checked after a fix |
| I4 | Light and dark theme | Change the theme. The title bar changes too | 🟡 | 🟡 | 🟡 | Mac: scripted |
| I5 | Language | Change the language. The tray menu changes too | 🟡 | 🟡 | 🟡 | Mac: scripted, without the tray menu |
| I6 | Mini mode | The window stays on top, can be moved, and returns to the full window | 🟡 | 🟡 | 🟡 | Mac: scripted. Linux: with Wayland it may not stay on top |
| I7 | Display scaling | Use 125% and 150%. Text is sharp and not cut off | ⚪ | 🟡 | 🟡 | |

## Reporting a problem

[Open an issue](https://github.com/edopranata/fusionget/issues) with the ID from the table, the system version, the
display scaling and a screenshot. For a download, include the detail panel, but hide its URL if the download came from
a private account: the address can contain an access token.

## Keeping this page current

After a check on a real computer, change the icon and add the date to the note. A problem gets 🔴 and a note. Once the
fix has been checked on that platform, it becomes 🟢.
