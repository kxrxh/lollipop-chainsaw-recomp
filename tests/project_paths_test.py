"""Build a packaged launcher and its source kit from a relocated player directory."""

from pathlib import Path
import re
import sys
import tempfile
import zipfile

from scripts.build import default_sdk
from scripts.build_tools import ROOT, WINDOWS, executable, get_build_tools, host_tag, run
from scripts.sdk_package import RUNTIME


def add_arguments(parser):
    parser.add_argument("--rexglue-directory", type=Path, default=default_sdk() / "lib/cmake/rexglue")
    parser.add_argument("--generated-directory", type=Path, default=ROOT / "out/generated")
    parser.add_argument("--llvm-directory", type=Path)


def main(args):
    if host_tag() not in ("win-amd64", "linux-amd64"):
        print("Player-kit integration runs on x86-64 Windows and Linux.")
        return
    tools = get_build_tools(args.llvm_directory)
    sdk = args.rexglue_directory.resolve().parents[2]
    with tempfile.TemporaryDirectory(prefix="lc-") as temporary:
        root = Path(temporary)
        installer = root / "launcher output [1]" / executable("Lollipop Chainsaw Launcher")
        # Invoke the public entrypoint from outside the checkout.
        run([sys.executable, ROOT / "tools.py", "launcher", "--package", "--output", installer,
             "--sdk-directory", sdk, "--llvm-directory", tools.clangxx.parent], cwd=root, env=tools.env)
        if not installer.is_file():
            raise RuntimeError("Standalone launcher was not published.")
        if WINDOWS:
            run(["cargo", "test", "--locked", "--release", "--target", "x86_64-pc-windows-msvc",
                 "--target-dir", ROOT / "out/launcher/cargo", "--manifest-path", ROOT / "launcher/Cargo.toml",
                 "--test", "core", "packaging::bundled_sdk_installs_with_its_source_kit", "--", "--ignored"],
                cwd=root, env=dict(tools.env, LOLLIPOP_BUNDLE_WINDOWS="1"))
        cargo = ROOT / "out/launcher/cargo"
        if WINDOWS:
            cargo /= "x86_64-pc-windows-msvc"
        candidates = [path for path in (cargo / "release/build").rglob("kit.zip")
                      if any(part.startswith("lollipop-launcher") for part in path.parts)]
        if not candidates:
            raise RuntimeError("The launcher source kit was not generated.")
        kit = max(candidates, key=lambda path: path.stat().st_mtime)
        player_source = root / "player source & kit"
        # Keep '&' in allocator object paths instead of CMake shortening them to hashes.
        player_sdk = player_source / "SDK & [1] Ж"
        installation = "RecompLauncher installation & spaces Ж"
        build = root / installation / "recompdata/out/build/win"
        if WINDOWS:
            # At 150 UTF-16 units the former achievements .obj.rsp reached MAX_PATH.
            padding = max(0, 150 - len(str(build).encode("utf-16-le")) // 2)
            build = root / (installation + "x" * padding) / "recompdata/out/build/win"
        with zipfile.ZipFile(kit) as archive:
            names = archive.namelist()
            for name in ("VERSION", "THIRD_PARTY.md", "launcher/assets/LICENSE.LLVM",
                         "launcher/assets/LICENSE.Clang", "launcher/assets/LICENSE.LLD"):
                if name not in names:
                    raise RuntimeError(f"Game source kit is missing {name}")
            if any(re.search(r"^(game|user|cache|out|generated|tests|scripts|launcher/tests)/|\.(ps1|py|cs|csproj|xaml)$|default\.xex$|launcher/assets/(LICENSE\.(NET|Markdig)|NOTICES\.NET)$", name) for name in names):
                raise RuntimeError("Launcher payload contains private data, tests or development scripts.")
            archive.extractall(player_source)

        def configure(build, sdk):
            with zipfile.ZipFile(ROOT / "out/launcher/sdk.zip") as archive:
                archive.extractall(sdk)
            run([tools.cmake, "-S", player_source, "-B", build, "-G", "Ninja", f"-DCMAKE_MAKE_PROGRAM={tools.ninja}",
                 f"-DCMAKE_CXX_COMPILER={tools.clangxx}", f"-Drexglue_DIR={sdk / 'lib/cmake/rexglue'}",
                 f"-DLOLLIPOP_GENERATED_DIR={args.generated_directory.resolve()}", "-DBUILD_TESTING=OFF", "-DCMAKE_BUILD_TYPE=Release"], env=tools.env)
            targets = run([tools.ninja, "-C", build, "-t", "targets", "all"], env=tools.env, capture=True).stdout
            if WINDOWS:
                for source in ("rl_achievements.c", "rc_runtime.c"):
                    if f"{source}.obj:" not in targets:
                        raise RuntimeError(f"Missing achievements source in {build}: {source}")
                for obj in re.findall(r"^(.+\.obj): ", targets, re.M):
                    response = str(build / obj) + ".rsp"
                    if len(response.encode("utf-16-le")) // 2 >= 260:
                        raise RuntimeError(f"Ninja response path too long: {response}")
            return targets

        if WINDOWS:
            # At 75 units CMake used to retain one extra SDK path component,
            # leaving the shader helper's allocator .obj.rsp at 264 units.
            folder = "installation [clean]"
            padding = max(1, 75 - len(str(root / folder).encode("utf-16-le")) // 2 - 1)
            install = root / ("x" * padding) / folder
            configure(install / "out/build/win", install / "out/tools/sdk/0123456789abcdef")
        targets = configure(build, player_sdk)
        if re.search(r"(?m)^lollipop_([a-z_]*test|header_check|setup_check)(\.exe)?:", targets):
            raise RuntimeError("Player build includes development targets.")
        for helper in ("lollipop_shader_tool", "lollipop_dlc_tool"):
            commands = run([tools.ninja, "-C", build, "-t", "commands", helper], env=tools.env, capture=True).stdout
            if "rexglue_host_alloc_stub.cpp" not in commands:
                raise RuntimeError(f"Helper does not link the SDK allocator: {helper}")
        build_environment = tools.env
        if WINDOWS:
            # Keep only the supplied tools on PATH, as in a fresh launcher install.
            run([Path(tools.env["SYSTEMROOT"]) / "System32/chcp.com", "437"], env=tools.env)
            build_environment = dict(tools.env, PATH=";".join(map(str, (
                player_sdk / "bin", tools.clangxx.parent, tools.cmake.parent, tools.ninja.parent))))
        run([tools.cmake, "--build", build, "--parallel", "6", "--target",
             "lollipop", "lollipop_dlc_tool"], env=build_environment)
        if (build / executable("lollipop_shader_tool")).exists():
            raise RuntimeError("Player setup built the developer shader tool.")
        if WINDOWS and any(not (build / name).is_file() for name in RUNTIME):
            raise RuntimeError("Runtime staging failed at a long Unicode player path.")
