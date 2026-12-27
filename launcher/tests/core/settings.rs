use super::temp_dir;
use lollipop_launcher::settings::Settings;
use std::fs;

#[test]
fn game_languages_round_trip_without_resetting_the_selection() {
    let field = lollipop_launcher::settings::FIELDS
        .iter()
        .find(|f| f.name == "lollipop_language")
        .unwrap();
    assert_eq!(
        Settings::parse("").unwrap().values["lollipop_language"],
        "INT"
    );
    for (code, _) in field.choices {
        let text =
            format!("# Keep controls\nlollipop_language = \"{code}\"\nmnk_sensitivity = \"2.5\"\n");
        let mut profile = Settings::parse(&text).unwrap();
        profile.recommended();
        let rendered = profile.render().unwrap();
        assert_eq!(
            Settings::parse(&rendered).unwrap().values["lollipop_language"],
            *code
        );
        assert!(rendered.contains("mnk_sensitivity = \"2.5\""));
    }
    for code in ["JPN -exec=bad", "jpn", "ENG", "CZE", "", "../INT"] {
        assert!(Settings::parse(&format!("lollipop_language = \"{code}\"\n")).is_err());
    }
}

#[test]
fn text_and_audio_languages_are_saved_independently() {
    for text in ["INT", "JPN", "RUS"] {
        for audio in ["auto", "INT", "JPN"] {
            let input =
                format!("lollipop_language = \"{text}\"\nlollipop_voice_language = \"{audio}\"\n");
            let mut profile = Settings::parse(&input).unwrap();
            profile.recommended();
            let loaded = Settings::parse(&profile.render().unwrap()).unwrap();
            assert_eq!(loaded.values["lollipop_language"], text);
            assert_eq!(loaded.values["lollipop_voice_language"], audio);
        }
    }
    assert_eq!(
        Settings::parse("lollipop_language = \"JPN\"\n")
            .unwrap()
            .values["lollipop_voice_language"],
        "auto"
    );
    for value in ["ENG", "RUS", "jpn", "JPN -exec=bad", ""] {
        assert!(Settings::parse(&format!("lollipop_voice_language = \"{value}\"\n")).is_err());
    }
}

#[test]
fn retired_frame_rates_migrate_without_discarding_the_profile() {
    for fps in ["90", "120"] {
        let text = format!(
            "# My settings\r\nlollipop_fps = \"{fps}\"\r\nvsync = \"false\"\r\nmnk_sensitivity = \"2.5\"\r\n"
        );
        let mut settings = Settings::parse(&text).unwrap();
        assert_eq!(settings.values["lollipop_fps"], "60");
        assert_eq!(settings.values["vsync"], "false");
        assert!(!settings.is_modified());
        settings.values.insert("lollipop_fps".into(), "30".into());
        assert!(settings.is_modified());
        settings.values.insert("lollipop_fps".into(), "60".into());
        assert!(!settings.is_modified());
        let rendered = settings.render().unwrap();
        assert!(rendered.starts_with("# My settings\r\n"));
        assert!(rendered.contains("lollipop_fps = \"60\"\r\n"));
        assert!(rendered.contains("mnk_sensitivity = \"2.5\"\r\n"));
        settings.values.insert("lollipop_fps".into(), fps.into());
        assert!(settings.render().is_err());
    }
}

#[test]
fn legacy_stick_deadzones_are_capped_without_changing_other_controls() {
    let profile = Settings::parse(
        "left_stick_deadzone_percentage = 1\r\nright_stick_deadzone_percentage = \"0.995\"\r\nmnk_sensitivity = 2.5\r\n",
    )
    .unwrap();
    let rendered = profile.render().unwrap();
    assert!(rendered.starts_with(
        "left_stick_deadzone_percentage = \"0.99\"\r\nright_stick_deadzone_percentage = \"0.99\"\r\nmnk_sensitivity = 2.5\r\n"
    ));
    assert_eq!(
        Settings::parse(&rendered).unwrap().render().unwrap(),
        rendered
    );
}

#[test]
fn settings_migrate_legacy_fps_and_preserve_unedited_controls() {
    let mut settings = Settings::parse(
        "# player profile\nlollipop_60fps = false\nmnk_sensitivity = 2.5\nfullscreen = true\n",
    )
    .unwrap();
    assert_eq!(
        settings.values.get("lollipop_fps").map(String::as_str),
        Some("30")
    );
    settings.values.insert("fullscreen".into(), "false".into());
    let text = settings.render().unwrap();
    assert!(text.contains("mnk_sensitivity = 2.5"));
    assert!(text.contains("fullscreen = \"false\""));
    assert!(!text.contains("lollipop_60fps"));
}

#[test]
fn migrate_legacy_scale_only_on_load() {
    let mut profile = Settings::parse("resolution_scale = \"8\"\nlollipop_fps = 60").unwrap();
    assert_eq!(profile.values["resolution_scale"], "7");
    assert_eq!(profile.values["lollipop_fps"], "60");
    assert!(
        profile
            .render()
            .unwrap()
            .contains("resolution_scale = \"7\"")
    );
    profile.values.insert("resolution_scale".into(), "8".into());
    assert!(profile.render().is_err());
}

#[test]
fn compact_profile_assignments_round_trip() {
    let text =
        "  resolution_scale=3\r\nlollipop_fps=\"30\"\r\nvsync= false\r\nmnk_sensitivity\t=2.5\r\n";
    let mut profile = Settings::parse(text).unwrap();
    assert_eq!(profile.values["resolution_scale"], "3");
    assert_eq!(profile.values["lollipop_fps"], "30");
    assert_eq!(profile.values["vsync"], "false");
    profile.values.insert("lollipop_fps".into(), "60".into());
    let rendered = profile.render().unwrap();
    assert!(rendered.contains("mnk_sensitivity\t=2.5\r\n"));
    assert_eq!(Settings::parse(&rendered).unwrap().values, profile.values);
}

#[test]
fn malformed_and_duplicate_settings_are_rejected() {
    for text in [
        "lollipop_fps = 60\nlollipop_fps = 30",
        "lollipop_fps=30\nlollipop_fps = 60",
        "lollipop_fps==60",
        "resolution_scale=1 extra",
        "=1",
        "fullscreen = perhaps",
        "garbage",
        "lollipop_music_volume = +6",
        "window_width = +1920",
        "mnk_sensitivity = +1.0",
        "mnk_sensitivity = NaN",
        "mnk_sensitivity = 0",
        "mnk_sensitivity = 51",
        "left_stick_deadzone_percentage = -0.01",
        "left_stick_deadzone_percentage = +1",
        "right_stick_deadzone_percentage = 1bad",
        "right_stick_deadzone_percentage = 1.01",
        "window_width = 639",
        "window_width = 8193",
        "window_height = 479",
        "window_height = 8193",
        "resolution_scale = 0",
        "resolution_scale = 9",
        "anisotropic_override = -2",
        "anisotropic_override = 6",
    ] {
        assert!(Settings::parse(text).is_err(), "accepted {text}");
    }
}

#[test]
fn settings_save_detects_external_edits_and_keeps_file() {
    let temp = temp_dir();
    fs::create_dir_all(temp.path().join("out/launcher")).unwrap();
    fs::write(
        temp.path().join("out/launcher/install.id"),
        lollipop_launcher::game::IDENTITY,
    )
    .unwrap();
    fs::create_dir_all(temp.path().join("game/AshGame")).unwrap();
    fs::create_dir_all(temp.path().join("game/Engine")).unwrap();
    fs::write(temp.path().join("game/default.xex"), "test").unwrap();
    fs::create_dir_all(temp.path().join("user")).unwrap();
    let path = temp.path().join("user/pc-settings.toml");
    fs::write(&path, "fullscreen = true\n").unwrap();
    let settings = Settings::load(temp.path()).unwrap();
    fs::write(&path, "fullscreen = false\n").unwrap();
    let error = settings
        .save(temp.path(), &std::env::current_exe().unwrap())
        .unwrap_err();
    assert!(error.to_string().contains("changed outside"), "{error}");
    assert_eq!(fs::read_to_string(path).unwrap(), "fullscreen = false\n");
}

#[test]
#[ignore = "requires LOLLIPOP_SETTINGS_TEST pointing to the native C++ settings loader"]
fn native_loader_accepts_the_launcher_profile_when_available() {
    let loader = std::env::var_os("LOLLIPOP_SETTINGS_TEST")
        .expect("Set LOLLIPOP_SETTINGS_TEST to the native settings loader");
    let temp = temp_dir();
    for mode in [
        "--launcher-profile",
        "--launcher-profile-minimum",
        "--launcher-profile-maximum",
    ] {
        let minimum = mode == "--launcher-profile-minimum";
        let maximum = mode == "--launcher-profile-maximum";
        let mut text = "# Keep my settings\r\nlollipop_60fps = \"false\"\r\nlollipop_gpu_backend = \"vulkan\"\r\n".to_owned();
        for (name, normal, low, high) in [
            ("lollipop_music_volume", "6", "0", "10"),
            ("lollipop_sfx_volume", "7", "0", "10"),
            ("mnk_sensitivity", "22.5", "0.01", "50"),
            ("left_stick_deadzone_percentage", "0.25", "0", "0.99"),
            ("right_stick_deadzone_percentage", "0.5", "0", "0.99"),
            ("audio_mute", "true", "false", "true"),
            ("mnk_mouse", "false", "false", "true"),
            ("vibration", "false", "false", "true"),
            ("lollipop_camera_invert_y", "true", "false", "true"),
            ("lollipop_camera_invert_x", "true", "false", "true"),
            ("lollipop_manual_aim", "true", "false", "true"),
        ] {
            let value = if minimum {
                low
            } else if maximum {
                high
            } else {
                normal
            };
            text.push_str(&format!("{name} = \"{value}\"\r\n"));
        }
        if minimum || maximum {
            text.push_str(&format!("lollipop_subtitles = \"{maximum}\"\r\n"));
        }
        let mut profile = Settings::parse(&text).unwrap();
        for (key, normal, low, high) in [
            ("window_size", "1920x1080", "640x480", "8192x8192"),
            ("fullscreen", "false", "false", "true"),
            ("vsync", "false", "false", "true"),
            ("present_letterbox", "false", "false", "true"),
            ("resolution_scale", "3", "1", "7"),
            ("swap_post_effect", "fxaa", "none", "fxaa_extreme"),
            ("anisotropic_override", "4", "-1", "5"),
            ("lollipop_fps", "60", "30", "60"),
            ("present_dither", "true", "false", "true"),
            ("lollipop_shadow_resolution", "512", "0", "1024"),
            ("lollipop_film_grain", "false", "false", "true"),
            ("lollipop_depth_of_field", "true", "false", "true"),
            ("lollipop_vignette", "false", "false", "true"),
            ("lollipop_language", "JPN", "INT", "JPN"),
            ("lollipop_voice_language", "INT", "auto", "JPN"),
        ] {
            let value = if minimum {
                low
            } else if maximum {
                high
            } else {
                normal
            };
            profile.values.insert(key.into(), value.into());
        }
        let path = temp.path().join("pc-settings.toml");
        fs::write(&path, profile.render().unwrap()).unwrap();
        assert!(
            std::process::Command::new(&loader)
                .arg(&path)
                .arg(mode)
                .status()
                .unwrap()
                .success(),
            "native loader rejected {mode}"
        );
    }
}
