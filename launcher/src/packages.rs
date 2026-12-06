use crate::{files, tools::Tools};
use anyhow::{Result, ensure};
use std::{
    fs,
    path::{Path, PathBuf},
};

include!(concat!(env!("OUT_DIR"), "/payload.rs"));
#[cfg(feature = "main-source")]
mod main_source;
#[cfg(feature = "main-source")]
pub use main_source::download_main_kit;
pub const SDK_COMMIT: &str = "a3e1d82678ca20d68d4837a8e9ee4652ff073745";
#[cfg(not(target_os = "linux"))]
pub const RUNTIME: &[&str] = &[
    "rexapp.dll",
    "rexapu.dll",
    "rexapu-sdl3.dll",
    "rexbase.dll",
    "rexfilesystem.dll",
    "rexgpu.dll",
    "rexgpu-xenos-d3d12.dll",
    "rexgpu-xenos-null.dll",
    "rexgpu-xenos-vulkan.dll",
    "rexhid.dll",
    "rexhid-sdl3.dll",
    "rexhid-xinput.dll",
    "rexkernel.dll",
    "rexppc.dll",
    "rexui.dll",
    "rexui-sdl3.dll",
    "rexxam.dll",
    "rexxbdm.dll",
    "SDL3.dll",
];
#[cfg(target_os = "linux")]
pub const RUNTIME: &[&str] = &[
    "librexapp.so",
    "librexapu.so",
    "librexapu-sdl3.so",
    "librexbase.so",
    "librexfilesystem.so",
    "librexgpu.so",
    "librexgpu-xenos-null.so",
    "librexgpu-xenos-vulkan.so",
    "librexhid.so",
    "librexhid-sdl3.so",
    "librexkernel.so",
    "librexppc.so",
    "librexui.so",
    "librexui-sdl3.so",
    "librexxam.so",
    "librexxbdm.so",
    "libSDL3.so.0",
];
pub const CPP_RUNTIME: &[&str] = &[
    "msvcp140.dll",
    "msvcp140_1.dll",
    "msvcp140_2.dll",
    "msvcp140_atomic_wait.dll",
    "msvcp140_codecvt_ids.dll",
    "vcruntime140.dll",
    "vcruntime140_1.dll",
    "vcruntime140_threads.dll",
    "concrt140.dll",
];
#[cfg(not(target_os = "linux"))]
const REQUIRED: &[&str] = &[
    "lollipop-sdk.id",
    "bin/rexglue.exe",
    "bin/msvcp140.dll",
    "bin/msvcp140_atomic_wait.dll",
    "bin/vcruntime140.dll",
    "bin/vcruntime140_1.dll",
    "include/rex/app/title_app.h",
    "include/renderdoc_app.h",
    "lib/rexapp.lib",
    "lib/rexfilesystem.lib",
    "lib/rexgpu.lib",
    "lib/rexhid.lib",
    "lib/rexui.lib",
    "lib/cmake/rexglue/rexglueConfig.cmake",
    "lib/cmake/rexglue/rexglueTargets-release.cmake",
    "lib/cmake/rexglue/rexglueModules-Release.cmake",
    "cmake/SDL3Config.cmake",
    "cmake/SDL3sharedTargets-release.cmake",
    "licenses/rexglue/LICENSE",
    "licenses/SOURCES.txt",
];

#[cfg(target_os = "linux")]
const REQUIRED: &[&str] = &[
    "lollipop-sdk.id",
    "bin/rexglue",
    "include/rex/app/title_app.h",
    "lib/cmake/rexglue/rexglueConfig.cmake",
    "licenses/rexglue/LICENSE",
    "licenses/SOURCES.txt",
];

pub fn extract_kit(cache: &Path) -> Result<PathBuf> {
    let folder = cache.join(&files::hash(KIT)[..16]);
    files::no_links(&folder)?;
    if folder.is_dir() {
        return Ok(folder);
    }
    fs::create_dir_all(cache)?;
    let stage = tempfile::tempdir_in(cache)?;
    files::extract_zip(KIT, stage.path())?;
    match files::move_directory(stage.path(), &folder) {
        Ok(()) => (),
        Err(_) if folder.is_dir() => (),
        Err(e) => return Err(e),
    }
    Ok(folder)
}

pub fn sdk_identity(kit: &Path) -> Result<String> {
    let mut identity = SDK_COMMIT.to_owned();
    for patch in [
        "rexglue-fixes",
        "rexglue-shader-precompile",
        "rexglue-live-settings",
        "rexglue-input",
        "rexglue-game",
        "rexglue-unicode",
        "rexglue-shader-cancel",
        "rexglue-readback-lifetime",
        "rexglue-descriptor-heaps",
        "rexglue-dred",
        "rexglue-dxbc-bounds",
        "rexglue-achievement-toast",
        "rexglue-native-pso-cache",
        "rexglue-shader-validation",
        "rexglue-shader-packets",
        "rexglue-memexport-ranges",
    ] {
        identity.push('\n');
        identity.push_str(&files::hash_file(
            &kit.join(format!("patches/{patch}.patch")),
        )?);
    }
    Ok(files::hash(identity.as_bytes())[..16].into())
}

fn validate_sdk(path: &Path, identity: &str) -> Result<()> {
    ensure!(
        REQUIRED.iter().all(|name| path.join(name).is_file())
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
        [
            "msvcp140.dll",
            "msvcp140_atomic_wait.dll",
            "vcruntime140.dll",
            "vcruntime140_1.dll"
        ]
        .iter()
        .all(|name| source.join(name).is_file()),
        "The C++ runtime files are incomplete. Retry to download the missing runtime package."
    );
    fs::create_dir_all(destination)?;
    for name in CPP_RUNTIME {
        let file = source.join(name);
        if file.is_file() {
            fs::copy(file, destination.join(name))?;
        }
    }
    Ok(())
}
