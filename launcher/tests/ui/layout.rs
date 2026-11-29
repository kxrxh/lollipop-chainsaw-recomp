use super::*;

#[test]
fn busy_progress_and_elapsed_time_stay_inside_the_footer() {
    init_ui();
    let window = lollipop_launcher::ui::MainWindow::new().unwrap();
    window.set_page(1);
    window.set_busy(true);
    window.set_heading("Preparing your game".into());
    window.set_description("Keep the launcher open while this finishes.".into());
    window.set_detail("Extracting disc / Sectional_K.xxx (2048 bytes) [100%]".into());
    window.set_elapsed("Elapsed 00:12:34".into());
    window.show().unwrap();
    for (width, height) in [(900.0, 640.0), (1200.0, 780.0), (1600.0, 1000.0)] {
        window
            .window()
            .set_size(slint::LogicalSize::new(width, height));
        window.window().take_snapshot().unwrap();
        let mut previous_bottom = 0.0;
        for id in ["progress-detail", "progress-bar", "progress-elapsed"] {
            let element = i_slint_backend_testing::ElementHandle::find_by_element_id(
                &window,
                &format!("MainWindow::{id}"),
            )
            .next()
            .unwrap();
            let position = element.absolute_position();
            let size = element.size();
            assert!(
                position.y >= previous_bottom,
                "{id} overlaps the previous row"
            );
            assert!(size.height > 0.0, "{id} has no visible height");
            assert!(position.x >= 124.0 && position.x + size.width <= width - 28.0);
            assert!(
                position.y + size.height <= height - 24.0,
                "{id} is clipped at {width}x{height}"
            );
            previous_bottom = position.y + size.height;
        }
        let screenshots = Path::new(env!("CARGO_MANIFEST_DIR")).join("../out/launcher/screenshots");
        fs::create_dir_all(&screenshots).unwrap();
        save(
            &window,
            &screenshots.join(format!("busy-progress-{}.png", width as i32)),
        );
    }
    window.hide().unwrap();
}

#[test]
fn footer_buttons_stay_aligned_with_long_error_actions_and_keyboard_focus() {
    init_ui();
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
fn settings_toolbar_fits_without_using_play_button_sizing() {
    init_ui();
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
