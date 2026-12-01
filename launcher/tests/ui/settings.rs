use super::*;

#[test]
fn language_picker_uses_the_installed_discs_languages_and_preserves_controls() {
    init_ui();
    for languages in [
        vec!["INT", "DEU", "ESM", "ESN", "FRA", "ITA", "PTB", "RUS"],
        vec!["INT", "JPN"],
    ] {
        let temp = tempfile::tempdir().unwrap();
        for directory in [
            "out/launcher",
            "game/AshGame/CookedXbox360",
            "game/Engine",
            "user",
        ] {
            fs::create_dir_all(temp.path().join(directory)).unwrap();
        }
        fs::write(
            temp.path().join("out/launcher/install.id"),
            lollipop_launcher::game::IDENTITY,
        )
        .unwrap();
        fs::write(temp.path().join("game/default.xex"), "test disc").unwrap();
        for code in &languages {
            fs::write(
                temp.path()
                    .join(format!("game/AshGame/CookedXbox360/Coalesced_{code}.bin")),
                "fixture",
            )
            .unwrap();
        }
        let voices = if languages.contains(&"JPN") {
            vec!["INT", "JPN"]
        } else {
            vec!["INT"]
        };
        for code in &voices {
            fs::write(
                temp.path().join(format!(
                    "game/AshGame/CookedXbox360/voiceresource_LOC_{code}.xxx"
                )),
                "voice fixture",
            )
            .unwrap();
        }
        for code in ["CHN", "CZE", "HUN", "KOR"] {
            fs::write(
                temp.path()
                    .join(format!("game/AshGame/CookedXbox360/Coalesced_{code}.bin")),
                "Japanese fallback",
            )
            .unwrap();
        }
        let profile = temp.path().join("user/pc-settings.toml");
        fs::write(
            &profile,
            "# Player settings\r\nlollipop_language = \"INT\"\r\nmnk_sensitivity = \"2.5\"\r\n",
        )
        .unwrap();
        let location = temp.path().join("launcher-data/game-location.txt");
        lollipop_launcher::files::save_location(&location, temp.path()).unwrap();
        let controller =
            lollipop_launcher::ui::create(temp.path().join("launcher.exe"), Some(location), false)
                .unwrap();
        let window = &controller.window;
        for index in 0..window.get_fields().row_count() {
            let row = window.get_fields().row_data(index).unwrap();
            window.invoke_field_changed(index as i32, row.selected);
            assert!(!window.get_settings_dirty());
            assert!(!window.get_settings_status().contains("Unsaved"));
            if row.choices.row_count() > 1 {
                let other = (row.selected + 1) % row.choices.row_count() as i32;
                window.invoke_field_changed(index as i32, other);
                assert!(window.get_settings_dirty());
                window.invoke_field_changed(index as i32, row.selected);
                assert!(!window.get_settings_dirty());
            }
        }
        let first = window.get_fields().row_data(0).unwrap().selected;
        let second = window.get_fields().row_data(2).unwrap().selected;
        window.invoke_field_changed(0, 1);
        window.invoke_field_changed(2, 0);
        window.invoke_field_changed(0, first);
        assert!(window.get_settings_dirty());
        window.invoke_field_changed(2, second);
        assert!(!window.get_settings_dirty());
        let index = lollipop_launcher::settings::FIELDS
            .iter()
            .position(|f| f.name == "lollipop_language")
            .unwrap();
        let row = window.get_fields().row_data(index).unwrap();
        let audio_index = lollipop_launcher::settings::FIELDS
            .iter()
            .position(|f| f.name == "lollipop_voice_language")
            .unwrap();
        let audio_row = window.get_fields().row_data(audio_index).unwrap();
        assert_eq!(audio_row.choices.row_count(), voices.len() + 1);
        window.invoke_field_changed(audio_index as i32, voices.len() as i32);
        window.invoke_action("settings-save".into());
        window.invoke_action("settings-reload".into());
        assert_eq!(
            window.get_fields().row_data(audio_index).unwrap().selected,
            voices.len() as i32
        );
        assert_eq!(row.selected, 0);
        assert_eq!(row.choices.row_count(), languages.len());
        for (choice, code) in languages.iter().enumerate() {
            window.invoke_field_changed(index as i32, choice as i32);
            window.invoke_action("settings-save".into());
            window.invoke_action("settings-reload".into());
            assert_eq!(
                window.get_fields().row_data(index).unwrap().selected,
                choice as i32
            );
            let saved = fs::read_to_string(&profile).unwrap();
            assert!(saved.contains(&format!("lollipop_language = \"{code}\"\r\n")));
            assert!(saved.starts_with("# Player settings\r\n"));
            assert!(saved.contains("mnk_sensitivity = \"2.5\"\r\n"));
        }
        window.invoke_action("settings-recommended".into());
        assert_eq!(
            window.get_fields().row_data(audio_index).unwrap().selected,
            voices.len() as i32
        );
        assert_eq!(
            window.get_fields().row_data(index).unwrap().selected,
            (languages.len() - 1) as i32
        );
        window.invoke_action("settings-save".into());
        window.invoke_action("settings-recommended".into());
        assert!(!window.get_settings_dirty());
    }
}

#[test]
fn retired_frame_rates_load_as_60_and_only_30_and_60_can_be_saved() {
    init_ui();
    let temp = tempfile::tempdir().unwrap();
    for directory in ["out/launcher", "game/AshGame", "game/Engine", "user"] {
        fs::create_dir_all(temp.path().join(directory)).unwrap();
    }
    fs::write(
        temp.path().join("out/launcher/install.id"),
        lollipop_launcher::game::IDENTITY,
    )
    .unwrap();
    fs::write(temp.path().join("game/default.xex"), "test disc").unwrap();
    let location = temp.path().join("launcher-data/game-location.txt");
    lollipop_launcher::files::save_location(&location, temp.path()).unwrap();
    let index = lollipop_launcher::settings::FIELDS
        .iter()
        .position(|f| f.name == "lollipop_fps")
        .unwrap();
    let profile = temp.path().join("user/pc-settings.toml");
    let original = "# Player settings\r\nlollipop_fps = \"FPS\"\r\nvsync = \"false\"\r\nmnk_sensitivity = \"2.5\"\r\n";
    for fps in ["90", "120"] {
        fs::write(&profile, original.replace("FPS", fps)).unwrap();
        let controller = lollipop_launcher::ui::create(
            temp.path().join("launcher.exe"),
            Some(location.clone()),
            false,
        )
        .unwrap();
        let window = &controller.window;
        assert!(window.get_settings_available());
        let field = window.get_fields().row_data(index).unwrap();
        assert_eq!(
            field
                .choices
                .iter()
                .map(|s| s.to_string())
                .collect::<Vec<_>>(),
            ["30 FPS / Original", "60 FPS"]
        );
        assert_eq!(field.selected, 1);
        window.invoke_field_changed(index as i32, 2);
        assert!(!window.get_settings_dirty());
        for (choice, expected) in [(0, "30"), (1, "60")] {
            window.invoke_field_changed(index as i32, choice);
            assert!(window.get_settings_dirty());
            window.invoke_action("settings-save".into());
            assert!(!window.get_settings_dirty());
            window.invoke_action("settings-reload".into());
            assert_eq!(
                window.get_fields().row_data(index).unwrap().selected,
                choice
            );
            let saved = fs::read_to_string(&profile).unwrap();
            assert!(saved.starts_with("# Player settings\r\n"));
            assert!(saved.contains(&format!("lollipop_fps = \"{expected}\"\r\n")));
            assert!(saved.contains("vsync = \"false\"\r\n"));
            assert!(saved.contains("mnk_sensitivity = \"2.5\"\r\n"));
        }
        window.invoke_action("settings-recommended".into());
        assert_eq!(window.get_fields().row_data(index).unwrap().selected, 1);
    }
}
