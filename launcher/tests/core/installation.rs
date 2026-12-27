use super::temp_dir;
use lollipop_launcher::{game, packages, platform};
use std::{fs, path::Path};

fn playable_build(build: &Path) {
    fs::create_dir_all(build).unwrap();
    fs::write(build.join(platform::executable("lollipop")), "old game").unwrap();
    for name in packages::RUNTIME {
        fs::write(build.join(name), "runtime fixture").unwrap();
    }
    #[cfg(target_os = "linux")]
    fs::write(build.join("pipelines.txt"), "pipeline fixture").unwrap();
}

fn playable_installation(destination: &Path) {
    game::initialize(destination).unwrap();
    fs::create_dir_all(game::build_state(destination)).unwrap();
    for folder in ["game/Engine", "game/AshGame"] {
        fs::create_dir_all(destination.join(folder)).unwrap();
    }
    fs::write(destination.join("game/default.xex"), "disc fixture").unwrap();
    playable_build(&platform::build_directory(destination));
}

#[test]
fn cmake_recovers_unknown_compilers_without_refreshing_valid_builds() {
    let temp = temp_dir();
    let build = temp.path().join("build [one]");
    let metadata = build.join("CMakeFiles/3.31.8/CMakeCXXCompiler.cmake");
    fs::create_dir_all(metadata.parent().unwrap()).unwrap();
    let source = temp.path().join("source [two]");
    let compiler = temp.path().join("LLVM [three]/bin/clang++.exe");
    fs::write(
        build.join("CMakeCache.txt"),
        format!(
            "CMAKE_HOME_DIRECTORY:INTERNAL={}\nCMAKE_CXX_COMPILER:STRING={}\n",
            source.display(),
            compiler.display()
        ),
    )
    .unwrap();
    for id in ["", "Clang"] {
        fs::write(&metadata, format!("set(CMAKE_CXX_COMPILER_ID \"{id}\")\n")).unwrap();
        let args = lollipop_launcher::game::configure_options(&source, &build, &compiler);
        assert_eq!(
            args.iter().filter(|arg| *arg == "--fresh").count(),
            usize::from(id.is_empty())
        );
    }
}

#[test]
fn interrupted_repair_restores_ready_build_and_keeps_saves() {
    let temp = temp_dir();
    let state = lollipop_launcher::game::build_state(temp.path());
    fs::create_dir_all(&state).unwrap();
    let id = "0123456789abcdef0123456789abcdef";
    playable_build(&state.join(id));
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
#[cfg(all(any(windows, target_os = "linux"), target_arch = "x86_64"))]
fn incomplete_update_is_set_aside_before_restoring_a_working_backup() {
    let temp = temp_dir();
    let root = temp.path();
    playable_installation(root);
    let state = game::build_state(root);
    let active = platform::build_directory(root);
    let id = "0123456789abcdef0123456789abcdef";
    playable_build(&state.join(id));
    fs::remove_file(active.join(packages::RUNTIME[0])).unwrap();
    fs::write(active.join("bindings.toml"), "custom bindings").unwrap();
    fs::write(state.join("publish.pending"), format!("{id}\nready")).unwrap();
    fs::write(state.join("setup.pending"), "Updating").unwrap();

    // Neither copy may be discarded when both are incomplete.
    let runtime = state.join(id).join(packages::RUNTIME[0]);
    fs::remove_file(&runtime).unwrap();
    assert!(game::recover(root).is_err());
    assert!(state.join("publish.pending").exists());
    assert!(active.join("bindings.toml").exists());
    fs::write(runtime, "restored runtime").unwrap();

    game::recover(root).unwrap();
    game::recover(root).unwrap();
    assert!(game::ready(root));
    assert!(!state.join("publish.pending").exists());
    assert_eq!(
        fs::read_to_string(state.join(format!("incomplete-{id}/bindings.toml"))).unwrap(),
        "custom bindings"
    );
}

#[test]
#[cfg(all(any(windows, target_os = "linux"), target_arch = "x86_64"))]
fn early_play_and_shader_preparation_leave_an_empty_folder_installable() {
    let temp = temp_dir();
    let root = temp.path();
    for action in [game::Action::Play, game::Action::Shaders] {
        let error = game::run(
            root,
            root,
            &root.join("launcher"),
            None,
            action,
            std::sync::Arc::new(|_| {}),
        )
        .unwrap_err();
        assert!(error.to_string().contains("Run setup first"));
        assert!(!root.join("out").exists());
    }
    game::initialize(root).unwrap();
}

#[test]
#[cfg(all(any(windows, target_os = "linux"), target_arch = "x86_64"))]
fn interrupted_staging_preserves_only_a_previously_playable_build() {
    let temp = temp_dir();
    let root = temp.path();
    playable_installation(root);
    let pending = game::build_state(root).join("setup.pending");
    for during_build in [false, true] {
        if during_build {
            fs::create_dir_all(game::stage(root)).unwrap();
        }
        fs::write(&pending, "Updating").unwrap();
        assert!(!game::ready(root));
        game::recover(root).unwrap();
        assert!(game::ready(root));
    }
    #[cfg(not(feature = "main-source"))]
    for source in [None, Some(root.join("ejected/disc.iso"))] {
        // The UI can still remember an ISO from removable media. Repair must
        // recover the existing build before the missing source kit stops it.
        fs::write(&pending, "Updating").unwrap();
        let result = game::run(
            &root.join("missing source kit"),
            root,
            &root.join("launcher"),
            source.as_deref(),
            game::Action::Repair,
            std::sync::Arc::new(|_| {}),
        );
        assert!(result.is_err());
        assert!(game::ready(root));
    }
    fs::write(&pending, "Installing").unwrap();
    game::recover(root).unwrap();
    assert!(!game::ready(root));
    fs::write(&pending, "Updating").unwrap();
    fs::remove_file(platform::build_directory(root).join(packages::RUNTIME[0])).unwrap();
    game::recover(root).unwrap();
    assert!(pending.is_file());
    assert!(game::can_update(root));
}

#[test]
#[cfg(all(any(windows, target_os = "linux"), target_arch = "x86_64"))]
fn play_requires_runtime_files_but_not_optional_helpers() {
    let temp = temp_dir();
    let root = temp.path();
    playable_installation(root);
    let build = platform::build_directory(root);
    assert!(game::ready(root));
    for name in packages::RUNTIME {
        fs::remove_file(build.join(name)).unwrap();
        assert!(!game::ready(root), "missing {name}");
        assert!(game::can_update(root));
        fs::write(build.join(name), "runtime").unwrap();
    }
    #[cfg(target_os = "linux")]
    {
        fs::remove_file(build.join("pipelines.txt")).unwrap();
        assert!(!game::ready(root));
    }
}

#[test]
#[cfg(windows)]
fn locked_marker_keeps_publish_journal_for_retry() {
    use std::os::windows::fs::OpenOptionsExt;
    let temp = temp_dir();
    let root = temp.path();
    playable_installation(root);
    let state = game::build_state(root);
    let marker = state.join("setup.pending");
    let journal = state.join("publish.pending");
    fs::write(&marker, "Updating").unwrap();
    fs::write(&journal, "0123456789abcdef0123456789abcdef\nready").unwrap();
    let lock = fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(&marker)
        .unwrap();
    assert!(game::recover(root).is_err());
    assert!(journal.is_file());
    drop(lock);
    game::recover(root).unwrap();
    assert!(!journal.exists() && !marker.exists());
    assert!(game::ready(root));
}

#[test]
#[cfg(target_os = "linux")]
fn repair_from_an_older_launcher_preserves_the_installed_linux_launcher() {
    let temp = temp_dir();
    let root = temp.path();
    playable_installation(root);
    let external = root.join("external-launcher");
    let installed = root.join(platform::LAUNCHER_NAME);
    fs::write(&external, "older launcher").unwrap();
    game::install_launcher(&external, root).unwrap();
    assert_eq!(fs::read_to_string(&installed).unwrap(), "older launcher");

    fs::write(&installed, "newer launcher").unwrap();
    game::install_launcher(&external, root).unwrap();
    assert_eq!(fs::read_to_string(installed).unwrap(), "newer launcher");
}

#[test]
fn publish_rejects_an_older_game_without_replacing_the_installation() {
    for (installed, candidate, allowed) in [
        ("v2.0.0", "1.9.9", false),
        ("2.0.0", "2.0.0-dev", false),
        ("2.0.0", "2.0.0", true),
        ("2.0.0", "2.0.1", true),
        ("unknown", "2.0.1", true),
        ("", "9.8.7-dev", true),
    ] {
        let temp = temp_dir();
        let root = temp.path();
        playable_installation(root);
        let active = platform::build_directory(root);
        let stage = game::stage(root);
        playable_build(&stage);
        fs::write(
            stage.join(platform::executable("lollipop_dlc_tool")),
            "helper",
        )
        .unwrap();
        if !installed.is_empty() {
            fs::write(active.join("recomp-version.txt"), installed).unwrap();
        }
        fs::write(stage.join("recomp-version.txt"), candidate).unwrap();
        let result = game::publish(root, true);
        assert_eq!(
            result.is_ok(),
            allowed,
            "{installed} -> {candidate}: {result:?}"
        );
        assert_eq!(
            fs::read_to_string(active.join("recomp-version.txt")).unwrap(),
            if allowed { candidate } else { installed },
        );
        assert!(!game::build_state(root).join("publish.pending").exists());
    }
}

#[test]
fn invalid_recovery_record_cannot_select_arbitrary_directories() {
    let temp = temp_dir();
    fs::create_dir_all(lollipop_launcher::game::build_state(temp.path())).unwrap();
    fs::write(
        lollipop_launcher::game::build_state(temp.path()).join("publish.pending"),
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
    fs::write(temp.path().join("user/pc-settings.toml"), "").unwrap();
    assert!(lollipop_launcher::game::initialize(temp.path()).is_err());
}

#[test]
fn incomplete_publish_keeps_the_previous_build() {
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
    assert!(
        !lollipop_launcher::game::build_state(temp.path())
            .join("publish.pending")
            .exists()
    );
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
        lollipop_launcher::game::configure_options(&source, temp.path(), &source.join("clang++"))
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
fn compiler_migration_refreshes_cmake_without_losing_game_paths() {
    let temp = temp_dir();
    let source = temp.path().join("source [one]");
    let compiler = temp.path().join("LLVM [new]/bin/clang++.exe");
    for kind in ["FILEPATH", "STRING"] {
        for changed in [false, true] {
            let cached = if changed {
                temp.path().join("LLVM [old]/bin/clang++.exe")
            } else {
                compiler.clone()
            };
            fs::write(
                temp.path().join("CMakeCache.txt"),
                format!(
                    "CMAKE_HOME_DIRECTORY:INTERNAL={}\nCMAKE_CXX_COMPILER:{kind}={}\n",
                    source.display(),
                    cached.display()
                ),
            )
            .unwrap();
            assert_eq!(
                lollipop_launcher::game::configure_options(&source, temp.path(), &compiler)
                    .iter()
                    .any(|arg| arg == "--fresh"),
                changed
            );
        }
    }
}
