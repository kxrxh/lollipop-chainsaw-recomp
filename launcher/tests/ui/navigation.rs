use super::*;

#[test]
#[cfg(windows)]
fn current_preferences_do_not_import_retired_launcher_location() {
    const CHILD: &str = "LOLLIPOP_TEST_CURRENT_LOCATION";
    if let Some(root) = std::env::var_os(CHILD) {
        init_ui();
        let root = std::path::PathBuf::from(root);
        let executable = root.join("launcher.exe");
        let controller = lollipop_launcher::ui::create(executable.clone(), None, false).unwrap();
        assert_eq!(
            controller.window.get_destination().as_str(),
            "Select a game folder"
        );
        let destination = root.join("current installation");
        fs::create_dir_all(&destination).unwrap();
        lollipop_launcher::files::save_location(
            &root.join("launcher-data/game-location.txt"),
            &destination,
        )
        .unwrap();
        let controller = lollipop_launcher::ui::create(executable, None, false).unwrap();
        assert!(lollipop_launcher::platform::same_path(
            Path::new(controller.window.get_destination().as_str()),
            &destination,
        ));
        return;
    }
    let temp = tempfile::tempdir().unwrap();
    let old = temp.path().join("retired installation");
    fs::create_dir_all(&old).unwrap();
    let preferences = temp.path().join("app-data");
    lollipop_launcher::files::save_location(
        &preferences.join("Lollipop Chainsaw Recomp/launcher/game-location.txt"),
        &old,
    )
    .unwrap();
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "navigation::current_preferences_do_not_import_retired_launcher_location",
            "--nocapture",
        ])
        .env(CHILD, temp.path())
        .env("LOCALAPPDATA", preferences)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn launcher_keeps_navigation_drafts_settings_and_platform_guards() {
    init_ui();
    let temp = tempfile::tempdir_in(std::env::temp_dir().canonicalize().unwrap()).unwrap();
    let destination = temp.path().join("game installation [test]");
    for directory in ["out/launcher", "game/AshGame", "game/Engine", "user"] {
        fs::create_dir_all(destination.join(directory)).unwrap();
    }
    fs::write(
        destination.join("out/launcher/install.id"),
        lollipop_launcher::game::IDENTITY,
    )
    .unwrap();
    fs::write(destination.join("game/default.xex"), "test disc metadata").unwrap();
    fs::write(
        destination.join("user/pc-settings.toml"),
        "# player settings\nfullscreen = true\nmnk_sensitivity = 2.5\n",
    )
    .unwrap();
    let location = temp.path().join("launcher-data/game-location.txt");
    lollipop_launcher::files::save_location(&location, &destination).unwrap();
    let controller =
        lollipop_launcher::ui::create(temp.path().join("launcher.exe"), Some(location), false)
            .unwrap();
    let window = &controller.window;
    window
        .window()
        .set_size(slint::LogicalSize::new(1200.0, 780.0));
    window.show().unwrap();
    assert!(window.get_settings_available());
    assert_eq!(
        window.get_fields().row_count(),
        lollipop_launcher::settings::FIELDS.len()
    );
    window.invoke_field_changed(2, 0);
    assert!(window.get_settings_dirty());
    let selected = window.get_fields().row_data(2).unwrap().selected;
    window.set_page(3);
    window.window().take_snapshot().unwrap();
    let quality =
        i_slint_backend_testing::ElementHandle::find_by_accessible_label(window, "Quality")
            .next()
            .expect("Settings need a Quality tab instead of one long list");
    quality.invoke_accessible_default_action();
    window.window().take_snapshot().unwrap();
    assert!(
        i_slint_backend_testing::ElementHandle::find_by_accessible_label(
            window,
            "Frame rate limit"
        )
        .next()
        .is_some()
    );
    assert!(
        i_slint_backend_testing::ElementHandle::find_by_accessible_label(
            window,
            "Window resolution"
        )
        .next()
        .is_none()
    );
    i_slint_backend_testing::ElementHandle::find_by_accessible_label(window, "Effects")
        .next()
        .unwrap()
        .invoke_accessible_default_action();
    window.window().take_snapshot().unwrap();
    assert!(
        i_slint_backend_testing::ElementHandle::find_by_accessible_label(window, "Film grain")
            .next()
            .is_some()
    );
    assert_eq!(window.get_fields().row_data(2).unwrap().selected, selected);
    i_slint_backend_testing::ElementHandle::find_by_accessible_label(window, "General")
        .next()
        .unwrap()
        .invoke_accessible_default_action();
    for page in 0..5 {
        window.set_page(page);
        i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(120));
    }
    assert_eq!(window.get_fields().row_data(2).unwrap().selected, selected);
    window.invoke_action("settings-save".into());
    assert!(!window.get_settings_dirty());
    let saved = fs::read_to_string(destination.join("user/pc-settings.toml")).unwrap();
    assert!(saved.contains("window_width = \"1280\""));
    assert!(saved.contains("mnk_sensitivity = 2.5"));
    window.set_page(0);
    // Exercise the actual sidebar hit target rather than invoking navigation directly.
    for event in [
        slint::platform::WindowEvent::PointerPressed {
            position: slint::LogicalPosition::new(50.0, 217.0),
            button: slint::platform::PointerEventButton::Left,
        },
        slint::platform::WindowEvent::PointerReleased {
            position: slint::LogicalPosition::new(50.0, 217.0),
            button: slint::platform::PointerEventButton::Left,
        },
    ] {
        window.window().dispatch_event(event);
    }
    assert_eq!(window.get_page(), 1);
    window
        .window()
        .dispatch_event(slint::platform::WindowEvent::PointerExited);
    let screenshots = Path::new(env!("CARGO_MANIFEST_DIR")).join("../out/launcher/screenshots");
    fs::create_dir_all(&screenshots).unwrap();
    for (width, height) in [(1200.0, 780.0), (900.0, 640.0), (1600.0, 1000.0)] {
        window
            .window()
            .set_size(slint::LogicalSize::new(width, height));
        for page in 0..5 {
            window.set_page(page);
            i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(120));
            save(
                window,
                &screenshots.join(format!("page-{page}-{}.png", width as i32)),
            );
            assert_button_row(window, &["Minimize", "Maximize or restore", "Close"], width);
            let secondary = i_slint_backend_testing::ElementHandle::find_by_element_id(
                window,
                "MainWindow::footer-secondary",
            )
            .next()
            .unwrap();
            let primary = i_slint_backend_testing::ElementHandle::find_by_element_id(
                window,
                "MainWindow::footer-primary",
            )
            .next()
            .unwrap();
            assert_eq!(
                secondary.absolute_position().y,
                primary.absolute_position().y
            );
            assert_eq!(secondary.size().height, primary.size().height);
            assert!(secondary.absolute_position().x >= 124.0);
            assert!(
                secondary.absolute_position().x + secondary.size().width
                    <= primary.absolute_position().x
            );
            assert!(primary.absolute_position().x + primary.size().width <= width);
            let mut previous_nav_bottom = 0.0;
            for label in ["Overview", "Manage game", "DLC", "Game settings", "Updates"] {
                let nav =
                    i_slint_backend_testing::ElementHandle::find_by_accessible_label(window, label)
                        .find(|button| button.absolute_position().x < 124.0)
                        .unwrap();
                assert!((nav.absolute_position().x - 22.0).abs() < 0.5);
                assert_eq!(nav.size(), slint::LogicalSize::new(76.0, 76.0));
                assert!(nav.absolute_position().y >= previous_nav_bottom);
                previous_nav_bottom = nav.absolute_position().y + nav.size().height;
            }
            match page {
                1 => {
                    let path = i_slint_backend_testing::ElementHandle::find_by_element_id(
                        window,
                        "MainWindow::game-location",
                    )
                    .next()
                    .unwrap();
                    assert!(path.size().width > 100.0);
                    assert!(path.absolute_position().x + path.size().width < width - 28.0);
                    let saves = i_slint_backend_testing::ElementHandle::find_by_accessible_label(
                        window,
                        "Saves folder",
                    )
                    .next()
                    .unwrap();
                    assert!(saves.absolute_position().x > path.absolute_position().x);
                }
                2 => assert_button_row(window, &["Add ZIPs", "Add folder", "Refresh"], width),
                3 => {
                    assert_button_row(window, &["General", "Quality", "Effects"], width);
                    assert_button_row(window, &["Save settings", "Reload", "Recommended"], width);
                    let selectors: Vec<_> =
                        i_slint_backend_testing::ElementHandle::find_by_element_type_name(
                            window, "ComboBox",
                        )
                        .collect();
                    assert!((4..=6).contains(&selectors.len()));
                    for label in ["Text language", "Audio language"] {
                        assert!(
                            i_slint_backend_testing::ElementHandle::find_by_accessible_label(
                                window, label
                            )
                            .next()
                            .is_some()
                        );
                    }
                    for selector in &selectors {
                        assert_eq!(selector.size().height, 36.0);
                        assert!(
                            (selector.absolute_position().x - selectors[0].absolute_position().x)
                                .abs()
                                < 0.5
                        );
                        assert!(
                            selector.absolute_position().x + selector.size().width <= width - 52.0
                        );
                    }
                    if selectors.len() < 6 {
                        window.window().dispatch_event(
                            slint::platform::WindowEvent::PointerScrolled {
                                position: slint::LogicalPosition::new(width - 100.0, 300.0),
                                delta_x: 0.0,
                                delta_y: -400.0,
                            },
                        );
                        i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(500));
                        window.window().take_snapshot().unwrap();
                        assert!(
                            i_slint_backend_testing::ElementHandle::find_by_accessible_label(
                                window,
                                "Aspect ratio"
                            )
                            .next()
                            .is_some(),
                            "General settings must remain reachable in a small window"
                        );
                        assert_button_row(
                            window,
                            &["Save settings", "Reload", "Recommended"],
                            width,
                        );
                        window.window().dispatch_event(
                            slint::platform::WindowEvent::PointerScrolled {
                                position: slint::LogicalPosition::new(width - 100.0, 300.0),
                                delta_x: 0.0,
                                delta_y: 400.0,
                            },
                        );
                        i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(500));
                    }
                }
                4 => {
                    assert_button_row(window, &["View release"], width);
                    let title = i_slint_backend_testing::ElementHandle::find_by_element_id(
                        window,
                        "MainWindow::updates-title",
                    )
                    .next()
                    .unwrap();
                    assert_eq!(title.absolute_position().x, 148.0);
                }
                _ => (),
            }
            let divider = i_slint_backend_testing::ElementHandle::find_by_element_id(
                window,
                "MainWindow::footer-divider",
            )
            .next()
            .unwrap();
            assert!(
                divider.absolute_position().y + divider.size().height + 8.0
                    <= primary.absolute_position().y,
                "Footer divider overlaps the action buttons at {width}×{height}, page {page}"
            );
            if page == 3 {
                let save_action = i_slint_backend_testing::ElementHandle::find_by_accessible_label(
                    window,
                    "Save settings",
                )
                .next()
                .unwrap();
                assert_eq!(save_action.accessible_enabled(), Some(false));
            }
        }
        window.set_help_open(true);
        i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(120));
        let topics: Vec<_> = [
            "Install game",
            "Play",
            "Updates & repair",
            "Saves & settings",
            "About",
        ]
        .iter()
        .map(|label| {
            i_slint_backend_testing::ElementHandle::find_by_accessible_label(window, label)
                .find(|button| {
                    button.accessible_role()
                        == Some(i_slint_backend_testing::AccessibleRole::Button)
                })
                .unwrap()
        })
        .collect();
        for topic in &topics {
            assert_eq!(topic.size(), topics[0].size());
            assert_eq!(topic.absolute_position().x, topics[0].absolute_position().x);
        }
        topics[0].invoke_accessible_default_action();
        save(
            window,
            &screenshots.join(format!("help-{}.png", width as i32)),
        );
        topics[4].invoke_accessible_default_action();
        window.window().take_snapshot().unwrap();
        save(
            window,
            &screenshots.join(format!("about-{}.png", width as i32)),
        );
        window.set_help_open(false);
    }
    #[cfg(not(any(windows, all(target_os = "linux", target_arch = "x86_64"))))]
    {
        window.invoke_action("shaders".into());
        assert_eq!(window.get_status().as_str(), "Needs attention");
        assert!(
            !lollipop_launcher::game::build_state(&destination)
                .join("setup.pending")
                .exists()
        );
        window.invoke_action("primary".into());
        assert!(!window.get_primary_enabled());
    }
    window.hide().unwrap();
}

#[test]
fn long_installation_paths_keep_the_browse_label_inside_the_field() {
    init_ui();
    let window = lollipop_launcher::ui::MainWindow::new().unwrap();
    window
        .window()
        .set_size(slint::LogicalSize::new(900.0, 640.0));
    window.set_destination(format!("/{}", "a long installation folder/".repeat(30)).into());
    window.set_page(1);
    window.show().unwrap();
    window.window().take_snapshot().unwrap();
    let field = i_slint_backend_testing::ElementHandle::find_by_accessible_label(
        &window,
        "Choose install folder",
    )
    .next()
    .unwrap();
    let browse = field
        .query_descendants()
        .match_id("ActionButton::trailing-label")
        .find_first()
        .unwrap();
    assert!(browse.size().width > 30.0);
    assert!(
        field.absolute_position().x + field.size().width <= 872.0,
        "A long path stretched the field beyond the window"
    );
    assert!(
        browse.absolute_position().x + browse.size().width
            <= field.absolute_position().x + field.size().width,
        "Browse is clipped"
    );
    window.hide().unwrap();
}
