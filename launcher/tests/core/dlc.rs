use super::temp_dir;
use std::{fs, io::Write};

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
