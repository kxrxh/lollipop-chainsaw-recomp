#![cfg(feature = "ui")]
use slint::{ComponentHandle, Model};
use std::{fs, time::Duration};

mod dialogs;
mod dlc;
mod layout;
mod navigation;
mod settings;
mod updates;

fn init_ui() {
    slint::platform::set_platform(Box::new(i_slint_backend_testing::TestingBackend::new(
        i_slint_backend_testing::TestingBackendOptions {
            mock_time: true,
            threading: false,
            renderer_name: Some("software".into()),
        },
    )))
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
