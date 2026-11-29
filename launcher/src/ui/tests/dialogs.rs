use super::*;

#[test]
fn modal_picker_defers_timer_events_until_the_state_is_released() {
    init_ui();
    let temp = tempfile::tempdir().unwrap();
    let controller = create(
        temp.path().join("launcher.exe"),
        Some(temp.path().join("launcher-data/game-location.txt")),
        false,
    )
    .unwrap();
    controller.window.set_checking(true);
    controller
        .events
        .send(Event::Release(Err(
            "queued while the picker was open".into()
        )))
        .unwrap();

    // A native modal loop pumps Slint timers while handle() still owns State.
    let dialog_state = controller.state.borrow_mut();
    i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(110));
    slint::platform::update_timers_and_animations();
    assert!(controller.window.get_checking());

    drop(dialog_state);
    i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(110));
    slint::platform::update_timers_and_animations();
    assert!(!controller.window.get_checking());
    assert_eq!(
        controller.window.get_update_status().as_str(),
        "Couldn't check for updates."
    );
    assert!(
        controller
            .window
            .get_update_detail()
            .contains("queued while the picker was open")
    );
}
