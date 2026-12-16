# Rcommander

Ultra-compact (~114 KB), zero-dependency (`#![no_std]` + `alloc` + pure Win32 API) dual-pane Total Commander-style terminal file manager for Windows, written in Rust.

**Author:** Titus  
**Version:** v0.1.0 (2026-12-16)

## Features

- **Single tiny executable** (~114 KB `rcommander.exe`) with zero external crates and an embedded 2-bit dual-pane PE icon.
- **Dual-pane TUI** with keyboard and mouse support (click, double-click, right-click mark, wheel scroll, F-key bar).
- **Basic file operations:** View (`F3`, text + hex + search), Edit (`F4`), Copy (`F5`, `Shift+F5`), Move/Rename (`F6`), Rename & File Attributes `[R/H/S/A]` (`Shift+F6` / `Alt+Enter`), New Directory (`F7`), Delete (`F8`/`Del`), Drive Switcher (`F2`, `Alt+F1`/`Alt+F2`).
- **Built-in ZIP browser & extractor:** Enter `.zip` archives like folders (`Enter`), view files directly (`F3`), copy selected files/folders out (`F5`), or extract the whole archive (`F9` / `Alt+F9`) via a custom pure-Rust RFC 1951 Deflate + ZIP64 reader.
- **Top menu bar & TrueColor themes:** 5 built-in themes (**Classic**, **Nord**, **Vampire**, **Synthwave**, **Gruvbox**), switchable via **Settings** menu (`Alt+M` / `F12`) or `Ctrl+T`.
- **English / Hungarian UI:** Switchable live via **Settings -> Language** or `Ctrl+L`.
- **Persistent state:** Automatically saves and restores left/right paths, cursor position, hidden-files toggle, theme, and language in `rcommander.ini` on exit.

## Building

Requires Rust with the `x86_64-pc-windows-gnu` target (`gcc` + `windres` from MinGW-w64):

```powershell
cargo test --lib
cargo build --release
```

The compiled binary is written to `target\x86_64-pc-windows-gnu\release\rcommander.exe`.
