"""Generate game code, build with CMake/Ninja and run CTest."""

from pathlib import Path
import sys
from .build_tools import ROOT, configure_options, executable, get_build_tools, host_tag, run, write_manifest
from .game import validate_game
from .sdk_package import SDK_VERSION


def default_sdk():
    suffix = "" if host_tag().startswith("win-") else f"-{host_tag()}"
    return ROOT / "out" / f"sdk-{SDK_VERSION}{suffix}"


def default_build():
    return ROOT / "out/build" / (host_tag() + "-release")


def add_arguments(parser):
    parser.add_argument("--game-directory", type=Path, default=ROOT / "game")
    parser.add_argument("--sdk-directory", type=Path, default=default_sdk())
    parser.add_argument("--generated-directory", type=Path, default=ROOT / "out/generated")
    parser.add_argument("--build-directory", type=Path, default=default_build())
    parser.add_argument("--llvm-directory", type=Path)
    parser.add_argument("--jobs", type=int, default=6)


def main(args):
    sdk, game = args.sdk_directory.resolve(), args.game_directory.resolve()
    generated, build = args.generated_directory.resolve(), args.build_directory.resolve()
    generator = sdk / "bin" / executable("rexglue")
    if not generator.is_file():
        raise RuntimeError("Run python tools.py sdk or supply --sdk-directory.")
    if args.jobs < 1:
        raise ValueError("--jobs must be positive.")
    template = validate_game(game)
    tools = get_build_tools(args.llvm_directory)
    manifest = build / "codegen.toml"
    write_manifest(template, manifest, game, generated)
    run([generator, "codegen", manifest], cwd=ROOT, env=tools.env)
    configure = [tools.cmake, *configure_options(ROOT, build, tools.clangxx),
                 "-S", ROOT, "-B", build, "-G", "Ninja",
                 f"-DCMAKE_MAKE_PROGRAM={tools.ninja}", f"-DCMAKE_CXX_COMPILER={tools.clangxx}",
                 f"-DCMAKE_PREFIX_PATH={sdk}", f"-Drexglue_DIR={sdk / 'lib/cmake/rexglue'}",
                 "-USDL3_DIR", f"-DLOLLIPOP_GAME_DIR={game}", f"-DLOLLIPOP_GENERATED_DIR={generated}",
                 f"-DLOLLIPOP_MANIFEST={manifest}", f"-DPython3_EXECUTABLE={sys.executable}",
                 "-DBUILD_TESTING=ON", "-DCMAKE_BUILD_TYPE=Release"]
    run(configure, env=tools.env)
    run([tools.cmake, "--build", build, "--parallel", str(args.jobs)], env=tools.env)
    run([tools.ctest, "--test-dir", build, "--output-on-failure"], env=tools.env)
