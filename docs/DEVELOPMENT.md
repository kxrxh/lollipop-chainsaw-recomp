# Development

Follow [AGENTS.md](../AGENTS.md). See the [build guide](BUILDING.md) for setup.
Run commands from the checkout. Examples use `out/build/win-amd64-release`.
Linux uses `out/build/linux-amd64-release` and executables without `.exe`.

## Source layout

| Directory | Contents |
| --- | --- |
| `src/app/` | Startup and lifecycle |
| `src/game/` | Guest hooks, menus, DLC and shaders |
| `src/input/` | Keyboard, mouse and button prompts |
| `src/settings/`, `src/ui/` | Settings, menus and dialogs |
| `src/testing/` | Game control bridge |
| `launcher/` | Rust launcher and Slint UI |
| `scripts/`, `tests/` | Build tools and regression tests |

## Build and tests

```sh
python tools.py build
python tools.py check
cargo test --locked --manifest-path launcher/Cargo.toml
cargo fmt --manifest-path launcher/Cargo.toml --check
cargo clippy --locked --manifest-path launcher/Cargo.toml --all-targets -- -D warnings
```

`build` regenerates game code, compiles changed sources and runs CTest.
To rerun an existing build's tests, use `ctest --test-dir out/build/win-amd64-release --output-on-failure`.
The `lollipop_project_paths` check packages the launcher and builds the game and
both helper tools from paths containing spaces, `&` and Cyrillic characters.
On Windows it also checks DLL staging from a legacy console code page with only the supplied tools on PATH.

Live checks create separate saves, caches and captures under `out/`.
The Windows D3D12 settings check copies the supplied save directory and logs frame
intervals in `d3d12/frames.csv`. Each 30 or 60 FPS change has half a second to
settle, followed by a one-second measurement. The check requires at least 80%
of the expected swaps and an effective frame rate within 15% of the cap.
The test also simulates a D3D12 render-scale rollback after Apply and verifies
that the saved profile follows the restored scale. Frame reports use nearest-rank
percentiles. Memexport readbacks and bytes count completed synchronous transfers.
The separate failure counter also covers delayed transfers.

```sh
python tools.py test-shaders --game-directory game
python tools.py test-settings --game-directory game --save-directory user
```

## Guest integration

- Keep manifest hook symbols and signatures unchanged. Regenerate translations after manifest edits.
- Run native game calls on their owning guest thread, without runtime or registry locks held.
- Preserve native saves, pause state, and input release when changing menus or settings.
- Patch UI packages in the cache. Keep original disc files unchanged.
- Keep generated code, disc files, saves, captures and logs out of Git.

The launcher and native loader validate saved values against
[`src/settings/profile.txt`](../src/settings/profile.txt). Each line gives a key
and either `bool`, `choice` followed by accepted values, or `int` or `float`
followed by inclusive bounds. Keep display labels in each UI. Run the native
launcher profile test after changing the rules.
The loader validates partial files independently of launch overrides. Saving
unrelated changes preserves the preferences hidden by those overrides.
RecompLauncher reads its choices from the installed project's manifest.
After disc import and on managed launches, the launcher filters the text and
audio lists independently using the files in the installed copy. An update
can restore the full list, so each refresh starts from the bundled manifest.
Custom manifests are left alone. If saved choices are unavailable, the launcher
uses an available text language and the default voice track for that session
without changing the player's settings.

## Control bridge

Start a test session with isolated data, then wait for the title screen.

```sh
python tools.py run --user-directory out/test-user --cache-directory out/test-cache -- --lollipop.test_directory=out/test-control
```

Send commands from another terminal.

```sh
python tools.py control "input 4096 0 0 0 0 150"
python tools.py control "capture"
python tools.py control "quit"
```

`input` takes a decimal Xbox button mask, four stick axes, and a duration in
milliseconds. Axes range from -32768 to 32767. Optional left/right trigger values
range from 0 to 255. The example presses A for 150 ms.

Use `get <setting>` or `set <setting> <value>` to inspect or change live settings.
`input_device keyboard` and `mouse_motion <dx> <dy>` test mouse input while the
game is focused. Check `input_state` for `pointer_locked=true`.
Captures are written to `out/test-control/capture.bmp`.
The bridge marks achievement sessions Casual. Full commands are in
[`test_bridge.cpp`](../src/testing/test_bridge.cpp).

## Shader collection

Play the affected scene using a separate cache, then close the game and collect it.

```sh
python tools.py run --user-directory out/test-user --cache-directory out/test-cache
./out/build/win-amd64-release/lollipop_shader_tool.exe collect out/test-cache out/pipelines.txt "Stage and effects tested"
```

Review the output before updating `assets/shaders/pipelines.txt`. Verify changes
with a fresh cache and normal rendering.

For frame timing, launch with `--lollipop.perf_log_csv=out/frames.csv`, then run
`python tools.py frames out/frames.csv --target-fps 60`.
The CSV measures guest swap intervals. Keep loading and frame captures out of comparisons.
On D3D12, `copy_export_draws` counts recognized memory-copy draws and
`copy_export_cpu_mirrors` counts copies that avoid GPU readback. The synchronous
fallback records `memexport_readbacks`, `memexport_readback_bytes` and
`memexport_sync_us`. Use these together: a high draw count alone does not establish
a GPU readback stall. Recognized copies read back only the chunk written by that
draw, preserving the full-range fallback for other shaders.
The tool streams complete rows and keeps the last 600 by default. Use
`--start-host-us` and `--end-host-us` to select whole intervals within a time
window. The reader waits up to five seconds for an unfinished window.
