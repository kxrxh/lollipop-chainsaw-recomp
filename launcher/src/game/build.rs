use super::stage;
use crate::{files, platform, toolchain, tools::Tools};
use anyhow::{Context, Result};
use std::{fs, path::Path};

pub fn manifest(template: &str, game: &Path, generated: &Path) -> Result<String> {
    let mut text = template.to_owned();
    for (name, path) in [
        ("game_root", game.to_owned()),
        ("file_path", game.join("default.xex")),
        ("out_directory_path", generated.to_owned()),
    ] {
        let path = path
            .to_str()
            .context("The installation path is not valid Unicode.")?
            .replace('\\', "/")
            .replace('"', "\\\"");
        let pattern = regex::Regex::new(&format!(r"(?m)^{name}\s*=.*$"))?;
        text = pattern
            .replace_all(&text, regex::NoExpand(&format!("{name} = \"{path}\"")))
            .into_owned();
    }
    Ok(text)
}
pub fn configure_options(source: &Path, build: &Path, compiler: &Path) -> Vec<String> {
    let mut args = vec!["-DCMAKE_SUPPRESS_REGENERATION=ON".into()];
    let unknown_compiler = walkdir::WalkDir::new(build.join("CMakeFiles"))
        .max_depth(2)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_name() == "CMakeCXXCompiler.cmake")
        .any(|entry| {
            fs::read_to_string(entry.path()).is_ok_and(|text| {
                text.lines()
                    .any(|line| line == "set(CMAKE_CXX_COMPILER_ID \"\")")
            })
        });
    if let Ok(cache) = fs::read_to_string(build.join("CMakeCache.txt"))
        && cache.lines().any(|line| {
            let cached_path = line
                .strip_prefix("CMAKE_HOME_DIRECTORY:INTERNAL=")
                .map(|path| (path, source))
                .or_else(|| {
                    line.strip_prefix("CMAKE_CXX_COMPILER:")
                        .and_then(|entry| entry.split_once('='))
                        .map(|(_, path)| (path, compiler))
                });
            cached_path.is_some_and(|(path, current)| {
                !platform::same_path(Path::new(path.trim()), current)
            })
        })
    {
        args.push("--fresh".into());
    }
    if unknown_compiler && !args.iter().any(|arg| arg == "--fresh") {
        args.push("--fresh".into());
    }
    args
}

pub(super) fn build_game(
    tools: &Tools,
    kit: &Path,
    destination: &Path,
    sdk: &Path,
    toolchain: &toolchain::Toolchain,
) -> Result<()> {
    let source = destination.join("out/source");
    files::sync_kit(kit, &source)?;
    let build = destination.join(if cfg!(target_os = "linux") {
        "out/build/linux-compile"
    } else {
        // Keep room for nested object and response file names on Windows.
        "out/build/win"
    });
    fs::create_dir_all(&build)?;
    let generated = destination.join("out/generated");
    let game = destination.join("game");
    let manifest_path = build.join("codegen.toml");
    let content = manifest(
        &fs::read_to_string(source.join(super::validate_game(&game)?))?,
        &game,
        &generated,
    )?;
    if fs::read_to_string(&manifest_path).ok().as_deref() != Some(&content) {
        files::atomic_write(&manifest_path, content.as_bytes())?;
    }
    tools.run(
        &sdk.join("bin").join(platform::executable("rexglue")),
        destination,
        &[
            "codegen".into(),
            manifest_path.to_string_lossy().into_owned(),
        ],
        "Translating game code",
    )?;
    let mut configure = configure_options(&source, &build, &toolchain.compiler);
    configure.extend([
        "-S".into(),
        source.to_string_lossy().into_owned(),
        "-B".into(),
        build.to_string_lossy().into_owned(),
        "-G".into(),
        "Ninja".into(),
        format!("-DCMAKE_MAKE_PROGRAM={}", toolchain.ninja.display()),
        format!("-DCMAKE_CXX_COMPILER={}", toolchain.compiler.display()),
        format!("-DCMAKE_PREFIX_PATH={}", sdk.display()),
        format!("-Drexglue_DIR={}", sdk.join("lib/cmake/rexglue").display()),
        "-USDL3_DIR".into(),
        format!("-DLOLLIPOP_GAME_DIR={}", game.display()),
        format!("-DLOLLIPOP_GENERATED_DIR={}", generated.display()),
        format!("-DLOLLIPOP_MANIFEST={}", manifest_path.display()),
        "-DBUILD_TESTING=OFF".into(),
        format!(
            "-DCMAKE_RUNTIME_OUTPUT_DIRECTORY={}",
            stage(destination).display()
        ),
        "-DCMAKE_BUILD_TYPE=Release".into(),
    ]);
    configure.extend(toolchain.arguments.clone());
    tools.run(
        &toolchain.cmake,
        destination,
        &configure,
        "Configuring the game",
    )?;
    #[cfg(windows)]
    {
        let targets = tools.run_polled(
            &toolchain.ninja,
            &build,
            &["-t".into(), "targets".into(), "all".into()],
            "Checking build paths",
            false,
            || Ok(()),
        )?;
        check_response_paths(&build, &targets)?;
    }
    tools.run(
        &toolchain.cmake,
        destination,
        &[
            "--build".into(),
            build.to_string_lossy().into_owned(),
            "--target".into(),
            "lollipop".into(),
            "lollipop_shader_tool".into(),
            "lollipop_dlc_tool".into(),
            "--parallel".into(),
            "6".into(),
        ],
        "Building the game",
    )?;
    files::atomic_write(
        &stage(destination).join("recomp-version.txt"),
        fs::read_to_string(source.join("VERSION"))?
            .trim()
            .as_bytes(),
    )?;
    #[cfg(feature = "main-source")]
    files::atomic_write(
        &stage(destination).join("github-main-commit.txt"),
        &fs::read(source.join("github-main-commit.txt"))?,
    )?;
    Ok(())
}

#[cfg(windows)]
fn check_response_paths(build: &Path, targets: &str) -> Result<()> {
    use std::os::windows::ffi::OsStrExt;
    for line in targets.lines() {
        if let Some((object, _)) = line.rsplit_once(": ")
            && object.ends_with(".obj")
        {
            let path = build.join(object);
            anyhow::ensure!(
                path.as_os_str().encode_wide().count() + ".rsp".len() < 260,
                "The installation path is too long for Ninja. Choose a shorter folder closer to the drive root."
            );
        }
    }
    Ok(())
}

#[cfg(all(test, windows))]
#[test]
fn ninja_response_paths_include_the_rsp_suffix() {
    let target = "CMakeFiles/lollipop.dir/src/main.cpp.obj";
    let targets = format!("{target}: CXX_COMPILER\n");
    let limit = 260 - target.len() - "/.rsp".len();
    assert!(check_response_paths(Path::new(&"a".repeat(limit - 1)), &targets).is_ok());
    assert!(check_response_paths(Path::new(&"a".repeat(limit)), &targets).is_err());
}
