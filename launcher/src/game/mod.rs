mod build;
mod installation;
mod launch;

use build::build_game;
pub use build::{configure_options, manifest};
pub(crate) use installation::build_complete;
pub use installation::{
    IDENTITY, build_state, can_update, initialize, install_launcher, publish, ready, recover,
    stage, validate_game,
};
use launch::play_game;

use crate::{
    files, packages, platform, toolchain,
    tools::{Package, Reporter, Tools},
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
pub fn run(
    kit: &Path,
    destination: &Path,
    executable: &Path,
    source: Option<&Path>,
    action: Action,
    report: Reporter,
) -> Result<()> {
    platform::require_game_support()?;
    let play = matches!(action, Action::Play | Action::Shaders);
    let repair = matches!(action, Action::Repair);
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
        initialize(destination)?;
    } else {
        ensure!(
            ready(destination),
            "This installation is incomplete. Run setup first."
        );
    }
    let _lock = files::lock_installation(destination)?;
    let mut tools = Tools::new(report, &destination.join("out/launcher/latest.log"))?;
    let mut had_playable = ready(destination);
    let result = (|| -> Result<()> {
        platform::check_closed(destination, executable)?;
        if repair {
            recover(destination)?;
            had_playable = ready(destination);
        }
        let cache = destination.join(if platform::managed() {
            "cache/tools/packages"
        } else {
            "out/tools/packages"
        });
        if play {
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
        let pending = build_state(destination).join("setup.pending");
        files::atomic_write(&pending, if repair { b"Updating" } else { b"Installing" })?;
        tools.report(
            "Preparing game tools",
            "Step 1 of 4 / Unpacking the bundled SDK and runtime libraries.",
            -1,
        );
        let sdk = packages::install_sdk(kit, destination)?;
        let runtime = sdk.join("bin");
        let mut path = vec![runtime.clone()];
        path.extend(std::env::split_paths(
            &std::env::var_os("PATH").unwrap_or_default(),
        ));
        tools.env.insert("PATH".into(), std::env::join_paths(path)?);
        let game = destination.join("game");
        tools.report(
            "Reading your disc",
            "Step 2 of 4 / Extracting and verifying your disc files.",
            -1,
        );
        if !game.exists() {
            let source = source.context("Choose an Xbox 360 ISO file to import.")?;
            if source.is_dir() {
                validate_game(source)?;
                let source = platform::canonical_path(source)?;
                let data = platform::canonical_path(destination)?;
                ensure!(
                    !data.starts_with(&source) && !source.starts_with(&data),
                    "Choose separate folders for the game copy and its data."
                );
            }
            let import = destination.join("cache/disc-import");
            files::no_links(&import)?;
            if import.exists() {
                fs::remove_dir_all(&import)?;
            }
            fs::create_dir_all(import.parent().context("Missing import directory")?)?;
            if source.is_dir() {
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
            validate_game(&import).inspect_err(|error| {
                if platform::managed() {
                    println!("wrong-input game {error}");
                }
            })?;
            fs::rename(import, &game)?;
        }
        validate_game(&game)?;
        tools.report(
            "Preparing build tools",
            "Step 3 of 4 / Reusing compatible tools and downloading private packages.",
            -1,
        );
        let toolchain = toolchain::prepare(&mut tools, &cache, destination, &runtime)?;
        tools.report(
            "Building your game",
            "Step 4 of 4 / Compiling your game.",
            -1,
        );
        build_game(&tools, kit, destination, &sdk, &toolchain)?;
        #[cfg(windows)]
        packages::copy_runtime(&runtime, &stage(destination))?;
        if !platform::managed() {
            install_launcher(executable, destination)?;
        }
        publish(destination, had_playable)?;
        tools.report("Installation complete", "Ready to play", 100);
        Ok(())
    })();
    if let Err(error) = &result {
        tools.report("Needs attention", &format!("{error:#}"), -1);
        if repair
            && had_playable
            && platform::build_directory(destination)
                .join(platform::executable("lollipop"))
                .is_file()
            && !build_state(destination).join("publish.pending").is_file()
        {
            let _ = fs::remove_file(build_state(destination).join("setup.pending"));
        }
    }
    result
}
