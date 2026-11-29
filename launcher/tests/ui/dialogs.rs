use super::*;

#[test]
fn help_about_displays_the_slint_attribution_at_supported_window_sizes() {
    init_ui();
    let window = lollipop_launcher::ui::MainWindow::new().unwrap();
    window.show().unwrap();
    window.window().take_snapshot().unwrap();
    i_slint_backend_testing::ElementHandle::find_by_accessible_label(&window, "Help and support")
        .next()
        .unwrap()
        .invoke_accessible_default_action();
    window.window().take_snapshot().unwrap();
    i_slint_backend_testing::ElementHandle::find_by_accessible_label(&window, "About")
        .next()
        .unwrap()
        .invoke_accessible_default_action();
    assert!(window.get_help_open());
    let screenshots = Path::new(env!("CARGO_MANIFEST_DIR")).join("../out/launcher/screenshots");
    fs::create_dir_all(&screenshots).unwrap();
    for (width, height) in [(900.0, 640.0), (1200.0, 780.0), (1600.0, 1000.0)] {
        window
            .window()
            .set_size(slint::LogicalSize::new(width, height));
        window.window().take_snapshot().unwrap();
        let badge = i_slint_backend_testing::ElementHandle::find_by_accessible_label(
            &window,
            "#MadeWithSlint",
        )
        .next()
        .expect("Help > About must display the bundled AboutSlint widget");
        let close =
            i_slint_backend_testing::ElementHandle::find_by_accessible_label(&window, "Got it")
                .next()
                .unwrap();
        let position = badge.absolute_position();
        assert!(badge.size().width >= 256.0 && badge.size().height >= 48.0);
        assert!(position.x >= 0.0 && position.x + badge.size().width <= width);
        assert!(
            position.y >= 0.0 && position.y + badge.size().height < close.absolute_position().y
        );
        save(
            &window,
            &screenshots.join(format!("help-about-{}.png", width as i32)),
        );
    }
    i_slint_backend_testing::ElementHandle::find_by_accessible_label(&window, "Got it")
        .next()
        .unwrap()
        .invoke_accessible_default_action();
    assert!(!window.get_help_open());
    window.hide().unwrap();
}

#[test]
fn release_notes_open_in_a_modal_and_close_with_escape_after_tab() {
    init_ui();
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
fn escape_closes_help_after_keyboard_focus_moves_to_a_control() {
    init_ui();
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
