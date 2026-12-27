use crate::{files, tools::Tools};
use anyhow::{Result, ensure};
use std::{
    fs,
    io::{Cursor, Read},
    path::{Path, PathBuf},
};

include!(concat!(env!("OUT_DIR"), "/payload.rs"));
#[cfg(feature = "main-source")]
mod main_source;
#[cfg(feature = "main-source")]
pub use main_source::download_main_kit;

// The cache name identifies the embedded archive. Check the actual tree before
// sync_kit uses it to replace (or remove) files in the working source directory.
fn kit_matches(folder: &Path) -> Result<bool> {
    let mut archive = zip::ZipArchive::new(Cursor::new(KIT))?;
    let mut count = 0;
    let mut expected = Vec::new();
    for entry in walkdir::WalkDir::new(folder) {
        let entry = entry?;
        if entry.file_type().is_dir() {
            continue;
        }
        let name = entry
            .path()
            .strip_prefix(folder)?
            .to_string_lossy()
            .replace(std::path::MAIN_SEPARATOR, "/");
        let Ok(mut member) = archive.by_name(&name) else {
            return Ok(false);
        };
        if !entry.file_type().is_file() || entry.metadata()?.len() != member.size() {
            return Ok(false);
        }
        expected.clear();
        member.read_to_end(&mut expected)?;
        if fs::read(entry.path())? != expected {
            return Ok(false);
        }
        count += 1;
    }
    Ok(count == archive.len())
}

pub fn extract_kit(cache: &Path) -> Result<PathBuf> {
    let folder = cache.join(&files::hash(KIT)[..16]);
    files::no_links(&folder)?;
    if folder.is_dir() {
        if kit_matches(&folder)? {
            return Ok(folder);
        }
        fs::rename(
            &folder,
            cache.join(format!("incomplete-{}", uuid::Uuid::new_v4().simple())),
        )?;
    }
    fs::create_dir_all(cache)?;
    let stage = tempfile::tempdir_in(cache)?;
    files::extract_zip(KIT, stage.path())?;
    match files::move_directory(stage.path(), &folder) {
        Ok(()) => (),
        Err(_) if folder.is_dir() && kit_matches(&folder)? => (),
        Err(e) => return Err(e),
    }
    Ok(folder)
}

pub fn sdk_identity(kit: &Path) -> Result<String> {
    let mut identity = SDK_COMMIT.to_owned();
    let manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(kit.join("patches/sdk.json"))?)?;
    ensure!(
        manifest["commit"] == SDK_COMMIT && manifest["patches"] == serde_json::json!(SDK_PATCHES),
        "This source kit requires a different SDK revision or patch list."
    );
    for patch in SDK_PATCHES {
        identity.push('\n');
        identity.push_str(&files::hash_file(&kit.join("patches").join(patch))?);
    }
    Ok(files::hash(identity.as_bytes())[..16].into())
}

fn validate_sdk(path: &Path, identity: &str) -> Result<()> {
    ensure!(
        REQUIRED.iter().all(|name| path.join(name).is_file())
            && (cfg!(target_os = "linux")
                || CPP_REQUIRED
                    .iter()
                    .all(|name| path.join("bin").join(name).is_file()))
            && RUNTIME.iter().all(|name| path
                .join(if cfg!(target_os = "linux") {
                    "lib"
                } else {
                    "bin"
                })
                .join(name)
                .is_file()),
        "The bundled SDK is incomplete. Use a complete launcher download."
    );
    ensure!(
        fs::read_to_string(path.join("lollipop-sdk.id"))? == identity,
        "The bundled SDK does not match this launcher's game sources. Rebuild the SDK before packaging the launcher."
    );
    Ok(())
}

pub fn install_sdk(kit: &Path, destination: &Path) -> Result<PathBuf> {
    ensure!(
        !SDK.is_empty(),
        "This launcher was built without the bundled game tools. Download the packaged launcher release to install or repair the game."
    );
    let cache = destination.join(if crate::platform::managed() {
        "cache/tools/sdk"
    } else {
        "out/tools/sdk"
    });
    files::no_links(&cache)?;
    fs::create_dir_all(&cache)?;
    let folder = cache.join(&files::hash(SDK)[..16]);
    let identity = sdk_identity(kit)?;
    files::no_links(&folder)?;
    if folder.is_dir() {
        if validate_sdk(&folder, &identity).is_ok() {
            return Ok(folder);
        }
        fs::rename(
            &folder,
            cache.join(format!("incomplete-{}", uuid::Uuid::new_v4().simple())),
        )?;
    }
    let stage = tempfile::tempdir_in(&cache)?;
    files::extract_zip(SDK, stage.path())?;
    validate_sdk(stage.path(), &identity)?;
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(
            stage.path().join("bin/rexglue"),
            fs::Permissions::from_mode(0o755),
        )?;
    }
    files::move_directory(stage.path(), &folder)?;
    Ok(folder)
}

pub fn install_compiler(tools: &Tools, cache: &Path) -> Result<PathBuf> {
    ensure!(
        !COMPILER.is_empty(),
        "This launcher was built without the bundled LLVM compiler. Download the complete launcher release."
    );
    tools.get_package(
        "LLVM",
        "llvm.tar.gz",
        &files::hash(COMPILER),
        "bin/clang++.exe",
        cache,
        Some(COMPILER),
    )
}

pub fn copy_runtime(source: &Path, destination: &Path) -> Result<()> {
    ensure!(
        CPP_REQUIRED.iter().all(|name| source.join(name).is_file()),
        "The C++ runtime files are incomplete. Retry to download the missing runtime package."
    );
    fs::create_dir_all(destination)?;
    for name in CPP_REQUIRED.iter().chain(CPP_OPTIONAL) {
        let file = source.join(name);
        if file.is_file() {
            fs::copy(file, destination.join(name))?;
        }
    }
    Ok(())
}
