use super::temp_dir;
use std::fs;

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
    assert!(
        !lollipop_launcher::game::build_state(temp.path())
            .join("publish.pending")
            .exists()
    );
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
    for name in ["lollipop_shader_tool", "lollipop_dlc_tool"] {
        fs::write(
            stage.join(lollipop_launcher::platform::executable(name)),
            "helper fixture",
        )
        .unwrap();
    }
    #[cfg(target_os = "linux")]
    fs::write(stage.join("pipelines.txt"), "pipeline fixture").unwrap();
    fs::write(stage.join("recomp-version.txt"), "9.8.7-dev").unwrap();
    fs::create_dir_all(lollipop_launcher::game::build_state(temp.path())).unwrap();
    fs::write(
        lollipop_launcher::game::build_state(temp.path()).join("setup.pending"),
        "Updating",
    )
    .unwrap();
    lollipop_launcher::game::publish(temp.path(), true).unwrap();
    assert_eq!(
        fs::read_to_string(active.join("recomp-version.txt")).unwrap(),
        "9.8.7-dev"
    );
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
    assert!(
        !lollipop_launcher::game::build_state(temp.path())
            .join("publish.pending")
            .exists()
    );
    assert!(
        !lollipop_launcher::game::build_state(temp.path())
            .join("setup.pending")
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
