# Compatibility and troubleshooting

Windows x64 uses Direct3D 12. Native x86-64 Linux uses Vulkan.
The macOS launcher cannot install or run the game.

Known issues include occasional dialogue sync errors and scenery flicker.

## Native Linux

Install the [Linux dependencies](BUILDING.md#linux-build-dependencies) and your GPU's
Vulkan driver. Software drivers such as `llvmpipe` are unsuitable for play.

```sh
chmod +x Lollipop-Chainsaw-Launcher-linux-x86_64
```

Open the launcher, select a [supported disc](BUILDING.md#supported-game), choose a
writable installation folder, then install and select **Play**. Keep the executable,
libraries and `pipelines.txt` together. Native and Proton builds use different caches.

## Steam Proton

1. Add the Windows launcher `.exe` to Steam as a non-Steam game.
2. In **Properties → Compatibility**, enable Proton 11.
3. Start it through Steam. Select the ISO from `Z:` and install into an empty folder
   on Proton's `C:` drive, such as `C:\Games\Lollipop`. Linked destinations are rejected.
4. Use the same Steam entry and the launcher's **Play** button for later sessions.

The GPU's Vulkan driver must support D3D12 rasterizer-ordered views through
vkd3d-proton. If launcher buttons close the window, try this Steam launch option.

```text
WINEDLLOVERRIDES="tabtip.exe=" %command%
```

## Frame rate and display

- Choose 30 or 60 FPS. The default is 60 FPS. Prerecorded movies may run at 30 FPS.
- **Window resolution** sets the window size. Borderless fullscreen uses the desktop.
- **Render resolution** controls image detail and GPU load. Lower it if scenes run slowly.

## Controls

The mouse controls the camera and blaster aim directly. Adjust sensitivity in
**Options**. Scripted cameras and the game's aiming limits still apply.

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

Restart after rebinding keys. If a controller drifts, increase that stick's deadzone.
Both sticks use a maximum deadzone of 99%. Older profiles with higher values load at
99%, so full stick deflection can still register.

## Gameplay problems

Saves and PC preferences are in `user/`. For RecompLauncher installations,
look inside `recompdata/`.

- Check that the installation folder is writable and launch arguments are not overriding settings.
- To reset PC preferences, close the game and rename only `user/pc-settings.toml`.
  Keep the rest of `user/`, which contains saves.
- For setup errors, see [setup and build problems](BUILDING.md#setup-and-build-problems).
- Report the game version, OS, GPU and driver, resolution, FPS limit, checkpoint and
  steps to reproduce. Attach `logs/lollipop.log` before launching again.
  For Proton issues, also include the Proton version and a log made with
  `PROTON_LOG=1 %command%`.

### Shader preparation

Installation and updates prepare shaders automatically. The first run can take
several minutes. GPU, driver or renderer changes can require preparation again.
Use **Manage game → Prepare shaders** to retry, then check `cache/shader-precompile.log`
if it fails. Cancel or Escape stops preparation and keeps existing cache files.
New effects can still compile during play.
