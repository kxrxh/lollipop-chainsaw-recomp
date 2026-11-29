use super::*;

#[test]
fn failed_update_check_keeps_release_link_visible_without_empty_notes() {
    init_ui();
    let window = lollipop_launcher::ui::MainWindow::new().unwrap();
    window.set_page(4);
    window.set_game_supported(true);
    window.set_launcher_version("0.2.16".into());
    window.set_game_version("0.1.12".into());
    window.set_update_status("Couldn't check for updates.".into());
    window.set_update_detail(
        "GitHub limited update checks. Try again later or use View release.".into(),
    );
    window.show().unwrap();
    for (width, height) in [(900.0, 640.0), (1200.0, 780.0)] {
        window
            .window()
            .set_size(slint::LogicalSize::new(width, height));
        window.window().take_snapshot().unwrap();
        assert!(
            i_slint_backend_testing::ElementHandle::find_by_accessible_label(
                &window,
                "Release notes"
            )
            .next()
            .is_none()
        );
        let link = i_slint_backend_testing::ElementHandle::find_by_accessible_label(
            &window,
            "View release",
        )
        .next()
        .unwrap();
        let panel = i_slint_backend_testing::ElementHandle::find_by_element_id(
            &window,
            "MainWindow::updates-panel",
        )
        .next()
        .unwrap();
        assert!(
            link.absolute_position().y + link.size().height
                <= panel.absolute_position().y + panel.size().height - 8.0,
            "The release link requires scrolling at {width}×{height}"
        );
        let screenshots = Path::new(env!("CARGO_MANIFEST_DIR")).join("../out/launcher/screenshots");
        fs::create_dir_all(&screenshots).unwrap();
        save(
            &window,
            &screenshots.join(format!("update-error-{}.png", width as i32)),
        );
    }
    window.hide().unwrap();
}

#[test]
fn game_update_is_available_from_updates_and_preserves_the_repair_action() {
    init_ui();
    let window = lollipop_launcher::ui::MainWindow::new().unwrap();
    window
        .window()
        .set_size(slint::LogicalSize::new(900.0, 640.0));
    window.set_game_supported(true);
    window.set_ready(true);
    window.set_repairable(true);
    window.set_status("Ready to play".into());
    window.set_heading("Ready when you are.".into());
    window.set_description("Jump back into San Romero.".into());
    window.set_primary_label("Play".into());
    window.set_primary_enabled(true);
    window.set_destination("C:\\Games\\Lollipop Chainsaw".into());
    window.set_shaders_available(true);
    window.set_installed_version("0.1.11".into());
    window.set_game_version("0.1.12".into());
    window.set_game_update_available(true);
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
    let nav = i_slint_backend_testing::ElementHandle::find_by_element_id(
        &window,
        "MainWindow::updates-nav",
    )
    .next()
    .unwrap();
    let dot = i_slint_backend_testing::ElementHandle::find_by_element_id(
        &window,
        "MainWindow::updates-dot",
    )
    .next()
    .unwrap();
    assert!(window.get_updates_available());
    assert!(dot.absolute_position().x > nav.absolute_position().x + nav.size().width / 2.0);
    assert!(
        dot.absolute_position().x + dot.size().width < nav.absolute_position().x + nav.size().width
    );
    assert!(
        dot.absolute_position().y + dot.size().height
            < nav.absolute_position().y + nav.size().height / 2.0
    );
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
    window.set_status("Ready to play".into());
    window.set_heading("Ready when you are.".into());
    window.set_description("Jump back into San Romero.".into());
    window.set_primary_label("Play".into());
    window.set_primary_enabled(true);
    let screenshots = Path::new(env!("CARGO_MANIFEST_DIR")).join("../out/launcher/screenshots");
    for (width, height) in [(1200.0, 780.0), (900.0, 640.0)] {
        window
            .window()
            .set_size(slint::LogicalSize::new(width, height));
        window.window().take_snapshot().unwrap();
        save(
            &window,
            &screenshots.join(format!("manage-game-{}.png", width as i32)),
        );
        if height >= 780.0 {
            let mut previous_bottom = 0.0;
            let mut column: Option<f32> = None;
            for label in ["Saves folder", "Prepare shaders", "Desktop shortcut"] {
                let action = i_slint_backend_testing::ElementHandle::find_by_accessible_label(
                    &window, label,
                )
                .next()
                .unwrap();
                let position = action.absolute_position();
                assert!(
                    position.y >= previous_bottom + 12.0,
                    "Actions need separate explanatory rows"
                );
                if let Some(x) = column {
                    assert!((position.x - x).abs() < 0.5);
                }
                column = Some(position.x);
                previous_bottom = position.y + action.size().height;
                assert!(
                    previous_bottom <= height - 132.0,
                    "Management action is clipped"
                );
            }
            for title in [
                "Your progress",
                "Smoother gameplay",
                "Launch from your desktop",
            ] {
                assert!(
                    i_slint_backend_testing::ElementHandle::find_by_accessible_label(
                        &window, title
                    )
                    .next()
                    .is_some()
                );
            }
        }
    }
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
