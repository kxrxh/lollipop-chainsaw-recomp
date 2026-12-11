# Build guide

For installation and play, see the [README](../README.md). Run these commands from
the checkout, or pass the full path to `tools.py`. Use `python3` where needed.

## Requirements

- Python 3.10+, Git, Rust 1.95+ with Cargo.
- Windows x64 requires [LLVM 22.1.8](https://github.com/llvm/llvm-project/releases/tag/llvmorg-22.1.8), Visual Studio 2022 Build Tools with x64 C++ tools, Windows SDK, CMake 3.25+ and Ninja. Use the MSVC Rust toolchain.
- Native Linux requires LLVM 20.1.8, x86-64, Vulkan drivers and the packages below.

Pass `--llvm-directory <LLVM root or bin>` to `sdk`, `build` or `launcher` if LLVM
is not on PATH. The Windows scripts load the Visual Studio environment.

## Linux build dependencies

On Ubuntu 24.04, install LLVM 20.1.8 from the [LLVM repository](https://apt.llvm.org/)
and the [SDK build dependencies](https://github.com/rexglue/rexglue-sdk/blob/v0.14.0/.github/actions/setup-toolchain/action.yml).
The game and launcher also need these packages.

```sh
sudo apt install clang-20 lld-20 cmake ninja-build g++-13 pkg-config libcairo2-dev libssl-dev libvulkan-dev libxkbcommon-x11-0
```

For versioned Clang installations, pass `--llvm-directory /usr/lib/llvm-20`.
The launcher additionally needs fontconfig, X11/Wayland development libraries and
an XDG portal file picker. For Proton, see [Compatibility](COMPATIBILITY.md#steam-proton).

## Supported game

Both discs use Xbox 360 title ID `565707D0`. Other executables are rejected.

| Edition | Media ID | Version | `default.xex` SHA-256 |
| --- | --- | --- | --- |
| International | `31BE13D9` | `0.0.0.2` | `a687f47d537b011600146c665e59f5d2b4d4243284799d84fee7da45cdd2df26` |
| Japan Premium | `3759EFF2` | `0.0.0.11` | `3af1746b8d8e42f8e964ab89c9aec2a7a387a0fca02fee068b1bb55a50dc86e7` |

## Import, build and run

Import an extracted folder containing `default.xex`, `AshGame/` and `Engine/`.

```sh
python tools.py import-game --input "path/to/disc folder"
```

For an ISO, install [extract-xiso](https://github.com/XboxDev/extract-xiso).
Unpack `.7z` archives first.

```sh
python tools.py import-game --input "path/to/game.iso" --extract-xiso "path/to/extract-xiso"
```

Then build and run.

```sh
python tools.py sdk
python tools.py build
python tools.py run
```

The importer keeps the source and refuses to overwrite `game/`. The build command
selects the disc's manifest, generates C++, builds the game and runs CTest.
The executable checks the disc hash at startup. If you switch editions, rebuild
with the matching game directory before running the game.
The SDK command fetches ReXGlue 0.14.0 at
`54dc932a01b044847f022810a6abbb9d4f8ca4d4` and applies the ordered patches in
[`patches/sdk.json`](../patches/sdk.json). Repeating the command checks overlapping
patches in a temporary copy and applies missing patches to the SDK checkout.
Packaging and the launcher use the same manifest to check required runtime files.

## Custom paths

Defaults are checkout-relative. Explicit paths are relative to the current directory.
Use matching game and build paths when building and running.

```sh
python tools.py build --game-directory "path/to/disc folder" --build-directory out/custom-build
python tools.py run --game-directory "path/to/disc folder" --build-directory out/custom-build --user-directory out/test-user --cache-directory out/test-cache
```

Use `--sdk-directory` for an existing patched SDK. Pass runtime flags after `--`,
for example `python tools.py run -- --lollipop.fps=60`.
Run `python tools.py <command> --help` for all options.

## Build the launcher

```sh
python tools.py sdk
python tools.py launcher --package
```

Windows packaging also requires `rustup component add rust-docs`. Output is under
`out/launcher/`, including a Windows ZIP or Linux tarball with `recomplauncher.json`.
Publish the archive and standalone launcher. Unpackaged development launchers omit
the tools needed to install or repair the game.

macOS supports the launcher UI only and requires Xcode command-line tools.
Build its app bundle with `python tools.py launcher`, then `python tools.py package-macos`.

## Files and logs

| Path | Contents |
| --- | --- |
| `game/` | Imported disc |
| `user/` | Saves, save headers and `pc-settings.toml` |
| `cache/` | Shaders and UI artwork |
| `out/` | SDK, tools, generated code and builds |
| `out/build/win/` | Intermediate Windows launcher compilation files |
| `logs/lollipop.log` | Game log |
| `out/launcher/latest.log` | Setup log |
| `cache/shader-precompile.log` | Shader preparation log |

RecompLauncher keeps these paths inside its `recompdata/` folder.

## Setup and build problems

| Problem | Fix |
| --- | --- |
| Unsupported disc | Check the identifiers and hash above. Re-extract incomplete copies. |
| Missing compiler or SDK | Check Requirements, run `python tools.py sdk`, or supply the tool paths. |
| Ninja response path too long on Windows | Use a shorter installation folder near the drive root. For manual builds, choose a short `--build-directory` under `out/`. |
| Interrupted setup or failed download | Retry the same destination. Check disk space and the setup log. |
| Rejected destination | Use an empty, writable folder for a new installation. Close other game and launcher processes. |
| Old paths or repeated Ninja regeneration | Rerun `python tools.py build` and check for files dated in the future. |
| SDK patch failure | Use fresh `--source-directory` and `--build-directory` paths for `python tools.py sdk`. |

## Updating or removing an installation

Close the game. Use **Updates → Update launcher**, then **Update game** or
**Repair game**. Repair keeps imported files, saves, settings and bindings.
If interrupted, run Repair again. RecompLauncher manages its own updates.

Back up the entire `user/` folder, including save headers, before moving or
removing an installation. Keep `game/` if you want to avoid importing the disc again.
