# Development

Start with the [build guide](BUILDING.md) and [project rules](../AGENTS.md).
Run commands from the repository root. On Linux, replace `win-amd64-release`
with `linux-amd64-release` and omit `.exe`.

## Build and tests

```sh
python tools.py build
python tools.py check
cargo test --locked --manifest-path launcher/Cargo.toml
cargo fmt --manifest-path launcher/Cargo.toml --check
cargo clippy --locked --manifest-path launcher/Cargo.toml --all-targets -- -D warnings
```

`check` runs the Python tooling tests. `build` runs CTest, including
[packaging from paths with spaces and non-ASCII characters](../tests/project_paths_test.py).
Rerun CTest with `ctest --test-dir out/build/win-amd64-release --output-on-failure`.

### Live tests

These checks isolate saves, caches and captures under `out/`.

| Command | Coverage |
| --- | --- |
| `python tools.py test-shaders` | Cold and warm shader caches |
| `python tools.py test-shaders --switch-backends` | Windows RTV and Vulkan replay, asynchronous compilation and disc cache repair |
| `python tools.py test-settings` | Windows D3D12 display changes, effects, render-scale rollback and [FPS limits](../scripts/live_settings.py) |

To test with a copy of existing saves, add `--save-directory user` to `test-settings`.

### Color grading at higher resolutions

The game packs 16 slices of its color lookup table into a horizontal strip.
At higher render scales, the first sample in a slice can fall just before
its left edge. This wraps dark reds to full intensity and selects the
previous blue slice. On D3D12 and Vulkan, the shader translators move the
wrap point left by half a lookup texel for this shader and subtract the
offset after taking the fractional part. The 1× path stays unchanged.

Check the shadows around the overturned car at the prologue barricade and
during a zombie grab. Switch from 2× to 3× and back with character shadows
at 1024. At 3×, check with film grain on and off. Shadows should stay dark
and hit flashes and blood should keep their original colors.

### Reading performance logs

Check `Video settings at launch` and any later changes to `Frame output`.
With performance counters enabled, D3D12 logs the first frame queue wait over
25 ms. If more occur in the next 119 frames, the summary includes the first
wait in its count, total and peak. Count it once. Other fence waits, such as a
queue drain during a resolution change, are logged separately.

Check `Audio underruns at title unload` after a clean exit. A zero count can
still occur when dialogue timing drifts relative to the video.

## Game integration

Make guest calls on their owning thread. Patch UI packages in the cache and keep
disc files unchanged. Regenerate translations after editing a manifest.

### Settings

Define shared settings in [profile.txt](../src/settings/profile.txt), one key
per line. Use `bool`, `choice` with allowed values, or `int` and `float` with
inclusive bounds. Keep labels in the UI. Run `lollipop_launcher_native_settings`
after changes.

- Validate saved values separately from launch flags. Preserve overridden preferences when saving other settings.
- [RecompLauncher language choices](../launcher/src/game/recomplauncher.rs) come from the installed text and voice files. Recheck both lists at import and launch. Apply fallbacks for the current session only.

## Control bridge

The bridge makes the session Casual. Launch with isolated saves and wait for the title screen.

```sh
python tools.py run --user-directory out/test-user --cache-directory out/test-cache -- --lollipop.test_directory=out/test-control
```

Run these commands in a second terminal to press A for 150 ms, save
`out/test-control/capture.bmp` and quit.

```sh
python tools.py control "input 4096 0 0 0 0 150"
python tools.py control "capture"
python tools.py control "quit"
```

| [Bridge command](../src/testing/test_bridge.cpp) | Usage |
| --- | --- |
| `input buttons lx ly rx ry ms [lt rt]` | Decimal Xbox button mask, axes from −32768 to 32767, 0 to 10000 ms, optional triggers from 0 to 255 |
| `get key` / `set key value` | Read or change a live setting |
| `input_device keyboard` / `mouse_motion dx dy` | Focus the game and check `input_state` for `pointer_locked=true` |

## Shader collection

Play the affected scene, close the game, then collect the cache.

```sh
python tools.py run --user-directory out/test-user --cache-directory out/test-cache
./out/build/win-amd64-release/lollipop_shader_tool.exe collect out/test-cache out/pipelines.txt "Stage and effects tested"
```

Review `out/pipelines.txt` before updating `assets/shaders/pipelines.txt`.
Verify the result with a fresh cache and normal rendering.

ReXGlue 0.16.1 uses a new D3D12 pipeline layout. The game converts the
bundled 0.15 text inventory on load and rebuilds obsolete binary caches.
Collection and prediction write the new `20261222` text format. Keep each
inventory in a single format. The binary cache also tracks the selected
`gpu.xenos.vertex_math` and `gpu.xenos.texture_fetch` modes.

The bundled inventory groups recorded keys separately from modes
inferred from similar draws. Prefer a recording when replacing an inferred
mode. Entries without a known mode preserve shader relationships and skip
precompilation until a matching draw is recorded.

Keep the `# [recorded]`, `# [inferred]` and `# [generic]` section markers when
editing an inventory. Collect after running the current build at least once.
Collection requires the bundled inventory snapshot and the ROV cache with
its matching `.observed` draw log. Only selected pipelines count as new
recordings. Preserve the section markers when merging inventories.
For discovery, copy or rename the `.xpso` and `.observed` files together
so both have the same stem.

The native D3D12 cache under `cache/shaders/local` is disposable. When the
adapter or build changes, startup can retire recognized native blobs from
other generations of this title after 14 days of inactivity. Shareable
recordings and the user directory are independent of this cleanup.

### Shadergen

Use the SDK to inspect uncompressed shader containers or translate them to
HLSL. For example, run these commands against an imported disc on Windows.

```sh
./out/sdk-0.16.1/bin/rexglue.exe shadergen info game/AshGame/CookedXbox360/GlobalShaderCache-Xbox360.bin
./out/sdk-0.16.1/bin/rexglue.exe shadergen hlsl game/AshGame/CookedXbox360/GlobalShaderCache-Xbox360.bin --output out/shadergen
```

The [Shadergen cache](https://github.com/rexglue/rexglue-sdk/releases/tag/v0.16.0)
targets custom renderers. LC uses the SDK's Xenos drivers, which build
pipelines from guest shader code and draw state. LC also unpacks compressed
UE3 packages and prepares a memory export shader that Shadergen skips.
Normal setup and gameplay don't require DXC.

## Frame timing

```sh
python tools.py run --user-directory out/test-user --cache-directory out/test-cache -- --perf.counters_csv=out/frames.csv
python tools.py frames out/frames.csv --target-fps 60
```

[The report](../scripts/frames.py) defaults to the last 600 guest swap intervals.
Use `--start-host-us` and `--end-host-us` to exclude loading and captures.

ReXGlue writes the run settings to `out/frames.csv.info`. The previous
`--lollipop.perf_log_csv` flag still works. The frame report accepts both the
SDK's `gpu_wait_us` and the older `command_buffer_wait_us` column.

On D3D12, `copy_export_cpu_mirrors` counts draws that avoid readback.
Use `memexport_readbacks`, `memexport_readback_bytes` and `memexport_sync_us`
to measure synchronous transfers. Failures also include delayed transfers.
