use crate::{files, game, packages, platform, tools::Reporter};
use anyhow::{Context, Result, bail, ensure};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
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
    if let Some(game) = request.game.as_ref().filter(|p| p.is_dir()) {
        let source = platform::canonical_path(game)?;
        ensure!(
            !destination.starts_with(&source) && !source.starts_with(&destination),
            "Choose separate folders for the game copy and its data."
        );
        game::validate_game(game).inspect_err(|error| println!("wrong-input game {error}"))?;
    }
    let report: Reporter = Arc::new(|progress| {
        let text = format!("{} {}", progress.activity, progress.status).replace(['\r', '\n'], " ");
        println!("progress {} {text}", progress.percent.max(0) as f64 / 100.0);
    });
    if !request.prepare {
        return game::run(
            Path::new(""),
            &destination,
            executable,
            None,
            game::Action::Play,
            report,
        );
    }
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
    println!("progress 0 Checking imported copy and build");
    let copy = request
        .game
        .as_ref()
        .map(|path| {
            files::hash_file(&if path.is_dir() {
                path.join("default.xex")
            } else {
                path.to_owned()
            })
        })
        .transpose()?;
    let marker = destination.join("out/launcher/recomplauncher-build.txt");
    game::initialize(&destination)?;
    let already_built = {
        let _lock = files::lock_installation(&destination)?;
        game::recover(&destination)?;
        let previous = fs::read_to_string(&marker).unwrap_or_default();
        if let Some(copy) = &copy {
            ensure!(
                previous.lines().nth(1).is_none_or(|old| old == copy),
                "This data folder contains a different copy. Use the original copy or a new data folder."
            );
        }
        game::ready(&destination)
            && game::build_complete(&platform::build_directory(&destination))
            && previous.lines().next() == Some(identity.as_str())
    };
    if already_built {
        println!("progress 0 Preparing shaders for the existing build");
        return game::run(
            Path::new(""),
            &destination,
            executable,
            None,
            game::Action::Shaders,
            report,
        );
    }
    ensure!(
        !cfg!(windows) || request.accept_msvc && request.accept_windows_sdk,
        "Accept the Microsoft C++ tools and Windows SDK terms before building: pass --accept-msvc-license and --accept-windows-sdk-license."
    );
    let kit = packages::extract_kit(&destination.join("cache/source"))?;
    let action = if game::can_update(&destination) {
        game::Action::Repair
    } else {
        game::Action::Install
    };
    let copy = copy
        .or_else(|| {
            fs::read_to_string(&marker)
                .ok()
                .and_then(|s| s.lines().nth(1).map(str::to_owned))
        })
        .unwrap_or_default();
    if marker.is_file() {
        fs::remove_file(&marker)?;
    }
    game::run(
        &kit,
        &destination,
        executable,
        request.game.as_deref(),
        action,
        report,
    )?;
    let _lock = files::lock_installation(&destination)?;
    files::atomic_write(&marker, format!("{identity}\n{copy}").as_bytes())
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
        for values in [
            vec!["--prepare"],
            vec!["--play", "--data=relative"],
            vec!["--play", "--game=disc.iso"],
            vec!["--prepare", "--game="],
            vec!["--prepare", "--unknown=x"],
            vec!["--prepare", "--game=a", "--game=b"],
        ] {
            assert!(Request::parse(&args(&values), None).is_err());
        }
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
        let mut required: Vec<_> = ["lollipop", "lollipop_shader_tool", "lollipop_dlc_tool"]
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
        fs::write(
            destination.join("out/launcher/recomplauncher-build.txt"),
            files::hash(
                format!(
                    "{}:{}:{}",
                    files::hash(packages::KIT),
                    packages::SDK_COMMIT,
                    std::env::consts::OS
                )
                .as_bytes(),
            ),
        )
        .unwrap();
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
        assert!(log.contains("--lollipop_precompile_only=true"));
        assert!(!destination.join("cache/source").exists());
        request.accept_msvc = true;
        request.accept_windows_sdk = true;
        // Stop rebuilds before unpacking tools or accessing the network.
        fs::create_dir_all(destination.join("cache")).unwrap();
        fs::write(destination.join("cache/source"), "blocked source cache").unwrap();
        for name in &required {
            fs::remove_file(build.join(name)).unwrap();
            assert!(
                run(&request, Path::new("unused")).is_err(),
                "missing {name}"
            );
            fs::write(build.join(name), "build fixture").unwrap();
        }
        fs::write(
            destination.join("out/launcher/recomplauncher-build.txt"),
            "previous release\noriginal copy",
        )
        .unwrap();
        assert!(run(&request, Path::new("unused")).is_err());
        assert_eq!(
            fs::read_to_string(destination.join("user/save")).unwrap(),
            "player save"
        );
    }
}
