use super::{Event, MainWindow, State};
use super::{
    pages::{refresh_costumes, refresh_home},
    progress::{fail, progress_detail},
    settings_page::reload_settings,
    updates::set_notes,
};
use crate::{releases, updater};

pub(super) fn receive(window: &MainWindow, state: &mut State, event: Event) {
    match event {
        Event::Progress(p) => {
            window.set_progress(p.percent);
            window.set_detail(progress_detail(&p).into());
            if p.activity == "Game is running" {
                window.set_status("In game".into());
                window.set_heading("Game is running".into());
                window.set_description("Close the game window to return to the launcher.".into());
            }
        }
        Event::Release(result) => {
            window.set_checking(false);
            match result {
                Ok(Some(release)) => {
                    let newer = releases::is_newer(&release.tag, releases::GAME_VERSION.trim())
                        .unwrap_or(false);
                    window.set_update_badge(newer);
                    window.set_update_notice(
                        newer && state.dismissed.as_deref() != Some(&release.tag),
                    );
                    window.set_update_notice_text(
                        format!("Recomp {} is available", release.tag).into(),
                    );
                    window.set_update_status(
                        if newer {
                            format!("Recomp {} is available", release.tag)
                        } else {
                            "No newer release found.".into()
                        }
                        .into(),
                    );
                    window.set_notes_heading(format!("What's new in {}", release.tag).into());
                    set_notes(
                        window,
                        release
                            .body
                            .as_deref()
                            .unwrap_or("No release notes were published."),
                    );
                    state.latest = Some(release);
                }
                Ok(None) => window.set_update_status("No stable release is available yet.".into()),
                Err(e) => {
                    window.set_update_status("Couldn't check for updates.".into());
                    window.set_update_detail(
                        format!("Check your connection and try again, or browse releases. {e}")
                            .into(),
                    );
                }
            }
        }
        Event::GameDone(result) => {
            refresh_home(window, state);
            reload_settings(window, state);
            refresh_costumes(window, state);
            match result {
                Ok(message) if !message.is_empty() => window.set_description(message.into()),
                Ok(_) => (),
                Err(e) => fail(window, state, &e),
            }
        }
        Event::DlcScan(result) => {
            refresh_home(window, state);
            match result {
                Ok(import) => {
                    window.set_costume_status(
                        format!(
                            "{} DLC pack(s) found. Review them before installing.",
                            import.packs.len()
                        )
                        .into(),
                    );
                    state.import = Some(import);
                    refresh_costumes(window, state);
                }
                Err(e) => window.set_costume_status(e.into()),
            }
        }
        Event::DlcDone(result) => {
            refresh_home(window, state);
            match result {
                Ok(()) => {
                    state.import = None;
                    window.set_costume_status("DLC installed. Restart the game to use it.".into());
                }
                Err(e) => window.set_costume_status(e.into()),
            }
            refresh_costumes(window, state);
        }
        Event::Shortcut(result) => {
            refresh_home(window, state);
            window.set_description(
                match result {
                    Ok(()) => "Desktop shortcut created.".into(),
                    Err(e) => e,
                }
                .into(),
            );
        }
        Event::LauncherUpdate(result) => {
            refresh_home(window, state);
            window.set_page(4);
            match result {
                Ok(Some((path, hash))) => {
                    match updater::start_replacement(&path, &state.executable, &hash) {
                        Ok(()) => std::process::exit(0),
                        Err(e) => window.set_update_detail(
                            format!("Couldn't update the launcher. {e:#}").into(),
                        ),
                    }
                }
                Ok(None) => window.set_update_status("You have the latest stable launcher.".into()),
                Err(e) => {
                    window.set_update_status("Couldn't update the launcher.".into());
                    window.set_update_detail(e.into());
                }
            }
        }
    }
}
