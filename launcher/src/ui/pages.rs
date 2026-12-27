use super::{MainWindow, PackRow, State};
use crate::{dlc, files, game, platform, releases};
use slint::{ModelRc, VecModel};

pub(super) fn refresh_home(window: &MainWindow, state: &mut State) {
    *state.progress.lock().unwrap() = None;
    state.failure = false;
    window.set_busy(false);
    window.set_log_text("".into());
    window.set_detail("".into());
    let repair = state
        .destination
        .as_ref()
        .is_some_and(|p| game::can_update(p));
    let recovery = state
        .destination
        .as_deref()
        .filter(|p| {
            platform::GAME_AVAILABLE
                && repair
                && game::build_state(p).join("setup.pending").is_file()
        })
        .map(|p| {
            let _lock = files::lock_installation(p)?;
            platform::check_closed(p, &state.executable)?;
            game::recover(p)
        })
        .transpose();
    let ready = state.destination.as_ref().is_some_and(|p| game::ready(p));
    let incomplete = state
        .destination
        .as_deref()
        .filter(|_| platform::GAME_AVAILABLE && !ready && !repair)
        .and_then(|path| game::check_existing_game(path).err())
        .map(|error| error.to_string());
    window.set_ready(ready);
    window.set_incomplete_game(incomplete.is_some());
    window.set_repairable(repair);
    window.set_shaders_available(
        ready
            && state.destination.as_ref().is_some_and(|p| {
                platform::build_directory(p)
                    .join("shader-precompile-v1.ready")
                    .is_file()
            }),
    );
    window.set_destination(
        state
            .destination
            .as_ref()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Select a game folder".into())
            .into(),
    );
    window.set_iso_name(
        state
            .source
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Select an ISO file".into())
            .into(),
    );
    window.set_installed_version(
        state
            .destination
            .as_ref()
            .map(|p| releases::installed_version(p))
            .unwrap_or_else(|| "Not installed".into())
            .into(),
    );
    window.set_game_update_available(
        platform::GAME_AVAILABLE
            && repair
            && releases::is_newer(
                releases::GAME_VERSION.trim(),
                window.get_installed_version().as_str(),
            )
            .unwrap_or(false),
    );
    let (status, heading, description) = if !platform::GAME_AVAILABLE {
        (
            "Game port pending",
            "Native game port pending",
            "Setup and play require the native game port.",
        )
    } else if ready {
        (
            "Ready to play",
            "Ready when you are.",
            "Jump back into San Romero.",
        )
    } else if repair {
        (
            "Repair needed",
            "Finish your game setup",
            "Rebuild from your imported disc. Your saves are kept.",
        )
    } else if let Some(message) = incomplete.as_deref() {
        ("Incomplete game", "Game files are missing", message)
    } else {
        (
            "Not installed",
            "Ready to get started?",
            "Install your Xbox 360 copy or locate an existing game.",
        )
    };
    window.set_status(status.into());
    window.set_heading(heading.into());
    window.set_description(match recovery {
        Err(error) => format!("{error:#}").into(),
        Ok(_) => description.into(),
    });
    window.set_secondary_label("Locate game".into());
    refresh_primary(window, state);
}

pub(super) fn refresh_primary(window: &MainWindow, state: &State) {
    let install = window.get_page() == 1 && !window.get_ready() && !window.get_repairable();
    let label = if !platform::GAME_AVAILABLE {
        "Coming soon"
    } else if window.get_incomplete_game() {
        "Check again"
    } else if window.get_ready() {
        "Play"
    } else if window.get_repairable() {
        "Repair game"
    } else if install {
        "Install game"
    } else {
        "Set up game"
    };
    window.set_primary_label(label.into());
    window.set_primary_enabled(
        platform::GAME_AVAILABLE
            && (window.get_incomplete_game()
                || !install
                || state.source.is_some() && state.destination.is_some()),
    );
}

pub(super) fn refresh_costumes(window: &MainWindow, state: &State) {
    let packs = state.destination.as_ref().map(|p| dlc::list(p)).transpose();
    let installed = match packs {
        Ok(packs) => packs.unwrap_or_default(),
        Err(e) => {
            window.set_costume_status(e.to_string().into());
            Vec::new()
        }
    };
    window.set_installed_packs(ModelRc::new(VecModel::from(
        installed
            .into_iter()
            .map(|p| PackRow {
                name: p.name.into(),
                detail: "Installed".into(),
            })
            .collect::<Vec<_>>(),
    )));
    let candidates: Vec<PackRow> = state
        .import
        .as_ref()
        .map(|i| {
            i.packs
                .iter()
                .map(|p| PackRow {
                    name: p.name.clone().into(),
                    detail: format!(
                        "{} / {:.1} MiB{}",
                        p.source,
                        p.size as f64 / 1048576.0,
                        if state
                            .destination
                            .as_ref()
                            .is_some_and(|d| dlc::installed(d, &p.id))
                        {
                            " / Already installed"
                        } else {
                            ""
                        }
                    )
                    .into(),
                })
                .collect()
        })
        .unwrap_or_default();
    window.set_candidates(ModelRc::new(VecModel::from(candidates)));
}
