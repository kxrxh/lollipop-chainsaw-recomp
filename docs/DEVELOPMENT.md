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
| `python tools.py test-shaders --switch-backends` | Windows RTV and Vulkan replay, parallel pipeline creation, asynchronous compilation and disc cache repair |
| `python tools.py test-settings` | Windows D3D12 display changes, effects, render-scale rollback and [FPS limits](../scripts/live_settings.py) |

To test with a copy of existing saves, add `--save-directory user` to `test-settings`.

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

### Android Vulkan

After [installing the APK and disc](BUILDING.md#experimental-android-build),
close LC and use a separate save directory for profiling. In PowerShell with
`adb` on the path, start a run with a unique log name.

```powershell
$pkg = 'org.lcrecomp.lollipop'
$files = "/storage/emulated/0/Android/data/$pkg/files"
$run = "profile-$(Get-Date -Format yyyyMMdd-HHmmss)"
adb shell "am start -W -n $pkg/dev.rexglue.app.ReXActivity --esa args --app.user_root=$files/cache/test-user,--perf.counters_csv=$files/logs/$run.csv,--perf.gpu_timing=true"
```

Play through the same scene for each run. After several hundred frames, pull
the counters and the device information from the app's log directory.

```powershell
adb pull "$files/logs/$run.csv" "out/android/$run.csv"
adb pull "$files/logs/$run.csv.info" "out/android/$run.csv.info"
python tools.py frames "out/android/$run.csv" --target-fps 60
```

Compare `frame_time_us` and `gpu_busy_us` over the same camera angle. Check
`pipeline_cache_misses` and `frames_skipped_incomplete` separately from
steady gameplay. `shared_memory_upload_bytes` counts host uploads.
`texture_load_bytes` counts guest texture data loaded from resident memory,
including GPU-written data. Neither counter measures total GPU bandwidth.
Close the profiling session before launching from the app drawer to return
to normal saves.

For an uncapped benchmark, append
`,--lollipop.uncapped=true,--gpu.vsync=false,--gpu.frame_limit=0` to
`--esa args`. Use the same flags for both runs. Compare warm samples at
similar GPU frequencies and temperatures. Display refresh, the compositor
and other guest waits may still limit presentation.

Vulkan specializes sign, format and sampling operations for pixel textures
0–7 at pipeline creation. The pipeline key includes only the used slots.
For flat 2D textures with only level zero, the shader can omit gradients
when every sampler on that slot uses equal minification and magnification
filters and no anisotropy. Exponent, coordinate clamp and LOD bias each
have a separate check. With native draws on Windows, the shader reads
LOD bias from each texture's fetch constant. Streaming mip levels can then
change bias without compiling a pipeline for each combination. The loader
validates old records and merges variants that differ only in this flag
in memory. Other sampling and conversion flags still distinguish pipelines.
Allow for compilation on the first launch or after a storage version change.
Early depth testing can also apply when guest boolean 128 is clear, every
discard is guarded by that condition and neither the shader exports nor
the coverage state require late tests. Validate dumped SPIR-V with the
NDK's `spirv-val` after changing the translator.

For diagnostic runs, `--lollipop.screen_percentage=50` requests UE3's
scene upscaler at half width and height. The HUD keeps its original size.
The default of 100 leaves the guest settings alone. Smaller rectangles can
show bands and incorrect colors on Adreno, so use 100 for visual checks.

### Color grading at higher resolutions

LC generates a 16-slice color lookup table in a horizontal strip.
The red coordinate starts at zero in each slice. At higher resolutions a
sample just before that position can wrap to full red and select the
previous blue slice. Both shader translators shift the wrap by half a
lookup texel for this shader and undo the shift after taking the fraction.
The original 1× path stays unchanged.

Check the overturned car at the prologue barricade and the shadows during
a zombie grab. At 3×, test with film grain both on and off. The shadows
should stay dark and hit flashes and blood should keep their original colors.

### Shared Vulkan rendering

The PC and Android targets compile the same built-in GLSL programs from
[`rexglue-native-vulkan.patch`](../patches/rexglue-native-vulkan.patch)
with the SDK's host shader compiler. Test the switches independently.

- `gpu.vulkan.native_draws` selects LC vertex and fragment shaders for
  matching video, vertex color, depth, mesh and radial blur draws. It
  defaults on for Android and off for PC. The SDK still decodes commands and supplies shader metadata,
  descriptors, render state and synchronization. Pipeline creation checks
  the shader hashes and complete variants. Video and radial blur also check
  live texture registers. Unmatched draws use translated shaders. Look for
  `LC native Vulkan` draw counts in the log. Verify movie playback as well
  as the school gate, since Xenos prints vertex fetch slots in reverse order.
- `gpu.vulkan.native_render_targets` enables direct render-to-texture passes,
  partial shadow updates and direct loads of supported scaled color and
  depth textures. Unsupported conversions use a compute shader and a
  temporary buffer. It defaults on for Android and off for PC.
  Set both switches to `false` for the SDK baseline.

On Windows, native draws can compile independent pipelines on the Vulkan
workers while the command processor records the rest of the submission.
With asynchronous shader compilation disabled, the submission waits for
those pipelines before binding them. Draws with export or transfer
dependencies still compile immediately. Set `gpu.vulkan.pipeline_creation_threads=0`
to check the serial path. Use a fresh cache when comparing first-use stalls.
On the synchronous path, both `async_placeholder_draws_skipped` and
`frames_skipped_incomplete` should remain zero.

LC clears the scene and shadow buffers through four-sample surfaces.
Each pixel covers a 2×2 block of the single-sample depth image. With
native render targets enabled, a constant stencil clear can go directly
to that image when the renderer proves exact rectangle coverage, a full
write mask and one matching owner for all affected tiles. Depth stays
intact unless the draw also unconditionally writes zero depth with an
identity Z transform and no depth bias. Other draws use the regular
ownership and transfer code.

The renderer can skip copies under fully overwritten rectangles and
fullscreen color quads. On devices with depth clamping, a rectangle
whose depth falls just below zero can still cover all its pixels.
Verify the school gate shadows, the crowd, HUD and video playback.

Direct resolves require dynamic rendering, one attachment owning the whole
source and an exact match for a previously sampled texture. The front
buffer and HDR passes support uniform 1×, 2× and 3× scales. At 2× and 3×,
full-frame RGBA8, RGB10 and floating-point depth copies can also resolve
directly. The RGB10 pass preserves the bit pattern of the scene's 7e3
colors. The depth pass keeps stencil in the backing buffer and samples the
quantized depth. A full-width RGBA8 or RGB10 copy starting at the origin
and ending on a tile row can reuse the same pass. The shader reads the
remaining rows from the tiled buffer without overwriting them.

For LC's 640×360 post-processing target at 2× and 3×, a single draw
converts signed fixed-point pixels into the sampled image and writes
the tiled copy. The expanded view samples reduced-precision values
while the tiled copy keeps the original half-float bits. The normalized
view uses an exponent bias of −5. Other combinations and devices
without an unsigned integer view use the regular conversion path.

Scaled texture loads can draw directly into the sampled image for
RGBA16_EXPAND and for RGBA8 with gamma on RGB only. Check both the
brightness of the scene and the colors and transparency of the HUD.

At higher scales, each tiled 16-byte run expands in column-major order in
the scaled resolve buffer. The draw scale is a shader specialization constant.
The pass produces both the Vulkan image and its tiled copy so other views and
partial resolves see the same data. For consecutive full HDR resolves to the
same scaled range in one command buffer, only the last needs to write the
tiled copy. Any intervening access to the scaled buffer keeps the earlier
write. Both sampled images are always rendered.
The first use and unsupported layouts
use the SDK resolve path. Keep eligible repeat writes to the HDR texture on
the native path. Switching back to a generic resolve mid-frame produced a
yellow-green cast at the school gate on Adreno 740. Check the prologue bike
sequence, sky, lighting, shadows, UI and video playback after changes.
