# OVERDOSE

**[Magyar leírás lent](#magyarul)**

OVERDOSE is a standalone Windows x64 launcher and Xbox Series compatibility layer. It runs the title from a copy you supply, with a redesigned launcher, a performance page, and a new in-game overlay.

**This repository and its packages contain no original game files, game code, game assets, saves, caches, or proprietary SDK binaries.** Supply your own copy of the Xbox Series title. The project is independent of the game's developer and publisher.

## What is new

- **Launcher:** Onyx and OVERDOSE themes, a new logo and launch animation, a **Performance** page with a graph of every play session, and playtime tracking.
- **In-game overlay:** the F10 settings menu and the F9 performance panel as glass cards with a real typeface, rounded corners, sliders and switches. The game picture shows blurred through them.
- **Hungarian:** the launcher and the in-game overlay speak Hungarian when the launcher is set to Hungarian (or to the system language on a Hungarian Windows).
- **Simple and Advanced:** F10 opens on the settings that matter most; **M** shows all of them.
- **Bug reports:** **Ctrl+F12** saves a folder with your settings, logs and a summary, ready to attach to an issue.

## Download

Until the first release, every push builds a portable package: open the latest successful run under [Actions](../../actions/workflows/overdose-build.yml) and download the `overdose-windows-…` artifact (you need to be signed in to GitHub). Extract it to a writable folder outside your game directory.

## Requirements

- Windows 10 or 11 x64, a CPU with AVX2.
- **NVIDIA GeForce RTX** is the tested configuration. AMD Radeon RDNA 2 and newer is experimental.
- A Direct3D 12 GPU and driver with enhanced barriers, Shader Model 6.6, Resource Binding Tier 3 and 32-lane waves. Ray tracing needs DXR.
- The launcher's **Runtimes** page downloads the Direct3D 12 Agility SDK and the optional DLSS, FidelityFX, Streamline and SDL3 files.

## Quick start

1. Start the launcher (the files are still named `vodka-launcher.exe` and `vodka.exe`; they will be renamed).
2. On **Play**, choose your game folder, then install the recommended files under **Runtimes**.
3. Press **Play**. In the game, **F10** opens the settings, **F9** the performance panel.

| Key | In the game |
|---|---|
| F10 | Settings menu |
| F9 | Performance panel |
| Tab, ← → | Next / previous page |
| M | Simple / Advanced |
| Ctrl+F12 | Save a bug report |

Safety switches: `LARP_OVERLAY_GLASS=0` turns off the glass blur, `LARP_OVERLAY_STYLE=classic` brings back the old grid overlay.

## Reporting problems

Open an [issue](../../issues) and attach the folder Ctrl+F12 saved (zip it first). It is in `bug-reports` in the launcher's data folder.

---

## Magyarul

Az OVERDOSE egy önálló Windowsos launcher és Xbox Series kompatibilitási réteg. A játékot a saját példányodból futtatja, új kinézetű launcherrel, teljesítmény oldallal és új játékbeli menüvel.

**A tároló és a csomagok nem tartalmaznak eredeti játékfájlt, játékkódot vagy -tartalmat.** A játékot neked kell biztosítanod.

**Letöltés:** az első kiadásig minden feltöltés után elkészül egy hordozható csomag. Az [Actions](../../actions/workflows/overdose-build.yml) oldalon nyisd meg a legutóbbi sikeres futást, és töltsd le az `overdose-windows-…` fájlt (ehhez be kell lépned a GitHubra). Csomagold ki egy írható mappába, a játék mappáján kívül.

**Játékban:** F10 a beállítások, F9 a teljesítménypanel, Tab a lapváltás, M az Egyszerű/Haladó nézet, Ctrl+F12 a hibacsomag mentése.

**Hibabejelentés:** nyiss egy [issue-t](../../issues), és csatold a Ctrl+F12-vel mentett mappát (előtte tömörítsd zipbe).

---

<sub>OVERDOSE is based on VODKA by skuza (https://github.com/skuza-oss/vodka), itself a fork of `larp`, and is distributed under the same license, GPL-3.0-or-later (see `LICENSE`).</sub>
