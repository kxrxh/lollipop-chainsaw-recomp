# Build guide

The project commands use Python 3.10 or newer with no pip dependencies. Run them
from the repository folder, or pass the full path to `tools.py` from any directory.
Use `python3` instead of `python` where that is your interpreter's name.
For installation and play instructions, see the [README](../README.md).

The tooling runs on Windows, Linux and macOS. The playable game currently requires
Windows x64: the native game APIs, renderer and player tool bundles still need a
Linux/macOS port. The Rust launcher can be built on all three platforms.

## Build the launcher

```sh
python tools.py sdk
python tools.py launcher --package
```

Install Rust 1.95 or newer with Cargo and the platform's native build tools.
For a Windows player package, run the commands above with the MSVC Rust toolchain.
Output: `out/launcher/Lollipop Chainsaw Launcher.exe`, containing the patched
ReXGlue SDK, runtime DLLs, minimal LLVM 20.1.8, source kit and dependency notices.
Players do not need Visual Studio, LLVM, Rust, Python or .NET installed.

Cargo dependencies are recorded in `launcher/Cargo.lock`. Pass
`--sdk-directory <folder>` for an existing patched SDK, or
`--llvm-directory <LLVM bin or root>` if LLVM is not on PATH.
The SDK's patch identity must match the game sources.

For development on Windows, Linux or macOS:

```sh
cargo run --locked --manifest-path launcher/Cargo.toml
python tools.py launcher --tests
```

On macOS, create an app bundle with its Finder and Dock icon after building:

```sh
python tools.py launcher
python tools.py package-macos
```

Output: `out/launcher/Lollipop Chainsaw Launcher.app`. The packaging script also
accepts `--executable <path>` and `--output <app path>`.

Build output stays under `out/launcher/cargo/`. On Linux, install the native
build dependencies for `winit` (X11/Wayland and xkbcommon), fontconfig, OpenSSL development headers and the XDG
portal file picker used by `rfd`. macOS requires the Xcode command-line tools;
Windows requires the Visual Studio C++ build tools. Windows release packaging also
requires `rustup component add rust-docs` to include the Rust runtime notices. The launcher uses Slint's
OpenGL renderer for transparent window corners and native file dialogs. Headless UI
checks use the software renderer.

Development builds omit the SDK and compiler payloads. Installing or repairing a
Windows game requires the packaged launcher produced by `python tools.py launcher --package`.
Linux/macOS can navigate the launcher, read releases and manage an existing settings
profile; game installation, Play, shaders, DLC installation, shortcuts and launcher
self-update remain unavailable until native game tools and release packages exist.

`VERSION` sets the bundled recomp version; `launcher/VERSION` sets the launcher
version. Stable release tags use `vMAJOR.MINOR.PATCH`; development builds use `-dev`.

Setup installs the launcher in the game folder. Create a desktop shortcut during
setup or from **Game → Launch from your desktop → Create shortcut**. The shortcut opens the
launcher; select **Play** to start the game.

The selected game folder is saved in `launcher-data/game-location.txt` beside the
launcher. A launcher inside an installation uses that game folder.
Use **Locate game** to select an installation or if the saved folder has moved.

### Portable player setup

The **DLC** page imports Xbox 360 STFS costume packages for title
`565707D0`, from ZIPs or recursively from folders (including Xbox content-tree
folders). Imports are staged in `out/launcher/dlc/`, validated with the bundled
ReXGlue container reader, and installed under
`user/0000000000000000/565707D0/00000002/`, with metadata in the adjacent
`Headers/00000002/` folder. Installed packs are shared across local profiles.
Existing packages are kept; installing does not replace disc files or saves.
Close the game before installing, then restart it to load the packs.
The recomp opens installed content through the runtime and passes it to UE3's
native DLC manager at the main menu, so local packs load without Xbox LIVE.

Setup extracts the bundled SDK into `out/tools/sdk/<archive hash>/` and reuses it
on repair. It compiles the game locally from your disc; Git and an SDK build are
not required. The launcher contains no game files or generated translations.

Compatible installed tools are reused. Bundled LLVM is extracted into
`out/tools/packages/` by the Rust launcher, without requiring
`tar.exe` or `xz` on the player's computer. Missing CMake, Ninja, Microsoft C++
headers/libraries and Windows SDK files are downloaded there from pinned official
packages. Runtime DLLs are copied beside the game and SDK executables. No system
installers or administrator rights are required. Microsoft license terms are linked in setup.

Keep the launcher in a writable folder. `launcher-data/` holds its source cache and
preferences on Windows; game files, saves and settings stay in the selected
installation. macOS stores launcher data in
`~/Library/Application Support/Lollipop Chainsaw Recomp/launcher/`; Linux uses
`$XDG_DATA_HOME/lollipop-chainsaw-recomp/launcher/` or
`~/.local/share/lollipop-chainsaw-recomp/launcher/`.

## Supported game

Both supported discs are Xbox 360 releases with title ID `565707D0`.

| Edition | Media ID | Executable version | `default.xex` SHA-256 |
| --- | --- | --- | --- |
| International | `31BE13D9` | `0.0.0.2` | `A687F47D537B011600146C665E59F5D2B4D4243284799D84FEE7DA45CDD2DF26` |
| Japan Premium Edition | `3759EFF2` | `0.0.0.11` | `3AF1746B8D8E42F8E964AB89C9AEC2A7A387A0FCA02FEE068B1BB55A50DC86E7` |

Setup and manual builds reject other executables.
The launcher and `tools.py build` automatically choose the matching code-generation
manifest. Direct ReXGlue invocations must use `lollipop_japan_manifest.toml` for the
Japanese Premium Edition.

Choose **Game settings → General → Text language / Audio language**, then **Save settings** before
launching. Only languages present on the installed disc are offered:

- International: English, French, German, Italian, Spanish, Latin American Spanish,
  Brazilian Portuguese and Russian.
- Japan Premium Edition: English and Japanese. Other regional coalesced files on
  this disc contain Japanese fallback game text.

Text is stored in `user/pc-settings.toml` as `lollipop_language` and applies
on the next launch. Saving in-game settings keeps it; Recommended resets graphics
and display settings while preserving both language selections.

The international disc supplies English speech. Japan Premium includes English
and Japanese dialogue packages and native voice-selection functions, but those
functions normally check the text locale. The launcher can override the sound
manager's voice locale independently with `lollipop_voice_language` (`INT` for
English, `JPN` for Japanese, or `auto` for the game's existing voice setting).
Only installed voice packages are offered. Both selectors apply on the next launch
and are intentionally absent from the in-game menu. Text languages do not add new
spoken-language recordings.

## Manual build

### Requirements

- Python 3.10 or newer and Git on PATH.
- Visual Studio 2022 Build Tools: x64 C++ tools, Windows SDK, CMake and Ninja.
- [LLVM 20.1.8](https://github.com/llvm/llvm-project/releases/tag/llvmorg-20.1.8).
- The supported disc files.

The scripts initialize the Visual Studio environment. If LLVM is not on PATH,
pass `--llvm-directory "C:/Program Files/LLVM/bin"` to `sdk` or `build`.
The SDK shader toolchain uses the same Python interpreter that runs `tools.py`.
On Linux/macOS the SDK command discovers native Clang, CMake and Ninja on PATH;
install those and the SDK's platform development libraries before building it.

### Import the game

For an extracted folder containing `default.xex`, `AshGame/` and `Engine/`:

```sh
python tools.py import-game --input "D:/Disc Dumps/Lollipop Chainsaw"
```

For an ISO, install [extract-xiso](https://github.com/XboxDev/extract-xiso):

```sh
python tools.py import-game --input "D:/Disc Dumps/Lollipop Chainsaw.iso" --extract-xiso "D:/Tools/extract-xiso.exe"
```

The importer validates the executable and writes to `game/`. It preserves the
source and refuses to overwrite an existing destination. Partial imports stay
in an `import-*` folder beside the destination. Unpack archives before importing.
To validate an existing import, run `python tools.py import-game --input ./game`.

### Build and run

```sh
python tools.py sdk
python tools.py build
python tools.py run
```

The SDK script downloads ReXGlue 0.11.0 at
`a3e1d82678ca20d68d4837a8e9ee4652ff073745`, applies the patches in `patches/`,
and installs to `out/sdk-0.11.0/`. It fetches the pinned Vulkan 1.4.313 headers
and Vulkan Memory Allocator 3.3.0 for the Windows SDK build. The new
versioned SDK source, build and install directories leave earlier checkouts
and caches intact. `python tools.py build` validates the executable, updates generated
C++, builds changed sources and runs CTest. Unchanged translations and compiled
objects are reused. For launch behavior and shader caches, see
[shader preparation](COMPATIBILITY.md#shader-preparation).

Start the game through **Lollipop Chainsaw Launcher → Play**. Opening the game
executable without a game path displays instructions to use the launcher.
For source development, `python tools.py run` supplies the game, save and cache
paths; custom runtime arguments remain supported.

Windows game executables and helper tools use UTF-8 for paths, including accented
characters, non-Latin scripts and emoji. This requires Windows 10 version 1903 or
newer; no change to the Windows system locale is needed.

The launcher and run script continue to use the installation's user and cache
directories. Existing saves and their headers remain readable in place.
Custom runtime launches without save/cache arguments default to
`Documents/lollipop` for saves and the user directory's `cache` subfolder.
Advanced configuration is loaded from `lollipop.toml` beside the EXE.

### Custom paths

```sh
python tools.py build --game-directory "E:/Games/My Disc Dump" --sdk-directory "E:/SDKs/rexglue"
python tools.py run --game-directory "E:/Games/My Disc Dump"
```

| Command after `python tools.py` | Path parameters |
| --- | --- |
| `import-game` | `--input`, `--destination`, `--extract-xiso` |
| `sdk` | `--source-directory`, `--install-directory`, `--build-directory`, `--llvm-directory` |
| `build` | `--game-directory`, `--sdk-directory`, `--generated-directory`, `--build-directory`, `--llvm-directory` |
| `run` | `--game-directory`, `--user-directory`, `--cache-directory`, `--build-directory` |
| `launcher` | `--output`, `--sdk-directory`, `--llvm-directory` |

Use the same `--build-directory` for build and launch. Separate runtime flags with
`--`, for example `python tools.py run -- --lollipop_fps=60`.
Defaults are checkout-relative; explicit paths are relative to your current directory.
Game build output is `out/build/<host>-release/`; SDK installs use
`out/sdk-0.11.0/` on Windows and `out/sdk-0.11.0-<host>/` on other hosts.
Use `python tools.py --help` or `python tools.py <command> --help` for all options.

Direct CMake builds need `rexglue_DIR`, `LOLLIPOP_GAME_DIR`,
`LOLLIPOP_GENERATED_DIR` and `LOLLIPOP_MANIFEST`. `python tools.py build` writes a manifest
with the chosen paths into its build directory.

## Files and logs

Paths are relative to the checkout or chosen install folder.

| Location | Contents |
| --- | --- |
| `game/` | Imported disc files |
| `user/` | Saves and `pc-settings.toml` |
| `cache/` | Shader and UI artwork caches |
| `out/generated/` | Generated C++ |
| `out/source/` | Stable game source kit used by launcher builds |
| `out/tools/sdk/` | Bundled SDK unpacked by player setup |
| `out/tools/`, `out/sdk-0.11.0/` | Compiler packages and the developer-built SDK |
| `out/build/` | SDK, game and test builds |
| `out/build/win-amd64-release/lollipop.exe` | Playable game |
| `out/build/win-amd64-release/lollipop_shader_tool.exe` | Exports a pipeline report from the local shader cache |
| `out/launcher/latest.log` | Setup and launcher log |
| `out/build/win-amd64-release/recomp-version.txt` | Installed recomp version, published with the game |
| `out/build/win-amd64-release/logs/` | Game logs; override with `--log_file` |
| `cache/shader-precompile.log` | Prepare shaders log |

The launcher caches its source kit under `launcher-data/source/` beside its EXE.

## Setup and build problems

### Launcher setup

Setup writes its log to `out/launcher/latest.log` in the installation folder.

| Symptom | What to try |
| --- | --- |
| Setup stopped halfway | Reopen the launcher and select the same destination. If the disc was imported, choose **Updates → Update game** (or **Repair game** when the versions match). Otherwise, select the same ISO again. |
| Preparing game tools failed | Download a fresh copy of the launcher and retry. |
| A tool download failed | Check your connection and free disk space, then retry. Setup reuses verified downloads. |
| Install folder rejected | For a new install, choose an empty, writable folder. Close the game and any other launcher windows. |
| Unsupported or incomplete disc | Check the [supported disc identifiers](#supported-game). For an extracted copy, verify the `default.xex` hash and that `AshGame/` and `Engine/` are present. Re-extract from the supported disc if needed. |
| Ninja reports `build.ninja` is still dirty after 100 tries | Update the launcher, then run **Repair**. |

### Manual builds

- **Missing compiler.** Check the [required tools](#requirements). If LLVM is installed elsewhere, pass its path with `--llvm-directory`.
- **Paths point to an old checkout.** Rerun `python tools.py build`. If you moved the SDK, build it in a fresh build directory.
- **Ninja keeps regenerating `build.ninja`.** Check Windows date and time synchronization. Files dated in the future can trigger this loop.

If an SDK patch fails to apply, build in fresh directories to keep the existing checkout intact.

```sh
python tools.py sdk --source-directory out/tools/rexglue-clean --build-directory out/build/sdk-clean
python tools.py build
```

## Updating or removing an installation

1. Close the game. In **Updates**, select **Update launcher**. The launcher verifies the download and restarts. On launcher 0.2.4 or earlier, download the latest launcher manually and use **Locate game** to select your installation.
2. Select **Updates → Update game** (or **Repair game** when the versions match) to update the game itself. Repair reuses the imported disc and preserves saves, settings and bindings. If interrupted, run Repair again.

A new SDK or compiler may require a full rebuild. Keep `out/source/`,
`out/generated/` and `out/build/game-compile/` to reuse previous build work.

Before moving or removing the installation, back up `user/`. It contains your saves and settings.
