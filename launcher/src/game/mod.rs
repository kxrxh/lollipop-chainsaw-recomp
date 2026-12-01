mod build;
mod installation;
mod launch;

use build::build_game;
pub use build::{configure_options, manifest};
pub use installation::{
    IDENTITY, can_update, initialize, install_launcher, publish, ready, recover, stage,
    validate_game,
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

const DISC: Package = Package {
    name: "Disc",
    url: "https://github.com/XboxDev/extract-xiso/releases/download/build-202609111233/extract-xiso-Win64_Release.zip",
    hash: "fc891dfa72f08e3838a2f8b7ec34a8e4d61678da1cc8fee879677f00bf114ce3",
    file: "artifacts/extract-xiso.exe",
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
            source.is_some_and(
                |p| p.is_file() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("iso"))
            ),
            "Choose an Xbox 360 ISO file to install."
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
        let cache = destination.join("out/tools/packages");
        if play {
            let build = platform::build_directory(destination);
            if !platform::runtime_available(&build) {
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
        let pending = destination.join("out/launcher/setup.pending");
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
            let extractor = tools.get(&DISC, &cache, None)?;
            packages::copy_runtime(
                &runtime,
                extractor.parent().context("Missing extractor directory")?,
            )?;
            let import = destination.join(format!("import-{}", uuid::Uuid::new_v4().simple()));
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
            validate_game(&import)?;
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
            "Step 4 of 4 / Compiling your Windows game.",
            -1,
        );
        build_game(&tools, kit, destination, &sdk, &toolchain)?;
        packages::copy_runtime(&runtime, &stage(destination))?;
        install_launcher(executable, destination)?;
        publish(destination, had_playable)?;
        tools.report("Installation complete", "Ready to play", 100);
        Ok(())
    })();
    if let Err(error) = &result {
        tools.report("Needs attention", &format!("{error:#}"), -1);
        if repair
            && had_playable
            && platform::build_directory(destination)
                .join("lollipop.exe")
                .is_file()
            && !destination.join("out/launcher/publish.pending").is_file()
        {
            let _ = fs::remove_file(destination.join("out/launcher/setup.pending"));
        }
    }
    result
}
