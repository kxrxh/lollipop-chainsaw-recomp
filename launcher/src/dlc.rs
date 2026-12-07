use crate::{files, platform, tools::Tools};
use anyhow::{Context, Result, bail, ensure};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

pub const TITLE_PATH: &str = "user/0000000000000000/565707D0";
const HEADER_SIZE: usize = 0x971a;
const MAX_PACKAGE: u64 = 64 * 1024 * 1024;
const MAX_IMPORT: u64 = 256 * 1024 * 1024;
#[derive(Clone, Debug, Default)]
pub struct Pack {
    pub id: String,
    pub name: String,
    pub source: String,
    pub file: PathBuf,
    pub size: u64,
}
pub struct Import {
    pub packs: Vec<Pack>,
    stage: tempfile::TempDir,
}
fn be(bytes: &[u8], offset: usize) -> u32 {
    u32::from_be_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    ])
}
fn name(bytes: &[u8]) -> String {
    let units: Vec<_> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|p| u16::from_be_bytes([p[0], p[1]]))
        .take_while(|c| *c != 0)
        .collect();
    let value = String::from_utf16_lossy(&units).trim().to_owned();
    if value.is_empty() {
        "Costume DLC".into()
    } else {
        value
    }
}
pub fn inspect(bytes: &[u8], length: u64) -> Result<Pack> {
    ensure!(bytes.len() >= HEADER_SIZE, "The DLC package is truncated.");
    ensure!(
        [b"CON ".as_slice(), b"LIVE".as_slice(), b"PIRS".as_slice()].contains(&&bytes[..4])
            && be(bytes, 0x360) == 0x565707d0
            && be(bytes, 0x344) == 2
            && be(bytes, 0x3a9) == 0
            && be(bytes, 0x340) >= HEADER_SIZE as u32
            && be(bytes, 0x340) as u64 <= length
            && length <= MAX_PACKAGE,
        "Choose Xbox 360 costume DLC for Lollipop Chainsaw (565707D0)."
    );
    let id: String = bytes[0x32c..0x340]
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect();
    ensure!(
        bytes[0x32c..0x340].iter().any(|b| *b != 0),
        "The DLC package has no content ID."
    );
    Ok(Pack {
        id,
        name: name(&bytes[0x411..0x511]),
        size: length,
        ..Pack::default()
    })
}
fn is_id(id: &str) -> bool {
    (40..=42).contains(&id.len()) && id.bytes().all(|c| c.is_ascii_hexdigit())
}
pub fn package_path(destination: &Path, id: &str) -> PathBuf {
    destination.join(TITLE_PATH).join("00000002").join(id)
}
fn header_path(destination: &Path, id: &str) -> PathBuf {
    destination
        .join(TITLE_PATH)
        .join("Headers/00000002")
        .join(format!("{id}.header"))
}
pub fn installed(destination: &Path, id: &str) -> bool {
    is_id(id) && package_path(destination, id).is_dir() && header_path(destination, id).is_file()
}

pub fn scan(sources: &[PathBuf], staging_root: &Path) -> Result<Import> {
    files::no_links(staging_root)?;
    fs::create_dir_all(staging_root)?;
    let stage = tempfile::tempdir_in(staging_root)?;
    let mut packs = BTreeMap::<String, Pack>::new();
    let mut count = 0;
    let mut total = 0u64;
    let mut read_package = |input: &mut dyn Read, size: u64, source: &Path| -> Result<()> {
        count += 1;
        total = total
            .checked_add(size)
            .context("The DLC selection is too large.")?;
        ensure!(
            count <= 4096 && size <= MAX_PACKAGE && total <= MAX_IMPORT,
            "This selection is too large. Choose only your costume DLC packages."
        );
        let mut magic = [0; 4];
        if input.read_exact(&mut magic).is_err() || ![b"CON ", b"LIVE", b"PIRS"].contains(&&magic) {
            return Ok(());
        }
        let file = stage.path().join(uuid::Uuid::new_v4().simple().to_string());
        let mut output = fs::File::create(&file)?;
        output.write_all(&magic)?;
        let copied = io::copy(&mut input.take(MAX_PACKAGE + 1), &mut output)? + 4;
        ensure!(
            copied == size && copied <= MAX_PACKAGE,
            "The DLC package is truncated or exceeds its declared size."
        );
        drop(output);
        let mut header = vec![0; HEADER_SIZE];
        fs::File::open(&file)?.read_exact(&mut header)?;
        let mut pack = inspect(&header, size)?;
        pack.file = file;
        pack.source = source
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        if let Some(previous) = packs.get(&pack.id) {
            ensure!(
                files::hash_file(&previous.file)? == files::hash_file(&pack.file)?,
                "Two different packages have the same content ID."
            );
        } else {
            packs.insert(pack.id.clone(), pack);
        }
        Ok(())
    };
    for source in sources {
        files::no_links(source)?;
        let mut paths = Vec::new();
        if source.is_dir() {
            for entry in walkdir::WalkDir::new(source)
                .max_depth(16)
                .follow_links(false)
            {
                let entry = entry?;
                if entry.file_type().is_file() {
                    paths.push(entry.path().to_owned());
                }
            }
        } else {
            paths.push(source.clone());
        }
        for path in paths {
            if path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("zip"))
            {
                let mut archive = zip::ZipArchive::new(fs::File::open(&path)?)?;
                ensure!(archive.len() <= 4096, "The ZIP contains too many files.");
                for i in 0..archive.len() {
                    let mut entry = archive.by_index(i)?;
                    if !entry.is_dir() {
                        let size = entry.size();
                        read_package(&mut entry, size, &path)?;
                    }
                }
            } else {
                let mut input = fs::File::open(&path)?;
                let length = input.metadata()?.len();
                read_package(&mut input, length, &path)?;
            }
        }
    }
    ensure!(
        !packs.is_empty(),
        "No Xbox 360 costume DLC packages found. Choose a DLC ZIP or a folder containing the original packages."
    );
    Ok(Import {
        packs: packs.into_values().collect(),
        stage,
    })
}
pub fn list(destination: &Path) -> Result<Vec<Pack>> {
    let root = destination.join(TITLE_PATH).join("Headers/00000002");
    let mut packs = Vec::new();
    if !root.is_dir() {
        return Ok(packs);
    }
    files::no_links(&root)?;
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let path = entry.path();
        let id = path.file_stem().unwrap_or_default().to_string_lossy();
        if !path.extension().is_some_and(|e| e == "header") || !installed(destination, &id) {
            continue;
        }
        let mut header = [0; 0x148];
        if fs::File::open(&path)?.read_exact(&mut header).is_err()
            || be(&header, 4) != 2
            || be(&header, 0x140) != 0x565707d0
        {
            continue;
        }
        packs.push(Pack {
            id: id.into_owned(),
            name: name(&header[8..264]),
            source: "Installed".into(),
            file: path,
            size: 0,
        });
    }
    packs.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(packs)
}
pub fn install(import: &Import, destination: &Path, launcher: &Path, tools: &Tools) -> Result<()> {
    platform::require_game_support()?;
    let _lock = files::lock_installation(destination)?;
    platform::check_closed(destination, launcher)?;
    let helper =
        platform::build_directory(destination).join(platform::executable("lollipop_dlc_tool"));
    ensure!(
        helper.is_file(),
        "Apply this launcher build from Manage game before installing costumes."
    );
    let pending: Vec<_> = import
        .packs
        .iter()
        .filter(|p| !installed(destination, &p.id))
        .collect();
    for pack in &pending {
        ensure!(is_id(&pack.id), "Invalid DLC content ID.");
        let target = package_path(destination, &pack.id);
        let header = header_path(destination, &pack.id);
        files::no_links(&target)?;
        files::no_links(&header)?;
        if target.exists() || (header.exists() && !pending_header(destination, &pack.id).is_file())
        {
            bail!(
                "An incomplete or existing package was kept. Check the game folder before retrying: {}",
                pack.name
            );
        }
    }
    let attempt = tempfile::tempdir_in(import.stage.path())?;
    for pack in &pending {
        tools.report("Installing costumes", &format!("Reading {}", pack.name), -1);
        tools.run(
            &helper,
            destination,
            &[
                "prepare".into(),
                pack.file.to_string_lossy().into_owned(),
                attempt.path().join(&pack.id).to_string_lossy().into_owned(),
            ],
            "Validating costume package",
        )?;
    }
    for pack in &pending {
        publish(destination, &pack.id, &attempt.path().join(&pack.id))?;
    }
    Ok(())
}

fn pending_header(destination: &Path, id: &str) -> PathBuf {
    destination
        .join("out/launcher/dlc")
        .join(format!("{id}.pending"))
}

fn publish(destination: &Path, id: &str, prepared: &Path) -> Result<()> {
    let target = package_path(destination, id);
    let header = header_path(destination, id);
    let pending = pending_header(destination, id);
    files::no_links(&pending)?;
    let staged_header = prepared.join("content.header");
    let content = prepared.join("content");
    ensure!(
        staged_header.is_file() && content.is_dir(),
        "The DLC helper returned an incomplete package."
    );
    ensure!(!target.exists(), "Existing DLC content was kept.");
    fs::create_dir_all(target.parent().context("Missing content directory")?)?;
    let digest = files::hash_file(&staged_header)?;
    if header.exists() {
        // Resume only a header published by this launcher for the same validated package.
        ensure!(
            fs::read_to_string(&pending).is_ok_and(|record| record == digest)
                && files::hash_file(&header)? == digest,
            "An unrelated DLC header was kept. Check the game folder before retrying."
        );
    } else {
        fs::create_dir_all(header.parent().context("Missing header directory")?)?;
        files::atomic_write(&pending, digest.as_bytes())?;
        fs::rename(staged_header, &header)?;
    }
    fs::rename(content, target)?;
    let _ = fs::remove_file(pending);
    Ok(())
}

#[test]
fn interrupted_publication_resumes_only_for_the_recorded_header() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let id = "12".repeat(20);
    let prepared = root.join("prepared");
    fs::create_dir_all(prepared.join("content")).unwrap();
    fs::write(prepared.join("content.header"), "verified").unwrap();
    let header = header_path(root, &id);
    files::atomic_write(&header, b"verified").unwrap();
    assert!(publish(root, &id, &prepared).is_err());
    let pending = pending_header(root, &id);
    files::atomic_write(&pending, files::hash(b"verified").as_bytes()).unwrap();
    fs::write(&header, "unrelated").unwrap();
    assert!(publish(root, &id, &prepared).is_err());
    assert_eq!(fs::read_to_string(&header).unwrap(), "unrelated");
    fs::write(&header, "verified").unwrap();
    publish(root, &id, &prepared).unwrap();
    assert!(installed(root, &id));
    assert!(!pending.exists());
}
