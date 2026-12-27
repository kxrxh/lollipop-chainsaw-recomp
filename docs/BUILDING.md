# Build from source

## Requirements

Install Git, Python 3.10+, CMake 3.25+, Ninja and Rust 1.95+ with Cargo.
If packaging or CTest reports missing Rust notices, run `rustup component add rust-docs`.

- **Windows x64** requires [LLVM 22.1.8](https://github.com/llvm/llvm-project/releases/tag/llvmorg-22.1.8), Visual Studio 2022 Build Tools (x64 C++ tools and a Windows 10 or 11 SDK with `fxc.exe`) and the MSVC Rust toolchain. The scripts load the Visual Studio environment.
- **Linux x86-64** requires LLVM 20.1.8, a Vulkan driver and the packages below.

### Linux build dependencies

On Ubuntu 24.04, use the [LLVM repository](https://apt.llvm.org/) and install
the [ReXGlue dependencies](https://github.com/rexglue/rexglue-sdk/blob/v0.16.1/.github/actions/setup-toolchain/action.yml).

```sh
sudo apt install clang-20 lld-20 cmake ninja-build g++-13 pkg-config libcairo2-dev libssl-dev libvulkan-dev libxkbcommon-x11-0
```

The launcher also needs fontconfig, X11 or Wayland development libraries and
an XDG portal file picker.

## Supported game

Only these two Xbox 360 discs (title ID `565707D0`) are supported.

| Edition | Media ID | Version | `default.xex` SHA-256 |
| --- | --- | --- | --- |
| International | `31BE13D9` | `0.0.0.2` | `a687f47d537b011600146c665e59f5d2b4d4243284799d84fee7da45cdd2df26` |
| Japan Premium | `3759EFF2` | `0.0.0.11` | `3af1746b8d8e42f8e964ab89c9aec2a7a387a0fca02fee068b1bb55a50dc86e7` |

## Import, build and run

Run from the repository root. Use `python3` if needed.

### 1. Import a folder or ISO

Choose the folder containing `default.xex`, `AshGame/` and `Engine/`.

```sh
python tools.py import-game --input "path/to/disc folder"
```

For an ISO, unpack any `.7z` archive and install
[extract-xiso](https://github.com/XboxDev/extract-xiso).

```sh
python tools.py import-game --input "path/to/game.iso" --extract-xiso "path/to/extract-xiso"
```

Import preserves the source and refuses to overwrite `game/`.

### 2. Build and run

```sh
python tools.py sdk
python tools.py build
python tools.py run
```

`sdk` builds [patched ReXGlue 0.16.1](../patches/sdk.json). `build` selects
the disc manifest, generates C++, compiles the game and runs CTest.
Rebuild after switching discs. The game checks `default.xex` at startup.

## Custom paths

Defaults use the repository root. Explicit paths use the working directory.
Match the game and build paths in both commands.

```sh
python tools.py build --game-directory "path/to/disc folder" --build-directory out/custom
python tools.py run --game-directory "path/to/disc folder" --build-directory out/custom --user-directory out/test-user --cache-directory out/test-cache
```

- Pass `--llvm-directory` to `sdk`, `build` or `launcher` if LLVM is missing from `PATH`. For versioned Clang on Linux, use `--llvm-directory /usr/lib/llvm-20`.
- Pass `--sdk-directory` to `build` or `launcher` to reuse a patched SDK.
- Put game flags after `--`, as in `python tools.py run -- --lollipop.fps=60`.

## Build the launcher

Windows and Linux packages require the SDK. You can skip the disc import.

```sh
python tools.py sdk
python tools.py launcher --package
```

`out/launcher/` contains the standalone launcher and the RecompLauncher ZIP
or tarball. Without `--package`, the launcher lacks the tools for setup and repair.

For the macOS UI only, install Xcode command-line tools, then run
`python tools.py launcher` and `python tools.py package-macos`.

## Setup and build problems

| Error | Fix |
| --- | --- |
| Missing compiler or SDK | Check [requirements](#requirements) and [tool paths](#custom-paths). Run `python tools.py sdk`. |
| SDK patch failed | Retry `sdk` with fresh `--source-directory` and `--build-directory` paths. |
| Ninja path too long | Use a short checkout path and `--build-directory out/b`. |
| Ninja keeps regenerating | Check for future timestamps and rerun `python tools.py build`. |

See [player troubleshooting](COMPATIBILITY.md#troubleshooting) for setup errors and logs.
