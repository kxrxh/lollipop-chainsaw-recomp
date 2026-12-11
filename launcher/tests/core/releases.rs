use super::temp_dir;
use lollipop_launcher::releases;
use std::fs;

#[test]
fn release_comparison_handles_prereleases_without_downgrades() {
    assert!(releases::is_newer("v1.2.3", "1.2.3-beta.1").unwrap());
    assert!(releases::is_newer("v1.3.0", "1.2.3").unwrap());
    assert!(!releases::is_newer("v1.2.2", "1.2.3").unwrap());
    assert!(releases::is_newer("v01.2.3", "1.2.3").is_err());
}

#[test]
fn release_assets_require_exact_github_url_size_and_digest() {
    let mut release = lollipop_launcher::releases::Release {
        tag: "v0.2.16".into(),
        assets: vec![lollipop_launcher::releases::Asset {
            name: releases::LAUNCHER_ASSET.into(),
            url: "https://evil.invalid/launcher.exe".into(),
            digest: Some(format!("sha256:{}", "a".repeat(64))),
            size: 100,
        }],
        ..Default::default()
    };
    assert!(lollipop_launcher::releases::launcher_asset(&release).is_err());
    release.assets[0].url = format!(
        "https://github.com/kxrxh/lollipop-chainsaw-recomp/releases/download/v0.2.16/{}",
        releases::LAUNCHER_ASSET
    );
    assert!(lollipop_launcher::releases::launcher_asset(&release).is_ok());
    release.assets[0].digest = None;
    assert!(lollipop_launcher::releases::launcher_asset(&release).is_err());
}

#[test]
fn updater_rejects_self_waiting_and_relative_destinations() {
    let mut args = vec![
        "--finish-launcher-update".into(),
        "launcher.exe".into(),
        (std::process::id() + 1).to_string(),
        std::env::temp_dir()
            .join("source.exe")
            .to_string_lossy()
            .into_owned(),
        "a".repeat(64),
    ];
    assert!(lollipop_launcher::updater::validate_request(&args).is_err());
    args[1] = std::env::temp_dir()
        .join("launcher.exe")
        .to_string_lossy()
        .into_owned();
    assert!(lollipop_launcher::updater::validate_request(&args).is_ok());
    args[2] = std::process::id().to_string();
    assert!(lollipop_launcher::updater::validate_request(&args).is_err());
}

#[test]
fn native_release_notes_keep_headings_links_and_inert_html() {
    let blocks = lollipop_launcher::notes::blocks(
        "# Changes\n\n- Fixed **settings**.\n- [Guide](docs/BUILDING.md)\n\n<script>alert(1)</script>\n",
    );
    assert_eq!(blocks[0].plain, "Changes");
    assert!(blocks[0].size > blocks[1].size);
    assert!(blocks.iter().all(|b| !b.markdown.contains("<script>")));
    assert!(
        blocks
            .iter()
            .any(|b| b.markdown.contains("docs/BUILDING.md"))
    );
    assert!(lollipop_launcher::notes::link_target("javascript:alert(1)").is_none());
    assert_eq!(
        lollipop_launcher::notes::link_target("docs/BUILDING.md").unwrap(),
        "https://github.com/kxrxh/lollipop-chainsaw-recomp/blob/main/docs/BUILDING.md"
    );
}

#[test]
fn launcher_replacement_verifies_staged_bytes_before_touching_current_executable() {
    let temp = temp_dir();
    let current = temp.path().join("launcher.exe");
    let downloaded = temp.path().join("download.exe");
    fs::write(&current, "current launcher").unwrap();
    fs::write(&downloaded, "changed download").unwrap();
    let hash = lollipop_launcher::files::hash(b"verified launcher");
    assert!(lollipop_launcher::updater::replace_verified(&downloaded, &current, &hash).is_err());
    assert_eq!(fs::read_to_string(&current).unwrap(), "current launcher");
    fs::write(&downloaded, "verified launcher").unwrap();
    lollipop_launcher::updater::replace_verified(&downloaded, &current, &hash).unwrap();
    assert_eq!(fs::read_to_string(current).unwrap(), "verified launcher");
}
