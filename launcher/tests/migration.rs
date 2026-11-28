use lollipop_launcher::{files, releases, settings::Settings};
use std::{
    fs,
    io::{Cursor, Write},
};

fn temp_dir() -> tempfile::TempDir {
    tempfile::tempdir_in(std::env::temp_dir().canonicalize().unwrap()).unwrap()
}

#[test]
fn settings_migrate_legacy_fps_and_preserve_unedited_controls() {
    let mut settings = Settings::parse(
        "# player profile\nlollipop_60fps = false\nmnk_sensitivity = 2.5\nfullscreen = true\n",
    )
    .unwrap();
    assert_eq!(
        settings.values.get("lollipop_fps").map(String::as_str),
        Some("30")
    );
    settings.values.insert("fullscreen".into(), "false".into());
    let text = settings.render().unwrap();
    assert!(text.contains("mnk_sensitivity = 2.5"));
    assert!(text.contains("fullscreen = \"false\""));
    assert!(!text.contains("lollipop_60fps"));
}

#[test]
fn malformed_and_duplicate_settings_are_rejected() {
    for text in [
        "lollipop_fps = 60\nlollipop_fps = 30",
        "fullscreen = perhaps",
        "garbage",
        "mnk_sensitivity = NaN",
    ] {
        assert!(Settings::parse(text).is_err(), "accepted {text}");
    }
}

#[test]
fn release_comparison_handles_prereleases_without_downgrades() {
    assert!(releases::is_newer("v1.2.3", "1.2.3-beta.1").unwrap());
    assert!(releases::is_newer("v1.3.0", "1.2.3").unwrap());
    assert!(!releases::is_newer("v1.2.2", "1.2.3").unwrap());
    assert!(releases::is_newer("v01.2.3", "1.2.3").is_err());
}

#[test]
fn zip_paths_cannot_escape_on_any_host_os() {
    for name in ["../escape", "..\\escape", "C:/escape", "/escape"] {
        let temp = temp_dir();
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        zip.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(b"payload").unwrap();
        let bytes = zip.finish().unwrap().into_inner();
        assert!(
            files::extract_zip(&bytes, temp.path()).is_err(),
            "accepted {name}"
        );
    }
}

#[test]
fn source_sync_keeps_unchanged_timestamps_and_removes_stale_sources() {
    let source = temp_dir();
    let target = temp_dir();
    fs::write(source.path().join("main.cpp"), "new").unwrap();
    fs::write(target.path().join("old.cpp"), "old").unwrap();
    files::sync_kit(source.path(), target.path()).unwrap();
    let before = fs::metadata(target.path().join("main.cpp"))
        .unwrap()
        .modified()
        .unwrap();
    files::sync_kit(source.path(), target.path()).unwrap();
    assert_eq!(
        fs::read_to_string(target.path().join("main.cpp")).unwrap(),
        "new"
    );
    assert_eq!(
        fs::metadata(target.path().join("main.cpp"))
            .unwrap()
            .modified()
            .unwrap(),
        before
    );
    assert!(!target.path().join("old.cpp").exists());
}

#[test]
#[cfg(not(windows))]
fn future_game_platforms_reject_windows_operations_before_mutating_data() {
    assert!(lollipop_launcher::platform::require_game_support().is_err());
}

#[test]
fn interrupted_repair_restores_ready_build_and_keeps_saves() {
    let temp = temp_dir();
    let state = temp.path().join("out/launcher");
    fs::create_dir_all(&state).unwrap();
    let id = "0123456789abcdef0123456789abcdef";
    fs::create_dir_all(state.join(id)).unwrap();
    fs::write(
        state
            .join(id)
            .join(lollipop_launcher::platform::executable("lollipop")),
        "old game",
    )
    .unwrap();
    fs::write(state.join("publish.pending"), format!("{id}\nready")).unwrap();
    fs::write(state.join("setup.pending"), "Updating").unwrap();
    fs::create_dir_all(temp.path().join("user")).unwrap();
    fs::write(temp.path().join("user/save"), "player save").unwrap();
    lollipop_launcher::game::recover(temp.path()).unwrap();
    assert_eq!(
        fs::read_to_string(
            lollipop_launcher::platform::build_directory(temp.path())
                .join(lollipop_launcher::platform::executable("lollipop"))
        )
        .unwrap(),
        "old game"
    );
    assert_eq!(
        fs::read_to_string(temp.path().join("user/save")).unwrap(),
        "player save"
    );
    assert!(!state.join("setup.pending").exists());
}

#[test]
fn invalid_recovery_record_cannot_select_arbitrary_directories() {
    let temp = temp_dir();
    fs::create_dir_all(temp.path().join("out/launcher")).unwrap();
    fs::write(
        temp.path().join("out/launcher/publish.pending"),
        "../../user\nready",
    )
    .unwrap();
    assert!(lollipop_launcher::game::recover(temp.path()).is_err());
}

#[test]
fn setup_refuses_existing_player_data_without_an_install_marker() {
    let temp = temp_dir();
    fs::create_dir(temp.path().join("user")).unwrap();
    assert!(lollipop_launcher::game::initialize(temp.path()).is_err());
}

#[test]
fn dlc_inspects_title_type_and_content_identity() {
    let mut header = vec![0; 0x971a];
    header[..4].copy_from_slice(b"LIVE");
    header[0x340..0x344].copy_from_slice(&0x971au32.to_be_bytes());
    header[0x344..0x348].copy_from_slice(&2u32.to_be_bytes());
    header[0x360..0x364].copy_from_slice(&0x565707d0u32.to_be_bytes());
    header[0x32c..0x340].fill(0x12);
    header[0x411..0x415].copy_from_slice(&[0, b'T', 0, b'A']);
    let pack = lollipop_launcher::dlc::inspect(&header, header.len() as u64).unwrap();
    assert_eq!(pack.id, "1212121212121212121212121212121212121212");
    assert_eq!(pack.name, "TA");
    header[0x360] = 0;
    assert!(lollipop_launcher::dlc::inspect(&header, header.len() as u64).is_err());
}

#[test]
fn settings_save_detects_external_edits_and_keeps_file() {
    let temp = temp_dir();
    fs::create_dir_all(temp.path().join("out/launcher")).unwrap();
    fs::write(
        temp.path().join("out/launcher/install.id"),
        lollipop_launcher::game::IDENTITY,
    )
    .unwrap();
    fs::create_dir_all(temp.path().join("game/AshGame")).unwrap();
    fs::create_dir_all(temp.path().join("game/Engine")).unwrap();
    fs::write(temp.path().join("game/default.xex"), "test").unwrap();
    fs::create_dir_all(temp.path().join("user")).unwrap();
    let path = temp.path().join("user/pc-settings.toml");
    fs::write(&path, "fullscreen = true\n").unwrap();
    let settings = Settings::load(temp.path()).unwrap();
    fs::write(&path, "fullscreen = false\n").unwrap();
    let error = settings
        .save(temp.path(), &std::env::current_exe().unwrap())
        .unwrap_err();
    assert!(error.to_string().contains("changed outside"), "{error}");
    assert_eq!(fs::read_to_string(path).unwrap(), "fullscreen = false\n");
}

#[test]
fn release_assets_require_exact_github_url_size_and_digest() {
    let mut release = lollipop_launcher::releases::Release {
        tag: "v0.2.16".into(),
        assets: vec![lollipop_launcher::releases::Asset {
            name: "Lollipop-Chainsaw-Launcher.exe".into(),
            url: "https://evil.invalid/launcher.exe".into(),
            digest: Some(format!("sha256:{}", "a".repeat(64))),
            size: 100,
        }],
        ..Default::default()
    };
    assert!(lollipop_launcher::releases::launcher_asset(&release).is_err());
    release.assets[0].url = "https://github.com/kxrxh/lollipop-chainsaw-recomp/releases/download/v0.2.16/Lollipop-Chainsaw-Launcher.exe".into();
    assert!(lollipop_launcher::releases::launcher_asset(&release).is_ok());
    release.assets[0].digest = None;
    assert!(lollipop_launcher::releases::launcher_asset(&release).is_err());
}

#[test]
fn updater_rejects_self_waiting_and_relative_destinations() {
    let mut args = vec![
        "--finish-launcher-update".into(),
        "launcher.exe".into(),
        "12345".into(),
        "/source.exe".into(),
        "a".repeat(64),
    ];
    assert!(lollipop_launcher::updater::validate_request(&args).is_err());
    args[1] = std::env::temp_dir()
        .join("launcher.exe")
        .to_string_lossy()
        .into_owned();
    args[2] = std::process::id().to_string();
    assert!(lollipop_launcher::updater::validate_request(&args).is_err());
}

#[test]
fn incomplete_publish_keeps_the_previous_build_and_saves() {
    let temp = temp_dir();
    let active = lollipop_launcher::platform::build_directory(temp.path());
    fs::create_dir_all(&active).unwrap();
    fs::write(
        active.join(lollipop_launcher::platform::executable("lollipop")),
        "old",
    )
    .unwrap();
    let stage = lollipop_launcher::game::stage(temp.path());
    fs::create_dir_all(&stage).unwrap();
    fs::write(
        stage.join(lollipop_launcher::platform::executable("lollipop")),
        "new",
    )
    .unwrap();
    assert!(lollipop_launcher::game::publish(temp.path(), true).is_err());
    assert_eq!(
        fs::read_to_string(active.join(lollipop_launcher::platform::executable("lollipop")))
            .unwrap(),
        "old"
    );
    assert!(!temp.path().join("out/launcher/publish.pending").exists());
}

#[test]
fn successful_publish_preserves_bindings_and_player_saves() {
    let temp = temp_dir();
    let active = lollipop_launcher::platform::build_directory(temp.path());
    fs::create_dir_all(&active).unwrap();
    fs::write(active.join("bindings.toml"), "player bindings").unwrap();
    fs::write(
        active.join(lollipop_launcher::platform::executable("lollipop")),
        "old",
    )
    .unwrap();
    fs::create_dir_all(temp.path().join("user")).unwrap();
    fs::write(temp.path().join("user/save"), "save").unwrap();
    let stage = lollipop_launcher::game::stage(temp.path());
    fs::create_dir_all(&stage).unwrap();
    fs::write(
        stage.join(lollipop_launcher::platform::executable("lollipop")),
        "new",
    )
    .unwrap();
    for name in lollipop_launcher::packages::RUNTIME {
        fs::write(stage.join(name), "runtime fixture").unwrap();
    }
    lollipop_launcher::game::publish(temp.path(), true).unwrap();
    assert_eq!(
        fs::read_to_string(active.join("bindings.toml")).unwrap(),
        "player bindings"
    );
    assert_eq!(
        fs::read_to_string(active.join(lollipop_launcher::platform::executable("lollipop")))
            .unwrap(),
        "new"
    );
    assert_eq!(
        fs::read_to_string(temp.path().join("user/save")).unwrap(),
        "save"
    );
    assert!(!temp.path().join("out/launcher/publish.pending").exists());
}

#[test]
fn source_manifest_and_cmake_refresh_support_spaces_and_brackets() {
    let temp = temp_dir();
    let source = temp.path().join("source [one]");
    let old = temp.path().join("old [two]");
    fs::write(
        temp.path().join("CMakeCache.txt"),
        format!("CMAKE_HOME_DIRECTORY:INTERNAL={}\n", old.display()),
    )
    .unwrap();
    assert!(
        lollipop_launcher::game::configure_options(&source, temp.path())
            .iter()
            .any(|s| s == "--fresh")
    );
    let rendered = lollipop_launcher::game::manifest(
        "game_root = \"old\"\nfile_path = \"old\"\nout_directory_path = \"old\"\n",
        &source,
        &temp.path().join("generated [three]"),
    )
    .unwrap();
    assert!(rendered.contains("source [one]/default.xex"));
    assert!(!rendered.contains("\"old\""));
}

#[test]
fn native_release_notes_keep_headings_links_and_inert_html() {
    let blocks = lollipop_launcher::notes::blocks(
        "# Changes\n\n- Fixed **settings**.\n- [Guide](docs/BUILDING.md)\n\n<script>alert(1)</script>\n",
    );
    assert_eq!(blocks[0].size, 25);
    assert!(blocks.iter().all(|b| !b.markdown.contains("<script>")));
    assert!(
        blocks
            .iter()
            .any(|b| b.markdown.contains("docs/BUILDING.md"))
    );
    assert!(lollipop_launcher::notes::link_target("javascript:alert(1)").is_none());
    assert_eq!(
        lollipop_launcher::notes::link_target("docs/BUILDING.md").unwrap(),
        "https://github.com/kxrxh/lollipop-chainsaw-recomp/blob/main/docs/BUILDING.md"
    );
}

#[test]
#[cfg(unix)]
fn tool_output_handles_non_utf8_and_preserves_argument_boundaries() {
    let temp = temp_dir();
    let tools =
        lollipop_launcher::tools::Tools::new(std::sync::Arc::new(|_| {}), &temp.path().join("log"))
            .unwrap();
    let output = tools
        .run(
            std::path::Path::new("/bin/sh"),
            temp.path(),
            &[
                "-c".into(),
                "printf '\\377\\n'; printf '%s' \"$1\"".into(),
                "test".into(),
                "a path [with spaces] and 'quotes'".into(),
            ],
            "Checking process output",
        )
        .unwrap();
    assert!(output.contains("a path [with spaces] and 'quotes'"));
}

#[test]
#[cfg(unix)]
fn cached_tool_links_are_rejected_before_execution_or_download() {
    use std::os::unix::fs::symlink;
    let temp = temp_dir();
    let cache = temp.path().join("cache");
    let outside = temp.path().join("outside");
    fs::create_dir_all(&cache).unwrap();
    fs::create_dir_all(&outside).unwrap();
    fs::write(outside.join("tool.exe"), "outside executable").unwrap();
    let hash = lollipop_launcher::files::hash(b"verified payload");
    symlink(&outside, cache.join(format!("Tool-{}", &hash[..12]))).unwrap();
    let tools =
        lollipop_launcher::tools::Tools::new(std::sync::Arc::new(|_| {}), &temp.path().join("log"))
            .unwrap();
    assert!(
        tools
            .get_package(
                "Tool",
                "https://example.invalid/tool.exe",
                &hash,
                "tool.exe",
                &cache,
                Some(b"verified payload")
            )
            .is_err()
    );
}

#[test]
fn resumable_download_checks_range_and_keeps_verified_bytes() {
    use std::{
        io::{BufRead, BufReader},
        net::TcpListener,
    };
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(std::time::Duration::from_secs(5)))
            .unwrap();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut headers = String::new();
        loop {
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            if line == "\r\n" {
                break;
            }
            headers.push_str(&line);
        }
        assert!(headers.to_ascii_lowercase().contains("range: bytes=4-"));
        stream.write_all(b"HTTP/1.1 206 Partial Content\r\nContent-Length: 4\r\nContent-Range: bytes 4-7/8\r\nConnection: close\r\n\r\nefgh").unwrap();
    });
    let temp = temp_dir();
    let file = temp.path().join("download");
    fs::write(&file, "abcd").unwrap();
    let tools =
        lollipop_launcher::tools::Tools::new(std::sync::Arc::new(|_| {}), &temp.path().join("log"))
            .unwrap();
    tools
        .download(&format!("http://{address}/asset"), &file, "fixture")
        .unwrap();
    server.join().unwrap();
    assert_eq!(fs::read_to_string(file).unwrap(), "abcdefgh");
}

#[test]
fn bundled_source_kit_excludes_disc_and_generated_code() {
    let temp = temp_dir();
    let kit = lollipop_launcher::packages::extract_kit(temp.path()).unwrap();
    assert!(kit.join("CMakeLists.txt").is_file());
    assert!(kit.join("patches/rexglue-game.patch").is_file());
    assert!(!kit.join("game").exists());
    assert!(!kit.join("out/generated").exists());
    let second = lollipop_launcher::packages::extract_kit(temp.path()).unwrap();
    assert_eq!(kit, second);
}

#[test]
#[ignore = "requires LOLLIPOP_SETTINGS_TEST pointing to the native C++ settings loader"]
fn native_loader_accepts_the_launcher_profile_when_available() {
    let loader = std::env::var_os("LOLLIPOP_SETTINGS_TEST")
        .expect("Set LOLLIPOP_SETTINGS_TEST to the native settings loader");
    let temp = temp_dir();
    let mut profile=Settings::parse("# Keep my settings\r\nlollipop_music_volume = \"6\"\r\nmnk_sensitivity = \"22.5\"\r\nlollipop_60fps = \"false\"\r\nlollipop_gpu_backend = \"vulkan\"\r\n").unwrap();
    for (key, value) in [
        ("window_size", "1920x1080"),
        ("fullscreen", "false"),
        ("vsync", "false"),
        ("present_letterbox", "false"),
        ("resolution_scale", "3"),
        ("swap_post_effect", "fxaa"),
        ("anisotropic_override", "4"),
        ("lollipop_fps", "90"),
        ("present_dither", "true"),
        ("lollipop_shadow_resolution", "512"),
        ("lollipop_film_grain", "false"),
        ("lollipop_vignette", "false"),
    ] {
        profile.values.insert(key.into(), value.into());
    }
    let path = temp.path().join("pc-settings.toml");
    fs::write(&path, profile.render().unwrap()).unwrap();
    assert!(
        std::process::Command::new(loader)
            .arg(path)
            .arg("--launcher-profile")
            .status()
            .unwrap()
            .success()
    );
}

#[test]
fn launcher_replacement_verifies_staged_bytes_before_touching_current_executable() {
    let temp = temp_dir();
    let current = temp.path().join("launcher.exe");
    let downloaded = temp.path().join("download.exe");
    fs::write(&current, "current launcher").unwrap();
    fs::write(&downloaded, "changed download").unwrap();
    let hash = lollipop_launcher::files::hash(b"verified launcher");
    assert!(lollipop_launcher::updater::replace_verified(&downloaded, &current, &hash).is_err());
    assert_eq!(fs::read_to_string(&current).unwrap(), "current launcher");
    fs::write(&downloaded, "verified launcher").unwrap();
    lollipop_launcher::updater::replace_verified(&downloaded, &current, &hash).unwrap();
    assert_eq!(fs::read_to_string(current).unwrap(), "verified launcher");
}

#[test]
fn archive_paths_reject_windows_aliases_on_every_host() {
    for name in [
        ".. /escape",
        "dir./file",
        "NUL",
        "folder/COM1.txt",
        "folder/trailing /file",
    ] {
        assert!(
            lollipop_launcher::files::safe_relative(name).is_err(),
            "accepted {name}"
        );
    }
}

#[test]
fn installation_lock_prevents_a_second_writer() {
    let temp = temp_dir();
    let first = lollipop_launcher::files::lock_installation(temp.path()).unwrap();
    assert!(lollipop_launcher::files::lock_installation(temp.path()).is_err());
    drop(first);
    assert!(lollipop_launcher::files::lock_installation(temp.path()).is_ok());
}

#[test]
fn dlc_scan_deduplicates_content_and_never_extracts_archive_paths() {
    let temp = temp_dir();
    let mut header = vec![0; 0x971a];
    header[..4].copy_from_slice(b"LIVE");
    header[0x32c..0x340].fill(0x13);
    header[0x340..0x344].copy_from_slice(&0x971au32.to_be_bytes());
    header[0x344..0x348].copy_from_slice(&2u32.to_be_bytes());
    header[0x360..0x364].copy_from_slice(&0x565707d0u32.to_be_bytes());
    let archive = temp.path().join("costumes.zip");
    let mut zip = zip::ZipWriter::new(fs::File::create(&archive).unwrap());
    for name in ["../../escape", "duplicate"] {
        zip.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(&header).unwrap();
    }
    zip.finish().unwrap();
    let import = lollipop_launcher::dlc::scan(&[archive], &temp.path().join("staging")).unwrap();
    assert_eq!(import.packs.len(), 1);
    assert_eq!(fs::read(&import.packs[0].file).unwrap(), header);
    assert!(!temp.path().join("escape").exists());
    let duplicate = temp.path().join("other");
    header[0x411..0x415].copy_from_slice(&[0, b'T', 0, b'A']);
    fs::write(&duplicate, &header).unwrap();
    assert!(
        lollipop_launcher::dlc::scan(
            &[import.packs[0].file.clone(), duplicate],
            &temp.path().join("second staging")
        )
        .is_err()
    );
}

#[test]
#[cfg(windows)]
fn windows_runtime_checks_use_file_versions_and_canonical_launcher_paths() {
    let root = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap());
    let kernel = root.join("System32/kernel32.dll");
    assert!(
        !lollipop_launcher::platform::canonical_path(&kernel)
            .unwrap()
            .to_string_lossy()
            .starts_with(r"\\?\")
    );
    assert!(lollipop_launcher::platform::binary_version(&kernel, false).unwrap()[0] > 0);
    assert!(lollipop_launcher::platform::same_path(
        &kernel,
        &kernel.canonicalize().unwrap()
    ));
    let temp = temp_dir();
    assert!(!lollipop_launcher::platform::runtime_available(temp.path()));
}

#[test]
#[cfg(windows)]
fn locked_windows_runtime_blocks_settings_and_game_replacement() {
    use std::os::windows::fs::OpenOptionsExt;
    let temp = temp_dir();
    let build = lollipop_launcher::platform::build_directory(temp.path());
    fs::create_dir_all(&build).unwrap();
    let dll = build.join("UPPER.DLL");
    fs::write(&dll, "runtime fixture").unwrap();
    let _locked = fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(dll)
        .unwrap();
    assert!(
        lollipop_launcher::platform::check_closed(temp.path(), &std::env::current_exe().unwrap())
            .is_err()
    );
}
