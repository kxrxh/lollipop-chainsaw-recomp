use super::*;

#[test]
fn large_failure_log_renders_a_preview_and_returns_to_setup() {
    init_ui();
    let temp = tempfile::tempdir().unwrap();
    let controller = create(
        temp.path().join("launcher.exe"),
        Some(temp.path().join("launcher-data/game-location.txt")),
        false,
    )
    .unwrap();
    controller.state.borrow_mut().destination = Some(temp.path().to_owned());
    fs::create_dir_all(temp.path().join("out/launcher")).unwrap();
    fs::write(
        temp.path().join("out/launcher/latest.log"),
        format!(
            "{}\nFINAL ERROR",
            format!(
                "extracting H:\\{}CookedXbox360\\Sectional_K.xxx (17432576 bytes) [100%]\r\n",
                "a long installation folder [QA]\\".repeat(12)
            )
            .repeat(10_000)
        ),
    )
    .unwrap();
    controller
        .window
        .window()
        .set_size(slint::LogicalSize::new(900.0, 640.0));
    controller.window.show().unwrap();
    let start = Instant::now();
    fail(
        &controller.window,
        &mut controller.state.borrow_mut(),
        "Setup failed",
    );
    controller.window.window().take_snapshot().unwrap();
    eprintln!(
        "Large log preview: {} bytes rendered in {:?}",
        controller.window.get_log_text().len(),
        start.elapsed()
    );
    assert!(controller.window.get_log_text().ends_with("FINAL ERROR"));
    assert!(controller.window.get_log_text().lines().count() <= 200);
    assert_eq!(
        controller.window.get_primary_label().as_str(),
        "Back to game"
    );
    controller.window.invoke_action("primary".into());
    assert!(controller.window.get_log_text().is_empty());
    assert!(!controller.window.get_busy());
    controller.window.hide().unwrap();
}

#[test]
fn log_preview_keeps_recent_errors_and_bounds_large_or_long_lines() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("latest.log");
    let mut log = "old extraction output\r\n".repeat(100_000);
    for index in 0..300 {
        log.push_str(&format!("recent {index} Ж\r\n"));
    }
    log.push_str(&"long output ".repeat(10_000));
    log.push_str("\r\nFINAL ERROR: game build failed\r\n");
    fs::write(&path, &log).unwrap();
    let preview = log_preview(&path).unwrap();
    assert!(preview.ends_with("FINAL ERROR: game build failed"));
    assert!(!preview.contains("old extraction output"));
    assert!(preview.lines().count() <= 200);
    assert!(preview.lines().all(|line| line.chars().count() <= 513));
    assert!(!preview.contains('\r'));
    fs::write(
        &path,
        (0..300)
            .map(|index| format!("recent {index} Ж\r\n"))
            .collect::<String>(),
    )
    .unwrap();
    let preview = log_preview(&path).unwrap();
    assert_eq!(preview.lines().count(), 200);
    assert!(preview.starts_with("recent 100 Ж\n"));
    assert!(preview.ends_with("recent 299 Ж"));
    fs::write(&path, "Ж".repeat(100_000)).unwrap();
    assert!(!log_preview(&path).unwrap().is_empty());
    fs::write(&path, "first\nsecond\n").unwrap();
    assert_eq!(log_preview(&path).unwrap(), "first\nsecond");
}

#[test]
fn progress_bursts_keep_only_the_latest_sample_and_do_not_survive_completion() {
    init_ui();
    let temp = tempfile::tempdir().unwrap();
    let controller = create(
        temp.path().join("launcher.exe"),
        Some(temp.path().join("launcher-data/game-location.txt")),
        false,
    )
    .unwrap();
    controller.window.set_elapsed("Elapsed 00:03:41".into());
    begin(
        &controller.window,
        &mut controller.state.borrow_mut(),
        "Installing",
    );
    assert_eq!(controller.window.get_elapsed().as_str(), "Elapsed 00:00:00");
    let report = reporter(&controller.state.borrow());
    for index in 0..100_000 {
        report(Progress {
            step: None,
            activity: "Extracting disc".into(),
            status: format!("extracting C:\\game\\file-{index}.xxx"),
            percent: -1,
        });
    }
    i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(110));
    slint::platform::update_timers_and_animations();
    assert_eq!(
        controller.window.get_detail().as_str(),
        "Extracting disc / file-99999.xxx"
    );
    assert!(controller.state.borrow().progress.lock().unwrap().is_none());
    report(Progress {
        step: None,
        activity: "Late progress".into(),
        status: "done".into(),
        percent: 100,
    });
    controller
        .events
        .send(Event::GameDone(Ok(String::new())))
        .unwrap();
    for _ in 0..2 {
        i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(110));
        slint::platform::update_timers_and_animations();
    }
    assert!(!controller.window.get_busy());
    assert!(controller.window.get_detail().is_empty());
}

#[test]
fn progress_status_shows_one_line_and_the_extracted_filename() {
    for separator in ["\r", "\n", "\r\n"] {
        let progress = Progress {
            step: None,
            activity: "Extracting disc".into(),
            status: format!(
                "old progress{separator}extracting H:\\A folder [test]\\game\\Sectional_K.xxx (2048 bytes) [100%]{separator}"
            ),
            percent: -1,
        };
        assert_eq!(
            progress_detail(&progress),
            "Extracting disc / Sectional_K.xxx (2048 bytes) [100%]"
        );
    }
    assert_eq!(
        progress_detail(&Progress {
            step: None,
            activity: "Building the game".into(),
            status: "[3/6] Linking lollipop.exe\n".into(),
            percent: 50,
        }),
        "Building the game / [3/6] Linking lollipop.exe (50%)"
    );
}
