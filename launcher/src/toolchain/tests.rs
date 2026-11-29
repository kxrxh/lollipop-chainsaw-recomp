use super::*;
use std::sync::Arc;

#[test]
#[ignore = "requires bundled SDK/compiler payloads and internet access"]
fn packaged_tools_build_without_installed_development_tools() {
    assert!(
        !packages::SDK.is_empty() && !packages::COMPILER.is_empty(),
        "Run with LOLLIPOP_BUNDLE_WINDOWS=1 after packaging the SDK and compiler"
    );
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../out/launcher")
        .join(format!(
            "toolchain-smoke-{} [tools]",
            uuid::Uuid::new_v4().simple()
        ));
    fs::create_dir_all(&root).unwrap();
    eprintln!("Build tools evidence: {}", root.display());
    let kit = packages::extract_kit(&root.join("kit")).unwrap();
    let sdk = packages::install_sdk(&kit, &root).unwrap();
    let runtime = sdk.join("bin");
    let mut tools = Tools::new(
        Arc::new(|p| eprintln!("{} / {}", p.activity, p.status)),
        &root.join("tools.log"),
    )
    .unwrap();
    let cache = root.join("out/tools/packages");
    let toolchain = prepare_with_discovery(&mut tools, &cache, &root, &runtime, false).unwrap();
    for tool in [&toolchain.compiler, &toolchain.cmake, &toolchain.ninja] {
        assert!(
            tool.starts_with(&cache),
            "Used an installed build tool: {}",
            tool.display()
        );
    }
    for name in ["INCLUDE", "LIB", "WindowsSdkDir", "VCToolsInstallDir"] {
        for path in env::split_paths(&tools.env[std::ffi::OsStr::new(name)]) {
            assert!(
                path.starts_with(&cache),
                "Used installed headers or libraries: {}",
                path.display()
            );
        }
    }
    tools
        .run(
            &runtime.join("rexglue.exe"),
            &root,
            &["--version".into()],
            "Checking bundled SDK",
        )
        .unwrap();
    let source = root.join("source [C++23]");
    fs::create_dir_all(&source).unwrap();
    fs::write(
        source.join("CMakeLists.txt"),
        r#"
cmake_minimum_required(VERSION 3.25)
project(LauncherToolchainSmoke LANGUAGES CXX RC)
set(CMAKE_CXX_STANDARD 23)
find_package(rexglue 0.11.0 EXACT REQUIRED CONFIG)
add_executable(smoke main.cpp app.rc)
target_link_libraries(smoke PRIVATE rex::base)
rexglue_configure_target(smoke)
"#,
    )
    .unwrap();
    fs::write(
        source.join("main.cpp"),
        r#"
#include <windows.h>
#include <filesystem>
#include <iostream>
#include <span>
#include <thread>
#include <vector>
#include <rex/platform/file.h>
int main() {
  std::vector<int> values{30, 60};
  std::span<const int> rates(values);
  std::jthread worker([] {});
  if (rates.size() != 2 || rex::platform::GetExecutableFolder().empty() ||
      !FindResourceW(nullptr, MAKEINTRESOURCEW(101), MAKEINTRESOURCEW(10))) return 1;
  std::cout << "Bundled SDK, C++23, Windows resources and runtime work\n";
}
"#,
    )
    .unwrap();
    fs::write(source.join("app.rc"), "101 RCDATA { 30, 60 }\n").unwrap();
    let build = root.join("build");
    let mut arguments = vec![
        "-S".into(),
        source.to_string_lossy().into_owned(),
        "-B".into(),
        build.to_string_lossy().into_owned(),
        "-G".into(),
        "Ninja".into(),
        format!("-DCMAKE_MAKE_PROGRAM={}", toolchain.ninja.display()),
        format!("-DCMAKE_CXX_COMPILER={}", toolchain.compiler.display()),
        format!("-Drexglue_DIR={}", sdk.join("lib/cmake/rexglue").display()),
        "-DCMAKE_BUILD_TYPE=Release".into(),
    ];
    arguments.extend(toolchain.arguments);
    tools
        .run(
            &toolchain.cmake,
            &root,
            &arguments,
            "Configuring clean build",
        )
        .unwrap();
    tools
        .run(
            &toolchain.cmake,
            &root,
            &[
                "--build".into(),
                build.to_string_lossy().into_owned(),
                "--parallel".into(),
                "2".into(),
            ],
            "Building with provided tools",
        )
        .unwrap();
    packages::copy_runtime(&runtime, &build).unwrap();
    let output = tools
        .run(
            &build.join("smoke.exe"),
            &root,
            &[],
            "Checking built program",
        )
        .unwrap();
    assert!(output.contains("Bundled SDK, C++23, Windows resources and runtime work"));
}
