use super::temp_dir;

fn patches() -> Vec<String> {
    let sdk: serde_json::Value =
        serde_json::from_str(include_str!("../../../patches/sdk.json")).unwrap();
    serde_json::from_value(sdk["patches"].clone()).unwrap()
}

#[test]
#[ignore = "requires the packaged launcher SDK"]
fn bundled_sdk_installs_with_its_source_kit() {
    use lollipop_launcher::packages::{extract_kit, install_sdk, sdk_identity};

    let temp = temp_dir();
    let kit = extract_kit(temp.path()).unwrap();
    let sdk = install_sdk(&kit, temp.path()).unwrap();
    assert_eq!(
        std::fs::read_to_string(sdk.join("lollipop-sdk.id")).unwrap(),
        sdk_identity(&kit).unwrap()
    );
    assert_eq!(install_sdk(&kit, temp.path()).unwrap(), sdk);
    let patch = kit.join("patches").join(&patches()[0]);
    std::fs::write(patch, "changed patch").unwrap();
    let destination = temp_dir();
    let error = install_sdk(&kit, destination.path()).unwrap_err();
    assert!(error.to_string().contains("does not match"));
}

#[test]
fn sdk_identity_includes_runtime_safety_patches() {
    let temp = temp_dir();
    let kit = lollipop_launcher::packages::extract_kit(temp.path()).unwrap();
    let identity = lollipop_launcher::packages::sdk_identity(&kit).unwrap();
    for name in patches() {
        let patch = kit.join("patches").join(&name);
        let original = std::fs::read(&patch).unwrap();
        let mut changed = original.clone();
        changed.push(b'\n');
        std::fs::write(&patch, changed).unwrap();
        assert_ne!(
            lollipop_launcher::packages::sdk_identity(&kit).unwrap(),
            identity,
            "{name} must participate in the SDK identity"
        );
        std::fs::write(patch, original).unwrap();
    }
    let manifest = kit.join("patches/sdk.json");
    let mut sdk: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&manifest).unwrap()).unwrap();
    sdk["patches"].as_array_mut().unwrap().reverse();
    std::fs::write(manifest, sdk.to_string()).unwrap();
    assert!(lollipop_launcher::packages::sdk_identity(&kit).is_err());
}

#[test]
fn launcher_notices_include_the_summary_and_embedded_asset_licenses() {
    let temp = temp_dir();
    let kit = lollipop_launcher::packages::extract_kit(temp.path()).unwrap();
    let notices = std::fs::read_to_string(kit.join("THIRD_PARTY.txt")).unwrap();
    assert!(notices.starts_with(include_str!("../../../THIRD_PARTY.md")));
    for license in [
        include_str!("../../../patches/LICENSE.libmspack"),
        include_str!("../../assets/fonts/LICENSE.txt"),
        include_str!("../../assets/fonts/LICENSE.JetBrainsMono"),
        include_str!("../../assets/LICENSE.Fluent"),
        include_str!("../../assets/NOTICES.Fluent"),
    ] {
        assert!(notices.contains(license));
    }
}

#[test]
fn source_kit_repairs_missing_and_modified_files_before_sync() {
    use lollipop_launcher::{files, packages};
    use std::fs;

    let temp = temp_dir();
    let cache = temp.path().join("source");
    let build = temp.path().join("out/source");
    let kit = packages::extract_kit(&cache).unwrap();
    files::sync_kit(&kit, &build).unwrap();
    let manifest = "lollipop_manifest.toml";
    let original = fs::read(kit.join(manifest)).unwrap();
    for missing in [true, false] {
        if missing {
            fs::remove_file(kit.join(manifest)).unwrap();
        } else {
            fs::write(kit.join(manifest), vec![0; original.len()]).unwrap();
        }
        let repaired = packages::extract_kit(&cache).unwrap();
        files::sync_kit(&repaired, &build).unwrap();
        assert_eq!(fs::read(build.join(manifest)).unwrap(), original);
    }
}

#[test]
fn bundled_source_kit_excludes_disc_and_generated_code() {
    let temp = temp_dir();
    let kit = lollipop_launcher::packages::extract_kit(temp.path()).unwrap();
    assert!(kit.join("CMakeLists.txt").is_file());
    assert!(kit.join("lollipop_japan_manifest.toml").is_file());
    assert!(kit.join("src/game/addresses.h").is_file());
    assert!(kit.join("src/settings/profile.txt").is_file());
    assert!(kit.join("patches/sdk.json").is_file());
    assert!(kit.join("src/game/launcher_achievements.cpp").is_file());
    for name in ["RecompAchievements", "rcheevos", "cJSON"] {
        assert!(
            kit.join(format!("launcher/assets/LICENSE.{name}"))
                .is_file()
        );
    }
    assert!(!kit.join("game").exists());
    assert!(!kit.join("out/generated").exists());
    assert!(!kit.join("tests").exists());
    for name in ["LICENSE.Slint", "LICENSE.Fluent", "NOTICES.Fluent"] {
        assert!(kit.join("launcher/assets").join(name).is_file());
    }
    let second = lollipop_launcher::packages::extract_kit(temp.path()).unwrap();
    assert_eq!(kit, second);
}
