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

### Test the shared Vulkan renderer

For high frame rates on PC, choose a Vulkan profile. The commands below
select 1280×720, 2560×1440 and 3840×2160 respectively.

```sh
python tools.py run --fast-vulkan
python tools.py run --fast-vulkan 1440p
python tools.py run --fast-vulkan 4k
```

This enables LC's native draw programs and render targets, keeps unchanged
geometry resident and batches GPU submissions. It selects the SDK's
conservative visibility fallback and disables the guest frame cap and VSync.
The profile requests mailbox presentation where available. Devices without
mailbox support may limit presentation to the display refresh rate.
The saved profile stays unchanged. Use the normal launcher to return to
the default settings. The in-game frame cap is inactive during an uncapped run.

The 1440p and 4K presets use the game's texture filtering settings. The 4K
preset also disables film grain because it adds bright red speckles to dark
shadows at 3× scale. Append `-- --lollipop.film_grain=true` to re-enable it.
New shader combinations can stall on the first run. For repeat measurements,
use the same cache and compare the same camera angle in gameplay.

To try just the LC shaders and native render targets at the original 720p
resolution with normal frame pacing, run

```sh
python tools.py run -- --gpu.driver=vulkan --lollipop.resolution_scale=1 --gpu.vulkan.native_draws=true --gpu.vulkan.native_render_targets=true
```

For a throughput test, append `--lollipop.uncapped=true --gpu.vsync=false --gpu.frame_limit=0`.
This disables guest timing waits and the host frame limit for this launch.
Use an [isolated save](DEVELOPMENT.md#live-tests) for benchmarking. Gameplay
above 60 FPS is experimental. The normal 30 and 60 FPS settings are unchanged.

## Experimental Android build

The Android target runs on ARM64 devices with Android 14 (API 34) or newer
and Vulkan. Build it on a desktop with the [native tools](#requirements),
a JDK (17 or newer) and the [Android SDK](https://developer.android.com/studio).
Set `JAVA_HOME` to the JDK and `ANDROID_HOME` to the SDK. With the Android
command-line tools, install the following packages.

```sh
sdkmanager "platforms;android-34" "build-tools;34.0.0" "platform-tools" "ndk;29.0.14206865"
```

After importing the disc, build the desktop code generator and the Android app.
The Android command reuses the patched SDK source from the first command.
Pass `--llvm-directory` to both commands if needed. Use `--android-home` and
`--ndk-directory` to override the SDK and NDK paths.

```sh
python tools.py sdk
python tools.py android
```

The debug-signed APK is `out/android/lollipop_android/Release/lollipop_android.apk`.
It contains no disc files. Connect the phone with USB debugging authorized.
The first install needs about 5 GB of free space for the extracted disc.

```sh
python tools.py android-deploy --game-directory game
```

For a disc outside the checkout, pass the same `--game-directory` to
`android` and the first `android-deploy`. Use `--serial` if multiple devices
are connected. The installer targets the primary Android user. It stages the
disc under `Android/data/org.lcrecomp.lollipop/files/` and refuses to replace
an existing `game/`. Saves, logs and caches stay in separate `user/`, `logs/`
and `cache/` folders there. Uninstalling the app can remove all these files.

For incremental C++ changes, keep the same build directory and debug key.
With CMake and Ninja on the path, run the following commands.

```sh
cmake --build out/android --target lollipop_android
python tools.py android-deploy
```

Launch **Lollipop Chainsaw** from the phone's app drawer. The touch controls
hide when SDL detects a gamepad. In Options, press Down past the last category
or setting to reach Apply. Use Left and Right for Apply, Default and Back,
A to confirm and Up to return to the list.

The Android build uses the original 720p render resolution and defaults to a
60 FPS limit. Existing frame limit selections take precedence.
Actual speed depends on the scene, GPU and phone temperature. The game compiles
Vulkan pipelines in the background. New scenes can stall while the first
pipelines compile. Later launches can reuse the local driver cache when the
device and driver match. The desktop launcher, keyboard artwork and launcher
achievements are excluded.

Android enables the shared Vulkan shaders, including the radial blur used in
the prologue bike sequence. It uses native render targets for supported 720p
scene and display textures and updates only changed shadow regions. To
measure uncapped performance, close the game and run

```sh
adb shell am start -W -n org.lcrecomp.lollipop/dev.rexglue.app.ReXActivity --esa args --lollipop.uncapped=true,--gpu.vsync=false,--gpu.frame_limit=0
```

For the standard SDK rendering path with the default frame limit, use

```sh
adb shell am start -W -n org.lcrecomp.lollipop/dev.rexglue.app.ReXActivity --esa args --gpu.vulkan.native_draws=false,--gpu.vulkan.native_render_targets=false
```

Close that session and launch from the app drawer to restore the default.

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
