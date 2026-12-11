use super::*;

#[test]
#[cfg(any(windows, target_os = "linux"))]
fn play_and_shader_actions_do_not_require_the_source_cache() {
    init_ui();
    let temp = tempfile::tempdir().unwrap();
    let controller = create(
        temp.path().join("launcher.exe"),
        Some(temp.path().join("launcher-data/game-location.txt")),
        false,
    )
    .unwrap();
    let destination = temp.path().join("game installation");
    game::initialize(&destination).unwrap();
    let build = platform::build_directory(&destination);
    for folder in ["game/AshGame", "game/Engine"] {
        fs::create_dir_all(destination.join(folder)).unwrap();
    }
    fs::write(destination.join("game/default.xex"), b"disc fixture").unwrap();
    write_game_build(&build);
    let blocked_cache = controller.state.borrow().data.join("source");
    fs::create_dir_all(blocked_cache.parent().unwrap()).unwrap();
    fs::write(&blocked_cache, b"unavailable source cache").unwrap();
    controller.state.borrow_mut().destination = Some(destination.clone());
    let active_setup = files::lock_installation(&destination).unwrap();
    let pending = game::build_state(&destination).join("setup.pending");
    fs::create_dir_all(pending.parent().unwrap()).unwrap();
    fs::write(&pending, "Updating").unwrap();
    refresh_home(&controller.window, &mut controller.state.borrow_mut());
    assert!(!controller.window.get_ready() && !controller.window.get_shaders_available());
    assert!(pending.is_file());
    drop(active_setup);

    refresh_home(&controller.window, &mut controller.state.borrow_mut());
    assert!(controller.window.get_ready() && controller.window.get_shaders_available());
    assert!(!pending.exists());
    let capability = build.join("shader-precompile-v1.ready");
    fs::remove_file(&capability).unwrap();
    refresh_home(&controller.window, &mut controller.state.borrow_mut());
    assert!(controller.window.get_ready() && !controller.window.get_shaders_available());
    fs::write(&capability, "").unwrap();
    let _lock = files::lock_installation(&destination).unwrap();

    for action in ["primary", "shaders"] {
        refresh_home(&controller.window, &mut controller.state.borrow_mut());
        controller.window.invoke_action(action.into());
        assert!(controller.window.get_busy());
        let deadline = Instant::now() + Duration::from_secs(5);
        while controller.window.get_busy() {
            std::thread::sleep(Duration::from_millis(10));
            i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(110));
            slint::platform::update_timers_and_animations();
            assert!(Instant::now() < deadline, "Game action timed out");
        }
        assert!(
            controller
                .window
                .get_description()
                .contains("already in use")
        );
        assert_eq!(
            fs::read(&blocked_cache).unwrap(),
            b"unavailable source cache"
        );
    }
}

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
