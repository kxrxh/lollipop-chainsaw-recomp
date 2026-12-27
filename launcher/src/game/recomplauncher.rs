use crate::{files, platform, settings, tools::Tools};
use anyhow::{Context, Result};
use serde_json::Value;
use std::{fs, path::Path};

const PROFILE: &str = include_str!("../../../recomplauncher.json");
const LANGUAGES: [&str; 2] = ["lollipop_language", "lollipop_voice_language"];

// Play can create the settings profile before Easy Setup imports the disc.
pub(super) fn initial_profile_only(data: &Path) -> Result<bool> {
    if !platform::managed()
        || !platform::data_directory().is_some_and(|root| platform::same_path(&root, data))
    {
        return Ok(false);
    }
    let profile = data.join("user/pc-settings.toml");
    files::no_links(&profile)?;
    if !profile.is_file() {
        return Ok(false);
    }
    let mut entries = fs::read_dir(data.join("user"))?;
    Ok(entries
        .next()
        .transpose()?
        .is_some_and(|entry| entry.path() == profile)
        && entries.next().transpose()?.is_none())
}

// RecompLauncher reads choices from the installed project's manifest. A setting's
// "when" can disable a whole row, but cannot hide an individual language.
pub(super) fn refresh(tools: &Tools, executable: &Path, data: &Path) {
    if !platform::managed() {
        return;
    }
    let Some(install) = executable.parent() else {
        return;
    };
    if !platform::same_path(&install.join("recompdata"), data) {
        return;
    }
    // A read-only profile must not prevent setup or play. The game still uses
    // the per-launch language fallback for preferences from a different disc.
    if let Err(error) = update(&install.join("recomplauncher.json"), data) {
        let _ = tools.log(&format!(
            "Could not refresh RecompLauncher languages: {error:#}"
        ));
    }
}

fn update(path: &Path, data: &Path) -> Result<()> {
    files::no_links(path)?;
    if !path.is_file() || path.metadata()?.len() > 1024 * 1024 {
        return Ok(());
    }
    let current: Value = serde_json::from_slice(&fs::read(path)?)?;
    let template: Value = serde_json::from_str(PROFILE)?;
    let mut next = template.clone();
    let mut original = current.clone();
    for key in LANGUAGES {
        let index = template["settings"]
            .as_array()
            .and_then(|rows| rows.iter().position(|row| row["id"] == key))
            .context("Missing language setting in the bundled profile")?;
        let full = &template["settings"][index]["choices"];
        let Some(existing) = current["settings"][index]["choices"].as_array() else {
            return Ok(());
        };
        let choices = next["settings"][index]["choices"]
            .as_array_mut()
            .context("Missing language choices in the bundled profile")?;
        if !existing.iter().all(|choice| choices.contains(choice)) {
            return Ok(());
        }
        // Always start from the full list so changing editions restores choices.
        original["settings"][index]["choices"] = full.clone();
        choices.retain(|choice| {
            choice["set"][key]
                .as_str()
                .is_some_and(|value| settings::available(Some(data), key, value.trim_matches('"')))
        });
        // The host requires two choices. Leave an incomplete import alone.
        if choices.len() < 2 {
            return Ok(());
        }
    }
    // Only update our own shipped or previously filtered profile.
    if original == template && current != next {
        let mut bytes = serde_json::to_vec_pretty(&next)?;
        bytes.push(b'\n');
        files::atomic_write(path, &bytes)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(profile: &Value, id: &str) -> Vec<String> {
        let row = profile["settings"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["id"] == id)
            .unwrap();
        row["choices"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["label"].as_str().unwrap().to_owned())
            .collect()
    }

    #[test]
    fn managed_choices_follow_the_installed_text_and_voice_files_independently() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("recompdata");
        let cooked = data.join("game/AshGame/CookedXbox360");
        fs::create_dir_all(&cooked).unwrap();
        let path = dir.path().join("recomplauncher.json");
        fs::write(&path, PROFILE).unwrap();
        let read = || serde_json::from_slice::<Value>(&fs::read(&path).unwrap()).unwrap();
        let sync = || {
            update(&path, &data).unwrap();
            read()
        };
        let full = read();
        assert_eq!(sync(), full);
        let eu = ["DEU", "ESM", "ESN", "FRA", "ITA", "PTB", "RUS"];
        for lang in eu.into_iter().chain(["INT"]) {
            fs::write(cooked.join(format!("Coalesced_{lang}.bin")), "").unwrap();
        }
        fs::write(cooked.join("voiceresource_LOC_INT.xxx"), "").unwrap();
        let international = sync();
        let text = labels(&international, LANGUAGES[0]);
        assert_eq!(text.len(), 8);
        assert!(!text.iter().any(|label| label == "Japanese"));
        assert_eq!(
            labels(&international, LANGUAGES[1]),
            ["Game default", "English"]
        );
        assert_eq!(sync(), international);

        fs::write(cooked.join("voiceresource_LOC_JPN.xxx"), "").unwrap();
        let mixed = sync();
        assert_eq!(labels(&mixed, LANGUAGES[0]), text);
        assert_eq!(
            labels(&mixed, LANGUAGES[1]),
            ["Game default", "English", "Japanese"]
        );

        for lang in eu {
            fs::remove_file(cooked.join(format!("Coalesced_{lang}.bin"))).unwrap();
        }
        fs::write(cooked.join("Coalesced_JPN.bin"), "").unwrap();
        let japan = sync();
        assert_eq!(labels(&japan, LANGUAGES[0]), ["English", "Japanese"]);
        assert_eq!(
            labels(&japan, LANGUAGES[1]),
            ["Game default", "English", "Japanese"]
        );
        assert_eq!(japan["config"], full["config"]);
        assert_eq!(japan["prepare"], full["prepare"]);
        assert_eq!(japan["settings"][2], full["settings"][2]);

        let custom = PROFILE.replace("Text language", "My language");
        fs::write(&path, &custom).unwrap();
        update(&path, &data).unwrap();
        assert_eq!(fs::read_to_string(path).unwrap(), custom);
    }
}
