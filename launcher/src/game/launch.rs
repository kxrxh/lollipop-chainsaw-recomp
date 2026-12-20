use crate::{files, platform, settings, tools::Tools};
use anyhow::{Result, ensure};
use std::{fs, path::Path, time::Instant};

// RecompLauncher offers a static list across discs. Override unavailable choices
// for this launch only, so the profile still works with a different edition.
fn language_overrides(destination: &Path) -> Vec<String> {
    let Ok(profile) = settings::Settings::load(destination) else {
        return Vec::new();
    };
    let mut args = Vec::new();
    for field in settings::FIELDS {
        if settings::available(Some(destination), field.name, &profile.values[field.name]) {
            continue;
        }
        if let Some((fallback, _)) = field
            .choices
            .iter()
            .find(|(value, _)| settings::available(Some(destination), field.name, value))
        {
            args.push(format!("--{}={fallback}", field.name.replacen('_', ".", 1)));
        }
    }
    args
}

fn shader_completion(text: &str) -> Result<Option<&'static str>> {
    let values: Vec<_> = text.split_whitespace().collect();
    match values.as_slice() {
        ["0", "0", "0", "Unsupported"] => Ok(Some(
            "Shader preparation skipped. This adapter lacks D3D12 rasterizer ordered views. Shaders will compile during play.",
        )),
        [done, total, "0", "Complete"]
            if done == total && total.parse::<u64>().is_ok_and(|n| n > 0) =>
        {
            Ok(None)
        }
        _ => anyhow::bail!(
            "Shader preparation did not finish. Check cache/shader-precompile.log before retrying."
        ),
    }
}

pub(super) fn play_game(
    tools: &mut Tools,
    destination: &Path,
    shaders: bool,
) -> Result<Option<&'static str>> {
    let build = platform::build_directory(destination);
    let cache = destination.join("cache");
    let mut args = vec![
        format!("--title.game_root={}", destination.join("game").display()),
        format!("--app.user_root={}", destination.join("user").display()),
        format!("--app.cache_root={}", cache.display()),
    ];
    let log = if shaders {
        cache.join("shader-precompile.log")
    } else {
        destination.join("logs").join("lollipop.log")
    };
    args.push(format!("--log.file_name={}", log.display()));
    if !shaders && platform::managed() {
        args.extend(language_overrides(destination));
    }
    if cfg!(windows) {
        args.extend([
            "--gpu.d3d12.pipeline_creation_threads=4".into(),
            "--gpu.d3d12.render_target_path=rov".into(),
        ]);
    }
    let report = cache.join("shader-precompile-progress.txt");
    if shaders {
        ensure!(
            build.join("shader-precompile-v1.ready").is_file(),
            "Update or rebuild this installation before preparing shaders."
        );
        files::atomic_write(&report, b"")?;
        tools.report("Preparing shaders", "Checking shader cache…", -1);
        if build.join("shader-precompile-headless-v1.ready").is_file() {
            args.push("--ui.driver=none".into());
        } else {
            // Older builds show their SDL window before applying window_hidden.
            #[cfg(windows)]
            tools
                .env
                .insert("SDL_VIDEO_DRIVER".into(), "offscreen".into());
            args.extend([
                "--lollipop.window_hidden=true".into(),
                "--ui.fullscreen=false".into(),
            ]);
        }
        args.extend([
            "--lollipop.precompile_only=true".into(),
            "--gpu.xenos.store_shaders=true".into(),
            "--apu.mute=true".into(),
            format!("--lollipop.shader_progress={}", report.display()),
        ]);
    }
    files::atomic_write(&log, b"")?;
    let mut previous = String::new();
    let mut last = Instant::now();
    tools.run_polled(
        &build.join(platform::executable("lollipop")),
        destination,
        &args,
        if shaders {
            "Preparing shaders"
        } else {
            "Game is running"
        },
        !shaders,
        || {
            if shaders && last.elapsed().as_millis() >= 100 {
                last = Instant::now();
                if let Ok(status) = fs::read_to_string(&report)
                    && status != previous
                {
                    previous = status.clone();
                    let values: Vec<_> = status.trim().splitn(4, ' ').collect();
                    if values.len() == 4
                        && let (Ok(done), Ok(total)) =
                            (values[0].parse::<u64>(), values[1].parse::<u64>())
                    {
                        tools.report(
                            values[3],
                            &format!("{done} of {total}"),
                            done.saturating_mul(100)
                                .checked_div(total)
                                .map_or(-1, |percent| percent.min(100) as i32),
                        );
                    }
                }
            }
        },
    )?;
    if shaders {
        return shader_completion(&fs::read_to_string(report)?);
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shader_completion_requires_a_consistent_final_record() {
        assert_eq!(shader_completion("6483 6483 0 Complete\n").unwrap(), None);
        let notice = shader_completion("0 0 0 Unsupported").unwrap().unwrap();
        assert!(notice.contains("skipped") && notice.contains("during play"));
        for invalid in [
            "0 0 0 Complete",
            "1 2 0 Complete",
            "2 1 0 Complete",
            "2 2 1 Complete",
            "2 2 0 Unsupported",
            "0 0 1 Failed",
            "1 1 0 Complete extra",
            "x x 0 Complete",
            "",
        ] {
            assert!(shader_completion(invalid).is_err(), "{invalid}");
        }
    }

    #[test]
    fn managed_launch_falls_back_only_for_missing_languages() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let cooked = root.join("game/AshGame/CookedXbox360");
        fs::create_dir_all(&cooked).unwrap();
        fs::write(cooked.join("Coalesced_INT.bin"), "").unwrap();
        fs::create_dir(root.join("user")).unwrap();
        let profile = root.join("user/pc-settings.toml");
        let text = "lollipop_language = \"JPN\"\nlollipop_voice_language = \"JPN\"\n";
        fs::write(&profile, text).unwrap();
        assert_eq!(
            language_overrides(root),
            ["--lollipop.language=INT", "--lollipop.voice_language=auto"]
        );
        fs::write(cooked.join("voiceresource_LOC_JPN.xxx"), "").unwrap();
        assert_eq!(language_overrides(root), ["--lollipop.language=INT"]);
        fs::write(cooked.join("Coalesced_JPN.bin"), "").unwrap();
        assert!(language_overrides(root).is_empty());
        assert_eq!(fs::read_to_string(profile).unwrap(), text);
    }

    #[test]
    fn shader_preparation_uses_the_installed_builds_ui_capability() {
        for (shaders, headless) in [(true, false), (true, true), (false, true)] {
            let temp = tempfile::tempdir().unwrap();
            let destination = temp.path().join("Game installation Ж");
            let build = platform::build_directory(&destination);
            fs::create_dir_all(&build).unwrap();
            fs::write(build.join("shader-precompile-v1.ready"), "").unwrap();
            if headless {
                fs::write(build.join("shader-precompile-headless-v1.ready"), "").unwrap();
            }
            let log = temp.path().join("launcher.log");
            let save = destination.join("save");
            fs::write(&save, "player save").unwrap();
            let linked = if shaders {
                "cache/shader-precompile-progress.txt"
            } else {
                "logs/lollipop.log"
            };
            fs::create_dir_all(destination.join(linked).parent().unwrap()).unwrap();
            fs::hard_link(&save, destination.join(linked)).unwrap();
            let mut tools = Tools::new(std::sync::Arc::new(|_| {}), &log).unwrap();
            // Stop at process creation so the real launch command can be checked without game files.
            let error = play_game(&mut tools, &destination, shaders).unwrap_err();
            assert!(error.to_string().contains("Could not start"));
            assert_eq!(fs::read_to_string(save).unwrap(), "player save");
            let command = fs::read_to_string(&log).unwrap();
            assert_eq!(command.matches("--log.file_name=").count(), 1);
            let game_log = destination.join("logs").join("lollipop.log");
            let shader_log = destination.join("cache").join("shader-precompile.log");
            let expected_log = if shaders { &shader_log } else { &game_log };
            let log_argument = format!("--log.file_name={}", expected_log.display());
            assert!(command.contains(&format!("{log_argument:?}")));
            assert_eq!(game_log.parent().unwrap().is_dir(), !shaders);
            assert_eq!(command.contains("--ui.driver=none"), shaders && headless);
            assert_eq!(
                command.contains("--ui.fullscreen=false"),
                shaders && !headless
            );
            #[cfg(windows)]
            assert_eq!(
                tools
                    .env
                    .get(std::ffi::OsStr::new("SDL_VIDEO_DRIVER"))
                    .map(|v| v.as_os_str()),
                (shaders && !headless).then_some(std::ffi::OsStr::new("offscreen"))
            );
            assert_eq!(
                command.contains("--lollipop.window_hidden=true"),
                shaders && !headless
            );
            assert_eq!(command.contains("--lollipop.precompile_only=true"), shaders);
            assert_eq!(command.contains("--gpu.xenos.store_shaders=true"), shaders);
            assert_eq!(command.contains("--apu.mute=true"), shaders);
        }
    }
}
