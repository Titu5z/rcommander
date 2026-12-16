<div align="center">

<img src="assets/rcommander-icon.png" alt="Rcommander Icon" width="96" height="96" />

# Rcommander

**Ultra-compact, zero-dependency dual-pane terminal file manager for Windows — built in `#![no_std]` Rust.**

[![Version](https://img.shields.io/badge/version-v0.6.0-00d8ff?style=flat-square)](https://github.com/Titu5z/rcommander/releases/tag/v0.6.0)
[![Platform](https://img.shields.io/badge/platform-Windows%20x64-0a1a38?style=flat-square)](https://github.com/Titu5z/rcommander/releases)
[![Rust](https://img.shields.io/badge/Rust-no__std%20%2B%20alloc-ffd23f?style=flat-square)](#architecture--optimization)

**Author:** Titusz &nbsp;|&nbsp; **Release Date:** 2026-12-16 &nbsp;|&nbsp; **[Download `rcommander.exe`](https://github.com/Titu5z/rcommander/releases/tag/v0.6.0)**

[English](#english) &nbsp;•&nbsp; [Magyar (lentebb)](#magyar) &nbsp;•&nbsp; [Teljes magyar leírás (`README.hu.md`)](README.hu.md)

</div>

---

## Screenshots

| Dual-Pane File Manager (`Nord` Theme) | Built-in Live System Fetch (`Help → System Fetch`) |
| :---: | :---: |
| ![Rcommander Dual Pane](assets/screenshot-main.png) | ![Rcommander System Fetch](assets/screenshot-fetch.png) |

---

<a id="english"></a>

## English

### Overview

**Rcommander** is a single-executable (`rcommander.exe`) Total Commander-inspired dual-pane console file manager for Windows. Written in `#![no_std]` Rust using `alloc` and direct Win32 / ntdll / DXGI / IPHelper FFI calls with zero external crates, it delivers instant startup, minimal memory usage, and rich built-in tools.

### Key Features

| Category | Capabilities |
| :--- | :--- |
| **Dual-Pane TUI** | Side-by-side panels, keyboard + mouse support (click, double-click, right-click mark, wheel scroll, F-key bar), sorting (`Name`, `Ext`, `Date`, `Size`), hidden files toggle, and quick prefix jump. |
| **File & Attribute Ops** | Copy (`F5`, `Shift+F5`), Move (`F6`), New Folder (`F7`), Delete (`F8`/`Del`), Drive Switcher (`F2`, `Alt+F1`/`Alt+F2`), plus **Rename & `[R/H/S/A]` Attributes Editor** (`Shift+F6` / `Alt+Enter`, single or batch). |
| **Built-in ZIP Engine (Pack & Unpack)** | Enter `.zip` archives like directories (`Enter`), preview files/images inside (`F3`), copy selected items out (`F5`), extract the full archive (`F9`/`Alt+F9`), or **pack selected files/folders into a new `.zip` (`Alt+F5` / `Shift+F9`)** using a custom pure-Rust RFC 1951 Deflate LZ77 compressor & reader (zero external tools). |
| **Search (`Alt+F7`)** | Recursive filename wildcard and case-insensitive file content search with instant panel jump (`Enter`) or preview (`F3`). |
| **Built-in Editor (`F4`)** | UTF-8 line-numbered text editor with `Ctrl+S`/`F2` save, `F7`/`Ctrl+F` search, and unsaved-changes prompt. Opens `.md`, `.txt`, `.nfo`, config, and source files directly on `Enter` / double-click. |
| **Built-in Image Viewer (`F3`)** | Pure-Rust decoders for **PNG, JPG (baseline), GIF, BMP, ICO, TGA, PPM/PGM**, rendered in crisp 24-bit TrueColor half-blocks (`▀`) with fit-to-screen (`Space`), zoom (`+`/`-`), pan (arrows), and hex view (`H`). |
| **System Fetch** | `neofetch`-style live analyzer under **Help → System Fetch**: 4-pane Windows logo, OS build, CPU model/cores + live `%`, RAM used/free/total, GPU/iGPU + VRAM, physical SSD/HDD inventory + free space per volume, and live network `↓/↑` bandwidth. |
| **Auto-Updater** | Periodically checks GitHub Releases in the background via WinHTTP (`Help → Check for Updates`) and supports one-key self-update & restart (`Enter`/`U`). |
| **Themes, Clock & i18n** | Top menu bar (`Alt+M` / `F12`) with live date/clock and 5 TrueColor themes (**Classic**, **Nord**, **Vampire**, **Synthwave**, **Gruvbox**). Auto-detects Hungarian vs English Windows on first launch (`Ctrl+L` to toggle). |
| **State Persistence** | Automatically saves left/right folders, cursor item, active pane, hidden toggle, theme, and language to `rcommander.ini` on navigation, idle ticks, `F10` quit, and window close (`[X]`). |

### Keyboard Shortcuts

| Shortcut | Action |
| :--- | :--- |
| `Tab` / `Arrows` / `PgUp` / `PgDn` | Switch pane / navigate list |
| `Enter` / `Backspace` | Open folder, `.zip`, built-in editor (`.md`/`.txt`/`.nfo`/code), or image viewer / parent dir |
| `Ins` / `Space` / `+` / `-` / `*` / `Ctrl+A` | Toggle mark / wildcard select / deselect / invert / select all |
| `F1` / `F2` | Help / Drive selector (`Alt+F1` left, `Alt+F2` right) |
| `F3` / `F4` / `Shift+F4` | Built-in Viewer (Text/Hex/Image) / Built-in Editor / New file |
| `F5` / `F6` / `Shift+F6` | Copy / Move / Rename & Attributes (`R/H/S/A`, also `Alt+Enter`) |
| `F7` / `F8` (`Del`) | New Directory / Delete |
| `Alt+F5` (`Shift+F9`) / `F9` (`Alt+F9`) | **Pack selected files/folders to `.zip`** / Extract `.zip` |
| `Alt+F7` / `Ctrl+F` | Recursive file & content search |
| `Ctrl+F3..F7` / `Ctrl+H` / `Ctrl+U` | Sort by Name, Ext, Date, Size, Unsorted / Toggle hidden / Swap panes |
| `Alt+M` / `F12` / `Ctrl+T` / `Ctrl+L` | Top Menu / Cycle TrueColor Theme / Toggle EN–HU Language |
| `F10` / `Alt+X` / `Ctrl+Q` | Quit (saving current state) |

### Architecture & Optimization

- `#![no_std]` + `extern crate alloc` with a custom `WinHeap` allocator backed directly by Win32 `HeapAlloc` / `HeapReAlloc` / `HeapFree`.
- Zero third-party Cargo dependencies (`KERNEL32.dll`, `msvcrt.dll`, `SHELL32.dll` static imports; optional dynamic loading for `dxgi.dll` and `iphlpapi.dll`).
- Compiled with `opt-level = "z"`, fat LTO, single codegen unit, `panic = "abort"`, symbol stripping, and an embedded 2-bit PE icon resource (`assets/rcommander.rc` + `assets/rcommander.ico`).

### Building from Source

Requires Rust (`x86_64-pc-windows-gnu` target) and MinGW-w64 (`gcc` + `windres`):

```powershell
cargo test --lib
cargo build --release
```

Output binary: `target\x86_64-pc-windows-gnu\release\rcommander.exe`

---

<a id="magyar"></a>

## Magyar

### Áttekintés

Az **Rcommander** egyetlen futtatható `.exe` fájlba (`rcommander.exe`) fordított, Total Commander-ihletésű, kétpaneles terminálos fájlkezelő Windowsra. Külső Rust csomagok nélkül, `#![no_std]` + `alloc` környezetben, közvetlen Win32 API hívásokkal készül a maximális sebesség és minimális erőforrás-használat érdekében.

### Főbb funkciók

| Kategória | Képességek |
| :--- | :--- |
| **Kétpaneles felület** | Egymás melletti panelek teljes billentyűzet- és egértámogatással (kattintás, dupla kattintás, jobb gombbal kijelölés, görgetés, F-billentyű sáv), rendezés (`Név`, `Kiterjesztés`, `Dátum`, `Méret`), rejtett fájlok kapcsolása és gépeléses gyorsugrás. |
| **Fájl- és attribútumműveletek** | Másolás (`F5`, `Shift+F5`), áthelyezés (`F6`), új mappa (`F7`), törlés (`F8`/`Del`), meghajtóválasztó (`F2`, `Alt+F1`/`Alt+F2`), valamint **Átnevezés és `[R/H/S/A]` attribútum-szerkesztő** (`Shift+F6` / `Alt+Enter`, egyesével vagy kötegelten). |
| **Beépített ZIP tömörítő és kicsomagoló** | A `.zip` archívumok mappaként böngészhetők (`Enter`), a bennük lévő fájlok/képek megtekinthetők (`F3`), a kijelölt elemek kimásolhatók (`F5`), a teljes archívum kicsomagolható (`F9`/`Alt+F9`), valamint a kijelölt fájlok és mappák **közvetlenül tömöríthetők saját `.zip` archívumba (`Alt+F5` / `Shift+F9`)** a beépített RFC 1951 Deflate LZ77 kompresszorral (külső program nélkül). |
| **Fájl- és tartalomkereső (`Alt+F7`)** | Rekurzív keresés fájlnév-minta és fájlon belüli szöveg alapján, azonnali ugrással (`Enter`) vagy előnézettel (`F3`). |
| **Beépített szövegszerkesztő (`F4`)** | Sorszámozott UTF-8 szerkesztő (`Ctrl+S`/`F2` mentés, `F7`/`Ctrl+F` keresés, mentetlen módosítás figyelmeztetés). Az `.md`, `.txt`, `.nfo`, konfigurációs és forrásfájlok `Enter`-re vagy dupla kattintásra közvetlenül ebben nyílnak meg. |
| **TrueColor képnézegető (`F3`)** | Saját dekóder **PNG, JPG (baseline), GIF, BMP, ICO, TGA, PPM/PGM** képekhez, félblokkos (`▀`) 24-bites TrueColor megjelenítéssel, nagyítással (`+`/`-`), mozgatással (nyilak), igazítással (`Space`) és hex nézettel (`H`). |
| **Élő System Fetch** | A **Súgó → Rendszerinfo (Élő Fetch)** ablakban `neofetch` stílusú hardverelemző: 4-paneles Windows logó, OS build, CPU típus/magszám + élő terhelés `%`, használt/szabad/teljes RAM, GPU/iGPU + VRAM, fizikai SSD/HDD leltár + kötetenkénti szabad hely és élő hálózati `↓/↑` sávszélesség. |
| **Automatikus frissítő** | Időnként a háttérben ellenőrzi a GitHub kiadásokat WinHTTP-n keresztül (**Súgó → Frissítés ellenőrzése**), és egy gombnyomással (`Enter`/`F`/`U`) letölti, kicseréli és újraindítja önmagát. |
| **Témák, óra és lokalizáció** | Felső menüsor (`Alt+M` / `F12`) élő dátummal és órával, 5 TrueColor témával (**Classic**, **Nord**, **Vampire**, **Synthwave**, **Gruvbox**). Magyar Windowson automatikusan magyarul indul, máshol angolul (`Ctrl+L` váltja). |
| **Állapotmentés** | A két panel útvonala, az aktuális fájlpozíció, a téma és a nyelv azonnal mentődik a `rcommander.ini`-be mappaváltáskor, üresjáratban, `F10` kilépéskor és ablakbezáráskor (`[X]`) is. |

### Gyorsbillentyűk

| Billentyű | Művelet |
| :--- | :--- |
| `Tab` / `Nyilak` / `PgUp` / `PgDn` | Panelváltás / navigáció a listában |
| `Enter` / `Backspace` | Mappa / `.zip` megnyitása, belső szerkesztő (`.md`/`.txt`/`.nfo`/kód), képnézegető / szülőmappa |
| `Ins` / `Space` / `+` / `-` / `*` / `Ctrl+A` | Kijelölés / minta szerinti kijelölés / levétel / megfordítás / összes kijelölése |
| `F1` / `F2` | Súgó / Meghajtóválasztó (`Alt+F1` bal, `Alt+F2` jobb) |
| `F3` / `F4` / `Shift+F4` | Beépített néző (Szöveg/Hex/Kép) / Beépített szerkesztő / Új fájl |
| `F5` / `F6` / `Shift+F6` | Másolás / Áthelyezés / Átnevezés és attribútumok (`R/H/S/A`, `Alt+Enter` is) |
| `F7` / `F8` (`Del`) | Új mappa / Törlés |
| `Alt+F5` (`Shift+F9`) / `F9` (`Alt+F9`) | **Tömörítés saját `.zip` archívumba** / `.zip` kicsomagolása |
| `Alt+F7` / `Ctrl+F` | Rekurzív fájlnév- és tartalomkeresés |
| `Ctrl+F3..F7` / `Ctrl+H` / `Ctrl+U` | Rendezés (Név, Kit., Dátum, Méret, Rendezetlen) / Rejtettek / Panelek cseréje |
| `Alt+M` / `F12` / `Ctrl+T` / `Ctrl+L` | Felső menüsor / Téma váltása / Magyar–Angol nyelvváltás |
| `F10` / `Alt+X` / `Ctrl+Q` | Kilépés (az aktuális állapot mentésével) |

### Fordítás forrásból

Rust (`x86_64-pc-windows-gnu`) és MinGW-w64 (`gcc` + `windres`) szükséges:

```powershell
cargo test --lib
cargo build --release
```

A lefordított program: `target\x86_64-pc-windows-gnu\release\rcommander.exe`
