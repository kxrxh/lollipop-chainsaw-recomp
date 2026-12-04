use crate::{
    packages,
    tools::{Package, Tools},
};
mod cmake;
use anyhow::{Context, Result};
use std::{
    env, fs,
    path::{Path, PathBuf},
};
include!("toolchain_packages.rs");
const SDK_VERSION: &str = "10.0.26100.0";

pub struct Toolchain {
    pub compiler: PathBuf,
    pub cmake: PathBuf,
    pub ninja: PathBuf,
    pub arguments: Vec<String>,
}
fn parent(path: &Path, count: usize) -> Result<PathBuf> {
    let mut path = path;
    for _ in 0..count {
        path = path.parent().context("Invalid tool package layout")?;
    }
    Ok(path.to_owned())
}
fn quote(path: &Path) -> String {
    format!("\"{}\"", path.to_string_lossy().replace('\\', "/"))
}

pub fn compatible(name: &str, output: &str) -> bool {
    if name == "LLVM" {
        return regex::Regex::new(r"clang version 20\.1\.8\b").is_ok_and(|p| p.is_match(output));
    }
    let text = if name == "CMake" {
        output.strip_prefix("cmake version ").unwrap_or("")
    } else {
        output
    };
    let version = text
        .split_whitespace()
        .next()
        .and_then(|s| semver::Version::parse(s).ok());
    version.is_some_and(|v| {
        if name == "CMake" {
            v >= semver::Version::new(3, 25, 0) && v < semver::Version::new(4, 0, 0)
        } else {
            name == "Ninja"
                && v >= semver::Version::new(1, 11, 0)
                && v < semver::Version::new(2, 0, 0)
        }
    })
}
fn installed(tools: &Tools, package: &Package, cache: &Path) -> Option<PathBuf> {
    let exe = match package.name {
        "CMake" => "cmake.exe",
        "Ninja" => "ninja.exe",
        _ => return None,
    };
    let path = tools
        .env
        .get(std::ffi::OsStr::new("PATH"))
        .cloned()
        .or_else(|| env::var_os("PATH"))
        .unwrap_or_default();
    let mut folders: Vec<_> = env::split_paths(&path).collect();
    if package.name == "CMake"
        && let Some(p) = env::var_os("ProgramFiles")
    {
        folders.push(PathBuf::from(p).join("CMake/bin"));
    }
    folders.into_iter().map(|p| p.join(exe)).find(|p| {
        p.is_file()
            && tools
                .run(
                    p,
                    cache,
                    &["--version".into()],
                    "Checking installed build tools",
                )
                .is_ok_and(|s| compatible(package.name, &s))
    })
}
fn get_tool(tools: &Tools, package: &Package, cache: &Path) -> Result<PathBuf> {
    if let Some(path) = installed(tools, package, cache) {
        return Ok(path);
    }
    tools.get(package, cache, None)
}

pub fn prepare(
    tools: &mut Tools,
    cache: &Path,
    destination: &Path,
    runtime: &Path,
) -> Result<Toolchain> {
    if cfg!(target_os = "linux") {
        let find = |names: &[&str]| -> Result<PathBuf> {
            let path = env::var_os("PATH").unwrap_or_default();
            names
                .iter()
                .find_map(|name| {
                    env::split_paths(&path)
                        .map(|p| p.join(name))
                        .find(|p| p.is_file())
                })
                .with_context(|| format!("Install {} and restart the launcher.", names[0]))
        };
        let compiler = find(&["clang++-20", "clang++"])?;
        let version = tools.run(
            &compiler,
            destination,
            &["--version".into()],
            "Checking Clang",
        )?;
        anyhow::ensure!(
            version.contains("clang version 20.1.8"),
            "Game setup requires Clang 20.1.8."
        );
        return Ok(Toolchain {
            compiler,
            cmake: find(&["cmake"])?,
            ninja: find(&["ninja"])?,
            arguments: vec![],
        });
    }
    let discover_installed = env::var_os("LOLLIPOP_IGNORE_INSTALLED_TOOLS").as_deref()
        != Some(std::ffi::OsStr::new("1"));
    prepare_with_discovery(tools, cache, destination, runtime, discover_installed)
}

fn prepare_with_discovery(
    tools: &mut Tools,
    cache: &Path,
    destination: &Path,
    runtime: &Path,
    discover_installed: bool,
) -> Result<Toolchain> {
    crate::platform::require_game_support()?;
    fs::create_dir_all(cache)?;
    let inherited = if discover_installed {
        env::var_os("PATH").unwrap_or_default()
    } else {
        Default::default()
    };
    let mut search = vec![runtime.to_owned()];
    let mut visual_studios = Vec::new();
    if discover_installed && let Some(program_files) = env::var_os("ProgramFiles(x86)") {
        let finder =
            PathBuf::from(program_files).join("Microsoft Visual Studio/Installer/vswhere.exe");
        if finder.is_file()
            && let Ok(paths) = tools.run(
                &finder,
                destination,
                &[
                    "-all",
                    "-products",
                    "*",
                    "-requires",
                    "Microsoft.VisualStudio.Component.VC.Tools.x86.x64",
                    "-property",
                    "installationPath",
                ]
                .map(String::from),
                "Checking installed build tools",
            )
        {
            visual_studios = paths
                .lines()
                .map(PathBuf::from)
                .filter(|p| p.is_dir())
                .collect();
        }
    }
    for vs in &visual_studios {
        search.push(vs.join("Common7/IDE/CommonExtensions/Microsoft/CMake/CMake/bin"));
        search.push(vs.join("Common7/IDE/CommonExtensions/Microsoft/CMake/Ninja"));
    }
    search.extend(env::split_paths(&inherited));
    tools.env.insert("PATH".into(), env::join_paths(search)?);
    let compiler = packages::install_compiler(tools, cache)?;
    let cmake = cmake::prepare(tools, cache, discover_installed)?;
    let ninja = if discover_installed {
        get_tool(tools, &NINJA, cache)?
    } else {
        tools.get(&NINJA, cache, None)?
    };
    let mut vcs = Vec::new();
    for vs in &visual_studios {
        if let Ok(entries) = fs::read_dir(vs.join("VC/Tools/MSVC")) {
            vcs.extend(
                entries
                    .filter_map(Result::ok)
                    .map(|e| e.path())
                    .filter(|p| {
                        p.file_name()
                            .is_some_and(|n| n.to_string_lossy().starts_with("14.44."))
                            && p.join("include/vector").is_file()
                            && p.join("lib/x64/msvcrt.lib").is_file()
                    }),
            );
        }
    }
    vcs.sort();
    let (vc_include, vc_library) = if let Some(vc) = vcs.last() {
        (vc.join("include"), vc.join("lib/x64"))
    } else {
        (
            parent(&tools.get(&HEADERS, cache, None)?, 1)?,
            parent(&tools.get(&LIBRARIES, cache, None)?, 1)?,
        )
    };
    #[cfg(windows)]
    let mut sdk: Option<PathBuf> = None;
    #[cfg(not(windows))]
    let sdk: Option<PathBuf> = None;
    #[cfg(windows)]
    {
        if discover_installed
            && let Ok(roots) = winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE)
                .open_subkey("SOFTWARE\\Microsoft\\Windows Kits\\Installed Roots")
            && let Ok(path) = roots.get_value::<String, _>("KitsRoot10")
        {
            let candidate = PathBuf::from(path);
            if [
                format!("Include/{SDK_VERSION}/um/Windows.h"),
                format!("Include/{SDK_VERSION}/ucrt/stdlib.h"),
                format!("Lib/{SDK_VERSION}/um/x64/kernel32.lib"),
                format!("Lib/{SDK_VERSION}/ucrt/x64/ucrt.lib"),
                format!("bin/{SDK_VERSION}/x64/rc.exe"),
                format!("bin/{SDK_VERSION}/x64/mt.exe"),
            ]
            .iter()
            .all(|p| candidate.join(p).is_file())
            {
                sdk = Some(candidate);
            }
        }
    }
    let sdk_headers = if let Some(path) = &sdk {
        path.clone()
    } else {
        parent(&tools.get(&SDK_HEADERS, cache, None)?, 4)?
    };
    let sdk_libraries = if let Some(path) = sdk {
        path.join(format!("Lib/{SDK_VERSION}"))
    } else {
        parent(&tools.get(&SDK_LIBRARIES, cache, None)?, 3)?
    };
    let mut includes = vec![
        parent(&compiler, 2)?.join("lib/clang/20/include"),
        vc_include.clone(),
    ];
    includes.extend(
        ["ucrt", "shared", "um", "winrt", "cppwinrt"]
            .map(|p| sdk_headers.join(format!("Include/{SDK_VERSION}/{p}"))),
    );
    let libraries = [
        vc_library,
        sdk_libraries.join("um/x64"),
        sdk_libraries.join("ucrt/x64"),
    ];
    tools
        .env
        .insert("INCLUDE".into(), env::join_paths(&includes)?);
    tools.env.insert("LIB".into(), env::join_paths(&libraries)?);
    tools.env.insert("LIBPATH".into(), "".into());
    tools.env.insert(
        "VCToolsInstallDir".into(),
        parent(&vc_include, 1)?.into_os_string(),
    );
    tools
        .env
        .insert("WindowsSdkDir".into(), sdk_headers.clone().into_os_string());
    tools
        .env
        .insert("WindowsSDKVersion".into(), SDK_VERSION.into());
    for name in [
        "VCINSTALLDIR",
        "CL",
        "_CL_",
        "LINK",
        "_LINK_",
        "CFLAGS",
        "CXXFLAGS",
        "LDFLAGS",
        "RCFLAGS",
    ] {
        tools.env.insert(name.into(), "".into());
    }
    let mut search = vec![
        runtime.to_owned(),
        parent(&compiler, 1)?,
        parent(&cmake, 1)?,
        parent(&ninja, 1)?,
        sdk_headers.join(format!("bin/{SDK_VERSION}/x64")),
    ];
    search.extend(env::split_paths(&inherited));
    tools.env.insert("PATH".into(), env::join_paths(search)?);
    let flags = format!(
        "-nostdinc -fms-compatibility-version=19.44 -fms-runtime-lib=dll {}",
        includes
            .iter()
            .map(|p| format!("-isystem {}", quote(p)))
            .collect::<Vec<_>>()
            .join(" ")
    );
    let link = format!(
        "-nostdlib -fuse-ld=lld {}",
        libraries
            .iter()
            .map(|p| format!("-Wl,/libpath:{}", quote(p)))
            .collect::<Vec<_>>()
            .join(" ")
    );
    let arguments = vec![
        "-DCMAKE_FIND_USE_PACKAGE_REGISTRY=OFF".into(),
        "-DCMAKE_FIND_USE_SYSTEM_PACKAGE_REGISTRY=OFF".into(),
        format!("-DCMAKE_C_FLAGS={flags}"),
        format!("-DCMAKE_CXX_FLAGS={flags}"),
        format!("-DCMAKE_EXE_LINKER_FLAGS={link}"),
        format!("-DCMAKE_SHARED_LINKER_FLAGS={link}"),
        format!("-DCMAKE_MODULE_LINKER_FLAGS={link}"),
        format!(
            "-DCMAKE_LINKER={}",
            parent(&compiler, 1)?.join("lld-link.exe").display()
        ),
        format!(
            "-DCMAKE_RC_COMPILER={}",
            sdk_headers
                .join(format!("bin/{SDK_VERSION}/x64/rc.exe"))
                .display()
        ),
        format!(
            "-DCMAKE_MT={}",
            sdk_headers
                .join(format!("bin/{SDK_VERSION}/x64/mt.exe"))
                .display()
        ),
    ]
    .into_iter()
    .map(|s| s.replace('\\', "/"))
    .collect();
    tools.report(
        "Build tools ready",
        "Using existing tools and private packages; no system installation",
        100,
    );
    Ok(Toolchain {
        compiler,
        cmake,
        ninja,
        arguments,
    })
}

#[cfg(all(test, windows))]
mod tests;
