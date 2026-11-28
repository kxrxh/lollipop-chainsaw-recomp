#![cfg(feature = "ui")]
use slint::{ComponentHandle, Model};
use std::{fs, path::Path, time::Duration};

fn save(window: &lollipop_launcher::ui::MainWindow, output: &Path) {
    let image = window.window().take_snapshot().unwrap();
    let mut encoder = png::Encoder::new(
        fs::File::create(output).unwrap(),
        image.width(),
        image.height(),
    );
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .unwrap()
        .write_image_data(image.as_bytes())
        .unwrap();
}

fn assert_button_row(window: &lollipop_launcher::ui::MainWindow, labels: &[&str], width: f32) {
    let buttons: Vec<_> = labels
        .iter()
        .map(|label| {
            i_slint_backend_testing::ElementHandle::find_by_accessible_label(window, label)
                .find(|button| {
                    button.absolute_position().x >= 124.0
                        && button.accessible_role()
                            == Some(i_slint_backend_testing::AccessibleRole::Button)
                })
                .unwrap_or_else(|| panic!("Missing button {label}"))
        })
        .collect();
    let first = &buttons[0];
    for (label, button) in labels.iter().zip(&buttons) {
        assert!(
            (button.absolute_position().y - first.absolute_position().y).abs() < 0.5,
            "{label} has a different row alignment"
        );
        assert!(
            (button.size().height - first.size().height).abs() < 0.5,
            "{label} has a different row height"
        );
        assert!(
            button.absolute_position().x >= 0.0
                && button.absolute_position().x + button.size().width <= width,
            "{label} extends beyond the window"
        );
    }
    for pair in buttons.windows(2) {
        assert!(
            pair[0].absolute_position().x + pair[0].size().width <= pair[1].absolute_position().x,
            "Buttons overlap"
        );
    }
}

#[test]
fn launcher_keeps_navigation_drafts_settings_and_platform_guards() {
    slint::platform::set_platform(Box::new(i_slint_backend_testing::TestingBackend::new(
        i_slint_backend_testing::TestingBackendOptions {
            mock_time: true,
            threading: false,
            renderer_name: Some("software".into()),
        },
    )))
    .unwrap();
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
    assert_eq!(window.get_fields().row_count(), 13);
    window.invoke_field_changed(0, 0);
    assert!(window.get_settings_dirty());
    let selected = window.get_fields().row_data(0).unwrap().selected;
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
    assert_eq!(window.get_fields().row_data(0).unwrap().selected, selected);
    i_slint_backend_testing::ElementHandle::find_by_accessible_label(window, "Display")
        .next()
        .unwrap()
        .invoke_accessible_default_action();
    for page in 0..5 {
        window.set_page(page);
        i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(120));
    }
    assert_eq!(window.get_fields().row_data(0).unwrap().selected, selected);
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
            assert_button_row(
                window,
                &[
                    window.get_secondary_label().as_str(),
                    window.get_primary_label().as_str(),
                ],
                width,
            );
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
                1 => assert_button_row(window, &["Game folder", "Saves folder", "Updates"], width),
                2 => assert_button_row(window, &["Add ZIPs", "Add folder", "Refresh"], width),
                3 => {
                    assert_button_row(window, &["Display", "Quality", "Effects"], width);
                    assert_button_row(window, &["Save settings", "Reload", "Recommended"], width);
                    let selectors: Vec<_> =
                        i_slint_backend_testing::ElementHandle::find_by_element_type_name(
                            window, "ComboBox",
                        )
                        .collect();
                    assert_eq!(selectors.len(), 4);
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
                }
                4 => {
                    assert_button_row(window, &["Release notes", "View release"], width);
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
            let primary = i_slint_backend_testing::ElementHandle::find_by_element_id(
                window,
                "MainWindow::footer-primary",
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
    #[cfg(not(windows))]
    {
        window.invoke_action("shaders".into());
        assert_eq!(window.get_status().as_str(), "Needs attention");
        assert!(!destination.join("out/launcher/setup.pending").exists());
        window.invoke_action("primary".into());
        assert!(!window.get_primary_enabled());
    }
    window.hide().unwrap();
}

#[test]
fn footer_buttons_stay_aligned_with_long_error_actions_and_keyboard_focus() {
    slint::platform::set_platform(Box::new(i_slint_backend_testing::TestingBackend::new(
        i_slint_backend_testing::TestingBackendOptions {
            mock_time: true,
            threading: false,
            renderer_name: Some("software".into()),
        },
    )))
    .unwrap();
    let window = lollipop_launcher::ui::MainWindow::new().unwrap();
    window.show().unwrap();
    for (width, height) in [(900.0, 640.0), (1200.0, 780.0), (1600.0, 1000.0)] {
        window
            .window()
            .set_size(slint::LogicalSize::new(width, height));
        for (secondary, primary) in [
            ("Locate game", "Coming soon"),
            ("Open launcher log", "Back to game"),
        ] {
            window.set_primary_label(primary.into());
            window.set_secondary_label(secondary.into());
            window.window().take_snapshot().unwrap();
            assert_button_row(&window, &[secondary, primary], width);
            window
                .window()
                .dispatch_event(slint::platform::WindowEvent::KeyPressed { text: "\t".into() });
            window.window().take_snapshot().unwrap();
            assert_button_row(&window, &[secondary, primary], width);
        }
    }
    window.hide().unwrap();
}

#[test]
fn release_notes_open_in_a_modal_and_close_with_escape_after_tab() {
    slint::platform::set_platform(Box::new(i_slint_backend_testing::TestingBackend::new(
        i_slint_backend_testing::TestingBackendOptions {
            mock_time: true,
            threading: false,
            renderer_name: Some("software".into()),
        },
    )))
    .unwrap();
    let window = lollipop_launcher::ui::MainWindow::new().unwrap();
    window
        .window()
        .set_size(slint::LogicalSize::new(900.0, 640.0));
    window.set_page(4);
    window.set_notes(slint::ModelRc::new(slint::VecModel::from(vec![
        lollipop_launcher::ui::NoteBlock {
            content: slint::StyledText::from_plain_text(
                &"A long release note with a useful change.\n\n".repeat(100),
            ),
            size: 14,
            code: false,
        },
    ])));
    window.show().unwrap();
    window.window().take_snapshot().unwrap();
    i_slint_backend_testing::ElementHandle::find_by_accessible_label(&window, "Release notes")
        .next()
        .unwrap()
        .invoke_accessible_default_action();
    window.window().take_snapshot().unwrap();
    let close = i_slint_backend_testing::ElementHandle::find_by_accessible_label(
        &window,
        "Close release notes",
    )
    .next()
    .expect("Release notes need a separate dialog with a close action");
    assert!(close.absolute_position().y + close.size().height < 640.0);
    let check = i_slint_backend_testing::ElementHandle::find_by_accessible_label(
        &window,
        "Check for updates",
    )
    .next()
    .unwrap();
    assert_eq!(check.accessible_enabled(), Some(false));
    let screenshots = Path::new(env!("CARGO_MANIFEST_DIR")).join("../out/launcher/screenshots");
    fs::create_dir_all(&screenshots).unwrap();
    save(&window, &screenshots.join("release-notes-900.png"));
    for text in ["\t", "\u{1b}"] {
        window
            .window()
            .dispatch_event(slint::platform::WindowEvent::KeyPressed { text: text.into() });
        window
            .window()
            .dispatch_event(slint::platform::WindowEvent::KeyReleased { text: text.into() });
    }
    assert!(
        i_slint_backend_testing::ElementHandle::find_by_accessible_label(
            &window,
            "Close release notes"
        )
        .next()
        .is_none()
    );
    assert_eq!(check.accessible_enabled(), Some(true));
    window.hide().unwrap();
}

#[test]
fn settings_toolbar_fits_without_using_play_button_sizing() {
    slint::platform::set_platform(Box::new(i_slint_backend_testing::TestingBackend::new(
        i_slint_backend_testing::TestingBackendOptions {
            mock_time: true,
            threading: false,
            renderer_name: Some("software".into()),
        },
    )))
    .unwrap();
    let window = lollipop_launcher::ui::MainWindow::new().unwrap();
    window
        .window()
        .set_size(slint::LogicalSize::new(900.0, 640.0));
    window.set_page(3);
    window.show().unwrap();
    window.window().take_snapshot().unwrap();
    let play =
        i_slint_backend_testing::ElementHandle::find_by_accessible_label(&window, "Set up game")
            .next()
            .unwrap();
    for label in ["Save settings", "Reload", "Recommended"] {
        let button =
            i_slint_backend_testing::ElementHandle::find_by_accessible_label(&window, label)
                .next()
                .unwrap();
        assert!(
            button.size().height < play.size().height,
            "Toolbar action {label} is as large as Play"
        );
        assert!(
            button.absolute_position().x >= 148.0
                && button.absolute_position().x + button.size().width <= 848.0,
            "Toolbar action {label} is clipped"
        );
    }
    window.hide().unwrap();
}

#[test]
fn escape_closes_help_after_keyboard_focus_moves_to_a_control() {
    slint::platform::set_platform(Box::new(i_slint_backend_testing::TestingBackend::new(
        i_slint_backend_testing::TestingBackendOptions {
            mock_time: true,
            threading: false,
            renderer_name: Some("software".into()),
        },
    )))
    .unwrap();
    let window = lollipop_launcher::ui::MainWindow::new().unwrap();
    window.show().unwrap();
    window.set_help_open(true);
    window.window().take_snapshot().unwrap();
    window
        .window()
        .dispatch_event(slint::platform::WindowEvent::KeyPressed { text: "\t".into() });
    window
        .window()
        .dispatch_event(slint::platform::WindowEvent::KeyReleased { text: "\t".into() });
    window
        .window()
        .dispatch_event(slint::platform::WindowEvent::KeyPressed {
            text: "\u{1b}".into(),
        });
    assert!(
        !window.get_help_open(),
        "Help stopped handling Escape after Tab moved focus"
    );
    window.hide().unwrap();
}

#[test]
fn long_installation_paths_keep_the_browse_label_inside_the_field() {
    slint::platform::set_platform(Box::new(i_slint_backend_testing::TestingBackend::new(
        i_slint_backend_testing::TestingBackendOptions {
            mock_time: true,
            threading: false,
            renderer_name: Some("software".into()),
        },
    )))
    .unwrap();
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

#[test]
fn game_update_is_available_from_updates_and_preserves_the_repair_action() {
    slint::platform::set_platform(Box::new(i_slint_backend_testing::TestingBackend::new(
        i_slint_backend_testing::TestingBackendOptions {
            mock_time: true,
            threading: false,
            renderer_name: Some("software".into()),
        },
    )))
    .unwrap();
    let window = lollipop_launcher::ui::MainWindow::new().unwrap();
    window
        .window()
        .set_size(slint::LogicalSize::new(900.0, 640.0));
    window.set_game_supported(true);
    window.set_ready(true);
    window.set_repairable(true);
    window.set_installed_version("0.1.11".into());
    window.set_game_version("0.1.12".into());
    window.set_launcher_version("0.2.16".into());
    window.set_status("Ready to play".into());
    window.set_heading("Ready when you are.".into());
    window.set_description("Jump back into San Romero.".into());
    window.set_primary_label("Play".into());
    window.set_page(4);
    let action = std::rc::Rc::new(std::cell::RefCell::new(String::new()));
    let observed = action.clone();
    window.on_action(move |name| *observed.borrow_mut() = name.to_string());
    window.show().unwrap();
    window.window().take_snapshot().unwrap();
    let update =
        i_slint_backend_testing::ElementHandle::find_by_accessible_label(&window, "Update game")
            .next()
            .expect("Game updates need a direct action in Updates");
    assert_eq!(update.accessible_enabled(), Some(true));
    assert_eq!(update.size().height, 40.0);
    for label in ["Check for updates", "Update launcher"] {
        let button =
            i_slint_backend_testing::ElementHandle::find_by_accessible_label(&window, label)
                .next()
                .unwrap();
        assert_eq!(button.size(), update.size());
        assert!(
            (button.absolute_position().x - update.absolute_position().x).abs() < 0.5,
            "{label} is outside the update action column"
        );
    }
    assert!(
        update.absolute_position().y + update.size().height < 528.0,
        "Game update is hidden below the initial viewport"
    );
    update.invoke_accessible_default_action();
    assert_eq!(action.borrow().as_str(), "repair");
    let screenshots = Path::new(env!("CARGO_MANIFEST_DIR")).join("../out/launcher/screenshots");
    fs::create_dir_all(&screenshots).unwrap();
    save(&window, &screenshots.join("updates-game-ready-900.png"));
    window.set_page(1);
    window.set_heading("Ready to get started?".into());
    window.set_description("Install your Xbox 360 copy or locate an existing game.".into());
    window.set_status("Not installed".into());
    window.set_primary_label("Install game".into());
    window.set_primary_enabled(false);
    window.set_ready(false);
    window.set_repairable(false);
    window.window().take_snapshot().unwrap();
    save(&window, &screenshots.join("setup-windows-900.png"));
    assert_button_row(
        &window,
        &["Choose install folder", "Choose Xbox 360 disc image"],
        900.0,
    );
    window.set_ready(true);
    window.set_repairable(true);
    window.window().take_snapshot().unwrap();
    i_slint_backend_testing::ElementHandle::find_by_accessible_label(
        &window,
        "Maintenance & shortcuts",
    )
    .next()
    .unwrap()
    .invoke_accessible_default_action();
    window.window().take_snapshot().unwrap();
    assert_button_row(&window, &["Prepare shaders", "Desktop shortcut"], 900.0);
    window.set_page(2);
    window.set_candidates(slint::ModelRc::new(slint::VecModel::from(vec![
        lollipop_launcher::ui::PackRow {
            name: "Test DLC pack".into(),
            detail: "Review before installing".into(),
        },
    ])));
    window.window().take_snapshot().unwrap();
    assert_button_row(&window, &["Add ZIPs", "Add folder", "Refresh"], 900.0);
    assert_button_row(&window, &["Install DLC", "Clear selection"], 900.0);
    window.set_page(4);
    window.window().take_snapshot().unwrap();
    let update =
        i_slint_backend_testing::ElementHandle::find_by_accessible_label(&window, "Update game")
            .next()
            .unwrap();
    window.set_busy(true);
    assert_eq!(update.accessible_enabled(), Some(false));
    window.set_busy(false);
    window.set_game_supported(false);
    assert_eq!(update.accessible_enabled(), Some(false));
    window.hide().unwrap();
}
