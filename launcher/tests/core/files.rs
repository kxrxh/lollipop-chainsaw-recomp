use super::temp_dir;
use lollipop_launcher::files;
use std::{
    fs,
    io::{Cursor, Write},
};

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
