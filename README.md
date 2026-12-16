# Rcommander

Ultra-compact, zero-dependency (`#![no_std]` + `alloc` + pure Win32 API) dual-pane Total Commander-style terminal file manager for Windows, written in Rust.

**Author:** Titusz  
**Version:** v0.4.1 (2026-12-16)

## Features

- **Single tiny executable** (`rcommander.exe`) with zero external crates and an embedded 2-bit dual-pane PE icon.
- **Dual-pane TUI** with keyboard and mouse support (click, double-click, right-click mark, wheel scroll, F-key bar).
- **Built-in Search (`Alt+F7` / `Ctrl+F`):** Recursive filename wildcard and case-insensitive file content search with instant jump or preview.
- **Built-in Viewer (`F3`) & Image Viewer:** Text/Hex viewer with search and wrap, plus built-in TrueColor half-block (`▀`) image viewer for **PNG, JPG, GIF, BMP, ICO, TGA, PPM/PGM** (with zoom & pan). Also opens automatically on `Enter`/double-click!
- **Built-in Text Editor (`F4` / `Shift+F4`):** Line-numbered UTF-8 editor with `Ctrl+S`/`F2` save, `F7`/`Ctrl+F` search, and unsaved-changes prompt. Opens automatically on `Enter`/double-click for `.md`, `.txt`, `.nfo`, source, and config files!
- **File operations:** Copy (`F5`, `Shift+F5`), Move/Rename (`F6`), Rename & File Attributes `[R/H/S/A]` (`Shift+F6` / `Alt+Enter`), New Directory (`F7`), Delete (`F8`/`Del`), Drive Switcher (`F2`, `Alt+F1`/`Alt+F2`).
- **Built-in ZIP browser & extractor:** Enter `.zip` archives like folders (`Enter`), view files/images directly (`F3`), copy selected files/folders out (`F5`), or extract the whole archive (`F9` / `Alt+F9`) via a custom pure-Rust RFC 1951 Deflate + ZIP64 reader.
- **Top menu bar, Live Clock & TrueColor themes:** 5 built-in themes (**Classic**, **Nord**, **Vampire**, **Synthwave**, **Gruvbox**) switchable via **Settings** or `Ctrl+T`, plus live date & clock in the top bar.
- **System Fetch (`Help -> System Fetch`):** Live-updating `neofetch`-style Windows system analyzer with retro 4-pane block logo, OS build, CPU + live %, RAM used/free/total, GPU/iGPU + VRAM (DXGI), physical SSD/HDD inventory + free space per volume, and live network RX/TX bandwidth.
- **Auto-detected English / Hungarian UI:** Automatically starts in Hungarian on Hungarian Windows (`GetUserDefaultUILanguage`), English otherwise, and can be switched anytime via **Settings -> Language** or `Ctrl+L`.
- **Persistent state:** Saves and restores left/right paths, cursor position, hidden-files toggle, theme, and language in `rcommander.ini` on exit.

## Building

Requires Rust with the `x86_64-pc-windows-gnu` target (`gcc` + `windres` from MinGW-w64):

```powershell
cargo test --lib
cargo build --release
```

The compiled binary is written to `target\x86_64-pc-windows-gnu\release\rcommander.exe`.
