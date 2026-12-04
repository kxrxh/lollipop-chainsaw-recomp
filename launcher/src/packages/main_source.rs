use super::sdk_identity;
use crate::{files, tools::Tools};
use anyhow::{Context, Result, ensure};
use std::{
    fs,
    path::{Path, PathBuf},
};

const REPOSITORY: &str = "https://github.com/kxrxh/lollipop-chainsaw-recomp";

fn validate_commit(sha: &str) -> Result<()> {
    ensure!(
        sha.len() == 40
            && sha
                .bytes()
                .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c)),
        "GitHub returned an invalid main commit."
    );
    Ok(())
}

fn archive_commit(path: &Path) -> Result<String> {
    let archive = zip::ZipArchive::new(fs::File::open(path)?)?;
    let sha = std::str::from_utf8(archive.comment())
        .context("The GitHub source archive has an invalid commit")?
        .to_owned();
    validate_commit(&sha)?;
    Ok(sha)
}

fn validate_kit(kit: &Path, identity: &str) -> Result<()> {
    for name in [
        "CMakeLists.txt",
        "VERSION",
        "lollipop_manifest.toml",
        "lollipop_japan_manifest.toml",
        "src/main.cpp",
    ] {
        ensure!(
            kit.join(name).is_file(),
            "The GitHub main source is incomplete: {name}"
        );
    }
    ensure!(
        sdk_identity(kit)? == identity,
        "GitHub main now requires a different SDK. Use an updated main test launcher; your installed game and saves were kept."
    );
    Ok(())
}

pub fn download_main_kit(bundled: &Path, tools: &Tools, destination: &Path) -> Result<PathBuf> {
    let cache = destination.join("out/tools/main-source");
    files::no_links(&cache)?;
    fs::create_dir_all(&cache)?;
    let stage = tempfile::tempdir_in(&cache)?;
    let archive = stage.path().join("source.zip");
    tools.download(
        &format!("{REPOSITORY}/archive/refs/heads/main.zip"),
        &archive,
        "GitHub main",
    )?;
    let commit = archive_commit(&archive)?;
    tools.log(&format!("GitHub main commit: {commit}"))?;
    let identity = sdk_identity(bundled)?;
    let folder = cache.join(&commit);
    files::no_links(&folder)?;
    if folder.is_dir() {
        validate_kit(&folder, &identity)?;
        return Ok(folder);
    }
    files::extract_zip_reader(fs::File::open(&archive)?, stage.path())?;
    let kit = stage.path().join("lollipop-chainsaw-recomp-main");
    validate_kit(&kit, &identity).context("Cannot build GitHub main with this launcher")?;
    files::atomic_write(&kit.join("github-main-commit.txt"), commit.as_bytes())?;
    files::move_directory(&kit, &folder)?;
    Ok(folder)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn source_archive_must_record_an_exact_commit() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("source.zip");
        let valid = "a".repeat(40);
        for comment in [valid.as_str(), "main", "../main", ""] {
            let mut archive = zip::ZipWriter::new(fs::File::create(&path).unwrap());
            archive.set_comment(comment);
            archive.finish().unwrap();
            let result = archive_commit(&path);
            if comment == valid {
                assert_eq!(result.unwrap(), valid);
            } else {
                assert!(result.is_err());
            }
        }
    }

    #[test]
    fn commit_cannot_escape_source_cache() {
        assert!(validate_commit(&"a".repeat(40)).is_ok());
        for value in [
            "",
            "main",
            "../main",
            &"a".repeat(39),
            &"A".repeat(40),
            &"/".repeat(40),
        ] {
            assert!(validate_commit(value).is_err(), "{value}");
        }
    }

    #[test]
    fn main_requires_complete_sources_and_matching_sdk_patches() {
        let temp = tempfile::tempdir().unwrap();
        let kit = crate::packages::extract_kit(temp.path()).unwrap();
        let identity = sdk_identity(&kit).unwrap();
        validate_kit(&kit, &identity).unwrap();
        fs::write(kit.join("patches/rexglue-unicode.patch"), "changed").unwrap();
        assert!(
            validate_kit(&kit, &identity)
                .unwrap_err()
                .to_string()
                .contains("different SDK")
        );
        fs::remove_file(kit.join("VERSION")).unwrap();
        assert!(
            validate_kit(&kit, &identity)
                .unwrap_err()
                .to_string()
                .contains("incomplete")
        );
    }

    #[test]
    #[ignore = "requires internet access to GitHub"]
    fn live_main_source_matches_bundled_sdk() {
        let temp = tempfile::tempdir().unwrap();
        let bundled = crate::packages::extract_kit(&temp.path().join("kit")).unwrap();
        let tools = Tools::new(
            Arc::new(|p| eprintln!("{} / {}", p.activity, p.status)),
            &temp.path().join("source.log"),
        )
        .unwrap();
        let kit = download_main_kit(&bundled, &tools, temp.path()).unwrap();
        let sha = fs::read_to_string(kit.join("github-main-commit.txt")).unwrap();
        validate_commit(&sha).unwrap();
        eprintln!("Verified GitHub main: {sha}");
    }
}
