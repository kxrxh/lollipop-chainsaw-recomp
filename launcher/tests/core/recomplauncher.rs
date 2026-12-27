use lollipop_launcher::{
    platform, releases,
    settings::{FIELDS, Settings},
    tools::Tools,
    updater,
};
use std::{fs, path::Path, sync::Arc};

#[test]
fn manifest_settings_match_the_existing_settings_loader() {
    let profile: serde_json::Value =
        serde_json::from_str(include_str!("../../../recomplauncher.json")).unwrap();
    let settings = profile["settings"].as_array().unwrap();
    assert_eq!(settings.len(), FIELDS.len());
    for (field, row) in FIELDS.iter().zip(settings) {
        assert_eq!(row["id"], field.name);
        let defaults = row["defaults"].as_object().unwrap();
        let render = |values: &serde_json::Map<String, serde_json::Value>| {
            values
                .iter()
                .map(|(key, value)| format!("{key} = {}\n", value.as_str().unwrap()))
                .collect::<String>()
        };
        let parsed = Settings::parse(&render(defaults)).unwrap();
        assert_eq!(parsed.values[field.name], field.default);
        assert_eq!(
            row["choices"].as_array().unwrap().len(),
            field.choices.len()
        );
        for (choice, (value, _)) in row["choices"].as_array().unwrap().iter().zip(field.choices) {
            let parsed = Settings::parse(&render(choice["set"].as_object().unwrap())).unwrap();
            assert_eq!(parsed.values[field.name], *value);
        }
    }
    let defaults = profile["config"][0]["new"].as_object().unwrap();
    let text = defaults
        .iter()
        .map(|(key, value)| format!("{key} = {}\n", value.as_str().unwrap()))
        .collect::<String>();
    Settings::parse(&text).unwrap();
}

#[test]
fn managed_setup_preserves_settings_and_blocks_self_updates() {
    let data = super::temp_dir();
    let result = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "recomplauncher::managed_launcher_child",
            "--ignored",
            "--nocapture",
        ])
        .env("RECOMPLAUNCHER", "1")
        .env("RECOMPLAUNCHER_DATA", data.path())
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
}

#[test]
#[ignore = "run in a child process with RECOMPLAUNCHER=1"]
fn managed_launcher_child() {
    assert!(platform::managed());
    assert!(releases::latest().unwrap().is_none());
    let data = platform::data_directory().unwrap();
    let user = data.join("user");
    let profile = user.join("pc-settings.toml");
    let settings = b"lollipop_language = \"FRA\"\n";
    fs::create_dir(&user).unwrap();
    fs::write(&profile, settings).unwrap();
    fs::write(user.join("save"), b"keep").unwrap();
    assert!(lollipop_launcher::game::initialize(&data).is_err());
    assert!(!data.join("out").exists());
    assert_eq!(fs::read(user.join("save")).unwrap(), b"keep");
    fs::rename(user.join("save"), data.join("saved-fixture")).unwrap();
    lollipop_launcher::game::initialize(&data).unwrap();
    assert_eq!(fs::read(&profile).unwrap(), settings);
    #[cfg(feature = "ui")]
    {
        slint::platform::set_platform(Box::new(i_slint_backend_testing::TestingBackend::new(
            i_slint_backend_testing::TestingBackendOptions {
                mock_time: true,
                threading: false,
                renderer_name: Some("software".into()),
            },
        )))
        .unwrap();
        let controller =
            lollipop_launcher::ui::create(std::env::current_exe().unwrap(), None, true).unwrap();
        assert!(controller.window.get_managed_updates());
        assert_eq!(
            controller.window.get_update_status(),
            platform::MANAGED_UPDATES
        );
        assert!(
            platform::data_directory()
                .unwrap()
                .join("out/launcher/install.id")
                .is_file()
        );
        drop(controller);
        if platform::GAME_AVAILABLE {
            for repair in [false, true] {
                if repair {
                    for folder in ["game/AshGame", "game/Engine"] {
                        fs::create_dir_all(data.join(folder)).unwrap();
                    }
                    fs::write(data.join("game/default.xex"), "disc fixture").unwrap();
                }
                let controller =
                    lollipop_launcher::ui::create(std::env::current_exe().unwrap(), None, false)
                        .unwrap();
                let window = &controller.window;
                assert_eq!(window.get_repairable(), repair);
                assert!(!window.get_ready());
                window.set_page(1);
                for action in ["primary", "repair"] {
                    window.invoke_action(action.into());
                    assert!(!window.get_busy(), "managed {action} started setup");
                    assert_eq!(window.get_description(), platform::MANAGED_UPDATES);
                    assert!(!data.join("cache/launcher/source").exists());
                    assert!(!data.join("out/launcher/latest.log").exists());
                }
            }
        }
    }
    let temp = super::temp_dir();
    let tools = Tools::new(Arc::new(|_| {}), &temp.path().join("update.log")).unwrap();
    for error in [
        updater::prepare(
            &releases::Release::default(),
            Path::new("missing"),
            temp.path(),
            &tools,
        )
        .unwrap_err(),
        updater::start_replacement(Path::new("missing"), Path::new("missing"), "bad").unwrap_err(),
        updater::complete(&[]).unwrap_err(),
    ] {
        assert_eq!(error.to_string(), platform::MANAGED_UPDATES);
    }
    assert_eq!(
        fs::read_to_string(temp.path().join("update.log")).unwrap(),
        ""
    );
    assert!(
        updater::create_shortcut(Path::new("missing"), Path::new("missing"))
            .unwrap_err()
            .to_string()
            .contains("managed by RecompLauncher")
    );
}
