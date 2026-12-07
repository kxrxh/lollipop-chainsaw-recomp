use anyhow::{Context, Result, bail, ensure};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Cursor, Read, Write},
    path::{Component, Path, PathBuf},
};
use walkdir::WalkDir;

pub fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
pub fn hash_file(path: &Path) -> Result<String> {
    let mut input = fs::File::open(path).with_context(|| format!("Read {}", path.display()))?;
    let mut digest = Sha256::new();
    io::copy(&mut input, &mut digest)?;
    Ok(format!("{:x}", digest.finalize()))
}

pub fn safe_relative(name: &str) -> Result<PathBuf> {
    let normalized = name.replace('\\', "/");
    ensure!(
        !normalized.is_empty()
            && !normalized.starts_with('/')
            && !normalized.contains(':')
            && !normalized.contains('\0'),
        "Archive path escapes its destination."
    );
    let path = Path::new(&normalized);
    ensure!(
        path.components()
            .all(|c| matches!(c, Component::Normal(_) | Component::CurDir)),
        "Archive path escapes its destination."
    );
    for component in path.components() {
        if let Component::Normal(value) = component {
            let value = value.to_string_lossy();
            let base = value.split('.').next().unwrap_or("").to_ascii_uppercase();
            let device = ["CON", "PRN", "AUX", "NUL"].contains(&base.as_str())
                || (base.len() == 4
                    && (base.starts_with("COM") || base.starts_with("LPT"))
                    && matches!(base.as_bytes()[3], b'1'..=b'9'));
            ensure!(
                !value.ends_with(['.', ' ']) && !value.chars().any(char::is_control) && !device,
                "Archive path uses an unsafe Windows filename."
            );
        }
    }
    Ok(path.to_owned())
}

pub fn no_links(path: &Path) -> Result<()> {
    for parent in path.ancestors() {
        match fs::symlink_metadata(parent) {
            Ok(meta) => {
                ensure!(
                    !meta.file_type().is_symlink(),
                    "The destination contains a folder link."
                );
                #[cfg(windows)]
                {
                    use std::os::windows::fs::MetadataExt;
                    ensure!(
                        meta.file_attributes() & 0x400 == 0,
                        "The destination contains a reparse point."
                    );
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}

pub fn extract_zip(bytes: &[u8], destination: &Path) -> Result<()> {
    extract_zip_reader(Cursor::new(bytes), destination)
}

pub fn extract_zip_reader(reader: impl Read + io::Seek, destination: &Path) -> Result<()> {
    no_links(destination)?;
    let mut archive = zip::ZipArchive::new(reader)?;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index)?;
        let target = destination.join(safe_relative(entry.name())?);
        ensure!(
            entry.unix_mode().unwrap_or(0) & 0o170000 != 0o120000,
            "Archive links are not allowed."
        );
        no_links(&target)?;
        if entry.is_dir() {
            fs::create_dir_all(&target)?;
        } else {
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            let mut output = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&target)?;
            io::copy(&mut entry, &mut output)?;
        }
    }
    Ok(())
}

pub fn extract_tar_gz(path: &Path, destination: &Path) -> Result<()> {
    let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(fs::File::open(path)?));
    for entry in archive.entries()? {
        let mut entry = entry?;
        let name = entry.path()?.to_string_lossy().into_owned();
        let target = destination.join(safe_relative(&name)?);
        no_links(&target)?;
        let kind = entry.header().entry_type();
        ensure!(
            kind.is_file() || kind.is_dir() || kind.is_hard_link(),
            "Unsupported compiler archive entry."
        );
        if let Some(link) = entry.link_name()? {
            let link = destination.join(safe_relative(&link.to_string_lossy())?);
            no_links(&link)?;
            ensure!(
                link.is_file(),
                "Compiler archive hard link has no regular target."
            );
            ensure!(!target.exists(), "Duplicate compiler archive entry.");
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            // Some installation drives do not support filesystem hard links.
            if fs::hard_link(&link, &target).is_err() {
                fs::copy(&link, &target)?;
            }
            continue;
        }
        ensure!(
            entry.unpack_in(destination)?,
            "Archive path escapes its destination."
        );
    }
    Ok(())
}

pub fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    no_links(path)?;
    let parent = path.parent().context("Missing output directory")?;
    fs::create_dir_all(parent)?;
    let mut temporary = tempfile::NamedTempFile::new_in(parent)?;
    temporary.write_all(bytes)?;
    temporary.as_file().sync_all()?;
    temporary.persist(path).map_err(|e| e.error)?;
    Ok(())
}

pub fn sync_kit(source: &Path, destination: &Path) -> Result<()> {
    no_links(destination)?;
    fs::create_dir_all(destination)?;
    for entry in WalkDir::new(source) {
        let entry = entry?;
        ensure!(
            !entry.file_type().is_symlink(),
            "Source kit contains a link."
        );
        let target = destination.join(entry.path().strip_prefix(source)?);
        no_links(&target)?;
        if entry.file_type().is_dir() {
            fs::create_dir_all(&target)?;
            continue;
        }
        if !entry.file_type().is_file() {
            continue;
        }
        if target.is_file() && hash_file(entry.path())? == hash_file(&target)? {
            continue;
        }
        let parent = target.parent().context("Missing output directory")?;
        fs::create_dir_all(parent)?;
        let mut input = fs::File::open(entry.path())
            .with_context(|| format!("Read {}", entry.path().display()))?;
        let mut temporary = tempfile::NamedTempFile::new_in(parent)?;
        io::copy(&mut input, &mut temporary)
            .with_context(|| format!("Copy {}", entry.path().display()))?;
        temporary.as_file().sync_all().context("Sync copied file")?;
        temporary
            .persist(&target)
            .map_err(|e| e.error)
            .with_context(|| format!("Publish {}", target.display()))?;
    }
    for entry in WalkDir::new(destination) {
        let entry = entry?;
        ensure!(
            !entry.file_type().is_symlink(),
            "Source cache contains a link."
        );
        if entry.file_type().is_file()
            && !source
                .join(entry.path().strip_prefix(destination)?)
                .exists()
        {
            fs::remove_file(entry.path())?;
        }
    }
    Ok(())
}

pub fn lock_installation(destination: &Path) -> Result<fs::File> {
    let state = destination.join("out/launcher");
    no_links(&state)?;
    fs::create_dir_all(&state)?;
    let lock = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(state.join("launcher.lock"))?;
    lock.try_lock().context(
        "This installation is already in use. Close the game and its other launcher first.",
    )?;
    Ok(lock)
}

pub fn load_location(file: &Path) -> Option<PathBuf> {
    let meta = fs::metadata(file).ok()?;
    if meta.len() > 128 * 1024 {
        return None;
    }
    let value = fs::read_to_string(file).ok()?;
    if value.contains(['\0', '\r', '\n']) {
        return None;
    }
    let path = PathBuf::from(value);
    (path.is_absolute() && path.is_dir()).then_some(path)
}

pub fn save_location(file: &Path, destination: &Path) -> Result<()> {
    ensure!(
        destination.is_absolute() && destination.is_dir(),
        "Choose an existing game folder."
    );
    let value = destination
        .to_str()
        .context("The game path is not valid Unicode.")?;
    ensure!(!value.contains(['\0', '\r', '\n']), "Invalid game folder.");
    atomic_write(file, value.as_bytes())
}

pub fn move_directory(source: &Path, destination: &Path) -> Result<()> {
    for attempt in 0..6 {
        match fs::rename(source, destination) {
            Ok(()) => return Ok(()),
            Err(e)
                if cfg!(windows)
                    && matches!(e.raw_os_error(), Some(5 | 32 | 33))
                    && attempt < 5 =>
            {
                std::thread::sleep(std::time::Duration::from_millis(100 << attempt))
            }
            Err(e) => return Err(e.into()),
        }
    }
    bail!("Could not publish the prepared files.")
}
