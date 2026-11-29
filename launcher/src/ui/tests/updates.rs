use super::*;

#[test]
fn updates_dot_tracks_available_versions_and_survives_opening_updates() {
    init_ui();
    let temp = tempfile::tempdir().unwrap();
    game::initialize(temp.path()).unwrap();
    for directory in ["game/AshGame", "game/Engine"] {
        fs::create_dir_all(temp.path().join(directory)).unwrap();
    }
    fs::write(temp.path().join("game/default.xex"), "test disc").unwrap();
    let build = platform::build_directory(temp.path());
    fs::create_dir_all(&build).unwrap();
    fs::write(build.join(platform::executable("lollipop")), "test game").unwrap();
    let controller = create(
        temp.path().join("launcher.exe"),
        Some(temp.path().join("launcher-data/game-location.txt")),
        false,
    )
    .unwrap();
    controller.state.borrow_mut().destination = Some(temp.path().to_owned());
    controller.window.show().unwrap();
    for (version, available) in [
        ("0.1.3", platform::GAME_AVAILABLE),
        (releases::GAME_VERSION.trim(), false),
        ("999.0.0", false),
        ("unknown", false),
    ] {
        fs::write(build.join("recomp-version.txt"), version).unwrap();
        refresh_home(&controller.window, &mut controller.state.borrow_mut());
        assert_eq!(controller.window.get_updates_available(), available);
        controller.window.set_page(4);
        assert_eq!(controller.window.get_updates_available(), available);
        controller.window.window().take_snapshot().unwrap();
        if platform::GAME_AVAILABLE {
            let action = if available {
                "Update game"
            } else {
                "Repair game"
            };
            let other = if available {
                "Repair game"
            } else {
                "Update game"
            };
            assert!(
                i_slint_backend_testing::ElementHandle::find_by_accessible_label(
                    &controller.window,
                    action,
                )
                .next()
                .is_some(),
                "Wrong game action for installed version {version}"
            );
            assert!(
                i_slint_backend_testing::ElementHandle::find_by_accessible_label(
                    &controller.window,
                    other,
                )
                .next()
                .is_none()
            );
            let hint = if available {
                format!("Update available: {}", releases::GAME_VERSION.trim())
            } else if version == releases::GAME_VERSION.trim() {
                "Up to date".into()
            } else {
                format!("Bundled version: {}", releases::GAME_VERSION.trim())
            };
            assert!(
                i_slint_backend_testing::ElementHandle::find_by_accessible_label(
                    &controller.window,
                    &hint,
                )
                .next()
                .is_some(),
                "Wrong update hint for installed version {version}"
            );
        }
    }
    controller.window.hide().unwrap();
    controller.state.borrow_mut().destination = None;
    refresh_home(&controller.window, &mut controller.state.borrow_mut());
    assert!(!controller.window.get_updates_available());
    let release = releases::parse(
        r#"{"tag_name":"v999.0.0","name":"Update","body":"Notes","html_url":"https://github.com/kxrxh/lollipop-chainsaw-recomp/releases/tag/v999.0.0","draft":false,"prerelease":false,"assets":[]}"#,
    )
    .unwrap();
    receive(
        &controller.window,
        &mut controller.state.borrow_mut(),
        Event::Release(Ok(Some(release))),
    );
    assert!(controller.window.get_updates_available());
    controller.window.invoke_action("dismiss-update".into());
    controller.window.set_page(4);
    assert!(controller.window.get_updates_available());
}
