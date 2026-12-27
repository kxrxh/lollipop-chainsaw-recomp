# Player guide

[Windows](../README.md#play-on-windows) uses Direct3D 12. [Linux](#native-linux)
uses Vulkan. macOS supports the launcher UI only.

## Languages and DLC

Choose text and voices in **Game Settings** (RecompLauncher) or
**Game settings → General** (standalone).

| Disc | Menus and subtitles | Voices |
| --- | --- | --- |
| US / Europe | English, German, Spanish (Spain and Latin America), French, Italian, Brazilian Portuguese, Russian | English |
| Japan Premium | English, Japanese | English, Japanese |

For costumes, open **DLC** in the standalone launcher, choose a ZIP or folder,
select **Install DLC** and restart the game.

## Controls

| Action | Default |
| --- | --- |
| Move | WASD |
| Camera | Mouse or arrow keys |
| Chainsaw slash / interact | Left mouse |
| Pom-pom bash | Right mouse |
| Low slash | Middle mouse |
| Dodge / leapfrog | Space |
| Lock on | Q |
| Chainsaw dash | E |
| Nick roulette | R |
| Star mode | V |
| Aim blaster / fire | Hold Shift / Shift + left mouse |
| Recover / use lollipop | C or 1 |
| D-pad down / left / right | 2 / 3 / 4 |
| Reset camera | F |
| Help | Tab |
| Pause / cutscene skip prompt | Esc |
| Confirm / skip | Enter or middle mouse |
| Cancel | Backspace or Space |

Restart after rebinding keys. Adjust mouse sensitivity in **Options → Camera**
and stick deadzones in **Options → Controls**.

**F6** opens Cheats and switches to Casual. Ranked leaderboard credit resumes after restart.

## Frame rate and display

Choose a frame rate limit of 60 FPS (default) or 30 FPS in **Options → Graphics**.
Movies may run at 30 FPS.

If controls feel delayed or gameplay runs below the limit, try **Render resolution**
at **1280 x 720** and **Shadow resolution** at **Original**. Compare the same
scene. If the frame rate still varies, try the 30 FPS limit. Changing **Window
resolution** alone leaves GPU rendering at the same resolution. Borderless
fullscreen uses the desktop resolution.

## Saves and updates

Back up the full `user/` folder, including save headers, before moving or
removing a build. Updates and repairs preserve saves, settings and DLC.

- **RecompLauncher** manages updates. Saves are in `recompdata/user/`.
- **Standalone** saves are under **Manage game → Open saves**. Close the game,
  then choose **Updates → Update launcher** followed by **Update game**.
  **Repair game** reinstalls the current version.

## Troubleshooting

In RecompLauncher, start from `recompdata/` for these paths.

| Problem | Fix |
| --- | --- |
| Disc rejected | Check the [media ID and hash](BUILDING.md#supported-game). Extracted folders need `default.xex`, `AshGame/` and `Engine/`. |
| Setup stopped | Check free space and `out/launcher/latest.log`. Close other instances and retry in the same folder. |
| Destination rejected | Choose an empty, writable folder with a short path. |
| Shader preparation failed | Check `cache/shader-precompile.log`. Retry **Manage game → Prepare shaders** in the standalone launcher. |
| Settings revert | Check write access and launch flags. To reset preferences, close the game and rename only `user/pc-settings.toml`. |

Known issues include dialogue sync errors and scenery flicker.

For bug reports, copy `logs/lollipop.log` before relaunching. Include the game
version, OS, GPU, driver, render resolution, FPS cap, checkpoint and reproduction
steps. For dialogue sync issues, include the scene, voice language and whether
the delay grows over time.

## Native Linux

Install [Clang 20.1.8 and dependencies](BUILDING.md#linux-build-dependencies)
and your GPU's Vulkan driver. If the [release](https://github.com/kxrxh/lollipop-chainsaw-recomp/releases/latest)
only includes Windows files, [build the launcher](BUILDING.md#build-the-launcher).

Run these commands in the launcher's folder (`out/launcher/` for a local build).

```sh
chmod +x Lollipop-Chainsaw-Launcher-linux-x86_64
./Lollipop-Chainsaw-Launcher-linux-x86_64
```

Choose an empty folder and ISO, then select **Install game**. Keep the executable,
libraries and `pipelines.txt` together. Use separate caches for Proton.

## Steam Proton

1. Add the Windows launcher to Steam as a non-Steam game.
2. Enable Proton 11 in **Properties → Compatibility**.
3. Launch through Steam. Select the ISO from `Z:` and install to an empty
   folder on Proton's `C:` drive, such as `C:\Games\Lollipop`. Avoid symlinks.
4. Use the same Steam entry and select **Play**.

Your Vulkan driver must support D3D12 rasterizer-ordered views through vkd3d-proton.
If buttons close the launcher, try this Steam launch option.

```text
WINEDLLOVERRIDES="tabtip.exe=" %command%
```

Include the Proton version and a `PROTON_LOG=1 %command%` log in bug reports.
