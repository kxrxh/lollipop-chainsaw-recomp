# Compatibility and troubleshooting

A player reported completing the prologue and all six stages on Windows. They saw occasional stutter, some cutscene dialogue drifted out of sync, and a few surfaces flickered in Stage 4. [Playthrough report](https://github.com/kxrxh/lollipop-chainsaw-recomp/issues/6#issuecomment-7075747322) · [Stage 4 report](https://github.com/kxrxh/lollipop-chainsaw-recomp/issues/6#issuecomment-7002269759)

The Windows playthrough configuration is Windows x64, Direct3D 12 ROV, an i7-10700K, 32 GB of RAM and an RTX 3080 at 2560×1440. Setup requires the [supported Xbox 360 disc](BUILDING.md#supported-game). Multi-monitor setups, physical controllers and Steam Deck hardware have limited test coverage.

## Native Linux

On x86-64 Linux, use the native Slint launcher and a Vulkan-capable graphics driver. On Ubuntu 24.04, install Clang 20.1.8, CMake, Ninja, GCC 13's C++ headers, Cairo and OpenSSL development files. The [build guide](BUILDING.md#linux-build-dependencies) lists the packages.

1. Download `Lollipop-Chainsaw-Launcher-linux-x86_64`. Enable **Allow executing file as program** in its file properties, or run `chmod +x Lollipop-Chainsaw-Launcher-linux-x86_64`.
2. Open the launcher, select your supported Xbox 360 ISO, then choose a writable installation folder. **Install game** extracts the disc and builds the Linux executable.
3. Choose **Play** to use Vulkan. **Prepare shaders** indexes shaders from your disc and replays Vulkan pipelines recorded on this installation. A new effect can compile the first time you see it.
4. Start subsequent sessions through the launcher's **Play** button. Keep the game executable, its libraries and `pipelines.txt` in the installed build folder.

Native and Proton builds use different executable and pipeline-cache formats. Native setup writes `out/launcher/latest.log` and shader preparation writes `cache/shader-precompile.log`.

Use your GPU's Vulkan driver for play. In an Ubuntu 24.04 virtual machine, Mesa 25.2.8's llvmpipe software driver completed shader preparation but crashed in LLVM while drawing the startup sequence. If your game log names `llvmpipe`, check that the graphics driver is installed and that the game can access the GPU.

## Steam Proton

1. Put the Windows release launcher in a writable folder on your Linux filesystem. In Steam, choose **Games → Add a Non-Steam Game** and browse to the launcher `.exe`.
2. Open that entry's **Properties → Compatibility**, enable **Force the use of a specific Steam Play compatibility tool**, and select Proton 11.
3. Start the launcher from Steam. Select your Xbox 360 ISO and an empty folder on Proton's `C:` drive, such as `C:\Games\Lollipop`. You can browse to the ISO on `Z:`. Wine can present Linux mount points as folder links, which the installer rejects as destinations. For an existing installation, use **Locate game** and select the folder containing `game/`, `user/` and `out/`.
4. Choose **Manage game → Prepare shaders** or **Play**. Preparing the bundled pipelines requires a Vulkan driver that exposes D3D12 rasterizer-ordered views through vkd3d-proton. The launcher can use software rendering independently of the game.

Use the same launcher Steam entry for subsequent launches, then choose **Play**. The launcher supplies the installation's game, save and shader-cache paths.

If clicking a launcher button closes the window under Proton 11, set the launcher's **Properties → General → Launch Options** to `WINEDLLOVERRIDES="tabtip.exe=" %command%` and restart it. This disables Wine's touch-keyboard helper for that shortcut.

For diagnostics, set the Steam entry's launch options to `PROTON_LOG=1 %command%`. Include the Proton version, GPU and driver along with the failing action's log. Setup writes `out/launcher/latest.log`, shader preparation writes `cache/shader-precompile.log`, and Proton writes `steam-<appid>.log` in your home directory by default. [Proton runtime options](https://github.com/ValveSoftware/Proton#runtime-config-options)

## Known issues

- **First-use stutter.** A new effect can briefly freeze the picture while its graphics pipeline compiles. Reports include explosions and cutscenes. If it happens again on the same effect, mention that in your report.
- **Scenery flicker.** Draws now wait for missing graphics pipelines to finish compiling. Reports of flickering car piles in Stage 1's junkyard and objects in Stage 4's digital sections at 1440p remain under investigation.
- **Reload hangs.** Earlier builds could hang on Continue, Restart or the phone call after the third prologue rescue. Recent checkpoint tests passed. If a hang recurs, include the checkpoint and the game log.

## Gameplay problems

For setup, disc import or compiler errors, see [setup and build problems](BUILDING.md#setup-and-build-problems). For a gameplay issue, include your game version, GPU, frame-rate limit, render resolution, and the steps that trigger it. After a crash, open the `logs` folder inside your installation folder and attach `lollipop.log` before launching again. This location applies to launcher Play and `python tools.py run` on Windows, Linux and Proton. Older releases keep game logs under `out/build/win-amd64-release/logs/` on Windows and Proton or `out/build/linux-amd64-release/logs/` on native Linux.

### Shader preparation

Installation and game updates automatically prepare shaders before reporting **Ready to play**. The first preparation can take several minutes. D3D12 keeps compiled native pipelines locally under `cache/shaders/local/` for subsequent launches. GPU or driver changes, renderer updates, changed graphics settings and damaged cache entries can require new compilation. To run preparation separately, select **Manage game → Prepare shaders**. From a source checkout, run `python tools.py run --precompile-shaders`.
Choosing **Cancel**, pressing **Escape**, or closing the preparation window stops preparation and exits the game. Existing cached files are kept for the next launch.

### Shader coverage

The bundled D3D12 pipeline inventory includes effects from all seven stages, including boss transformations, Juliet’s unlockable finishers and barrel explosions, with additional coverage for gym, barn, water and driving scenes. Preparation also predicts a limited number of additional pipelines from the disc's material relationships. Material scanning and compatible native pipelines are cached. Other moves, outfits and effects can still compile during play.

To report a D3D12 hitch, close the game and run this command from the installation folder. Replace the quoted text with the stage and effect you saw.

```powershell
./out/build/win-amd64-release/lollipop_shader_tool.exe collect cache stage-pipelines.txt "Stage 5, exploding barrel"
```

Attach `stage-pipelines.txt` to the issue. On older installations without the tool, attach `cache/shaders/shareable/565707D0.rov.d3d12.xpso` instead.

### Shader preparation fails

Check `cache/shader-precompile.log` after using **Prepare shaders**. Enable shader storage. The Windows build uses D3D12 ROV and the native Linux build uses Vulkan. To test from a source checkout, choose an unused cache directory so your existing cache stays intact.

```powershell
python tools.py run --cache-directory out/cache-check --precompile-shaders -- --store_shaders=true
```

### Graphics crash or slow scenes

On AMD, Windows builds request D3D12 device removal diagnostics (DRED) and label guest
draws with their shader IDs. On other GPUs, enable diagnostics with
`python tools.py run -- --gpu.d3d12.dred=true`. If the game reports a lost graphics device, save the log before
relaunching. Include the stage and the action just before the crash. A driver may
report the failure several draws later.

For slow scenes, try 60 FPS and a lower **Render resolution**. From a source checkout,
compare performance with diagnostics disabled using `python tools.py run -- --gpu.d3d12.dred=false`.
To compare the RTV renderer, run `python tools.py run -- --render_target_path_d3d12=rtv --readback_memexport=true`.

### Keyboard and controller prompts do not update

Restart the game after rebinding keys. For mixed keyboard and controller input, run `python tools.py run -- --readback_memexport=true --readback_memexport_fast=false` from a source checkout. For the original Xbox button artwork, use `python tools.py run -- --no-mnk_mode`.

### PC settings are unusable or do not persist

Check that the installation folder is writable and that a launch argument or environment variable isn’t overriding the setting. To reset PC preferences, close the game and rename **only** `user/pc-settings.toml` to `pc-settings.toml.bak`. The next launch restores defaults and imports native options. The rest of `user/` contains your saves.

## Frame rate and display

- **Frame rate.** The default is 60 FPS. You can switch to the original 30 FPS during play. Old 90 and 120 FPS profile selections fall back to 60 FPS. Prerecorded movies may run at 30 FPS.
- **Resolution.** Borderless fullscreen uses your desktop resolution. **Window resolution** sets the window size. **Render resolution** sets the resolution used to draw the game.
- **Shadows.** **Original** keeps the game’s character shadows, normally capped at 128. The 256, 512 and 1024 settings add detail and increase GPU load. You can switch during play.

## Controls

Adjust mouse sensitivity in **Options**. If a controller stick drifts, raise its movement or camera deadzone until the drift stops. At 100%, that stick is disabled.

| Action | Default key |
| --- | --- |
| Move | WASD |
| Camera | Mouse or arrow keys |
| Chainsaw slash / interact | Left mouse |
| Pom-pom bash | Right mouse |
| Low slash | Middle mouse |
| Dodge / leapfrog | Space |
| Lock-on | Q |
| Chainsaw dash | E |
| Nick roulette | R |
| Star mode | V |
| Aim blaster / fire | Hold Shift / Shift + left mouse |
| Recover / use lollipop | C or 1 |
| D-pad down, left, right | 2, 3, 4 |
| Reset camera | F |
| Help | Tab |
| Pause / cutscene skip dialog | Esc |
| Confirm menus / skip | Enter or middle mouse |
| Cancel menus | Backspace or Space |
