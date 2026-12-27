use super::*;
use crate::packages;

#[test]
#[cfg(all(any(windows, target_os = "linux"), target_arch = "x86_64"))]
fn incomplete_game_offers_a_recheck_before_asking_for_another_disc() {
    init_ui();
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    game::initialize(root).unwrap();
    fs::create_dir_all(root.join("game/AshGame")).unwrap();
    fs::write(root.join("game/default.xex"), "disc fixture").unwrap();
    let location = root.join("location");
    files::save_location(&location, root).unwrap();
    let controller = create(root.join("launcher.exe"), Some(location), false).unwrap();
    let window = &controller.window;
    window.set_page(1);
    pump(&controller);
    assert!(window.get_incomplete_game());
    assert!(window.get_description().contains("game/Engine"));
    assert!(window.get_primary_enabled());
    assert_eq!(window.get_primary_label().as_str(), "Check again");
    window.invoke_action("primary".into());
    assert!(!window.get_busy());
    fs::create_dir(root.join("game/Engine")).unwrap();
    window.invoke_action("primary".into());
    assert!(!window.get_incomplete_game());
    assert!(window.get_repairable());
    assert_eq!(window.get_primary_label().as_str(), "Repair game");
    assert!(!window.get_busy());
}

#[test]
fn primary_action_refreshes_a_changed_installation_before_dispatch() {
    init_ui();
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let controller = create(
        root.join("launcher.exe"),
        Some(root.join("location")),
        false,
    )
    .unwrap();
    controller.state.borrow_mut().destination = Some(root.into());
    refresh_home(&controller.window, &mut controller.state.borrow_mut());
    game::initialize(root).unwrap();
    fs::create_dir_all(root.join("game/AshGame")).unwrap();
    fs::create_dir_all(root.join("game/Engine")).unwrap();
    fs::write(root.join("game/default.xex"), "fixture").unwrap();
    pump(&controller);
    assert!(!controller.window.get_repairable());
    assert_eq!(
        controller.window.get_primary_label().as_str(),
        "Set up game"
    );
    controller.window.invoke_action("primary".into());
    assert!(!controller.window.get_busy());
    assert!(controller.window.get_repairable());
    assert_eq!(
        controller.window.get_primary_label().as_str(),
        "Repair game"
    );
}

fn pump(controller: &Controller) {
    i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(100));
    slint::platform::update_timers_and_animations();
    assert!(
        !controller.state.borrow().failure,
        "{}",
        controller.window.get_description()
    );
    std::thread::sleep(Duration::from_millis(100));
}

fn bridge(controller: &Controller, directory: &Path, command: &str) -> String {
    let id = uuid::Uuid::new_v4().simple().to_string();
    let deadline = Instant::now() + Duration::from_secs(15);
    let path = directory.join("command.txt");
    let request = format!("{id}\n{command}\n");
    loop {
        match files::atomic_write(&path, request.as_bytes()) {
            Ok(()) => break,
            // Windows can deny the rename while the game reads the previous command.
            Err(error)
                if Instant::now() < deadline
                    && error
                        .downcast_ref::<std::io::Error>()
                        .is_some_and(|e| matches!(e.raw_os_error(), Some(5 | 32 | 33))) =>
            {
                pump(controller);
            }
            Err(error) => panic!("Could not send {command}: {error:#}"),
        }
    }
    while Instant::now() < deadline {
        pump(controller);
        if let Ok(text) = fs::read_to_string(directory.join("response.txt")) {
            let mut lines = text.lines();
            if lines.next() == Some(&id) && text.ends_with('\n') {
                return lines.next().unwrap_or("").to_owned();
            }
        }
    }
    panic!("Game did not answer {command}");
}

#[test]
#[ignore = "requires an isolated installed game/GPU fixture in LOLLIPOP_SHADER_INSTALL_TEST"]
fn real_launcher_prepares_and_plays() {
    let destination = PathBuf::from(std::env::var_os("LOLLIPOP_SHADER_INSTALL_TEST").unwrap());
    assert_eq!(
        fs::read_to_string(destination.join(".shader-install-test")).unwrap(),
        "Lollipop shader preparation fixture v1"
    );
    assert!(game::ready(&destination));
    let marker = destination.join("out/launcher/install.id");
    files::atomic_write(&marker, game::IDENTITY.as_bytes()).unwrap();
    let executable = std::env::current_exe().unwrap();
    let location = destination.join("out/launcher/route-test-location.txt");
    files::save_location(&location, &destination).unwrap();
    init_ui();
    let controller = create(executable.clone(), Some(location), false).unwrap();
    assert!(controller.window.get_ready());
    let profile: serde_json::Value =
        serde_json::from_str(include_str!("../../../../recomplauncher.json")).unwrap();
    let request = |mode: &str| {
        let arguments = profile[mode]["args"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| {
                s.as_str()
                    .unwrap()
                    .replace("{data}", &destination.to_string_lossy())
                    .replace("{input:game}", &destination.join("game").to_string_lossy())
            })
            .collect::<Vec<_>>();
        crate::cli::Request::parse(&arguments, None)
            .unwrap()
            .unwrap()
    };
    if platform::managed() {
        assert_eq!(platform::data_directory().unwrap(), destination);
        let identity = files::hash(
            format!(
                "{}:{}:{}",
                files::hash(packages::KIT),
                packages::SDK_COMMIT,
                std::env::consts::OS
            )
            .as_bytes(),
        );
        files::atomic_write(
            &destination.join("out/launcher/recomplauncher-build.txt"),
            identity.as_bytes(),
        )
        .unwrap();
        let mut prepare = request("prepare");
        prepare.game = None;
        crate::cli::run(&prepare, &executable).unwrap();
        assert!(!destination.join("cache/source").exists());
    } else {
        controller.window.invoke_action("shaders".into());
        assert!(controller.window.get_busy());
        let deadline = Instant::now() + Duration::from_secs(600);
        while controller.window.get_busy() {
            pump(&controller);
            assert!(Instant::now() < deadline, "Shader preparation timed out");
        }
        assert!(
            controller
                .window
                .get_description()
                .contains("Shader preparation complete")
        );
    }
    assert!(
        fs::read_to_string(destination.join("cache/shader-precompile-progress.txt"))
            .unwrap()
            .trim_end()
            .ends_with(" 0 Complete")
    );
    let build = platform::build_directory(&destination);
    let control = destination.join(format!("out/route-control-{}", uuid::Uuid::new_v4()));
    fs::write(
        build.join("lollipop.toml"),
        format!(
            "[lollipop]\ntest_directory = \"{}\"\nwindow_hidden = true\n[apu]\nmute = true\n",
            control.to_string_lossy().replace('\\', "/")
        ),
    )
    .unwrap();
    let player = if platform::managed() {
        let request = request("start");
        Some(std::thread::spawn(move || {
            crate::cli::run(&request, &executable)
        }))
    } else {
        controller.window.invoke_action("primary".into());
        assert!(controller.window.get_busy());
        None
    };
    let deadline = Instant::now() + Duration::from_secs(600);
    while !fs::read_to_string(destination.join("logs/lollipop.log"))
        .is_ok_and(|s| s.contains("Frame output"))
        || !control.is_dir()
    {
        pump(&controller);
        assert!(Instant::now() < deadline, "Game did not render a frame");
    }
    assert!(bridge(&controller, &control, "capture").starts_with("ok "));
    assert!(fs::metadata(control.join("capture.bmp")).unwrap().len() > 100_000);
    assert_eq!(bridge(&controller, &control, "quit"), "ok quit");
    if let Some(player) = player {
        player.join().unwrap().unwrap();
    } else {
        let deadline = Instant::now() + Duration::from_secs(30);
        while controller.window.get_busy() {
            pump(&controller);
            assert!(Instant::now() < deadline, "Game did not exit");
        }
        assert!(controller.window.get_ready());
    }
}

#[test]
#[ignore = "requires bundled payloads, a supported ISO, internet and a GPU; builds the complete game"]
fn full_fresh_iso_installation_downloads_builds_and_plays() {
    #[cfg(windows)]
    assert_eq!(
        std::env::var("LOLLIPOP_IGNORE_INSTALLED_TOOLS").unwrap(),
        "1"
    );
    let iso = PathBuf::from(std::env::var_os("LOLLIPOP_TEST_ISO").expect("Set LOLLIPOP_TEST_ISO"));
    let root = PathBuf::from(
        std::env::var_os("LOLLIPOP_TEST_INSTALL_ROOT").expect("Set LOLLIPOP_TEST_INSTALL_ROOT"),
    );
    let executable = PathBuf::from(
        std::env::var_os("LOLLIPOP_TEST_LAUNCHER")
            .expect("Set LOLLIPOP_TEST_LAUNCHER to the packaged launcher"),
    );
    assert!(iso.is_file() && executable.is_file());
    assert!(
        !root.exists(),
        "Use a new test folder; existing files must be preserved"
    );
    fs::create_dir_all(&root).unwrap();
    assert!(!root.join("out").exists() && !root.join("game").exists());
    init_ui();
    let destination = root.join("installation [clean]");
    let controller = create(
        executable.clone(),
        Some(root.join("launcher-data/game-location.txt")),
        false,
    )
    .unwrap();
    {
        let mut state = controller.state.borrow_mut();
        state.destination = Some(destination.clone());
        state.source = Some(iso);
        refresh_home(&controller.window, &mut state);
    }
    controller.window.set_desktop_shortcut(false);
    controller.window.set_page(1);
    controller.window.invoke_action("primary".into());
    assert!(controller.window.get_busy());
    let deadline = Instant::now() + Duration::from_secs(2 * 60 * 60);
    let mut last = Instant::now();
    while controller.window.get_busy() {
        pump(&controller);
        assert!(
            Instant::now() < deadline,
            "Fresh installation timed out; inspect its setup log"
        );
        if last.elapsed() >= Duration::from_secs(5) {
            eprintln!(
                "{} / {}",
                controller.window.get_elapsed(),
                controller.window.get_detail()
            );
            last = Instant::now();
        }
    }
    assert!(controller.window.get_ready() && game::ready(&destination));
    assert_eq!(
        files::hash_file(&destination.join(platform::LAUNCHER_NAME)).unwrap(),
        files::hash_file(&executable).unwrap()
    );
    fs::copy(
        destination.join("out/launcher/latest.log"),
        root.join("install.log"),
    )
    .unwrap();
    #[cfg(windows)]
    {
        let cache = fs::read_to_string(destination.join("out/build/win/CMakeCache.txt")).unwrap();
        let normalized = destination
            .to_string_lossy()
            .replace('\\', "/")
            .to_ascii_lowercase();
        for key in [
            "CMAKE_CXX_COMPILER:",
            "CMAKE_AR:",
            "CMAKE_LINKER:",
            "CMAKE_MAKE_PROGRAM:",
            "CMAKE_RC_COMPILER:",
            "CMAKE_MT:",
        ] {
            let line = cache.lines().find(|line| line.starts_with(key)).unwrap();
            assert!(
                line.replace('\\', "/")
                    .to_ascii_lowercase()
                    .contains(&normalized),
                "Used an installed tool: {line}"
            );
        }
        let packages = destination.join("out/tools/packages");
        let names: Vec<_> = fs::read_dir(packages)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        for package in [
            "Disc-",
            "LLVM-",
            "CMake-",
            "Ninja-",
            "MSVCHeaders-",
            "MSVCLibraries-",
            "WindowsSDKHeaders-",
            "WindowsSDKLibraries-",
        ] {
            assert!(
                names.iter().any(|name| name.starts_with(package)),
                "Missing provided package {package}"
            );
        }
    }
    #[cfg(target_os = "linux")]
    assert!(
        destination
            .join("out/build/linux-compile/CMakeCache.txt")
            .is_file()
    );
    let build = platform::build_directory(&destination);
    let control = root.join("game-control");
    let log = root.join("game.log");
    let path = |p: &Path| p.to_string_lossy().replace('\\', "/");
    fs::write(build.join("lollipop.toml"), format!(
        "[lollipop]\ntest_directory = \"{}\"\nwindow_hidden = true\n[log]\nfile_name = \"{}\"\n[apu]\nmute = true\n", path(&control), path(&log)
    )).unwrap();
    fs::create_dir_all(destination.join("user")).unwrap();
    fs::write(destination.join("user/pc-settings.toml"), "fullscreen = \"false\"\nwindow_width = \"1280\"\nwindow_height = \"720\"\nresolution_scale = \"1\"\nlollipop_fps = \"60\"\n").unwrap();
    controller.window.invoke_action("settings-reload".into());
    controller.window.invoke_action("primary".into());
    assert!(controller.window.get_busy());
    let deadline = Instant::now() + Duration::from_secs(15 * 60);
    while !control.is_dir() {
        pump(&controller);
        assert!(
            controller.window.get_busy(),
            "Play returned before the game started"
        );
        assert!(
            Instant::now() < deadline,
            "Game startup timed out; see {}",
            log.display()
        );
    }
    let deadline = Instant::now() + Duration::from_secs(180);
    loop {
        let state = bridge(&controller, &control, "game_settings_state");
        if state.starts_with("ok ready ") {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "Native game settings did not initialize: {state}"
        );
        assert!(bridge(&controller, &control, "input 16 0 0 0 0 100").starts_with("ok "));
    }
    assert_eq!(bridge(&controller, &control, "get lollipop_fps"), "ok 60");
    // Native settings become ready before the menu's opening animation finishes.
    let settled = Instant::now() + Duration::from_secs(3);
    while Instant::now() < settled {
        pump(&controller);
    }
    assert!(bridge(&controller, &control, "capture").starts_with("ok "));
    assert!(fs::metadata(control.join("capture.bmp")).unwrap().len() > 1280 * 720 * 3);
    assert_eq!(bridge(&controller, &control, "quit"), "ok quit");
    let deadline = Instant::now() + Duration::from_secs(30);
    while controller.window.get_busy() {
        pump(&controller);
        assert!(Instant::now() < deadline, "Game did not shut down cleanly");
    }
    assert!(controller.window.get_ready());
    fs::write(root.join("PASS.txt"), "Fresh ISO extraction, provided tools, full game build, launcher Play, native settings, rendered capture and clean exit passed.\n").unwrap();
    eprintln!("Fresh installation passed: {}", root.display());
}
