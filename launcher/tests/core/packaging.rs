use super::temp_dir;

#[test]
fn bundled_source_kit_excludes_disc_and_generated_code() {
    let temp = temp_dir();
    let kit = lollipop_launcher::packages::extract_kit(temp.path()).unwrap();
    assert!(kit.join("CMakeLists.txt").is_file());
    assert!(kit.join("lollipop_japan_manifest.toml").is_file());
    assert!(kit.join("src/game/addresses.h").is_file());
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
