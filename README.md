# Lollipop Chainsaw Recomp

<a href="https://recomplauncher.com/game/lollipop-chainsaw-recomp"><picture><source media="(prefers-color-scheme: dark)" srcset="https://recomplauncher.com/assets/press/launcher/badge-light.svg"><img alt="Get it on RecompLauncher" src="https://recomplauncher.com/assets/press/launcher/badge-dark.svg" height="24"></picture></a>
<a href="https://playported.com/ports/1613-lollipop-chainsaw/"><img src="https://playported.com/badge.svg" alt="Listed on PlayPorted" height="24"></a>

<p align="center">
  <img src="assets/banner.png" alt="Lollipop Chainsaw Recomp" width="100%">
</p>

Lollipop Chainsaw recompiled for Windows and x86-64 Linux.

- Press **F6** for health, medal, and Star Soul cheats.
- Change resolution, adjust frame rate, or toggle film grain while playing.
- Choose text and audio languages in **Game settings → General** in the launcher.

## Getting started

Download the [launcher for your platform](https://github.com/kxrxh/lollipop-chainsaw-recomp/releases/latest).
On Linux, follow the [native Linux setup](docs/COMPATIBILITY.md#native-linux) for Vulkan
or the [Steam Proton instructions](docs/COMPATIBILITY.md#steam-proton) for the Windows build.
Setup requires internet access and an ISO of the
[supported Xbox 360 disc](docs/BUILDING.md#supported-game).
The Japanese Premium Edition is also supported. Unpack `.7z` archives before
selecting the ISO; the launcher lists the languages included on your disc.

RecompLauncher's Easy Setup accepts a supported ISO or extracted Xbox 360 folder,
builds the game, and starts it directly. It keeps saves, settings, logs and build
files in `recompdata/` inside its installation. RecompLauncher manages updates;
existing standalone installations keep their current data paths.

Installation and game updates prepare shaders before reporting that the game is
ready. This can take several minutes; later launches reuse the local cache.

RecompLauncher receives the original Xbox 360 achievement names, descriptions and
gamerscore from your disc, plus new unlocks while you play. Existing local unlocks
are imported as earlier (Casual); opening the cheat menu or enabling a cheat makes
the session Casual until restart, with no Ranked leaderboard credit. Your local
achievement save is kept.

## Updates

When a new stable release is available, the launcher shows a notice at startup.
Select the notice to open Updates; **Release notes** opens the notes in a dialog.
A dot on the Updates icon stays visible while a launcher or game update is available.

- To update the launcher, select **Updates → Update launcher**.
- If a game update is available, select **Updates → Update game**. The launcher shows your installed version and the available update.

Updates keep your saves and settings.

## Launcher

![Launcher overview with the game ready to play](docs/screenshots/launcher-home.jpg)

## DLC

Install your own Xbox 360 costume DLC from **DLC** in the launcher.
Choose one or more ZIPs, or a folder containing the original packages, review the
detected packs, then select **Install**. Restart the game to use your costumes.
Existing packs and saves are kept.

## Help

- [Compatibility and known issues](docs/COMPATIBILITY.md) · [Default controls](docs/COMPATIBILITY.md#controls)
- [Setup errors](docs/BUILDING.md#setup-and-build-problems) · [Update or repair](docs/BUILDING.md#updating-or-removing-an-installation)
- [Stutter, crashes and input problems](docs/COMPATIBILITY.md#gameplay-problems)

To build from source or contribute a fix, see the [build guide](docs/BUILDING.md)
and [development guide](docs/DEVELOPMENT.md).

## Credits

By [kxrxh](https://github.com/kxrxh). Built with
[ReXGlue](https://github.com/rexglue/rexglue-sdk) and Xenia.
[BSD-3-Clause](LICENSE) · [Credits and artwork notices](THIRD_PARTY.md).
