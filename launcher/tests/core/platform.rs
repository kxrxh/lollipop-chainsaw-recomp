#[cfg(windows)]
use super::temp_dir;
#[cfg(windows)]
use std::fs;

#[test]
fn game_support_matches_the_packaged_platforms() {
    assert_eq!(
        lollipop_launcher::platform::require_game_support().is_ok(),
        cfg!(all(
            target_arch = "x86_64",
            any(windows, target_os = "linux")
        ))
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
