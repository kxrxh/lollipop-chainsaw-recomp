use super::temp_dir;
use lollipop_launcher::files;
use std::{
    fs,
    io::{Cursor, Write},
    path::Path,
};

fn compiler_archive(path: &Path, link: &str) {
    let compressed = flate2::write::GzEncoder::new(
        fs::File::create(path).unwrap(),
        flate2::Compression::default(),
    );
    let mut archive = tar::Builder::new(compressed);
    let mut header = tar::Header::new_gnu();
    header.set_mode(0o755);
    header.set_size(8);
    header.set_cksum();
    archive
        .append_data(&mut header, "bin/clang.exe", &b"compiler"[..])
        .unwrap();
    header.set_entry_type(tar::EntryType::Link);
    header.set_size(0);
    archive
        .append_link(&mut header, "nested/bin/clang++.exe", link)
        .unwrap();
    archive.into_inner().unwrap().finish().unwrap();
}

#[test]
fn compiler_archive_links_when_supported_and_copies_otherwise() {
    let temp = temp_dir();
    let archive = temp.path().join("llvm.tar.gz");
    compiler_archive(&archive, "bin/clang.exe");
    let destination = temp.path().join("tools [with spaces]");
    fs::create_dir(&destination).unwrap();
    files::extract_tar_gz(&archive, &destination).unwrap();
    let copy = destination.join("nested/bin/clang++.exe");
    assert_eq!(fs::read(&copy).unwrap(), b"compiler");
    let supports_links = fs::hard_link(
        destination.join("bin/clang.exe"),
        destination.join("link-probe"),
    )
    .is_ok();
    fs::write(destination.join("bin/clang.exe"), b"changed").unwrap();
    assert_eq!(
        fs::read(copy).unwrap(),
        if supports_links {
            &b"changed"[..]
        } else {
            &b"compiler"[..]
        }
    );
}

#[test]
fn compiler_archive_rejects_unsafe_or_missing_hard_link_targets() {
    for link in ["../outside", "C:/outside", "/outside", "missing", "bin"] {
        let temp = temp_dir();
        let archive = temp.path().join("llvm.tar.gz");
        compiler_archive(&archive, link);
        fs::write(temp.path().join("outside"), b"untouched").unwrap();
        let destination = temp.path().join("tools");
        fs::create_dir(&destination).unwrap();
        assert!(
            files::extract_tar_gz(&archive, &destination).is_err(),
            "accepted {link}"
        );
        assert!(!destination.join("nested/bin/clang++.exe").exists());
        assert_eq!(fs::read(temp.path().join("outside")).unwrap(), b"untouched");
    }
}

#[test]
fn compiler_archive_hard_links_do_not_overwrite_existing_files() {
    let temp = temp_dir();
    let archive = temp.path().join("llvm.tar.gz");
    compiler_archive(&archive, "bin/clang.exe");
    let destination = temp.path().join("tools");
    fs::create_dir_all(destination.join("nested/bin")).unwrap();
    let existing = destination.join("nested/bin/clang++.exe");
    fs::write(&existing, b"untouched").unwrap();
    assert!(files::extract_tar_gz(&archive, &destination).is_err());
    assert_eq!(fs::read(existing).unwrap(), b"untouched");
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
    fs::create_dir_all(source.path().join("Engine/Config")).unwrap();
    fs::write(source.path().join("main.cpp"), "new").unwrap();
    fs::write(target.path().join("old.cpp"), "old").unwrap();
    files::sync_kit(source.path(), target.path()).unwrap();
    assert!(target.path().join("Engine/Config").is_dir());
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
fn source_sync_replaces_nested_binary_files_without_leaving_temporary_files() {
    let source = temp_dir();
    let target = temp_dir();
    let relative = Path::new("nested package [1]/data.bin");
    fs::create_dir_all(source.path().join(relative).parent().unwrap()).unwrap();
    fs::create_dir_all(target.path().join(relative).parent().unwrap()).unwrap();
    let payload: Vec<u8> = (0..4 * 1024 * 1024).map(|i| (i % 251) as u8).collect();
    fs::write(source.path().join(relative), &payload).unwrap();
    files::atomic_write(&target.path().join(relative), b"old content").unwrap();

    files::sync_kit(source.path(), target.path()).unwrap();

    assert_eq!(fs::read(target.path().join(relative)).unwrap(), payload);
    assert_eq!(
        fs::read_dir(target.path().join(relative).parent().unwrap())
            .unwrap()
            .count(),
        1
    );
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
