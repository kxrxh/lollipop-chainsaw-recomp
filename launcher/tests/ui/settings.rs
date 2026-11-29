use super::*;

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
