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
    window.set_installed_version("0.1.11".into());
    window.set_game_version("0.1.12".into());
    window.set_game_update_available(true);
    window.set_launcher_version("0.2.16".into());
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
    let panel = i_slint_backend_testing::ElementHandle::find_by_element_id(
        &window,
        "MainWindow::updates-panel",
    )
    .next()
    .unwrap();
    assert!(
        update.absolute_position().y + update.size().height
            <= panel.absolute_position().y + panel.size().height,
        "Game update is hidden below the initial viewport"
    );
    update.invoke_accessible_default_action();
    assert_eq!(action.borrow().as_str(), "repair");
    window.set_busy(true);
    assert_eq!(update.accessible_enabled(), Some(false));
    window.set_busy(false);
    window.set_game_supported(false);
    assert_eq!(update.accessible_enabled(), Some(false));
    window.hide().unwrap();
}
