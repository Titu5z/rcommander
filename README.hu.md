<div align="center">

<img src="assets/rcommander-icon.png" alt="Rcommander Ikon" width="96" height="96" />

# Rcommander

**Brutálisan kicsi, külső függőségek nélküli kétpaneles Total Commander-szerű terminálos fájlkezelő Windowsra — `#![no_std]` Rust nyelven.**

[![Verzió](https://img.shields.io/badge/verzió-v0.6.0-00d8ff?style=flat-square)](https://github.com/Titu5z/rcommander/releases/tag/v0.6.0)
[![Platform](https://img.shields.io/badge/platform-Windows%20x64-0a1a38?style=flat-square)](https://github.com/Titu5z/rcommander/releases)

**Készítette:** Titusz &nbsp;|&nbsp; **Dátum:** 2026-12-16 &nbsp;|&nbsp; **[`rcommander.exe` letöltése](https://github.com/Titu5z/rcommander/releases/tag/v0.6.0)**

[English (`README.md`)](README.md) &nbsp;•&nbsp; **🇭🇺 Magyar**

</div>

---

## Képernyőképek

| Kétpaneles fájlkezelő (`Nord` téma) | Élő rendszerelemző (`Súgó → Rendszerinfo`) |
| :---: | :---: |
| ![Rcommander főablak](assets/screenshot-main.png) | ![Rcommander System Fetch](assets/screenshot-fetch.png) |

---

## Áttekintés

Az **Rcommander** egyetlen, külső DLL-ektől és Rust crate-ektől mentes `.exe` fájl (`rcommander.exe`), amely a klasszikus Norton/Total Commander kétpaneles munkafolyamatát kínálja Windows konzolban. `#![no_std]` + `alloc` környezetben, közvetlen Win32 / ntdll / DXGI / IPHelper hívásokkal készül.

## Főbb képességek

- **Kétpaneles felület:** Egymás melletti fájl- és mappalisták billentyűzetes és egeres vezérléssel, rendezéssel, rejtett fájlok szűrésével és gépeléses gyorsugrással.
- **Alapvető műveletek és attribútumok:** Másolás (`F5`, `Shift+F5`), áthelyezés (`F6`), új mappa (`F7`), törlés (`F8`/`Del`), meghajtóválasztó (`F2`, `Alt+F1`/`Alt+F2`), valamint együttes **átnevezés és `[R/H/S/A]` attribútum-szerkesztő** (`Shift+F6` / `Alt+Enter`).
- **Teljes belső ZIP tömörítő és kicsomagoló:** `Enter`-rel mappaként nyitható a `.zip`, `F3`-mal megtekinthetők a benne lévő fájlok és képek, `F5`-tel kimásolhatók a kijelölt elemek, `F9`-cel kicsomagolható a teljes archívum, **`Alt+F5` / `Shift+F9`** kombinációval pedig saját belső RFC 1951 Deflate kompresszorral csomagolhatók `.zip`-be a kijelölt fájlok és mappák.
- **Fájl- és tartalomkereső (`Alt+F7` / `Ctrl+F`):** Rekurzív keresés fájlnév-minta és belső szöveg alapján.
- **Beépített szövegszerkesztő (`F4`, új fájl: `Shift+F4`):** Sorszámozott UTF-8 szerkesztő mentési megerősítéssel; az `.md`, `.txt`, `.nfo`, konfigurációs és forrásfájlok `Enter`-re is közvetlenül ebben nyílnak meg.
- **TrueColor képnézegető (`F3` / `Enter`):** Saját **PNG, JPG (baseline), GIF, BMP, ICO, TGA, PPM/PGM** dekóder, félblokkos (`▀`) 24-bites TrueColor megjelenítéssel, nagyítással és görgetéssel.
- **Élő System Fetch (`Súgó → Rendszerinfo`):** Részletes hardverelemző élő CPU %-kal, használt/szabad RAM-mal, GPU/iGPU + VRAM adattal, SSD/HDD leltárral, kötetenkénti szabad hellyel és élő hálózati `↓/↑` sávszélességgel.
- **Automatikus frissítés (`Súgó → Frissítés ellenőrzése`):** Háttérben futó időszakos GitHub verzióellenőrzés WinHTTP-n keresztül, és egygombos (`Enter`/`F`/`U`) önfrissítés újraindítással.
- **Témák, élő óra és automatikus nyelv:** 5 TrueColor téma (**Classic**, **Nord**, **Vampire**, **Synthwave**, **Gruvbox**), élő óra a menüsorban, magyar Windowson automatikus magyar indulás (`Ctrl+L` váltás), és megbízható pozíciómentés a `rcommander.ini`-be.

## Fordítás és tesztelés

```powershell
cargo test --lib
cargo build --release
```
