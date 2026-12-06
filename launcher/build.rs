use std::{env, fs, io::Write, path::PathBuf};

fn main() {
    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("manifest directory"))
        .parent()
        .expect("repository directory")
        .to_owned();
    let launcher_version =
        fs::read_to_string(root.join("launcher/VERSION")).expect("launcher version");
    assert_eq!(
        launcher_version.trim(),
        env!("CARGO_PKG_VERSION"),
        "Update launcher/VERSION and Cargo.toml together"
    );
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo output directory"));
    println!("cargo:rerun-if-changed={}", root.join("src").display());
    println!(
        "cargo:rerun-if-changed={}",
        root.join("launcher/assets").display()
    );
    let mut names = vec![
        "LICENSE",
        "THIRD_PARTY.md",
        "VERSION",
        "CMakeLists.txt",
        "lollipop_manifest.toml",
        "lollipop_japan_manifest.toml",
        "assets/lollipop.rc",
        "assets/windows.manifest",
        "launcher/assets/lollipop.ico",
        "assets/shaders/pipelines.txt",
        "patches/rexglue-fixes.patch",
        "patches/rexglue-shader-precompile.patch",
        "patches/rexglue-live-settings.patch",
        "patches/rexglue-input.patch",
        "patches/rexglue-game.patch",
        "patches/rexglue-unicode.patch",
        "patches/rexglue-shader-cancel.patch",
        "patches/rexglue-readback-lifetime.patch",
        "patches/rexglue-descriptor-heaps.patch",
        "patches/rexglue-dred.patch",
        "patches/rexglue-dxbc-bounds.patch",
        "patches/rexglue-achievement-toast.patch",
        "patches/rexglue-native-pso-cache.patch",
        "patches/rexglue-shader-validation.patch",
        "patches/rexglue-shader-packets.patch",
        "patches/rexglue-memexport-ranges.patch",
        "patches/LICENSE.rexglue",
        "patches/LICENSE.libmspack",
        "patches/SSX-RexGlue-LICENSE.txt",
    ]
    .into_iter()
    .map(String::from)
    .collect::<Vec<_>>();
    for entry in walkdir::WalkDir::new(root.join("src")) {
        let entry = entry.expect("game source file");
        if entry.file_type().is_file()
            && entry
                .path()
                .extension()
                .is_some_and(|e| e == "cpp" || e == "h")
        {
            names.push(
                entry
                    .path()
                    .strip_prefix(&root)
                    .expect("source inside checkout")
                    .to_string_lossy()
                    .replace('\\', "/"),
            );
        }
    }
    for entry in fs::read_dir(root.join("launcher/assets")).expect("launcher assets") {
        let entry = entry.expect("asset entry");
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with("LICENSE.") || name.starts_with("NOTICES.") {
            names.push(format!("launcher/assets/{name}"));
        }
    }
    names.sort();
    let kit_path = out.join("kit.zip");
    let mut zip = zip::ZipWriter::new(fs::File::create(&kit_path).expect("create source kit"));
    for name in names {
        println!("cargo:rerun-if-changed={}", root.join(&name).display());
        zip.start_file(&name, zip::write::SimpleFileOptions::default())
            .expect("source kit entry");
        zip.write_all(&fs::read(root.join(name)).expect("read source kit file"))
            .expect("write source kit file");
    }
    let linux_bundle = env::var_os("LOLLIPOP_BUNDLE_LINUX").is_some();
    if env::var_os("LOLLIPOP_BUNDLE_WINDOWS").is_some() || linux_bundle {
        let notices = root.join("out/launcher/NOTICES.Rust");
        println!("cargo:rerun-if-changed={}", notices.display());
        zip.start_file(
            "launcher/assets/NOTICES.Rust",
            zip::write::SimpleFileOptions::default(),
        )
        .expect("dependency notice entry");
        zip.write_all(
            &fs::read(notices).expect("Generate Rust dependency notices before packaging"),
        )
        .expect("write dependency notices");
    }
    zip.finish().expect("finish source kit");
    let mut payload = format!("pub static KIT: &[u8] = include_bytes!({:?});\n", kit_path);
    println!("cargo:rerun-if-env-changed=LOLLIPOP_BUNDLE_WINDOWS");
    println!("cargo:rerun-if-env-changed=LOLLIPOP_BUNDLE_LINUX");
    for (name, file) in [("SDK", "sdk.zip"), ("COMPILER", "llvm.tar.gz")] {
        let path = root.join("out/launcher").join(file);
        if path.exists() {
            println!("cargo:rerun-if-changed={}", path.display());
        }
        if env::var_os("LOLLIPOP_BUNDLE_WINDOWS").is_some() || (linux_bundle && name == "SDK") {
            assert!(
                path.is_file(),
                "Pack {file} before building a release launcher"
            );
            payload.push_str(&format!(
                "pub static {name}: &[u8] = include_bytes!({path:?});\n"
            ));
        } else {
            payload.push_str(&format!("pub static {name}: &[u8] = &[];\n"));
        }
    }
    fs::write(out.join("payload.rs"), payload).expect("write payload references");
    println!(
        "cargo:rerun-if-changed={}",
        root.join("launcher/VERSION").display()
    );
    #[cfg(feature = "ui")]
    {
        slint_build::compile_with_config(
            "ui/launcher.slint",
            slint_build::CompilerConfiguration::new()
                .with_style("fluent".into())
                .with_debug_info(env::var("PROFILE").as_deref() != Ok("release"))
                .embed_resources(slint_build::EmbedResourcesKind::EmbedFiles),
        )
        .expect("compile launcher UI");
        if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") && cfg!(windows) {
            let version = fs::read_to_string(root.join("launcher/VERSION"))
                .expect("launcher version")
                .trim()
                .to_owned();
            winresource::WindowsResource::new()
                .set_icon("assets/lollipop.ico")
                .set("ProductName", "Lollipop Chainsaw Recomp Launcher")
                .set("ProductVersion", &version)
                .set("FileVersion", &version)
                .compile()
                .expect("compile Windows launcher resources");
        }
    }
}
