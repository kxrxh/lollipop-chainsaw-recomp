use super::{MainWindow, SettingRow, State};
use crate::{
    game,
    settings::{self, Settings},
};
use anyhow::Context;
use slint::{ModelRc, SharedString, VecModel};

pub(super) fn refresh_fields(window: &MainWindow, state: &mut State) {
    if let Some(profile) = &state.profile {
        let dirty = profile.is_modified();
        window.set_settings_dirty(dirty);
        window.set_settings_status(
            if dirty {
                "Unsaved changes · Save or Play to apply."
            } else {
                "Changes apply on the next launch."
            }
            .into(),
        );
    }
    state.choices.clear();
    let rows = settings::FIELDS
        .iter()
        .map(|f| {
            let available: Vec<_> = f
                .choices
                .iter()
                .filter(|(value, _)| {
                    let file = match f.name {
                        "lollipop_language" => format!("Coalesced_{value}.bin"),
                        "lollipop_voice_language" if *value == "auto" => return true,
                        "lollipop_voice_language" => format!("voiceresource_LOC_{value}.xxx"),
                        _ => return true,
                    };
                    state.destination.as_ref().is_some_and(|root| {
                        root.join("game/AshGame/CookedXbox360").join(file).is_file()
                    })
                })
                .collect();
            let mut choices: Vec<_> = available.iter().map(|(v, _)| v.to_string()).collect();
            let mut labels: Vec<SharedString> =
                available.iter().map(|(_, s)| (*s).into()).collect();
            let value = state
                .profile
                .as_ref()
                .and_then(|s| s.values.get(f.name))
                .map_or(f.default, String::as_str);
            let selected = if let Some(i) = choices.iter().position(|s| s == value) {
                i
            } else {
                choices.push(value.into());
                labels.push(format!("{value} / Custom").into());
                choices.len() - 1
            };
            state.choices.push(choices);
            SettingRow {
                label: f.label.into(),
                help: f.help.into(),
                choices: ModelRc::new(VecModel::from(labels)),
                selected: selected as i32,
            }
        })
        .collect::<Vec<_>>();
    window.set_fields(ModelRc::new(VecModel::from(rows)));
}

pub(super) fn reload_settings(window: &MainWindow, state: &mut State) {
    state.profile = None;
    window.set_settings_dirty(false);
    if let Some(destination) = &state.destination {
        if game::ready(destination) || game::can_update(destination) {
            match Settings::load(destination) {
                Ok(settings) => {
                    state.profile = Some(settings);
                    window.set_settings_status("Changes apply on the next launch.".into());
                }
                Err(e) => window.set_settings_status(e.to_string().into()),
            }
        } else {
            window.set_settings_status(
                "Locate an installed game to configure language, graphics and display.".into(),
            );
        }
    } else {
        window.set_settings_status(
            "Locate an installed game to configure language, graphics and display.".into(),
        );
    }
    window.set_settings_available(state.profile.is_some());
    refresh_fields(window, state);
}

pub(super) fn save_settings(window: &MainWindow, state: &mut State) -> bool {
    if !window.get_settings_dirty() {
        return true;
    }
    let result = (|| {
        let destination = state
            .destination
            .as_deref()
            .context("Choose a game folder first.")?;
        state
            .profile
            .as_ref()
            .context("Reload the settings first.")?
            .save(destination, &state.executable)
    })();
    match result {
        Ok(()) => {
            reload_settings(window, state);
            window.set_settings_status("Saved · Applies on the next launch.".into());
            true
        }
        Err(error) => {
            window.set_page(3);
            window.set_settings_status(format!("Could not save settings. {error:#}").into());
            false
        }
    }
}
