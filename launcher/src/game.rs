use crate::{
    files, packages, platform, releases, toolchain,
    tools::{Package, Reporter, Tools},
};
use anyhow::{Context, Result, ensure};
use std::{
    fs,
    path::{Path, PathBuf},
    time::Instant,
};

pub const IDENTITY: &str = "Lollipop Chainsaw Recomp v1";
const GAME_HASH: &str = "a687f47d537b011600146c665e59f5d2b4d4243284799d84fee7da45cdd2df26";
const DISC: Package = Package {
    name: "Disc",
    url: "https://github.com/XboxDev/extract-xiso/releases/download/build-202609111233/extract-xiso-Win64_Release.zip",
    hash: "fc891dfa72f08e3838a2f8b7ec34a8e4d61678da1cc8fee879677f00bf114ce3",
    file: "artifacts/extract-xiso.exe",
};

pub fn can_update(destination: &Path) -> bool {
    fs::read_to_string(destination.join("out/launcher/install.id")).is_ok_and(|s| s == IDENTITY)
        && destination.join("game/default.xex").is_file()
        && destination.join("game/AshGame").is_dir()
        && destination.join("game/Engine").is_dir()
}
pub fn ready(destination: &Path) -> bool {
    platform::GAME_AVAILABLE
        && platform::build_directory(destination)
            .join(platform::executable("lollipop"))
            .is_file()
        && destination.join("game/default.xex").is_file()
        && destination.join("game/AshGame").is_dir()
        && destination.join("game/Engine").is_dir()
        && !destination.join("out/launcher/setup.pending").exists()
}
pub fn initialize(destination: &Path) -> Result<()> {
    files::no_links(destination)?;
    let marker = destination.join("out/launcher/install.id");
    if fs::read_to_string(&marker).is_ok_and(|s| s == IDENTITY) {
        return Ok(());
    }
    for name in [
        "out",
        "game",
        "user",
        "cache",
        platform::LAUNCHER_NAME,
        platform::LEGACY_NAME,
    ] {
        ensure!(
            !destination.join(name).exists(),
            "This folder already contains game or setup files. Choose a new folder for this installation."
        );
    }
    files::atomic_write(&marker, IDENTITY.as_bytes())
}
pub fn validate_game(folder: &Path) -> Result<()> {
    ensure!(
        folder.join("default.xex").is_file()
            && files::hash_file(&folder.join("default.xex"))? == GAME_HASH,
        "This disc does not match the supported Xbox 360 edition (media ID 31BE13D9, version 0.0.0.2)."
    );
    for name in ["AshGame", "Engine"] {
        ensure!(
            folder.join(name).is_dir(),
            "Missing game directory: {name}. Check that your disc was fully extracted."
        );
    }
    Ok(())
}
pub fn stage(destination: &Path) -> PathBuf {
    destination.join("out/build/game-staging")
}
pub fn recover(destination: &Path) -> Result<()> {
    let state = destination.join("out/launcher");
    let journal = state.join("publish.pending");
    if !journal.is_file() {
        return Ok(());
    }
    let record = fs::read_to_string(&journal)?;
    let mut lines = record.split('\n');
    let id = lines.next().unwrap_or("");
    let previous_state = lines.next().unwrap_or("");
    ensure!(
        id.len() == 32
            && id
                .bytes()
                .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
            && ["", "ready", "incomplete", "new"].contains(&previous_state)
            && lines.next().is_none(),
        "The update recovery record is invalid. Keep your user folder; details are in the setup log."
    );
    let previous = state.join(id);
    let active = platform::build_directory(destination);
    files::no_links(&previous)?;
    files::no_links(&active)?;
    let restored = previous.is_dir() && !active.is_dir();
    if restored {
        if let Some(parent) = active.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::rename(&previous, &active)?;
    }
    let playable = active.join(platform::executable("lollipop")).is_file();
    ensure!(
        !previous.is_dir() || playable,
        "The previous game build could not be recovered. Choose Repair game again."
    );
    let published =
        !restored && !stage(destination).exists() && (previous.is_dir() || previous_state == "new");
    if playable && (published || previous_state == "ready") {
        let _ = fs::remove_file(state.join("setup.pending"));
    }
    fs::remove_file(journal)?;
    if previous.is_dir() {
        let _ = fs::remove_dir_all(previous);
    }
    Ok(())
}
pub fn publish(destination: &Path, had_playable: bool) -> Result<()> {
    let stage = stage(destination);
    let active = platform::build_directory(destination);
    ensure!(
        stage.join(platform::executable("lollipop")).is_file()
            && packages::RUNTIME.iter().all(|n| stage.join(n).is_file()),
        "The updated game is incomplete. The previous build was kept."
    );
    files::atomic_write(
        &stage.join("recomp-version.txt"),
        releases::GAME_VERSION.trim().as_bytes(),
    )?;
    if active.is_dir() {
        for entry in fs::read_dir(&active)? {
            let entry = entry?;
            if entry
                .path()
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("toml"))
            {
                files::atomic_write(&stage.join(entry.file_name()), &fs::read(entry.path())?)?;
            }
        }
    }
    let state = destination.join("out/launcher");
    fs::create_dir_all(&state)?;
    if let Some(parent) = active.parent() {
        fs::create_dir_all(parent)?;
    }
    let id = uuid::Uuid::new_v4().simple().to_string();
    let previous_state = if active.is_dir() {
        if had_playable { "ready" } else { "incomplete" }
    } else {
        "new"
    };
    files::atomic_write(
        &state.join("publish.pending"),
        format!("{id}\n{previous_state}").as_bytes(),
    )?;
    if active.is_dir() {
        fs::rename(&active, state.join(&id))?;
    }
    if let Err(error) = fs::rename(&stage, &active) {
        recover(destination)?;
        return Err(error.into());
    }
    recover(destination)
}

pub fn install_launcher(executable: &Path, destination: &Path) -> Result<()> {
    ensure!(
        can_update(destination),
        "Choose an installation created by this launcher."
    );
    let target = destination.join(platform::LAUNCHER_NAME);
    if platform::same_path(executable, &target) {
        return Ok(());
    }
    files::atomic_write(&target, &fs::read(executable)?)
}

pub fn manifest(template: &str, game: &Path, generated: &Path) -> Result<String> {
    let mut text = template.to_owned();
    for (name, path) in [
        ("game_root", game.to_owned()),
        ("file_path", game.join("default.xex")),
        ("out_directory_path", generated.to_owned()),
    ] {
        let path = path
            .to_str()
            .context("The installation path is not valid Unicode.")?
            .replace('\\', "/")
            .replace('"', "\\\"");
        let pattern = regex::Regex::new(&format!(r"(?m)^{name}\s*=.*$"))?;
        text = pattern
            .replace_all(&text, regex::NoExpand(&format!("{name} = \"{path}\"")))
            .into_owned();
    }
    Ok(text)
}
pub fn configure_options(source: &Path, build: &Path) -> Vec<String> {
    let mut args = vec!["-DCMAKE_SUPPRESS_REGENERATION=ON".into()];
    if let Ok(cache) = fs::read_to_string(build.join("CMakeCache.txt"))
        && let Some(line) = cache
            .lines()
            .find_map(|l| l.strip_prefix("CMAKE_HOME_DIRECTORY:INTERNAL="))
        && !platform::same_path(Path::new(line.trim()), source)
    {
        args.push("--fresh".into());
    }
    args
}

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
            return play_game(&tools, destination, matches!(action, Action::Shaders));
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
        fs::remove_file(pending)?;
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

fn build_game(
    tools: &Tools,
    kit: &Path,
    destination: &Path,
    sdk: &Path,
    toolchain: &toolchain::Toolchain,
) -> Result<()> {
    let source = destination.join("out/source");
    files::sync_kit(kit, &source)?;
    let build = destination.join("out/build/game-compile");
    fs::create_dir_all(&build)?;
    let generated = destination.join("out/generated");
    let game = destination.join("game");
    let manifest_path = build.join("codegen.toml");
    let content = manifest(
        &fs::read_to_string(source.join("lollipop_manifest.toml"))?,
        &game,
        &generated,
    )?;
    if fs::read_to_string(&manifest_path).ok().as_deref() != Some(&content) {
        files::atomic_write(&manifest_path, content.as_bytes())?;
    }
    tools.run(
        &sdk.join("bin/rexglue.exe"),
        destination,
        &[
            "codegen".into(),
            manifest_path.to_string_lossy().into_owned(),
        ],
        "Translating game code",
    )?;
    let mut configure = configure_options(&source, &build);
    configure.extend([
        "-S".into(),
        source.to_string_lossy().into_owned(),
        "-B".into(),
        build.to_string_lossy().into_owned(),
        "-G".into(),
        "Ninja".into(),
        format!("-DCMAKE_MAKE_PROGRAM={}", toolchain.ninja.display()),
        format!("-DCMAKE_CXX_COMPILER={}", toolchain.compiler.display()),
        format!("-DCMAKE_PREFIX_PATH={}", sdk.display()),
        format!("-Drexglue_DIR={}", sdk.join("lib/cmake/rexglue").display()),
        "-USDL3_DIR".into(),
        format!("-DLOLLIPOP_GAME_DIR={}", game.display()),
        format!("-DLOLLIPOP_GENERATED_DIR={}", generated.display()),
        format!("-DLOLLIPOP_MANIFEST={}", manifest_path.display()),
        "-DBUILD_TESTING=OFF".into(),
        format!(
            "-DCMAKE_RUNTIME_OUTPUT_DIRECTORY={}",
            stage(destination).display()
        ),
        "-DCMAKE_BUILD_TYPE=Release".into(),
    ]);
    configure.extend(toolchain.arguments.clone());
    tools.run(
        &toolchain.cmake,
        destination,
        &configure,
        "Configuring the game",
    )?;
    tools.run(
        &toolchain.cmake,
        destination,
        &[
            "--build".into(),
            build.to_string_lossy().into_owned(),
            "--target".into(),
            "lollipop".into(),
            "lollipop_shader_tool".into(),
            "lollipop_dlc_tool".into(),
            "--parallel".into(),
            "6".into(),
        ],
        "Building the game",
    )?;
    Ok(())
}
fn play_game(tools: &Tools, destination: &Path, shaders: bool) -> Result<()> {
    let build = platform::build_directory(destination);
    let cache = destination.join("cache");
    let mut args = vec![
        format!("--game_data_root={}", destination.join("game").display()),
        format!("--user_data_root={}", destination.join("user").display()),
        format!("--cache_root={}", cache.display()),
        "--d3d12_pipeline_creation_threads=4".into(),
        "--render_target_path_d3d12=rov".into(),
    ];
    let report = cache.join("shader-precompile-progress.txt");
    if shaders {
        ensure!(
            build.join("shader-precompile-v1.ready").is_file(),
            "Update or rebuild this installation before preparing shaders."
        );
        fs::create_dir_all(&cache)?;
        fs::write(&report, "")?;
        args.extend([
            "--window_hidden=true".into(),
            "--lollipop_precompile_only=true".into(),
            format!("--lollipop_shader_progress={}", report.display()),
            format!(
                "--log_file={}",
                cache.join("shader-precompile.log").display()
            ),
        ]);
    }
    let mut previous = String::new();
    let mut last = Instant::now();
    tools.run_polled(
        &build.join("lollipop.exe"),
        destination,
        &args,
        if shaders {
            "Preparing shaders"
        } else {
            "Game is running"
        },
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
                            &format!("{done} / {total}"),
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
