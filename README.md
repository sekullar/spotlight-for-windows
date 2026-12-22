# Spotlight for Windows

A macOS Spotlight-style launcher for Windows 11, written in Rust. Press a key, type, and open apps, files and folders, run quick calculations or search the web.

[Türkçe README](README.tr.md)

Version 2.0 is a rewrite of the Electron app (1.x, branch [`v1`](../../tree/v1)). Same look, same results, a fraction of the memory:

| | 1.x (Electron) | 2.0 (Rust) |
|---|---|---|
| Memory while hidden (Task Manager) | ~276 MB (3 processes) | ~1 MB (about 11 MB private) |
| Memory while open | ~280 MB | ~35-50 MB |
| CPU while idle | small, never zero | 0 |
| Download | ~100 MB | ~4 MB |

## Features

- **Spotlight look and feel:** a frameless search bar with acrylic blur on Windows 11, light and dark themes that follow the system, rounded corners, a short fade in and out.
- **Fast fuzzy search** that ignores accents and case, grouped results (Top Hit, Applications, Folders, Documents, ...), real file icons, and ranking that learns from what you open. A search over 100 000 items takes about 2 ms.
- **What gets indexed:** every app the Start menu lists (classic and Microsoft Store), desktop shortcuts including game launchers, and files in Desktop, Documents, Downloads, Pictures, Music and Videos.
- **Calculator:** type `12*8+4` and press Enter to copy the result.
- **Commands:** `quit` and `rescan`.
- **Keys:** Alt+Space (Ctrl+Space when Alt+Space is taken), optionally the Windows key on its own (Win+E, Win+D and the other combinations keep working), Up/Down, Enter, Ctrl+Enter or Ctrl+O (show in folder), Ctrl+Shift+Enter (run as administrator), Alt+1-9, Esc.
- **Dynamic Bar integration:** the hotkey can open the search inside Dynamic Bar, which uses this app's index and results (see [Local API](#local-api)).
- **Sentinel Hub:** the settings page shows up in Sentinel Hub, and the Hub's Spotlight view searches through this app.
- **Languages:** English and Türkçe, from the tray menu or the settings page.

## Install

Download `Spotlight-<version>-setup.exe` from the [latest release](../../releases/latest) and run it (no administrator needed), or install it from Sentinel Hub.

The first start of 2.0 brings over the settings and usage counts of the 1.x version (`%APPDATA%\spotlight-clone`). Settings and the index live in `%APPDATA%\Spotlight`.

Uninstall 1.x first: both versions want Alt+Space and the Windows key.

## Settings

Tray icon menu: Open, Settings, Rescan, Launch at startup, Open with the Windows key, Integrate with Dynamic Bar, Language, Quit. "Settings" opens a small page in the browser (or in Sentinel Hub when it is installed): language, launch at startup, the Windows key, Dynamic Bar integration and its API key.

## Build

Rust (stable) and the MSVC build tools (Visual Studio Build Tools with the C++ workload and a Windows SDK).

```bat
cargo build --release -p spotlight
cargo test
```

The window uses Slint's software renderer on purpose: the OpenGL renderer loads the graphics driver and costs over 100 MB. `crates/app/ui/main.slint` is the whole interface.

Installer (NSIS 3):

```bat
makensis -DVERSION=2.0.0 "-DSOURCE_EXE=..\target\release\spotlight.exe" installer\spotlight.nsi
```

The setup keeps the contract Sentinel Hub relies on: `setup.exe /S /D=<folder>` installs silently, `"Uninstall Spotlight.exe" /S _?=<folder>` removes.

Layout:

- `crates/core`: the index and the search (normalising, scoring, calculator, scan, saved index). No window, no framework.
- `crates/app`: the window, tray, hotkeys, icons, local API, settings page.
- `tools/sp-tool`: scan / search / benchmark from the command line.
- `tools/js-fixture`: runs the original JavaScript functions of 1.x (branch `v1`, `main.js`) and writes the expected results that `crates/core/tests/js_compat.rs` checks the Rust core against.

Environment variables for development: `SP_DATA` (data folder), `SP_MULTI=1` (several copies side by side), `SP_SHOW=1` and `SP_QUERY=text` (open at once with a query).

## Local API

With "Integrate with Dynamic Bar" on, the app listens on `127.0.0.1` (a random port) and writes `%USERPROFILE%\.dynbar-ecosystem\spotlight.json` (`app`, `port`, `token`, `pid`). Every request needs `Authorization: Bearer <token>`, a `Host` of `127.0.0.1` or `localhost` and no `Origin` header.

- `GET /status`: version, item count, whether a scan runs, UI strings.
- `GET /search?q=...`: up to 40 numbered results.
- `GET /icon?id=...`: the icon of a result as a PNG data URL.
- `POST /open` with `{ "id": n, "mode": "open" | "reveal" }`: only a number handed out by `/search` is accepted, never a path.

## License

MIT
