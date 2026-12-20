use crate::{files, packages, platform, releases};
use anyhow::{Context, Result, ensure};
use std::{
    fs,
    path::{Path, PathBuf},
};

pub const IDENTITY: &str = "Lollipop Chainsaw Recomp v1";
const GAME_HASH: &str = "a687f47d537b011600146c665e59f5d2b4d4243284799d84fee7da45cdd2df26";
const JAPAN_GAME_HASH: &str = "3af1746b8d8e42f8e964ab89c9aec2a7a387a0fca02fee068b1bb55a50dc86e7";

pub fn can_update(destination: &Path) -> bool {
    fs::read_to_string(destination.join("out/launcher/install.id")).is_ok_and(|s| s == IDENTITY)
        && destination.join("game/default.xex").is_file()
        && destination.join("game/AshGame").is_dir()
        && destination.join("game/Engine").is_dir()
}
pub fn build_state(destination: &Path) -> PathBuf {
    destination.join(if cfg!(target_os = "linux") {
        "out/launcher/linux"
    } else {
        "out/launcher"
    })
}
pub fn ready(destination: &Path) -> bool {
    platform::GAME_AVAILABLE
        && playable_build(&platform::build_directory(destination))
        && destination.join("game/default.xex").is_file()
        && destination.join("game/AshGame").is_dir()
        && destination.join("game/Engine").is_dir()
        && !build_state(destination).join("setup.pending").exists()
}
fn playable_build(build: &Path) -> bool {
    build.join(platform::executable("lollipop")).is_file()
        && (!cfg!(target_os = "linux") || build.join("pipelines.txt").is_file())
        && packages::RUNTIME
            .iter()
            .all(|name| build.join(name).is_file())
}
pub fn initialize(destination: &Path) -> Result<()> {
    files::no_links(destination)?;
    let marker = destination.join("out/launcher/install.id");
    if fs::read_to_string(&marker).is_ok_and(|s| s == IDENTITY) {
        return Ok(());
    }
    for name in ["out", "game", "user", "cache", platform::LAUNCHER_NAME] {
        ensure!(
            !destination.join(name).exists(),
            "This folder already contains game or setup files. Choose a new folder for this installation."
        );
    }
    files::atomic_write(&marker, IDENTITY.as_bytes())
}
pub fn validate_game(folder: &Path) -> Result<(String, &'static str)> {
    ensure!(
        folder.join("default.xex").is_file(),
        "Missing default.xex. Check that your disc was fully extracted."
    );
    let hash = files::hash_file(&folder.join("default.xex"))?;
    let template = match hash.as_str() {
        GAME_HASH => "lollipop_manifest.toml",
        JAPAN_GAME_HASH => "lollipop_japan_manifest.toml",
        _ => anyhow::bail!(
            "Unsupported Xbox 360 disc. Use media ID 31BE13D9 (0.0.0.2) or Japan Premium 3759EFF2 (0.0.0.11)."
        ),
    };
    for name in ["AshGame", "Engine"] {
        ensure!(
            folder.join(name).is_dir(),
            "Missing game directory: {name}. Check that your disc was fully extracted."
        );
    }
    Ok((hash, template))
}
pub(crate) fn validate_source_location(source: &Path, destination: &Path) -> Result<PathBuf> {
    let source_path = platform::canonical_path(source)?;
    let data = platform::canonical_path(destination)?;
    let mut overlaps =
        source.is_dir() && (data.starts_with(&source_path) || source_path.starts_with(&data));
    let import = data.join("cache/disc-import");
    if import.exists() {
        let import = platform::canonical_path(&import)?;
        overlaps |= source_path.starts_with(&import);
        for parent in source.ancestors().skip(1) {
            let parent = if parent.as_os_str().is_empty() {
                Path::new(".")
            } else {
                parent
            };
            overlaps |= platform::same_path(&platform::canonical_path(parent)?, &import);
        }
    }
    ensure!(
        !overlaps,
        "Choose separate folders for the game copy and its data."
    );
    Ok(source_path)
}
pub fn stage(destination: &Path) -> PathBuf {
    destination.join(if cfg!(target_os = "linux") {
        "out/build/linux-staging"
    } else {
        "out/build/game-staging"
    })
}
fn clear_pending(state: &Path) -> Result<()> {
    match fs::remove_file(state.join("setup.pending")) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => {
            Err(e).context("Could not clear the setup marker. Close other programs and retry.")
        }
    }
}

pub fn recover(destination: &Path) -> Result<()> {
    let state = build_state(destination);
    let journal = state.join("publish.pending");
    let active = platform::build_directory(destination);
    if !journal.try_exists()? {
        // Staging never changes the active build. Only an update of a playable
        // installation may be abandoned without completing publication.
        let pending = state.join("setup.pending");
        if pending.try_exists()? && fs::read(&pending)? == b"Updating" && playable_build(&active) {
            clear_pending(&state)?;
        }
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
    files::no_links(&previous)?;
    files::no_links(&active)?;
    let restored = previous.is_dir() && !active.is_dir();
    if restored {
        if let Some(parent) = active.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::rename(&previous, &active)?;
    }
    let playable = playable_build(&active);
    ensure!(
        !previous.is_dir() || playable,
        "The previous game build could not be recovered. Choose Repair game again."
    );
    let published =
        !restored && !stage(destination).exists() && (previous.is_dir() || previous_state == "new");
    if playable && (published || previous_state == "ready") {
        clear_pending(&state)?;
    }
    fs::remove_file(journal)?;
    if previous.is_dir() {
        let _ = fs::remove_dir_all(previous);
    }
    Ok(())
}
pub(crate) fn build_complete(build: &Path) -> bool {
    playable_build(build)
        && ["lollipop_shader_tool", "lollipop_dlc_tool"]
            .iter()
            .all(|name| build.join(platform::executable(name)).is_file())
}

pub(super) fn check_version(destination: &Path, candidate: &Path) -> Result<()> {
    if platform::managed() {
        return Ok(());
    }
    // Older installations may not have a version file at all.
    let active = platform::build_directory(destination).join("recomp-version.txt");
    let installed = match fs::read_to_string(active) {
        Ok(version) => version,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e).context("Could not check the installed game version."),
    };
    let installed = installed.trim();
    if let Ok(current) = semver::Version::parse(installed.strip_prefix('v').unwrap_or(installed)) {
        let version = fs::read_to_string(candidate)?;
        let version = version.trim();
        let next = semver::Version::parse(version.strip_prefix('v').unwrap_or(version))?;
        ensure!(
            !next.cmp_precedence(&current).is_lt(),
            "The installed game ({current}) is newer than the bundled version ({next}). Use a launcher for version {current} or newer to repair it."
        );
    }
    Ok(())
}

pub fn publish(destination: &Path, had_playable: bool) -> Result<()> {
    let stage = stage(destination);
    let active = platform::build_directory(destination);
    ensure!(
        build_complete(&stage),
        "The updated game is incomplete. The previous build was kept."
    );
    if !stage.join("recomp-version.txt").is_file() {
        files::atomic_write(
            &stage.join("recomp-version.txt"),
            releases::GAME_VERSION.trim().as_bytes(),
        )?;
    }
    check_version(destination, &stage.join("recomp-version.txt"))?;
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
    let state = build_state(destination);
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
    // The launcher may have updated independently of the installed game.
    // On Linux, leave replacement of an existing launcher to Update launcher.
    #[cfg(target_os = "linux")]
    if target.is_file() {
        return Ok(());
    }
    #[cfg(windows)]
    if let Ok([major, minor, patch, _]) = platform::binary_version(&target, true) {
        let current = semver::Version::parse(releases::LAUNCHER_VERSION.trim())?;
        if (major as u64, minor as u64, patch as u64)
            > (current.major, current.minor, current.patch)
        {
            return Ok(());
        }
    }
    files::atomic_write(&target, &fs::read(executable)?)?;
    #[cfg(unix)]
    fs::set_permissions(&target, fs::metadata(executable)?.permissions())?;
    Ok(())
}
