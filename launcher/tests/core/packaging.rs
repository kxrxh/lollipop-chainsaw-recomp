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
    for name in patches() {
        let patch = kit.join("patches").join(name);
        let original = std::fs::read(&patch).unwrap();
        let mut changed = original.clone();
        changed.push(b'\n');
        std::fs::write(&patch, changed).unwrap();
        let destination = temp_dir();
        assert!(install_sdk(&kit, destination.path()).is_err());
        std::fs::write(patch, original).unwrap();
    }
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
    assert!(kit.join("patches/rexglue-game.patch").is_file());
    assert!(!kit.join("game").exists());
    assert!(!kit.join("out/generated").exists());
    assert!(!kit.join("tests").exists());
    for name in ["LICENSE.NET", "NOTICES.NET", "LICENSE.Markdig"] {
        assert!(!kit.join("launcher/assets").join(name).exists());
    }
    for name in ["LICENSE.Slint", "LICENSE.Fluent", "NOTICES.Fluent"] {
        assert!(kit.join("launcher/assets").join(name).is_file());
    }
    let second = lollipop_launcher::packages::extract_kit(temp.path()).unwrap();
    assert_eq!(kit, second);
}
