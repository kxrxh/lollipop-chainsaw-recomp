mod progress;

use crate::{
    files, game, packages, platform,
    tools::{InstallStep, Reporter},
};
use anyhow::{Context, Result, bail, ensure};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

#[derive(Debug, PartialEq)]
pub struct Request {
    pub prepare: bool,
    pub data: PathBuf,
    pub game: Option<PathBuf>,
    pub accept_msvc: bool,
    pub accept_windows_sdk: bool,
}

impl Request {
    pub fn parse(arguments: &[String], data: Option<PathBuf>) -> Result<Option<Self>> {
        let Some(mode) = arguments
            .first()
            .filter(|s| matches!(s.as_str(), "--prepare" | "--play"))
        else {
            return Ok(None);
        };
        let mut request = Self {
            prepare: mode == "--prepare",
            data: PathBuf::new(),
            game: None,
            accept_msvc: false,
            accept_windows_sdk: false,
        };
        for argument in &arguments[1..] {
            match argument.as_str() {
                "--accept-msvc-license" if request.prepare && !request.accept_msvc => {
                    request.accept_msvc = true;
                    continue;
                }
                "--accept-windows-sdk-license"
                    if request.prepare && !request.accept_windows_sdk =>
                {
                    request.accept_windows_sdk = true;
                    continue;
                }
                _ => (),
            }
            let (name, value) = argument
                .split_once('=')
                .context("Use --data=<folder> and --game=<ISO or extracted folder>.")?;
            ensure!(!value.is_empty(), "{name} needs a path.");
            match name {
                "--data" if request.data.as_os_str().is_empty() => request.data = value.into(),
                "--game" if request.prepare && request.game.is_none() => {
                    request.game = Some(value.into())
                }
                _ => bail!("Unknown or duplicate argument: {name}"),
            }
        }
        if request.data.as_os_str().is_empty() {
            request.data = data.context("Pass --data=<folder> or set RECOMPLAUNCHER_DATA.")?;
        }
        ensure!(
            request.data.is_absolute(),
            "The data folder must be an absolute path."
        );
        Ok(Some(request))
    }
}

pub fn run(request: &Request, executable: &Path) -> Result<()> {
    platform::require_game_support()?;
    let destination = &request.data;
    files::no_links(destination)?;
    fs::create_dir_all(destination)?;
    let destination = platform::canonical_path(destination)?;
    let source = request
        .game
        .as_deref()
        .map(|path| game::validate_source_location(path, &destination))
        .transpose()?;
    if request.prepare {
        game::check_existing_game(&destination)?;
        println!("progress 0 Checking game files and installed version");
    }
    if !request.prepare {
        let report: Reporter = Arc::new(|progress| {
            let text =
                format!("{} {}", progress.activity, progress.status).replace(['\r', '\n'], " ");
            println!("progress {} {text}", progress.percent.max(0) as f64 / 100.0);
        });
        return game::run(
            Path::new(""),
            &destination,
            executable,
            None,
            game::Action::Play,
            report,
        )
        .map(|_| ());
    }
    let preparation = Mutex::new(progress::Preparation::default());
    let report: Reporter = Arc::new(move |event| {
        let mut progress = preparation.lock().unwrap();
        if let Some(line) = progress.update(&event) {
            println!("{line}");
        }
    });
    // The source kit includes the game, SDK patches and build rules, so it identifies the build.
    let identity = files::hash(
        format!(
            "{}:{}:{}",
            files::hash(packages::KIT),
            packages::SDK_COMMIT,
            std::env::consts::OS
        )
        .as_bytes(),
    );
    let copy = source
        .as_ref()
        .map(|path| {
            if path.is_dir() {
                game::validate_game(path)
                    .inspect_err(|error| println!("wrong-input game {error}"))
                    .map(|(hash, _)| hash)
            } else {
                files::hash_file(path)
            }
        })
        .transpose()?;
    let marker = destination.join("out/launcher/recomplauncher-build.txt");
    let copy_marker = destination.join(game::COPY_MARKER);
    game::initialize(&destination)?;
    let lock = files::lock_installation(&destination)?;
    game::recover(&destination)?;
    let previous = fs::read_to_string(&marker).unwrap_or_default();
    let original_copy = match fs::read_to_string(&copy_marker) {
        Ok(copy) => Some(copy),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => previous
            .lines()
            .nth(1)
            .filter(|s| !s.is_empty())
            .map(str::to_owned),
        Err(e) => return Err(e.into()),
    };
    let installed = destination.join("game");
    let has_game = installed.try_exists()?;
    if has_game && let Some(candidate) = &copy {
        // For older installations without a marker we can compare the extracted
        // executable. An ISO digest cannot be inferred from an extracted tree.
        let expected = if let Some(recorded) = &original_copy {
            recorded
        } else {
            ensure!(
                source.as_ref().is_some_and(|path| path.is_dir()),
                "This installation has no recorded ISO. Omit --game to reuse it, select a matching extracted folder, or choose a new data folder."
            );
            &files::hash_file(&installed.join("default.xex"))?
        };
        ensure!(
            expected == candidate,
            "This data folder contains a different copy. Use the original copy or a new data folder."
        );
    }
    let copy = if has_game {
        copy.or(original_copy)
    } else {
        copy
    };
    let build = platform::build_directory(&destination);
    let already_built = game::ready(&destination)
        && game::build_complete(&build)
        && build.join("shader-precompile-v1.ready").is_file()
        && previous.lines().next() == Some(identity.as_str());
    if already_built {
        println!("progress 0 Preparing shaders for the existing build");
        let notice = game::run_locked(
            Path::new(""),
            &destination,
            executable,
            None,
            game::Action::Shaders,
            report,
            &lock,
        )?;
        println!("progress 1 {}", notice.unwrap_or("Shaders ready"));
        return Ok(());
    }
    ensure!(
        !cfg!(windows) || request.accept_msvc && request.accept_windows_sdk,
        "Accept the Microsoft C++ tools and Windows SDK terms before building: pass --accept-msvc-license and --accept-windows-sdk-license."
    );
    let action = if game::can_update(&destination) {
        game::Action::Repair
    } else {
        game::Action::Install
    };
    // Preserve a legacy build's known identity before removing its completion marker.
    if has_game
        && let Some(copy) = &copy
        && !copy_marker.try_exists()?
    {
        files::atomic_write(&copy_marker, copy.as_bytes())?;
    }
    if marker.is_file() {
        fs::remove_file(&marker)?;
    }
    println!(
        "progress 0 Step 1/{} · Unpacking game source",
        InstallStep::COUNT
    );
    let kit = packages::extract_kit(&destination.join("cache/source"))?;
    let notice = game::run_locked(
        &kit,
        &destination,
        executable,
        source.as_deref().map(|path| game::ImportSource {
            path,
            copy_id: copy.as_deref(),
        }),
        action,
        report,
        &lock,
    )?;
    let copy = copy.unwrap_or_default();
    files::atomic_write(&marker, format!("{identity}\n{copy}").as_bytes())?;
    println!("progress 1 {}", notice.unwrap_or("Installation complete"));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn headless_arguments_are_opt_in_and_keep_paths_together() {
        let temp = tempfile::tempdir().unwrap();
        assert_eq!(Request::parse(&[], None).unwrap(), None);
        assert_eq!(Request::parse(&args(&["--version"]), None).unwrap(), None);
        let request = Request::parse(
            &args(&["--prepare", "--game=disc [1] Ж.iso"]),
            Some(temp.path().into()),
        )
        .unwrap()
        .unwrap();
        assert!(request.prepare);
        assert_eq!(request.game, Some("disc [1] Ж.iso".into()));
        assert_eq!(request.data, temp.path());
        let licensed = Request::parse(
            &args(&[
                "--prepare",
                "--accept-msvc-license",
                "--accept-windows-sdk-license",
            ]),
            Some(temp.path().into()),
        )
        .unwrap()
        .unwrap();
        assert!(licensed.accept_msvc && licensed.accept_windows_sdk);
        assert!(Request::parse(&args(&["--prepare"]), None).is_err());
        for values in [
            vec!["--play", "--data=relative"],
            vec!["--play", "--game=disc.iso"],
            vec!["--prepare", "--game="],
            vec!["--prepare", "--unknown=x"],
            vec!["--prepare", "--game=a", "--game=b"],
        ] {
            assert!(
                Request::parse(&args(&values), Some(temp.path().into())).is_err(),
                "{values:?}"
            );
        }
    }

    #[test]
    fn relative_disc_path_survives_changing_the_extractor_working_directory() {
        let temp = tempfile::tempdir().unwrap();
        let relative = Path::new("Cargo.toml");
        let source = game::validate_source_location(relative, temp.path()).unwrap();
        assert_eq!(source, platform::canonical_path(relative).unwrap());
    }

    #[test]
    #[cfg(windows)]
    fn building_requires_both_licenses_before_unpacking_or_downloading_tools() {
        for (accept_msvc, accept_windows_sdk) in [(false, false), (true, false), (false, true)] {
            let temp = tempfile::tempdir().unwrap();
            let request = Request {
                prepare: true,
                data: temp.path().into(),
                game: None,
                accept_msvc,
                accept_windows_sdk,
            };
            let error = run(&request, Path::new("unused")).unwrap_err();
            assert!(error.to_string().contains("Accept the Microsoft"));
            assert!(!temp.path().join("cache").exists());
        }
    }

    #[test]
    #[cfg(all(any(windows, target_os = "linux"), target_arch = "x86_64"))]
    fn extracted_copy_cannot_overlap_the_data_or_import_staging_folder() {
        for source_inside in [true, false] {
            let temp = tempfile::tempdir().unwrap();
            let outer = temp.path().join("game and data");
            let inner = outer.join("cache/disc-import");
            fs::create_dir_all(&inner).unwrap();
            fs::write(inner.join("keep"), "player data").unwrap();
            let (source, data) = if source_inside {
                (&inner, &outer)
            } else {
                (&outer, &inner)
            };
            let request = Request {
                prepare: true,
                data: data.to_owned(),
                game: Some(source.to_owned()),
                accept_msvc: false,
                accept_windows_sdk: false,
            };
            assert!(
                run(&request, Path::new("unused"))
                    .unwrap_err()
                    .to_string()
                    .contains("separate folders")
            );
            assert_eq!(
                fs::read_to_string(inner.join("keep")).unwrap(),
                "player data"
            );
        }
    }

    #[test]
    #[cfg(all(any(windows, target_os = "linux"), target_arch = "x86_64"))]
    fn iso_inside_launcher_cleanup_directories_is_preserved() {
        let temp = tempfile::tempdir().unwrap();
        game::initialize(temp.path()).unwrap();
        for directory in ["out/source", "out/build/game-staging", "cache/disc-import"] {
            let source = temp.path().join(directory).join("original.iso");
            fs::create_dir_all(source.parent().unwrap()).unwrap();
            fs::write(&source, "original disc").unwrap();
            let request = Request {
                prepare: true,
                data: temp.path().into(),
                game: Some(source.clone()),
                accept_msvc: true,
                accept_windows_sdk: true,
            };
            assert!(
                run(&request, Path::new("unused"))
                    .unwrap_err()
                    .to_string()
                    .contains("separate folders")
            );
            assert_eq!(fs::read_to_string(&source).unwrap(), "original disc");
            assert!(
                game::run(
                    Path::new("unused"),
                    temp.path(),
                    Path::new("unused"),
                    Some(&source),
                    game::Action::Install,
                    Arc::new(|_| {}),
                )
                .unwrap_err()
                .to_string()
                .contains("separate folders")
            );
            assert_eq!(fs::read_to_string(source).unwrap(), "original disc");
        }
        let safe = temp.path().join("original.iso");
        fs::write(&safe, "original disc").unwrap();
        assert!(game::validate_source_location(&safe, temp.path()).is_ok());
    }

    #[test]
    #[cfg(windows)]
    fn iso_staging_guard_handles_windows_case_aliases() {
        let temp = tempfile::tempdir().unwrap();
        game::initialize(temp.path()).unwrap();
        let source = temp.path().join("CACHE/DISC-IMPORT/original.iso");
        fs::create_dir_all(source.parent().unwrap()).unwrap();
        fs::write(&source, "original disc").unwrap();
        for path in [&source, &temp.path().join("cache/disc-import/original.iso")] {
            assert!(game::validate_source_location(path, temp.path()).is_err());
        }
        assert_eq!(fs::read_to_string(source).unwrap(), "original disc");
    }

    #[test]
    #[cfg(any(windows, target_os = "linux"))]
    fn staging_guard_keeps_selected_links_to_external_inputs() {
        for directory in [false, true] {
            let temp = tempfile::tempdir().unwrap();
            let destination = temp.path().join("installation");
            game::initialize(&destination).unwrap();
            let outside = temp.path().join("original");
            let contents = if directory {
                fs::create_dir_all(&outside).unwrap();
                outside.join("keep")
            } else {
                outside.clone()
            };
            fs::write(&contents, "original disc").unwrap();
            let source = destination.join("cache/disc-import/selected");
            fs::create_dir_all(source.parent().unwrap()).unwrap();
            #[cfg(windows)]
            let link = if directory {
                std::os::windows::fs::symlink_dir(&outside, &source)
            } else {
                std::os::windows::fs::symlink_file(&outside, &source)
            };
            #[cfg(unix)]
            let link = std::os::unix::fs::symlink(&outside, &source);
            if cfg!(windows) && link.as_ref().is_err_and(|e| e.raw_os_error() == Some(1314)) {
                eprintln!("Symlinks require Windows developer mode or administrator privileges.");
                return;
            }
            link.unwrap();
            assert!(game::validate_source_location(&source, &destination).is_err());
            assert!(
                fs::symlink_metadata(source)
                    .unwrap()
                    .file_type()
                    .is_symlink()
            );
            assert_eq!(fs::read_to_string(contents).unwrap(), "original disc");
        }
    }

    #[test]
    #[cfg(all(any(windows, target_os = "linux"), target_arch = "x86_64"))]
    fn partial_game_keeps_existing_files_and_rejects_replacement_before_setup() {
        let temp = tempfile::tempdir().unwrap();
        let destination = temp.path();
        game::initialize(destination).unwrap();
        fs::create_dir_all(destination.join("game/AshGame")).unwrap();
        fs::write(destination.join("game/default.xex"), "original disc").unwrap();
        let source = destination.join("new.iso");
        fs::write(&source, "replacement").unwrap();
        let request = Request {
            prepare: true,
            data: destination.into(),
            game: Some(source.clone()),
            accept_msvc: true,
            accept_windows_sdk: true,
        };
        let error = run(&request, Path::new("unused")).unwrap_err();
        assert!(error.to_string().contains("game/Engine"));
        assert!(error.to_string().contains("new installation folder"));
        assert!(!destination.join("cache").exists());
        assert!(!destination.join("out/launcher/latest.log").exists());
        assert_eq!(
            fs::read_to_string(destination.join("game/default.xex")).unwrap(),
            "original disc"
        );
        assert_eq!(fs::read_to_string(source).unwrap(), "replacement");
    }

    #[test]
    #[cfg(all(any(windows, target_os = "linux"), target_arch = "x86_64"))]
    fn failed_rebuild_keeps_disc_identity_without_a_completion_marker() {
        let temp = tempfile::tempdir().unwrap();
        let destination = temp.path().join("installation");
        game::initialize(&destination).unwrap();
        fs::create_dir_all(destination.join("game/AshGame")).unwrap();
        fs::create_dir_all(destination.join("game/Engine")).unwrap();
        fs::write(destination.join("game/default.xex"), "disc fixture").unwrap();
        fs::create_dir_all(destination.join("user")).unwrap();
        fs::write(destination.join("user/save"), "player save").unwrap();
        let marker = destination.join("out/launcher/recomplauncher-build.txt");
        fs::write(&marker, "previous release\noriginal copy").unwrap();
        fs::create_dir_all(destination.join("cache")).unwrap();
        fs::write(destination.join("cache/source"), "blocked source cache").unwrap();
        let mut request = Request {
            prepare: true,
            data: destination.clone(),
            game: None,
            accept_msvc: true,
            accept_windows_sdk: true,
        };
        assert!(run(&request, Path::new("unused")).is_err());
        assert!(!marker.exists());
        let copy = destination.join("out/launcher/recomplauncher-copy.txt");
        assert_eq!(fs::read_to_string(&copy).unwrap(), "original copy");
        let other = temp.path().join("different.iso");
        fs::write(&other, "different disc").unwrap();
        request.game = Some(other);
        assert!(
            run(&request, Path::new("unused"))
                .unwrap_err()
                .to_string()
                .contains("different copy")
        );
        assert_eq!(fs::read_to_string(copy).unwrap(), "original copy");
        assert_eq!(
            fs::read_to_string(destination.join("user/save")).unwrap(),
            "player save"
        );
    }

    #[test]
    #[cfg(all(any(windows, target_os = "linux"), target_arch = "x86_64"))]
    fn preparation_leaves_another_owners_markers_untouched() {
        let temp = tempfile::tempdir().unwrap();
        game::initialize(temp.path()).unwrap();
        let marker = temp.path().join("out/launcher/recomplauncher-build.txt");
        fs::write(&marker, "previous release\noriginal copy").unwrap();
        let lock = files::lock_installation(temp.path()).unwrap();
        let request = Request {
            prepare: true,
            data: temp.path().into(),
            game: None,
            accept_msvc: true,
            accept_windows_sdk: true,
        };
        assert!(
            run(&request, Path::new("unused"))
                .unwrap_err()
                .to_string()
                .contains("already in use")
        );
        assert_eq!(
            fs::read_to_string(marker).unwrap(),
            "previous release\noriginal copy"
        );
        assert!(
            !temp
                .path()
                .join("out/launcher/recomplauncher-copy.txt")
                .exists()
        );
        drop(lock);
        assert!(files::lock_installation(temp.path()).is_ok());
    }

    #[test]
    #[cfg(all(any(windows, target_os = "linux"), target_arch = "x86_64"))]
    fn failed_import_can_retry_with_a_different_disc() {
        let temp = tempfile::tempdir().unwrap();
        let destination = temp.path().join("installation");
        game::initialize(&destination).unwrap();
        fs::create_dir_all(destination.join("cache")).unwrap();
        fs::write(destination.join("cache/source"), "blocked source cache").unwrap();
        for disc in ["first", "second"] {
            let source = temp.path().join(format!("{disc}.iso"));
            fs::write(&source, disc).unwrap();
            let request = Request {
                prepare: true,
                data: destination.clone(),
                game: Some(source.clone()),
                accept_msvc: true,
                accept_windows_sdk: true,
            };
            let error = run(&request, Path::new("unused")).unwrap_err();
            assert!(!error.to_string().contains("different copy"));
            assert!(!destination.join(game::COPY_MARKER).exists());
        }
    }

    #[test]
    #[cfg(all(any(windows, target_os = "linux"), target_arch = "x86_64"))]
    fn existing_unmarked_game_never_adopts_an_unused_iso() {
        let temp = tempfile::tempdir().unwrap();
        let destination = temp.path().join("installation");
        game::initialize(&destination).unwrap();
        fs::create_dir_all(destination.join("game/AshGame")).unwrap();
        fs::create_dir_all(destination.join("game/Engine")).unwrap();
        fs::write(destination.join("game/default.xex"), "installed copy").unwrap();
        let marker = destination.join("out/launcher/recomplauncher-build.txt");
        fs::write(&marker, "previous release").unwrap();
        for licensed in [false, true] {
            let source = temp.path().join(format!("{licensed}.iso"));
            fs::write(&source, format!("{licensed}")).unwrap();
            let request = Request {
                prepare: true,
                data: destination.clone(),
                game: Some(source),
                accept_msvc: licensed,
                accept_windows_sdk: licensed,
            };
            let error = run(&request, Path::new("unused")).unwrap_err();
            assert!(error.to_string().contains("no recorded ISO"));
            assert!(!destination.join(game::COPY_MARKER).exists());
            assert_eq!(fs::read_to_string(&marker).unwrap(), "previous release");
        }
    }

    #[test]
    #[cfg(all(any(windows, target_os = "linux"), target_arch = "x86_64"))]
    fn preparation_reuses_current_builds_but_still_refreshes_shaders() {
        let temp = tempfile::tempdir().unwrap();
        let destination = temp.path();
        game::initialize(destination).unwrap();
        let build = platform::build_directory(destination);
        fs::create_dir_all(&build).unwrap();
        for folder in ["game/AshGame", "game/Engine", "user"] {
            fs::create_dir_all(destination.join(folder)).unwrap();
        }
        fs::write(destination.join("game/default.xex"), "disc").unwrap();
        let mut required: Vec<_> = ["lollipop", "lollipop_dlc_tool"]
            .into_iter()
            .map(platform::executable)
            .chain(packages::RUNTIME.iter().map(|name| name.to_string()))
            .collect();
        if cfg!(target_os = "linux") {
            required.push("pipelines.txt".into());
        }
        for name in &required {
            fs::write(build.join(name), "build fixture").unwrap();
        }
        fs::write(build.join("shader-precompile-v1.ready"), "").unwrap();
        fs::write(build.join("shader-precompile-headless-v1.ready"), "").unwrap();
        fs::create_dir_all(game::build_state(destination)).unwrap();
        let marker = destination.join("out/launcher/recomplauncher-build.txt");
        let identity = files::hash(
            format!(
                "{}:{}:{}",
                files::hash(packages::KIT),
                packages::SDK_COMMIT,
                std::env::consts::OS
            )
            .as_bytes(),
        );
        fs::write(&marker, &identity).unwrap();
        fs::write(destination.join("user/save"), "player save").unwrap();
        let mut request = Request {
            prepare: true,
            data: destination.into(),
            game: None,
            accept_msvc: false,
            accept_windows_sdk: false,
        };
        // A current build must reach shader preparation without rebuilding or asking for licenses.
        let error = run(&request, Path::new("unused")).unwrap_err();
        assert!(format!("{error:#}").contains("Could not start"));
        let log = fs::read_to_string(destination.join("out/launcher/latest.log")).unwrap();
        assert!(log.contains("--lollipop.precompile_only=true"));
        assert!(!destination.join("cache/source").exists());
        assert!(marker.is_file());
        request.accept_msvc = true;
        request.accept_windows_sdk = true;
        // Stop rebuilds before unpacking tools or accessing the network.
        fs::create_dir_all(destination.join("cache")).unwrap();
        fs::write(destination.join("cache/source"), "blocked source cache").unwrap();
        for required in [
            platform::executable("lollipop_dlc_tool"),
            "shader-precompile-v1.ready".into(),
        ] {
            fs::write(&marker, &identity).unwrap();
            let path = build.join(&required);
            fs::remove_file(&path).unwrap();
            assert!(game::ready(destination));
            assert!(run(&request, Path::new("unused")).is_err());
            assert!(
                !marker.exists(),
                "missing {required} should force a rebuild"
            );
            fs::write(path, "build fixture").unwrap();
        }
        fs::write(&marker, "previous release\noriginal copy").unwrap();
        assert!(run(&request, Path::new("unused")).is_err());
        assert!(!marker.exists(), "a stale build should be rebuilt");
        assert_eq!(
            fs::read_to_string(destination.join("user/save")).unwrap(),
            "player save"
        );
    }
}
