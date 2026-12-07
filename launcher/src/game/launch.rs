use crate::{files, platform, tools::Tools};
use anyhow::{Result, ensure};
use std::{fs, path::Path, time::Instant};

pub(super) fn play_game(tools: &mut Tools, destination: &Path, shaders: bool) -> Result<()> {
    let build = platform::build_directory(destination);
    let cache = destination.join("cache");
    let mut args = vec![
        format!("--game_data_root={}", destination.join("game").display()),
        format!("--user_data_root={}", destination.join("user").display()),
        format!("--cache_root={}", cache.display()),
    ];
    let log = if shaders {
        cache.join("shader-precompile.log")
    } else {
        destination.join("logs").join("lollipop.log")
    };
    args.push(format!("--log_file={}", log.display()));
    if cfg!(windows) {
        args.extend([
            "--d3d12_pipeline_creation_threads=4".into(),
            "--render_target_path_d3d12=rov".into(),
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
            args.extend(["--window_hidden=true".into(), "--fullscreen=false".into()]);
        }
        args.extend([
            "--lollipop_precompile_only=true".into(),
            "--store_shaders=true".into(),
            "--audio_mute=true".into(),
            format!("--lollipop_shader_progress={}", report.display()),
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
            Ok(())
        },
    )?;
    if shaders {
        let text = fs::read_to_string(report)?;
        let values: Vec<_> = text.split_whitespace().collect();
        ensure!(
            values.len() == 4
                && values[0].parse::<u64>().is_ok()
                && values[1].parse::<u64>().is_ok()
                && values[2] == "0"
                && values[3] == "Complete",
            "Shader preparation did not finish. Check cache/shader-precompile.log before retrying."
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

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
            assert_eq!(command.matches("--log_file=").count(), 1);
            let game_log = destination.join("logs").join("lollipop.log");
            let shader_log = destination.join("cache").join("shader-precompile.log");
            let expected_log = if shaders { &shader_log } else { &game_log };
            let log_argument = format!("--log_file={}", expected_log.display());
            assert!(command.contains(&format!("{log_argument:?}")));
            assert_eq!(game_log.parent().unwrap().is_dir(), !shaders);
            assert_eq!(command.contains("--ui.driver=none"), shaders && headless);
            assert_eq!(command.contains("--fullscreen=false"), shaders && !headless);
            #[cfg(windows)]
            assert_eq!(
                tools
                    .env
                    .get(std::ffi::OsStr::new("SDL_VIDEO_DRIVER"))
                    .map(|v| v.as_os_str()),
                (shaders && !headless).then_some(std::ffi::OsStr::new("offscreen"))
            );
            assert_eq!(
                command.contains("--window_hidden=true"),
                shaders && !headless
            );
            assert_eq!(command.contains("--lollipop_precompile_only=true"), shaders);
            assert_eq!(command.contains("--store_shaders=true"), shaders);
            assert_eq!(command.contains("--audio_mute=true"), shaders);
        }
    }
}
