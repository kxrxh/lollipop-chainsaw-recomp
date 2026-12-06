# Development and testing

See [BUILDING.md](BUILDING.md) for setup and [COMPATIBILITY.md](COMPATIBILITY.md)
for controls and known issues. Run commands from the repository folder.

## Source layout

| Location | Responsibility |
| --- | --- |
| `src/main.cpp`, `src/app/` | Entrypoint and lifecycle |
| `src/game/` | Guest bridge, native menus, hooks, package decoding and shaders |
| `src/input/` | Bindings, prompt artwork and device switching |
| `src/settings/` | PC settings and persistence |
| `src/ui/` | Settings page, exit flow and shader loading |
| `src/testing/` | Local control bridge |
| `launcher/src/main.rs`, `launcher/src/ui/`, `launcher/ui/` | Rust startup, Slint UI controller, pages, actions and worker events |
| `launcher/src/game/` | Installation recovery, disc validation, game builds and launch commands |
| `launcher/src/` | Installation, releases, persistence, build tools, settings and DLC |
| `launcher/assets/` | Launcher artwork, shared app icon and dependency notices |
| `launcher/tests/core/`, `launcher/tests/ui/` | Rust core checks and UI flows |
| `launcher/src/ui/tests/`, `tests/CMakeLists.txt` | Controller regression checks and native test registration |
| `tools.py`, `scripts/`, `tests/` | Portable Python commands, packaging, SDK bootstrap and checks |

Follow [AGENTS.md](../AGENTS.md). Regenerate `out/generated/` after manifest
changes; hook symbols and signatures must match `lollipop_manifest.toml`.
Keep disc files, saves, generated code, caches, captures and logs out of Git.
Retain upstream notices when editing SDK patches.

The game links the [Recomp Achievements SDK](https://github.com/elripalda/RecompAchievements)
at commit `ba51afdb16f59bd6bb3a7171a39c9b7ef2ae96f6`. CMake downloads and verifies
its archive on the first configure. `src/game/launcher_achievements.cpp` exports
the runtime catalog and queues guest unlock notifications for the host thread.
It imports saved unlocks as earlier, drains pending unlocks during shutdown, and
reports cheat use before sending live unlocks. `lollipop_launcher_achievements`
checks those behaviors, including concurrent notifications and offline startup.
Enabling the test bridge marks the session Casual (`debug`), including unlocks
injected with `achievement_unlock <id>` for local integration checks.
The toast patch adds a transient `ui.external_achievement_toasts` setting. The
bridge suppresses native popups only while connected and after the launcher sends
`quiet`; disconnecting restores native popups. Unlock persistence and the F7
achievement list remain active. ReXGlue does not expose per-save-load events yet,
so the bridge currently reports the initial load.

## Build and tests

`python tools.py build` updates generated code, builds changed sources and runs CTest.
To test an existing build:

```sh
ctest --test-dir out/build/win-amd64-release --output-on-failure
python tools.py check
```

Pass `--llvm-directory` to `python tools.py build` if LLVM is not on PATH. Headers compile
independently. Development builds enable `BUILD_TESTING` by default and build the
full test suite, header checks and shader tool. Player installations configure
`BUILD_TESTING=OFF`, build `lollipop`, `lollipop_shader_tool` and `lollipop_dlc_tool`,
and skip CTest. Launcher payloads omit
test sources.

Run the Rust launcher checks independently of the game SDK:

```sh
cargo test --locked --manifest-path launcher/Cargo.toml
cargo clippy --locked --manifest-path launcher/Cargo.toml --all-targets -- -D warnings
cargo fmt --manifest-path launcher/Cargo.toml --check
```

Core checks use synthetic disc metadata, DLC packages, settings and installation
folders; they never use player saves. The Slint test exercises navigation and
settings, and renders all five pages and dialogs at 900×640, 1200×780 and 1600×1000 under
`out/launcher/screenshots/`. Game operations are rejected on unsupported hosts.
CMake's `lollipop_standalone_setup` test runs Cargo. The separate
`lollipop_launcher_native_settings` check passes the native settings loader through
`LOLLIPOP_SETTINGS_TEST` for profile compatibility validation.

The `core` and `ui` Cargo suites group tests by responsibility under `launcher/tests/`.
Shared fixtures stay in each suite's `main.rs`; controller tests live beside the UI
implementation. Run one group with `cargo test --locked --manifest-path launcher/Cargo.toml --test core settings::`
or `--test ui updates::`. Native checks are registered in `tests/CMakeLists.txt`;
player builds omit that file and disable `BUILD_TESTING`.

The Python checks use standard-library `unittest` and synthetic fixtures. Run a group
with `python tools.py check --pattern prepare_game_test.py`. CTest registers import,
frame-analysis and portable-tooling checks separately. `python tools.py check-project`
also packages the Windows launcher and configures its source kit from a path containing
spaces, brackets and Unicode, with developer tests disabled. This integration check
requires the native SDK and compiler; the portable checks need only Python 3.10+.

After packaging the SDK and compiler, verify the player build tools from an empty
cache without discovering installed Visual Studio, Windows SDK, CMake or Ninja:

```powershell
$env:LOLLIPOP_BUNDLE_WINDOWS = '1'
cargo test --locked --manifest-path launcher/Cargo.toml --lib toolchain::tests::packaged_tools_build_without_installed_development_tools -- --ignored --nocapture
Remove-Item Env:LOLLIPOP_BUNDLE_WINDOWS
```

This opt-in check downloads the pinned packages, builds and runs a C++23 program
using Windows resources and the bundled SDK, and keeps evidence under
`out/launcher/toolchain-smoke-*/`. It requires internet access; routine tests skip it.

On Windows, set `LOLLIPOP_IGNORE_INSTALLED_TOOLS=1` to force launcher setup to use bundled LLVM
and pinned downloads instead of discovering installed development tools. The
opt-in `ui::tests::installation::full_fresh_iso_installation_downloads_builds_and_plays`
test exercises the actual Install and Play actions. Build its test runner with
`LOLLIPOP_BUNDLE_WINDOWS=1` on Windows or `LOLLIPOP_BUNDLE_LINUX=1` on Linux.
Run it with `--ignored --nocapture` and set
`LOLLIPOP_TEST_ISO`, `LOLLIPOP_TEST_INSTALL_ROOT` (a new folder), and
`LOLLIPOP_TEST_LAUNCHER` (the packaged launcher executable). It keeps its isolated
installation, setup log, game log and frame capture for inspection.

Installation paths support spaces and square brackets. The launcher fixes CMake's
compiler-module glob escaping in its private package without modifying installed
tools. Repair refreshes CMake caches left with an unidentified compiler.

Launcher builds use `out/build/game-compile/` on Windows and `out/build/linux-compile/` on Linux.
Both compile the source in `out/source/`. Unchanged sources and manifests retain their timestamps. ReXGlue
skips unchanged translations; Ninja reuses objects and precompiled headers. Fixed
SDK/compiler archive timestamps keep package cache paths stable. CMake starts fresh
when source or compiler paths change, or compiler detection failed. Automatic
regeneration is disabled for launcher builds to avoid loops from archived timestamps.

Before replacing a playable build, the launcher checks its staged runtime in
`out/build/game-staging/` on Windows or `out/build/linux-staging/` on Linux.
Windows keeps recovery records in `out/launcher/` and Linux uses `out/launcher/linux/`.
The version marker is published with the build and restored on rollback. Older
installations show an unknown version until rebuilt.

The launcher embeds `VERSION` and `launcher/VERSION`; release notes come from GitHub releases. A background
startup check compares the latest stable tag with the bundled recomp version.
Newer releases show an Updates badge and a notice that can be dismissed for the
session. Failed checks stay on the Updates page. Self-update selects the latest
release's `Lollipop-Chainsaw-Launcher.exe` or `Lollipop-Chainsaw-Launcher-linux-x86_64`,
checks its official URL, size and SHA-256, and downloads it through the resumable package cache.
On Windows, the EXE file version guards against downgrades and a helper replaces it after exit.
On Linux, the launcher sets the executable permissions on the verified file, replaces the running binary atomically and restarts it.

`launcher/src/settings.rs` edits `user/pc-settings.toml`. It preserves unrelated
settings and comments, migrates the legacy FPS key, rejects malformed profiles and
detects external changes. Writes are atomic and hold the installation lock. On
Windows, the launcher refuses to save settings or replace game files while the
executable or runtime DLLs are in use.

The launcher is Rust with Slint 1.19.1, pinned in Cargo.toml and Cargo.lock.
`build.rs` compiles the existing artwork and Slint UI, and packages the native game
sources. `python tools.py launcher --package` embeds the host's SDK in the release executable.
The Windows package also includes the compiler. `--tests` runs the Rust test suite.
Inter 4.1 and JetBrains Mono 2.304 are embedded with the UI, so interface text and
logs use the same fonts on each platform without a font installation.

Downloads, builds and game processes run on worker threads. A UI timer consumes
progress and completion events; workers never access Slint components. Window close
is disabled while an operation or the game is running.

Release notes use CommonMark parsing and Slint text elements. Headings keep their
hierarchy; code and tables use separate text blocks. Web links open in the browser;
HTML stays inert and no remote images are fetched. Slint attribution uses the
`AboutSlint` widget in **Help → About** under section 2(a) of its royalty-free
license. The widget is bundled with the launcher; the license is retained in
`launcher/assets/LICENSE.Slint`. The project's source remains BSD-3-Clause.

Use an isolated save directory for game checks; copy existing saves there if needed.

## Settings and runtime integration

- D3D12 ROV uses descriptor tables by default. Cache-pressure replays of the Zed
  encounter reproduced NVIDIA GPU timeouts with bindless resources enabled.
  `--gpu.d3d12.bindless=true` overrides this default for diagnostics. The shader
  startup check accepts `--bindless` to verify that override with cold and warm caches.
- `src/settings/pc_settings.cpp` validates and atomically saves the PC profile.
  Command-line and environment values override it. `lollipop_60fps` migrates to
  `lollipop_fps`.
- `lollipop_shadow_resolution` keeps native character shadows at `0` (default), or
  raises their resolution cap and texel density to `256`, `512` or `1024` live.
  Startup captures the native baseline. The engine tick queues live settings to
  the render thread. Shadow projection uses the allocated target dimensions
  while the selected quality limits each light's viewport.
  Original restores the baseline, and native reloads cannot compound the density.
- `lollipop_film_grain`, `lollipop_depth_of_field` and `lollipop_vignette` default
  to `true`. The first two settings act on each scene's resolved post-process proxy.
  The vignette setting targets the shared stage material and the Stage 3 aiming material.
  The stage material keeps its original mask while the damage flash is active.
- Native options load after the save. Apply uses the game's setters and save
  routine on the engine tick thread. `game_bridge` restores the caller's PPC
  context; guest calls must not hold runtime or registry locks.
- Text and audio language selectors live in the launcher's General section and
  require a restart. `languages` intercepts the sound manager's native language
  setter after its singleton exists, replacing only nonempty locale arguments.
  The override is captured at launch; empty resource-unload requests and native
  voice defaults remain intact. Available choices come from the installed disc.
  Movie subtitle files and the localized cues on each sound wave follow the text
  selection. Japan Premium also carries Japanese captions timed for English speech.
- `game_menus` routes movie hooks. `native_quit_dialog` owns the native system
  window; `exit_flow` forwards UI input, blocks gameplay and waits for release.
  Cancelling preserves the settings draft and existing native pause state.
- The SDK keeps consumed buttons and triggers blocked until UI input confirms release,
  including when ImGui temporarily mutes the guest driver's state.
- Options renders Display, Graphics, Audio, Camera, Controls and Effects in the
  original Scaleform movie, using its font, paper panels, dividers, cursor and
  opening/closing animation. `OptionMenu_kis_common.xxx` is patched in the cache;
  disc files stay unchanged. The host owns navigation, drafts and confirmation
  state; movie updates run on the engine thread without holding the UI state lock.
  Display changes retain their 15-second rollback timer. Native settings sync runs
  every 250 ms; menu and quit updates run each frame.
  Native Options/pause-menu routing owns gameplay pause; the host only blocks input.
  Forcing `UWorld::IsPaused` here would also silence the main-menu music.
  The overlapping right sheet masks sidebar dividers. Descriptions share the native
  text angle and have clearance above Apply, Default and Back. Standard keyboard,
  mouse and controller navigation needs no instructional footer. Labels, hints and confirmations
  use the text language selected in the launcher. The Quit Game button follows the language of the
  original title-menu artwork, including its English lettering in Japanese.
  Both paper sheets continue below the viewport, as authored, so their flat texture
  cutoff is never exposed by the expanded layout.
  Restart-only entries get a small marker and an explanation in their help text,
  based on the setting registry's lifetime metadata.
- Render resolution, frame rate, FXAA and color dithering apply live. Resolution
  changes wait for a completed GPU frame, drain submissions and replace the
  scale-dependent render targets, texture cache and shader pipelines while keeping
  shared GPU memory and the guest running. A scale change can briefly compile shaders.
- F6 (`bind_cheats`) opens a separate Cheats window in `ui/cheats_menu.cpp`. It owns
  its input blocker and pause flag, preserving settings drafts and native pause.
  Cheat flags default off and are excluded from the PC profile. The engine-thread update in
  `game/cheats.cpp` validates the current Juliet pawn, restores the controller's
  previous god-mode flag when disabled, and uses native medal and Star Soul setters.
  Native save behavior is unchanged: disabling a cheat does not remove awarded
  medals or purchases. Scripted deaths and mission failures can still apply.
- The main menu reuses the disabled Downloads slot. Its patched `MENU_PL.xxx`
  lives in the cache; the tagged Options command bypasses native Kismet routing.
- Prompt artwork is cached under `cache/keyboard-prompts/`. Rebinding requires a
  restart. Mixed input needs synchronous memory-export readback.
- Host LZX decoding falls back to the guest decoder for unsupported layouts or
  errors. CPU copy mirroring requires current source data and retains the GPU draw.
  Chunked copy exports track only the bytes written by that draw, including vertex
  offsets and export rebasing, to avoid readback waits during streaming.
- Windows prefetches the executable code before starting the guest to reduce
  first-use instruction paging; this does not execute the game or alter saves.

## Shader preparation and collection

Run `python tools.py test-shaders --game-directory <disc> --build-directory <build>`
to check automatic preparation with a new cache and isolated saves, then a warm
relaunch. It checks that preparation runs only once per launch and captures a
guest frame after the handoff. Evidence stays under a unique `out/` directory.
Add `--prepare-only` to check cold and warm background preparation, including successful
completion without starting the UI or guest gameplay.
Builds advertise this mode with `shader-precompile-headless-v1.ready`. For older
builds with only `shader-precompile-v1.ready`, the Windows launcher and CLI use
SDL's offscreen video driver so shader preparation never shows a desktop window.

`assets/shaders/pipelines.txt` stores pipeline state and shader fingerprints.
Programs come from the user's disc or executable, except the engine loading copy
shader reconstructed by a fingerprint-checked generator. They are validated before
use and cached under `cache/shaders/`. Damaged local caches are rebuilt. See
[coverage limits](COMPATIBILITY.md#shader-coverage).

D3D12 preparation also reads cooked UE3 material shader maps and vertex-factory
references from the disc. It links shader semantic tables with vertex layouts
and fixed-function state represented in the bundled inventory. This produces at
most 4,096 additional candidates, cached locally as `shaders/automatic.*` with an
asset and inventory identity. Vulkan does not import these D3D12 descriptions.
Missing combinations still compile synchronously before their draws execute.
Semantic bindings remain separate when shader programs share identical bytecode.
Recorded state templates are accepted only when their original shader linkage
and translation modifiers can be reconstructed exactly.

D3D12 native PSO blobs are stored separately under `shaders/local/`. The directory
identity includes the adapter, driver version and renderer module fingerprint;
each entry also fingerprints the serialized root signature, translated shaders
and graphics pipeline state. Writes are atomic, and invalid or driver-rejected
entries fall back to normal synchronous compilation. These machine-specific
blobs are disposable and must not be included in portable inventories or packages.
Preparation applies the loaded resolution profile before creating pipelines.
Install and Repair run preparation after publishing the new build; a failed
preparation keeps that build and the player's saves available for a retry.
This applies to standalone setup and RecompLauncher's `--prepare` step. A current
RecompLauncher build skips rebuilding but still refreshes its shader cache.
Both launchers use the installation's `cache/` for preparation and Play.

The ignored launcher test `real_launcher_prepares_and_plays` exercises the
standalone Prepare shaders action, then Play, a rendered capture and clean exit.
Set `LOLLIPOP_SHADER_INSTALL_TEST` to an isolated installed fixture containing
`.shader-install-test` with the exact text `Lollipop shader preparation fixture v1`.
Run the same test separately with `RECOMPLAUNCHER=1` and
`RECOMPLAUNCHER_DATA` pointing to that fixture to exercise the manifest's Prepare
and Play arguments with an already built game. It writes test configuration and
build markers in the fixture; never use a player's installation.

To inspect predictions without playing, use an inventory that excludes the
recordings you will use for validation:

```powershell
./out/build/win-amd64-release/lollipop_shader_tool.exe predict `
    game out/training-inventory.txt out/predicted-inventory.txt
```

Add `--all` to export the full constrained candidate set for coverage research;
it bypasses the startup budget and can greatly increase driver compilation cost.
The output contains fingerprints, patch recipes and state, without shader code.
Compare exact descriptions against held-out recordings; report bounded and full
coverage separately. Asset membership alone does not establish that a state or
permutation is used by a draw. `collect` excludes the local automatic candidate
file so unused predictions do not become gameplay evidence.

The parser supports Xbox 360 cooked package version 813, licensee version 8,
including grouped LZX shader code, GUID references, material permutations and
vertex-factory maps. Shader interfaces provide semantic registers and generated
pixel-position inputs. Vertex binding copies a recorded layout, remaps matching
exports and removes unread exports. Blend, rasterizer, depth and stencil state
come from recorded pass templates; asset metadata cannot fully determine them.
`PersistentCookerShaderData.bin` contains source dependency hashes rather than
pipeline descriptions. Unsupported metadata is listed in the local automatic
report while the recorded inventory remains available.

Format references: [XenosRecomp shader containers](https://github.com/hedge-dev/XenosRecomp/blob/main/XenosRecomp/shader.h),
[Forza runtime shader binding](https://github.com/FH1-ReImagined/ForzaHorizon1-ReImagined/blob/main/docs/shader_prebuild.md),
[UE3 material shader maps](https://github.com/ME3Tweaks/LegendaryExplorer/blob/master/LegendaryExplorer/LegendaryExplorerCore/Unreal/BinaryConverters/ShaderCache.cs),
and [Epic PSO precaching](https://dev.epicgames.com/documentation/en-us/unreal-engine/pso-precaching-for-unreal-engine).

Collect with a copied save and separate cache:

```sh
python tools.py run --user-directory out/user-collection --cache-directory out/cache-collection
```

Play the required scenes, close the game, then collect:

```powershell
./out/build/win-amd64-release/lollipop_shader_tool.exe collect `
    out/cache-collection out/pipeline-inventory.txt "Stage and situations exercised"
```

Reusing the output merges records. Review before replacing
`assets/shaders/pipelines.txt`, rebuild, and check normal rendering with a fresh
cache. Watch `pipeline_cache_misses` for combinations compiled during play.

To search across playthroughs, close the game and collect
`cache/shaders/shareable/565707D0.rov.d3d12.xpso` from each recording. This
file contains pipeline descriptions and shader fingerprints. Compare one or more
recordings with the current inventory:

```powershell
./out/build/win-amd64-release/lollipop_shader_tool.exe discover assets/shaders/pipelines.txt `
    'out/recordings/stage 2.xpso' 'out/recordings/stage 6.xpso' > out/discovery.txt
```

The report counts unique pipelines across all inputs. Plain hex lines are new
combinations of vertex shader, pixel shader and fixed-function state already
represented in the inventory, including the shader modification bits. Append
those lines to a copy of the inventory for review. Commented records identify
new shader forms or render states for a full `collect` run. A tester can share
the small `.xpso` alone for this comparison. Verify additions by replaying the
scene with a fresh game cache and normal rendering.

If the tester exported a [full text report](COMPATIBILITY.md#shader-coverage),
combine it with the current inventory in a scratch file. This retains new shader
recipes as well as pipeline states. Review the additions before rebuilding.

```sh
python -c "from pathlib import Path; lines = [line for name in ('assets/shaders/pipelines.txt', 'out/stage-pipelines.txt') for line in Path(name).read_text(encoding='utf-8').splitlines()]; Path('out/candidate.txt').write_text('\n'.join(dict.fromkeys(lines)) + '\n', encoding='utf-8')"
```

Prioritize effects that appear briefly, including boss transformations, explosions
and combat moves. Streamed scenery alone will miss their draws. Record the scene
and the `pipeline_cache_misses` and `frame_time_us` counters together. Replay
the same segment using the updated inventory and a fresh pipeline cache. A
second run with the learned cache only measures a returning player's experience.
Long frames with zero misses warrant separate investigation.

Measure the release configuration first, keeping captures outside the measured interval.
D3D12 requests DRED breadcrumbs, page faults and shader markers by default on AMD.
To isolate their cost, compare `--gpu.d3d12.dred=true` and `--gpu.d3d12.dred=false`
on the same route outside RenderDoc with the debug layer and explicit markers off.
Enabling the debug layer or explicit markers also requests DRED.

The disc scan finds shader programs. A D3D12 pipeline also depends on the
vertex and pixel shader modifications, depth/stencil and blend state, and render
targets used by a particular draw. Unleashed Recompiled supplements its recorded
states by preparing pipelines from models and particle materials as assets load.
For a similar UE3 implementation, measure how many actual misses a material-load
predictor anticipates on a separate playthrough, and how much extra compilation
it schedules. [Unleashed Recompiled renderer](https://github.com/hedge-dev/UnleashedRecomp/blob/main/UnleashedRecomp/gpu/video.cpp)

Forza Motorsport 4 orders scripted races by the additional shaders their tracks
reference. Forza Horizon 1: ReImagined measures its prebuilt list on routes
excluded from capture. Apply both ideas here: select scenes with different
materials and effects, reserve unseen encounters, and count new pipelines over
the entire session, including loading and transitions. ReImagined also has a
Vulkan implementation that reads queued draws using a copy of the GPU registers
and starts creating their pipelines early. A D3D12 experiment should measure
the time spent predicting as well as the time saved at the draw.
[Motorsport 4 scripted warm-up](https://github.com/i2kiselev/fm4-static-recomp/blob/160ef51f716ebc6f90692d368d68f3a820fcecfe/tools/warm-up.ps1)
· [Horizon held-out measurements](https://github.com/FH1-ReImagined/ForzaHorizon1-ReImagined/blob/46d5ed62866af68700d15c61748df8c29ad0248d/docs/shader_prebuild.md#wider-coverage-276)
· [Horizon lookahead implementation](https://github.com/FH1-ReImagined/ForzaHorizon1-ReImagined/blob/46d5ed62866af68700d15c61748df8c29ad0248d/patches/rexglue-sdk/0270-vulkan-pipeline-lookahead.patch)

Saints Reborn reloads pipelines learned in earlier sessions. It separately
prefetches world chunks toward the camera's predicted position. For a slow
frame with zero pipeline misses, time package reads, decompression and texture
uploads separately before choosing what to prefetch.
[Saints Reborn cache startup](https://github.com/whompay/SaintsReborn/blob/6c6e07eab365c83554e0777b48688425995caa4a/project/src/main.cpp)
· [Saints Reborn chunk prefetch](https://github.com/whompay/SaintsReborn/blob/6c6e07eab365c83554e0777b48688425995caa4a/project/src/render_fixes.cpp)

Zelda 64: Recompiled uses RT64, which can draw with a general-purpose N64 shader
while background threads compile specialized versions. Applying that approach to
the Xbox 360 renderer would require a fallback that also reproduces guest shader
execution and memory exports. [Zelda 64: Recompiled](https://github.com/Zelda64Recomp/Zelda64Recomp)
and [RT64 shader cache](https://github.com/rt64/rt64/blob/main/src/render/rt64_raster_shader_cache.cpp)

For automated stage checks, resume a checkpoint through the title screen so the
game loads Juliet's costume. From gameplay, `game_console RemoteEvent START_PL_STAGE02`
uses the game's Stage 2 transition inside `START_PL`. Confirm the target stage
loaded and capture Juliet in gameplay. Opening the stage package directly can
leave her pawn using `SK_CH_Main_Juliet_dummy` and miss character pipelines.

`--d3d12_pipeline_collection=true --audio_mute=true` skips color/depth draws
while recording pipelines. Verify its results with normal rendering afterward.
The portable inventory includes the engine-generated loading copy pipeline.
Stream `Swan_Event_PL` into an initialized final-stage world; direct map boot
is unsupported.

## Background control bridge

```sh
python tools.py run --user-directory out/user-test -- --lollipop_test_directory=out/test-control --window_hidden=true --fullscreen=false --audio_mute=true --no-mnk_mode --perf_log_csv=out/lab-frames.csv
```

From another terminal:

```sh
python tools.py control "input 4096 0 0 0 0 150"
```

Supplying the bridge directory enables local file commands without desktop focus.
Injected input shares player 1 with real devices. Use `--directory` with the control
script for a different bridge path.

| Command | Purpose |
| --- | --- |
| `get name` / `set name value` | Read or change live settings; restart-only writes are rejected |
| `input buttons lx ly rx ry duration_ms [lt rt]` | Inject controller input for up to 10 seconds |
| `input_device keyboard` / `input_device gamepad` | Select injected device |
| `input_state` | Read guest/UI buttons, triggers and hint device |
| `game_settings_state` | Read cached native options |
| `game_cheats_state` | Read cheat readiness or a native integration error |
| `presentation_state` | Read the presenter's active dithering state |
| `game_console command` / `game_console_state` | Queue an engine-thread console command or read its status |
| `ui_state` | List active dialog rectangles |
| `ui_mouse x y down` / `ui_key key down` | Send UI mouse or navigation-key events |
| `capture` | Save `capture.bmp` without SDK overlays |
| `gpu_capture_start` / `gpu_capture_stop` | Capture under RenderDoc |
| `quit` | Close the test game |
| `quit_state` / `quit_selection` | Read native quit state and selection: 1 Yes, 2 No |

Button masks are decimal Xbox bits; axes range from -32768 to 32767. Triggers
range from 0 to 255; omitting them releases both. The example presses A.
`input 0 0 0 0 0 150 0 255` pulls RT for Star Soul.

UI events use 1 for press and 0 for release; send both. Keys: `enter`, `escape`,
`backspace`, `space`, `tab`, `up`, `down`, `left`, `right`.

Console commands accept 240 printable ASCII characters. Poll
`game_console_state` until `complete` or `error` before sending another command;
completion does not prove the requested scene loaded. Commands use the local
player console, falling back to the world console during startup. Use copied
saves for console travel and `--cl` launch arguments.

## Frame and engine measurements

Run `python tools.py test-settings --game-directory <disc> --build-directory <build>`
to verify 720p / 1440p / 4K switching, frame-rate changes, FXAA, dithering, shadow quality,
applying and restoring the three post-processing effects, repeated open/close cycles,
held Back keys, draft cancellation/discard, display confirmation/rejection, and
display rollback with Cheats open in one muted D3D12 process. Saves and captures stay in a new
`out/` directory.
Use `--save-directory <save-folder>` to test a copy of an existing save.

```sh
python tools.py run -- --perf_log_csv=out/frames.csv --lollipop_tick_trace_csv=out/ticks.csv
python tools.py frames out/frames.csv --target-fps 60
```

Frame logs measure guest swap intervals, not monitor presentation or GPU duration.
Hidden PC settings, achievement toasts and the F3 debug overlay update with guest
frames without extra host presents, so RTSS / MSI Afterburner tracks the game's frame
rate during normal play. Settings, the console and loading screens repaint independently.
Group tick records by engine object. `python tools.py frames` supports `--last-frames`,
`--after-frame`, and timed windows with `--start-host-us` / `--end-host-us` in Windows
Stopwatch microseconds. Only complete intervals count.

Verify native pause before leaving combat unattended: Start may open a skip
prompt or be ignored during a finisher. Close the game before replaying a GPU
capture or profiling another GPU workload.
