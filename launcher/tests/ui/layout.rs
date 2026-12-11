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
fn setup_and_management_actions_fit_above_the_footer() {
    init_ui();
    let window = lollipop_launcher::ui::MainWindow::new().unwrap();
    window.set_game_supported(true);
    window.set_page(1);
    window
        .window()
        .set_size(slint::LogicalSize::new(900.0, 640.0));
    window.show().unwrap();
    window.window().take_snapshot().unwrap();
    assert_button_row(
        &window,
        &["Choose install folder", "Choose Xbox 360 disc image"],
        900.0,
    );
    window.set_ready(true);
    window.set_shaders_available(true);
    window
        .window()
        .set_size(slint::LogicalSize::new(1200.0, 780.0));
    window.window().take_snapshot().unwrap();
    let footer = i_slint_backend_testing::ElementHandle::find_by_element_id(
        &window,
        "MainWindow::footer-divider",
    )
    .next()
    .unwrap();
    let mut previous_bottom = 0.0;
    let mut column: Option<f32> = None;
    for label in ["Saves folder", "Prepare shaders", "Desktop shortcut"] {
        let action =
            i_slint_backend_testing::ElementHandle::find_by_accessible_label(&window, label)
                .next()
                .unwrap();
        let position = action.absolute_position();
        assert!(
            position.y >= previous_bottom,
            "{label} overlaps the previous action"
        );
        if let Some(x) = column {
            assert!((position.x - x).abs() < 0.5);
        }
        column = Some(position.x);
        previous_bottom = position.y + action.size().height;
        assert!(
            previous_bottom <= footer.absolute_position().y,
            "{label} is clipped"
        );
    }
    window.hide().unwrap();
}
