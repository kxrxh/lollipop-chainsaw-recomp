mod build;
mod installation;
mod launch;
mod recomplauncher;

use build::build_game;
pub use build::{configure_options, manifest};
pub use installation::{
    IDENTITY, build_state, can_update, initialize, install_launcher, publish, ready, recover,
    stage, validate_game,
};
pub(crate) use installation::{build_complete, check_existing_game, validate_source_location};
use launch::play_game;

use crate::{
    files, packages, platform, toolchain,
    tools::{InstallStep, Package, Reporter, Tools},
};
use anyhow::{Context, Result, ensure};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[cfg(not(target_os = "linux"))]
const DISC: Package = Package {
    name: "Disc",
    url: "https://github.com/XboxDev/extract-xiso/releases/download/build-202609111233/extract-xiso-Win64_Release.zip",
    hash: "fc891dfa72f08e3838a2f8b7ec34a8e4d61678da1cc8fee879677f00bf114ce3",
    file: "artifacts/extract-xiso.exe",
};

#[cfg(target_os = "linux")]
const DISC: Package = Package {
    name: "Disc",
    url: "https://github.com/XboxDev/extract-xiso/releases/download/build-202609111233/extract-xiso_Linux.zip",
    hash: "c4b9fbf86b57c74d07fb643522740ae82034d8280ccde24528752cd1cb0b798d",
    file: "extract-xiso",
};

#[derive(Clone, Copy, Debug)]
pub enum Action {
    Install,
    Repair,
    Play,
    Shaders,
}

pub(crate) const COPY_MARKER: &str = "out/launcher/recomplauncher-copy.txt";
pub(crate) struct ImportSource<'a> {
    pub path: &'a Path,
    pub copy_id: Option<&'a str>,
}

/// Successful actions may carry a notice to display instead of the usual completion text.
pub fn run(
    kit: &Path,
    destination: &Path,
    executable: &Path,
    source: Option<&Path>,
    action: Action,
    report: Reporter,
) -> Result<Option<&'static str>> {
    platform::require_game_support()?;
    if matches!(action, Action::Install) {
        initialize(destination)?;
    } else if matches!(action, Action::Play | Action::Shaders) {
        // The lock creates out/launcher. Leave an uninitialized folder available for setup.
        ensure!(
            ready(destination) || can_update(destination),
            "This installation is incomplete. Run setup first."
        );
    }
    let lock = files::lock_installation(destination)?;
    let source = source.map(|path| ImportSource {
        path,
        copy_id: None,
    });
    run_locked(kit, destination, executable, source, action, report, &lock)
}

pub(crate) fn run_locked(
    kit: &Path,
    destination: &Path,
    executable: &Path,
    source: Option<ImportSource<'_>>,
    action: Action,
    report: Reporter,
    _lock: &fs::File,
) -> Result<Option<&'static str>> {
    platform::require_game_support()?;
    let copy_id = source.as_ref().and_then(|input| input.copy_id);
    let source = source.map(|input| input.path);
    let play = matches!(action, Action::Play | Action::Shaders);
    let repair = matches!(action, Action::Repair);
    if !play {
        check_existing_game(destination)?;
        // Repair reuses the imported files even if the original disc was ejected.
        if let Some(source) = source
            && (!repair || source.exists())
        {
            validate_source_location(source, destination)?;
        }
    }
    if repair {
        ensure!(
            can_update(destination),
            "Choose an installation created by this setup to update or repair it."
        );
    } else if !play {
        ensure!(
            source.is_some_and(|p| p.is_dir()
                || p.is_file() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("iso"))),
            "Choose an Xbox 360 ISO or extracted game folder to install."
        );
    }
    let mut tools = Tools::new(report, &destination.join("out/launcher/latest.log"))?;
    let mut updating = false;
    let result = (|| {
        platform::check_closed(destination, executable)?;
        if can_update(destination) {
            recover(destination)?;
        }
        let cache = destination.join(if platform::managed() {
            "cache/tools/packages"
        } else {
            "out/tools/packages"
        });
        if play {
            ensure!(
                ready(destination),
                "This installation is incomplete. Run setup first."
            );
            recomplauncher::refresh(&tools, executable, destination);
            let build = platform::build_directory(destination);
            if cfg!(windows) && !platform::runtime_available(&build) {
                let system = std::env::var_os("SystemRoot")
                    .map(PathBuf::from)
                    .unwrap_or_else(|| PathBuf::from("C:/Windows"))
                    .join("System32");
                let runtime = if platform::runtime_available(&system) {
                    system
                } else {
                    tools
                        .get(&toolchain::RUNTIME, &cache, None)?
                        .parent()
                        .context("Missing runtime directory")?
                        .to_owned()
                };
                packages::copy_runtime(&runtime, &build)?;
            }
            return play_game(&mut tools, destination, matches!(action, Action::Shaders));
        }
        #[cfg(feature = "main-source")]
        let main_kit = if platform::managed() {
            kit.to_owned()
        } else {
            packages::download_main_kit(kit, &tools, destination)?
        };
        #[cfg(feature = "main-source")]
        let kit = main_kit.as_path();
        installation::check_version(destination, &kit.join("VERSION"))?;
        let had_playable = ready(destination);
        let pending = build_state(destination).join("setup.pending");
        files::atomic_write(
            &pending,
            if had_playable {
                b"Updating"
            } else {
                b"Installing"
            },
        )?;
        updating = had_playable;
        tools.begin_step(
            InstallStep::GameTools,
            "Preparing game tools",
            "Unpacking the bundled SDK and runtime libraries.",
        );
        let sdk = packages::install_sdk(kit, destination)?;
        let runtime = sdk.join("bin");
        let mut path = vec![runtime.clone()];
        path.extend(std::env::split_paths(
            &std::env::var_os("PATH").unwrap_or_default(),
        ));
        tools.env.insert("PATH".into(), std::env::join_paths(path)?);
        let game = destination.join("game");
        tools.begin_step(
            InstallStep::GameFiles,
            "Checking game files",
            "Checking your copy of the game.",
        );
        let template = if game.exists() {
            validate_game(&game)?.1
        } else {
            let source = source.context("Choose an Xbox 360 ISO file to import.")?;
            let extracted = source.is_dir();
            // The managed launcher already validated the source when computing its copy ID.
            if extracted && copy_id.is_none() {
                validate_game(source)?;
            }
            let import = destination.join("cache/disc-import");
            files::no_links(&import)?;
            if import.exists() {
                fs::remove_dir_all(&import)?;
            }
            fs::create_dir_all(import.parent().context("Missing import directory")?)?;
            if extracted {
                tools.report("Copying game files", "Importing the selected folder.", -1);
                files::sync_kit(source, &import)?;
            } else {
                let extractor = tools.get(&DISC, &cache, None)?;
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    fs::set_permissions(&extractor, fs::Permissions::from_mode(0o755))?;
                }
                #[cfg(windows)]
                packages::copy_runtime(
                    &runtime,
                    extractor.parent().context("Missing extractor directory")?,
                )?;
                tools.run(
                    &extractor,
                    destination,
                    &[
                        "-x".into(),
                        "-s".into(),
                        "-d".into(),
                        import.to_string_lossy().into_owned(),
                        source.to_string_lossy().into_owned(),
                    ],
                    "Extracting disc",
                )?;
            }
            tools.report("Verifying game files", "Checking the imported copy.", -1);
            let (hash, template) = validate_game(&import).inspect_err(|error| {
                if platform::managed() {
                    println!("wrong-input game {error}");
                }
            })?;
            ensure!(
                !extracted || copy_id.is_none_or(|id| id == hash),
                "The extracted game changed during import. Retry with the original copy."
            );
            publish_import(destination, &import, copy_id)?;
            template
        };
        recomplauncher::refresh(&tools, executable, destination);
        tools.begin_step(
            InstallStep::BuildTools,
            "Preparing build tools",
            "Reusing compatible tools and downloading private packages.",
        );
        let toolchain = toolchain::prepare(&mut tools, &cache, destination, &runtime)?;
        tools.begin_step(
            InstallStep::BuildGame,
            "Preparing game code",
            "Preparing the source files for compilation.",
        );
        build_game(&tools, kit, destination, &sdk, &toolchain, template)?;
        tools.report("Installing game files", "Saving the new build.", -1);
        #[cfg(windows)]
        packages::copy_runtime(&runtime, &stage(destination))?;
        finish_installation(
            &mut tools,
            destination,
            had_playable,
            (!platform::managed()).then_some(executable),
        )
    })();
    if let Err(error) = &result {
        tools.report("Needs attention", &format!("{error:#}"), -1);
        if updating
            && !build_state(destination)
                .join("publish.pending")
                .try_exists()?
        {
            recover(destination).with_context(|| format!("{error:#}"))?;
        }
    }
    result
}

fn publish_import(destination: &Path, import: &Path, copy_id: Option<&str>) -> Result<()> {
    // A retry ignores the marker until game/ exists and needs it once the rename succeeds.
    if let Some(copy_id) = copy_id {
        files::atomic_write(&destination.join(COPY_MARKER), copy_id.as_bytes())?;
    }
    fs::rename(import, destination.join("game"))?;
    Ok(())
}

fn finish_installation(
    tools: &mut Tools,
    destination: &Path,
    had_playable: bool,
    launcher: Option<&Path>,
) -> Result<Option<&'static str>> {
    publish(destination, had_playable)?;
    if let Some(executable) = launcher {
        install_launcher(executable, destination).context(
            "The game is installed, but the launcher could not be copied. Close the other launcher and retry.",
        )?;
    }
    tools.begin_step(
        InstallStep::Shaders,
        "Preparing shaders",
        "Preparing shaders for your graphics settings.",
    );
    let notice = play_game(tools, destination, true).context(
        "The game build is installed, but shader preparation failed. Use Prepare shaders to retry.",
    )?;
    tools.report("Installation complete", "Ready to play", 100);
    Ok(notice)
}

#[cfg(all(test, any(windows, target_os = "linux")))]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[test]
    fn failed_copy_marker_write_leaves_the_import_ready_to_retry() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let import = root.join("cache/disc-import");
        let marker = root.join(COPY_MARKER);
        fs::create_dir_all(&import).unwrap();
        fs::write(import.join("default.xex"), "disc fixture").unwrap();
        fs::create_dir_all(&marker).unwrap();
        assert!(publish_import(root, &import, Some("disc hash")).is_err());
        assert!(!root.join("game").exists());
        assert!(import.join("default.xex").is_file());

        fs::remove_dir(&marker).unwrap();
        publish_import(root, &import, Some("disc hash")).unwrap();
        assert_eq!(fs::read_to_string(marker).unwrap(), "disc hash");
        assert!(root.join("game/default.xex").is_file());
    }

    #[test]
    #[ignore = "requires an isolated game/build fixture in LOLLIPOP_SHADER_INSTALL_TEST"]
    fn real_installation_prepares_shaders() {
        let destination = PathBuf::from(std::env::var_os("LOLLIPOP_SHADER_INSTALL_TEST").unwrap());
        assert_eq!(
            fs::read_to_string(destination.join(".shader-install-test")).unwrap(),
            "Lollipop shader preparation fixture v1"
        );
        let update = platform::build_directory(&destination).is_dir();
        let mut tools = Tools::new(
            Arc::new(|p| println!("{}: {}", p.activity, p.status)),
            &destination.join("out/launcher/prepare-test.log"),
        )
        .unwrap();
        assert_eq!(
            finish_installation(&mut tools, &destination, update, None).unwrap(),
            None
        );
        assert!(ready(&destination));
        assert!(
            fs::read_to_string(destination.join("cache/shader-precompile-progress.txt"))
                .unwrap()
                .trim_end()
                .ends_with(" 0 Complete")
        );
    }

    #[test]
    fn install_and_update_prepare_the_published_build_and_keep_saves_on_failure() {
        for update in [false, true] {
            let temp = tempfile::tempdir().unwrap();
            let destination = temp.path().join("Game installation Ж");
            let active = platform::build_directory(&destination);
            fs::create_dir_all(destination.join("game/AshGame")).unwrap();
            fs::create_dir_all(destination.join("game/Engine")).unwrap();
            fs::write(destination.join("game/default.xex"), "disc fixture").unwrap();
            fs::create_dir_all(destination.join("user")).unwrap();
            fs::write(destination.join("user/save"), "player save").unwrap();
            if update {
                fs::create_dir_all(&active).unwrap();
                fs::write(active.join(platform::executable("lollipop")), "old build").unwrap();
                fs::write(active.join("bindings.toml"), "player bindings").unwrap();
            }
            let staging = stage(&destination);
            fs::create_dir_all(&staging).unwrap();
            for name in ["lollipop", "lollipop_dlc_tool"] {
                fs::write(
                    staging.join(platform::executable(name)),
                    "new build fixture",
                )
                .unwrap();
            }
            for name in packages::RUNTIME {
                fs::write(staging.join(name), "runtime fixture").unwrap();
            }
            #[cfg(target_os = "linux")]
            fs::write(staging.join("pipelines.txt"), "pipeline fixture").unwrap();
            fs::write(staging.join("shader-precompile-v1.ready"), "").unwrap();
            fs::write(staging.join("shader-precompile-headless-v1.ready"), "").unwrap();
            fs::create_dir_all(build_state(&destination)).unwrap();
            fs::write(
                build_state(&destination).join("setup.pending"),
                "Installing",
            )
            .unwrap();
            let events = Arc::new(Mutex::new(Vec::new()));
            let reported = events.clone();
            let log = temp.path().join("setup.log");
            let mut tools = Tools::new(
                Arc::new(move |p| reported.lock().unwrap().push(p.activity)),
                &log,
            )
            .unwrap();
            // The invalid executable stops at process creation, after publication.
            let error = finish_installation(&mut tools, &destination, update, None).unwrap_err();
            assert!(error.to_string().contains("game build is installed"));
            assert!(
                fs::read_to_string(log)
                    .unwrap()
                    .contains("--lollipop.precompile_only=true")
            );
            assert!(ready(&destination));
            assert_eq!(
                fs::read_to_string(destination.join("user/save")).unwrap(),
                "player save"
            );
            assert_eq!(
                fs::read_to_string(active.join(platform::executable("lollipop"))).unwrap(),
                "new build fixture"
            );
            if update {
                assert_eq!(
                    fs::read_to_string(active.join("bindings.toml")).unwrap(),
                    "player bindings"
                );
            }
            let events = events.lock().unwrap();
            assert!(events.iter().any(|e| e == "Preparing shaders"));
            assert!(!events.iter().any(|e| e == "Installation complete"));
        }
    }
}
