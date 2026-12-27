use super::{Event, MainWindow, State, outcome};
use super::{
    pages::{refresh_costumes, refresh_home},
    progress::{begin, fail, reporter},
    settings_page::{refresh_fields, reload_settings, save_settings},
    updates::check_release,
};
use crate::{dlc, files, game, packages, platform, releases, tools::Tools, updater};
use anyhow::Context;
use std::{
    fs,
    sync::{Arc, mpsc},
};

pub(super) fn handle(window: &MainWindow, state: &mut State, name: &str, tx: &mpsc::Sender<Event>) {
    if platform::managed() && matches!(name, "update-launcher" | "check-updates" | "shortcut") {
        window.set_update_detail(platform::MANAGED_UPDATES.into());
        return;
    }
    if window.get_busy()
        || window.get_release_notes_open()
        || (window.get_help_open() && name != "notices")
    {
        return;
    }
    if name == "primary" && !state.failure {
        let previous = (window.get_ready(), window.get_repairable());
        let recheck = window.get_incomplete_game();
        refresh_home(window, state);
        if recheck
            || window.get_incomplete_game()
            || previous != (window.get_ready(), window.get_repairable())
        {
            // Let the player see the new action before starting it.
            return;
        }
    }
    match name {
        "notices" => {
            let result = packages::extract_kit(&state.data.join("source"))
                .and_then(|kit| platform::open_path(kit.join("THIRD_PARTY.txt")));
            if let Err(error) = result {
                window.set_description(format!("Couldn't open the notices. {error:#}").into());
            }
        }

        "primary" if state.failure => refresh_home(window, state),
        "primary" if !window.get_ready() && !window.get_repairable() && window.get_page() != 1 => {
            window.set_page(1)
        }
        "primary" | "repair" | "shaders" => {
            if let Err(e) = platform::require_game_support() {
                fail(window, state, &e.to_string());
                return;
            }
            let action = if name == "shaders" {
                game::Action::Shaders
            } else if name == "repair" || window.get_repairable() && !window.get_ready() {
                game::Action::Repair
            } else if window.get_ready() {
                game::Action::Play
            } else {
                game::Action::Install
            };
            if platform::managed() && matches!(action, game::Action::Install | game::Action::Repair)
            {
                fail(window, state, platform::MANAGED_UPDATES);
                return;
            }
            if !save_settings(window, state) {
                return;
            }
            let Some(destination) = state.destination.clone() else {
                fail(window, state, "Choose a game folder first.");
                return;
            };
            let shortcut = !platform::managed()
                && window.get_desktop_shortcut()
                && (matches!(action, game::Action::Install)
                    || matches!(action, game::Action::Repair) && !window.get_ready());
            begin(
                window,
                state,
                if matches!(action, game::Action::Play) {
                    "Getting ready to play"
                } else {
                    "Preparing your game"
                },
            );
            let data = state.data.clone();
            let executable = state.executable.clone();
            let source = state.source.clone();
            let report = reporter(state);
            let tx = tx.clone();
            std::thread::spawn(move || {
                let result = (|| {
                    let kit = if matches!(action, game::Action::Install | game::Action::Repair) {
                        packages::extract_kit(&data.join("source"))?
                    } else {
                        Default::default()
                    };
                    let notice = game::run(
                        &kit,
                        &destination,
                        &executable,
                        source.as_deref(),
                        action,
                        report,
                    )?;
                    if shortcut {
                        let message = match updater::create_shortcut(&destination, &executable) {
                            Ok(()) => "Desktop shortcut created.".to_owned(),
                            Err(e) => format!(
                                "Game setup finished. Couldn't create the desktop shortcut. {e}"
                            ),
                        };
                        return Ok(match notice {
                            Some(text) => format!("{text} {message}"),
                            None => message,
                        });
                    }
                    let success = if matches!(action, game::Action::Shaders) {
                        "Shader preparation complete. Ready when you are."
                    } else {
                        ""
                    };
                    Ok(notice.unwrap_or(success).into())
                })();
                let _ = tx.send(Event::GameDone(outcome(result)));
            });
        }
        "choose-folder" | "secondary" => {
            if state.failure && name == "secondary" {
                if let Some(d) = &state.destination {
                    let _ = platform::open_path(d.join("out/launcher/latest.log"));
                }
                return;
            }
            if !save_settings(window, state) {
                return;
            }
            let mut picker = rfd::FileDialog::new().set_title("Choose your game folder");
            if let Some(path) = &state.destination {
                picker = picker.set_directory(path);
            }
            if let Some(path) = picker.pick_folder() {
                let path = platform::canonical_path(&path).unwrap_or(path);
                state.destination = Some(path.clone());
                state.import = None;
                let remembered = files::save_location(&state.location, &path);
                reload_settings(window, state);
                refresh_home(window, state);
                refresh_costumes(window, state);
                if let Err(e) = remembered {
                    window.set_description(
                        format!("Couldn't remember this folder for next time. {e}").into(),
                    );
                }
            }
        }
        "choose-iso" => {
            if let Some(path) = rfd::FileDialog::new()
                .set_title("Choose your Xbox 360 disc image")
                .add_filter("Xbox 360 disc image", &["iso"])
                .pick_file()
            {
                state.source = Some(path);
                refresh_home(window, state);
            }
        }
        "settings-save" => {
            save_settings(window, state);
        }
        "settings-reload" => reload_settings(window, state),
        "settings-recommended" => {
            if let Some(s) = &mut state.profile {
                s.recommended();
                refresh_fields(window, state);
            }
        }
        "open-game" | "open-saves" => {
            if let Some(d) = &state.destination {
                let path = if name == "open-saves" {
                    d.join("user")
                } else {
                    d.clone()
                };
                if let Err(e) = platform::open_path(path) {
                    window.set_description(format!("Couldn't open the folder. {e}").into());
                }
            }
        }
        "shortcut" => {
            if let Some(destination) = state.destination.clone() {
                begin(window, state, "Creating desktop shortcut");
                let executable = state.executable.clone();
                let tx = tx.clone();
                std::thread::spawn(move || {
                    let _ = tx.send(Event::Shortcut(outcome(updater::create_shortcut(
                        &destination,
                        &executable,
                    ))));
                });
            }
        }
        "check-updates" => check_release(window, tx),
        "view-release" => {
            let url = state
                .latest
                .as_ref()
                .map(|r| format!("{}/tag/{}", releases::PAGE, r.tag))
                .unwrap_or_else(|| releases::PAGE.into());
            if let Err(e) = platform::open_url(&url) {
                window.set_update_detail(e.to_string().into());
            }
        }
        "dismiss-update" => {
            state.dismissed = state.latest.as_ref().map(|r| r.tag.clone());
            window.set_update_notice(false);
        }
        "update-launcher" => {
            if window.get_checking() || !save_settings(window, state) {
                return;
            }
            begin(window, state, "Updating launcher");
            let executable = state.executable.clone();
            let data = state.data.clone();
            let report = reporter(state);
            let tx = tx.clone();
            std::thread::spawn(move || {
                let result = (|| {
                    platform::require_game_support()?;
                    let release = releases::latest()?
                        .context("No stable launcher release is available yet.")?;
                    fs::create_dir_all(&data)?;
                    let tools = Tools::new(report, &data.join("launcher-update.log"))?;
                    updater::prepare(&release, &executable, &data.join("updates"), &tools)
                })();
                let _ = tx.send(Event::LauncherUpdate(outcome(result)));
            });
        }
        "dlc-zips" | "dlc-folder" => {
            if !window.get_ready() {
                return;
            }
            let paths = if name == "dlc-folder" {
                rfd::FileDialog::new()
                    .set_title("Choose DLC folder")
                    .pick_folder()
                    .map(|p| vec![p])
            } else {
                rfd::FileDialog::new()
                    .set_title("Choose DLC ZIPs")
                    .add_filter("ZIP archives", &["zip"])
                    .pick_files()
            };
            if let (Some(paths), Some(destination)) = (paths, state.destination.clone()) {
                begin(window, state, "Reading DLC packages");
                let tx = tx.clone();
                std::thread::spawn(move || {
                    let _ = tx.send(Event::DlcScan(outcome(
                        dlc::scan(&paths, &destination.join("out/launcher/dlc")).map(Arc::new),
                    )));
                });
            }
        }
        "dlc-refresh" => refresh_costumes(window, state),
        "dlc-clear" => {
            state.import = None;
            refresh_costumes(window, state);
            window.set_costume_status("Selection cleared. Your installed packs were kept.".into());
        }
        "dlc-install" => {
            if let (Some(import), Some(destination)) =
                (state.import.clone(), state.destination.clone())
            {
                begin(window, state, "Installing DLC");
                let executable = state.executable.clone();
                let report = reporter(state);
                let tx = tx.clone();
                std::thread::spawn(move || {
                    let result = (|| {
                        let tools =
                            Tools::new(report, &destination.join("out/launcher/dlc-install.log"))?;
                        dlc::install(&import, &destination, &executable, &tools)
                    })();
                    let _ = tx.send(Event::DlcDone(outcome(result)));
                });
            }
        }
        _ => (),
    }
}
