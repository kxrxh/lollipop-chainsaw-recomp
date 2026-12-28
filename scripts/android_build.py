"""Build the Android ARM64 runtime and a debug-signed LC APK."""

import os
from pathlib import Path
from .build import default_sdk
from .build_tools import ROOT, executable, get_build_tools, run, write_manifest
from .game import validate_game
from .sdk_package import SDK_COMMIT, SDK_VERSION, sdk_identity


def add_arguments(parser):
    parser.add_argument("--game-directory", type=Path, default=ROOT / "game")
    parser.add_argument("--build-directory", type=Path, default=ROOT / "out/android")
    parser.add_argument("--source-directory", type=Path, default=ROOT / f"out/tools/rexglue-source-{SDK_VERSION}")
    parser.add_argument("--host-sdk-directory", type=Path, default=default_sdk())
    parser.add_argument("--runtime-build-directory", type=Path, default=ROOT / "out/build/android-sdk")
    parser.add_argument("--sdk-directory", type=Path, default=ROOT / f"out/sdk-{SDK_VERSION}-android")
    parser.add_argument("--android-home", type=Path, default=os.environ.get("ANDROID_HOME", ROOT / "out/tools/android"))
    parser.add_argument("--ndk-directory", type=Path, default=os.environ.get("ANDROID_NDK_HOME"))
    parser.add_argument("--llvm-directory", type=Path)
    parser.add_argument("--jobs", type=int, default=6)


def main(args):
    if args.jobs < 1:
        raise ValueError("--jobs must be positive.")
    game = args.game_directory.resolve()
    template = validate_game(game)
    home = args.android_home.resolve()
    ndk = (args.ndk_directory or home / "ndk/29.0.14206865").resolve()
    toolchain = ndk / "build/cmake/android.toolchain.cmake"
    if not toolchain.is_file() or not (home / "platforms/android-34/android.jar").is_file():
        raise RuntimeError("Install Android platform 34 and the NDK. Check --android-home and --ndk-directory.")
    source = args.source_directory.resolve()
    host = args.host_sdk_directory.resolve()
    generator = host / "bin" / executable("rexglue")
    stamp = host / "lollipop-sdk.id"
    if (not generator.is_file() or not stamp.is_file() or stamp.read_text().strip() != sdk_identity()
            or not (source / "CMakeLists.txt").is_file()
            or run(["git", "-C", source, "rev-parse", "HEAD"], capture=True).stdout.strip() != SDK_COMMIT):
        raise RuntimeError("Run python tools.py sdk first with the same ReXGlue source and host SDK paths.")

    tools = get_build_tools(args.llvm_directory)
    env = dict(tools.env, ANDROID_HOME=home.as_posix(), ANDROID_NDK_HOME=ndk.as_posix(),
               CMAKE_BUILD_PARALLEL_LEVEL=str(args.jobs))
    if env.get("JAVA_HOME"):
        env["PATH"] = str(Path(env["JAVA_HOME"]) / "bin") + os.pathsep + env["PATH"]
    cross = ["-G", "Ninja", f"-DCMAKE_MAKE_PROGRAM={tools.ninja}", f"-DCMAKE_TOOLCHAIN_FILE={toolchain}",
             "-DANDROID_ABI=arm64-v8a", "-DANDROID_PLATFORM=android-34", "-DANDROID_STL=c++_shared",
             "-DCMAKE_BUILD_TYPE=Release"]
    build = args.build_directory.resolve()
    runtime = args.runtime_build_directory.resolve()
    sdk = args.sdk_directory.resolve()
    if sdk == host:
        raise ValueError("Choose separate host and Android SDK installation directories.")
    run([tools.cmake, "-S", source, "-B", runtime, *cross, f"-DCMAKE_INSTALL_PREFIX={sdk}",
         f"-DREXGLUE_HOST_TOOL:FILEPATH={generator}", "-DREXGLUE_ENABLE_TRACY=OFF",
         "-DREXGLUE_BUILD_TESTS=OFF", "-DCMAKE_OBJECT_PATH_MAX=235"], env=env)
    # ReXGlue builds its shader compiler for the host. D8 34 needs Java 17
    # class files with parameter metadata even when the host uses a newer JDK.
    sdk_env = dict(env, CC=str(tools.clang), CXX=str(tools.clangxx),
                   JDK_JAVAC_OPTIONS="--release 17 -parameters")
    run([tools.cmake, "--build", runtime], env=sdk_env)
    run([tools.cmake, "--install", runtime, "--strip"], env=sdk_env)

    manifest = build / "codegen.toml"
    generated = build / "generated"
    write_manifest(template, manifest, game, generated)
    run([generator, "codegen", manifest], cwd=ROOT, env=env)
    run([tools.cmake, "-S", ROOT, "-B", build, *cross, f"-Drexglue_DIR={sdk / 'lib/cmake/rexglue'}",
         f"-DLOLLIPOP_GAME_DIR={game}", f"-DLOLLIPOP_MANIFEST={manifest}",
         f"-DLOLLIPOP_GENERATED_DIR={generated}"], env=env)
    run([tools.cmake, "--build", build, "--target", "lollipop_android"], env=env)
    print(build / "lollipop_android/Release/lollipop_android.apk")
