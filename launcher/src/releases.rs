use crate::{files, platform};
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use std::{fs, path::Path, time::Duration};

pub const PAGE: &str = "https://github.com/kxrxh/lollipop-chainsaw-recomp/releases";
pub const ENDPOINT: &str =
    "https://api.github.com/repos/kxrxh/lollipop-chainsaw-recomp/releases/latest";
pub const GAME_VERSION: &str = include_str!("../../VERSION");
pub const LAUNCHER_VERSION: &str = include_str!("../VERSION");

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Release {
    #[serde(rename = "tag_name")]
    pub tag: String,
    pub body: Option<String>,
    pub draft: bool,
    pub prerelease: bool,
    pub assets: Vec<Asset>,
}
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Asset {
    pub name: String,
    #[serde(rename = "browser_download_url")]
    pub url: String,
    pub digest: Option<String>,
    pub size: u64,
}

fn stable(value: &str) -> Result<semver::Version> {
    let version = semver::Version::parse(value.strip_prefix('v').unwrap_or(value))?;
    ensure!(
        version.pre.is_empty() && version.build.is_empty(),
        "The release has an unsupported version tag."
    );
    Ok(version)
}
pub fn is_newer(latest: &str, current: &str) -> Result<bool> {
    let latest = stable(latest)?;
    let current = semver::Version::parse(current.strip_prefix('v').unwrap_or(current))?;
    Ok(latest > current)
}
pub fn parse(text: &str) -> Result<Release> {
    let release: Release =
        serde_json::from_str(text).context("The release response could not be read.")?;
    ensure!(
        !release.draft && !release.prerelease,
        "No stable release was returned."
    );
    stable(&release.tag)?;
    Ok(release)
}
pub fn latest() -> Result<Option<Release>> {
    let response = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(15))
        .user_agent(format!(
            "Lollipop-Chainsaw-Recomp-Launcher/{}",
            LAUNCHER_VERSION.trim()
        ))
        .build()?
        .get(ENDPOINT)
        .header("Accept", "application/vnd.github+json")
        .send()?;
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    Ok(Some(parse(&response.error_for_status()?.text()?)?))
}
pub fn installed_version(destination: &Path) -> String {
    fs::read_to_string(platform::build_directory(destination).join("recomp-version.txt"))
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty() && s.len() <= 80 && !s.chars().any(char::is_whitespace))
        .unwrap_or_else(|| "Unknown (older installation)".into())
}
pub fn launcher_asset(release: &Release) -> Result<(&Asset, &str)> {
    let assets: Vec<_> = release
        .assets
        .iter()
        .filter(|a| a.name == "Lollipop-Chainsaw-Launcher.exe")
        .collect();
    ensure!(
        assets.len() == 1,
        "This release does not contain a Windows launcher. Open View release to check its downloads."
    );
    let asset = assets[0];
    let digest = asset
        .digest
        .as_deref()
        .and_then(|s| s.strip_prefix("sha256:"))
        .context("The launcher download has no SHA-256.")?;
    ensure!(
        digest.len() == 64
            && digest
                .bytes()
                .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
            && asset.size > 0
            && asset.url == format!("{PAGE}/download/{}/{}", release.tag, asset.name),
        "The launcher download has no valid GitHub URL or SHA-256."
    );
    Ok((asset, digest))
}
pub fn verify_download(path: &Path, asset: &Asset, digest: &str) -> Result<()> {
    ensure!(
        fs::metadata(path)?.len() == asset.size && files::hash_file(path)? == digest,
        "The launcher download failed its integrity check. The current launcher was kept."
    );
    Ok(())
}
