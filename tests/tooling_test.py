"""Portable path, packaging, subprocess and test-bridge regressions."""

import ast
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tarfile
import tempfile
import threading
import time
import unittest
from unittest.mock import patch
import zipfile

from scripts import build_tools, launcher_build, pack_compiler, pack_sdk, run_game, sdk_build, sdk_package, test_control


class ToolingTest(unittest.TestCase):
    def test_player_archives_include_launcher_profile_at_the_root(self):
        with tempfile.TemporaryDirectory(prefix="lollipop release [1] Ж ") as directory:
            root = Path(directory)
            program = root / "launcher"
            program.write_bytes(b"launcher fixture")
            for windows in (True, False):
                output = launcher_build.release_archive(program, root, windows=windows)
                name = "Lollipop Chainsaw Launcher.exe" if windows else "lollipop-launcher"
                if windows:
                    with zipfile.ZipFile(output) as archive:
                        self.assertEqual(archive.read(name), b"launcher fixture")
                        for license in ("RecompAchievements", "rcheevos", "cJSON"):
                            self.assertEqual(archive.read(f"LICENSE.{license}"),
                                             (build_tools.ROOT / f"launcher/assets/LICENSE.{license}").read_bytes())
                        profile = archive.read("recomplauncher.json")
                else:
                    with tarfile.open(output) as archive:
                        self.assertEqual(archive.getmember(name).mode, 0o755)
                        self.assertEqual(archive.extractfile(name).read(), b"launcher fixture")
                        for license in ("RecompAchievements", "rcheevos", "cJSON"):
                            self.assertEqual(archive.extractfile(f"LICENSE.{license}").read(),
                                             (build_tools.ROOT / f"launcher/assets/LICENSE.{license}").read_bytes())
                        profile = archive.extractfile("recomplauncher.json").read()
                self.assertIn(name, json.loads(profile)["start"]["program"])
                self.assertEqual(profile, (build_tools.ROOT / "recomplauncher.json").read_bytes())

    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory(prefix="lollipop-tooling-")
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name) / "relocated project [1] Ж"
        self.root.mkdir()

    def test_manifest_escapes_paths_and_preserves_hooks_and_timestamp(self):
        template = build_tools.ROOT / "lollipop_manifest.toml"
        output = self.root / "out/codegen.toml"
        game, generated = self.root / "owner's $game files", self.root / "out/generated [2]"
        build_tools.write_manifest(template, output, game, generated)
        os.utime(output, (946684800, 946684800))
        build_tools.write_manifest(template, output, game, generated)
        self.assertEqual(output.stat().st_mtime, 946684800)
        expected = {"game_root": game, "file_path": game / "default.xex", "out_directory_path": generated}
        original, actual = template.read_text(), output.read_text(encoding="utf-8")
        for key, path in expected.items():
            match = re.search(rf"(?m)^{key}\s*= (.+)$", actual)
            self.assertEqual(json.loads(match[1]), path.resolve().as_posix())
        other = lambda text: [line for line in text.splitlines() if not re.match(r"(game_root|file_path|out_directory_path)\s*=", line)]
        self.assertEqual(other(original), other(actual))
        self.assertIn('game_root = "game"', original)
        self.assertIn('out_directory_path = "out/generated"', original)

    def test_configure_recovers_moved_or_unknown_compiler(self):
        build = self.root / "build"
        build.mkdir()
        compiler = self.root / "clang++"
        cache = build / "CMakeCache.txt"
        cache.write_text(f"CMAKE_HOME_DIRECTORY:INTERNAL={self.root.as_posix()}\nCMAKE_CXX_COMPILER:FILEPATH={compiler.as_posix()}\n", encoding="utf-8")
        self.assertEqual(build_tools.configure_options(self.root, build, compiler), [])
        self.assertEqual(build_tools.configure_options(self.root / "moved", build, compiler), ["--fresh"])
        self.assertEqual(build_tools.configure_options(self.root, build, compiler.with_name("new-clang++")), ["--fresh"])
        metadata = build / "CMakeFiles/4.1/CMakeCXXCompiler.cmake"
        metadata.parent.mkdir(parents=True)
        metadata.write_text('set(CMAKE_CXX_COMPILER_ID "")\n')
        self.assertEqual(build_tools.configure_options(self.root, build, compiler), ["--fresh"])

    def test_cli_from_arbitrary_directory_and_all_python_sources_parse(self):
        result = subprocess.run([sys.executable, str(build_tools.ROOT / "tools.py"), "--help"], cwd=self.root,
                                capture_output=True, text=True)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("pack-compiler", result.stdout)
        files = [build_tools.ROOT / "tools.py"]
        for directory in ("scripts", "tests"):
            files.extend((build_tools.ROOT / directory).glob("*.py"))
        for path in files:
            ast.parse(path.read_text(encoding="utf-8"), filename=str(path))

    def test_runtime_overrides_do_not_duplicate_flags(self):
        arguments = run_game.launch_arguments(self.root, self.root / "user", self.root / "cache",
                                              ["--game_data_root=other [2]", "--no-render_target_path_d3d12"])
        self.assertEqual(sum(a.startswith("--game_data_root=") for a in arguments), 1)
        self.assertNotIn("--render_target_path_d3d12=rov", arguments)
        self.assertIn("--game_data_root=other [2]", arguments)

    def test_game_logs_use_a_simple_path_and_keep_shader_and_explicit_logs_separate(self):
        with patch.object(run_game, "ROOT", self.root.resolve()):
            for precompile in (False, True):
                expected = self.root.resolve() / ("cache/shader-precompile.log" if precompile else "logs/lollipop.log")
                arguments = run_game.launch_arguments(self.root / "game", self.root / "user",
                                                      self.root / "cache", [], precompile)
                self.assertEqual([a for a in arguments if a.startswith("--log_file=")],
                                 [f"--log_file={expected}"])
                override = f"--log_file={self.root / 'custom crash.log'}"
                arguments = run_game.launch_arguments(self.root / "game", self.root / "user",
                                                      self.root / "cache", [override], precompile)
                self.assertEqual([a for a in arguments if a.startswith("--log_file=")], [override])
            build = self.root / "out/build"
            build.mkdir(parents=True)
            (build / build_tools.executable("lollipop")).write_bytes(b"fixture")
            parser = run_game.argparse.ArgumentParser()
            run_game.add_arguments(parser)
            with patch.object(run_game, "run") as run:
                run_game.main(parser.parse_args(["--build-directory", str(build)]))
            self.assertTrue((self.root / "logs").is_dir())
            self.assertIn(f"--log_file={self.root.resolve() / 'logs/lollipop.log'}", run.call_args.args[0])

    def test_linux_tool_discovery_needs_no_visual_studio(self):
        with patch.object(build_tools, "WINDOWS", False), patch.object(build_tools.shutil, "which", side_effect=lambda name, **kw: "/usr/bin/" + name), patch.object(build_tools, "run", return_value=subprocess.CompletedProcess([], 0, "clang version 20.1.8\n")):
            tools = build_tools.get_build_tools()
        self.assertEqual(tools.clangxx.name, "clang++")

    # CTest on Windows can drop empty Git config values while retaining their keys.
    @patch.dict(os.environ, GIT_CONFIG_COUNT="0")
    def test_sdk_patch_stack_can_resume_and_repeat_overlapping_edits(self):
        source = self.root / "sdk source"
        subprocess.run(["git", "init", "-q", source], check=True)
        file = source / "test.txt"
        file.write_bytes(b"first\n")
        patches = []
        for before, after in (("first", "second"), ("second", "third")):
            patch_file = self.root / f"{before}.patch"
            patch_file.write_text(f"--- a/test.txt\n+++ b/test.txt\n@@ -1 +1 @@\n-{before}\n+{after}\n",
                                  encoding="utf-8", newline="\n")
            patches.append(patch_file)
        sdk_build.apply_patches(source, patches[:1])
        sdk_build.apply_patches(source, patches)
        sdk_build.apply_patches(source, patches)
        self.assertEqual(file.read_text(), "third\n")
        file.write_text("local edit\n")
        with self.assertRaises(subprocess.CalledProcessError):
            sdk_build.apply_patches(source, patches)
        self.assertEqual(file.read_text(), "local edit\n")

    def test_linux_sdk_requires_all_player_libraries(self):
        sdk = self.root / "linux sdk"
        for name in pack_sdk.LINUX_REQUIRED:
            path = sdk / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text("fixture")
        (sdk / "lollipop-sdk.id").write_text(sdk_package.sdk_identity())
        output = self.root / "linux.zip"
        pack_sdk.package(sdk, output, linux=True)
        for library in ("librexhid.so", "libSDL3.so.0"):
            path = sdk / "lib" / library
            path.unlink()
            with self.assertRaisesRegex(RuntimeError, re.escape(library)):
                pack_sdk.package(sdk, output, linux=True)
            path.write_text("fixture")

    def sdk(self):
        sdk = self.root / "SDK [3]"
        for name in pack_sdk.REQUIRED:
            path = sdk / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text("fixture", encoding="utf-8")
        (sdk / "lollipop-sdk.id").write_text(sdk_package.sdk_identity(), encoding="utf-8")
        return sdk

    def test_sdk_is_reproducible_relocatable_and_keeps_notices(self):
        sdk = self.sdk()
        config = sdk / "lib/cmake/rexglue/rexglueConfig.cmake"
        config.write_text('file(GLOB _cmake_config_files "${CMAKE_CURRENT_LIST_DIR}/rexglueTargets-*.cmake")\n')
        logs = sdk / "bin/logs"
        logs.mkdir()
        (logs / "rexglue_123.log").write_text("private log")
        output = self.root / "sdk.zip"
        pack_sdk.package(sdk, output)
        digest = build_tools.sha256(output)
        os.utime(output, (946684800, 946684800))
        pack_sdk.package(sdk, output)
        self.assertEqual(build_tools.sha256(output), digest)
        self.assertEqual(output.stat().st_mtime, 946684800)
        with zipfile.ZipFile(output) as archive:
            self.assertNotIn("bin/logs/rexglue_123.log", archive.namelist())
            text = archive.read(config.relative_to(sdk).as_posix()).decode()
            self.assertEqual(text, 'set(_cmake_config_files "${CMAKE_CURRENT_LIST_DIR}/rexglueTargets-release.cmake")\n')
            self.assertIn("licenses/rexglue/LICENSE", archive.namelist())
        self.assertIn("file(GLOB", config.read_text())

    def test_sdk_rejects_wrong_identity_private_files_and_absolute_paths(self):
        sdk = self.sdk()
        marker = sdk / "lollipop-sdk.id"
        marker.write_text("outdated")
        with self.assertRaisesRegex(RuntimeError, "revision or patches"):
            pack_sdk.package(sdk, self.root / "sdk.zip")
        marker.write_text(sdk_package.sdk_identity())
        for name, contents, message in (("include/default.xex", "private", "game code"),
                                         ("bin/unexpected.dll", "extra", "game code"),
                                         ("cmake/host.cmake", 'set(path "C:/developer/sdk")', "absolute machine path")):
            path = sdk / name
            path.write_text(contents)
            with self.assertRaisesRegex(RuntimeError, message):
                pack_sdk.package(sdk, self.root / "sdk.zip")
            path.unlink()

    def test_compiler_is_reproducible_and_hardlinks_duplicate_tools(self):
        llvm = self.root / "llvm"
        (llvm / "bin").mkdir(parents=True)
        for name in pack_compiler.BINARIES:
            (llvm / "bin" / name).write_bytes(b"same test binary")
        include = llvm / "lib/clang/20/include"
        include.mkdir(parents=True)
        (include / "stddef.h").write_text("// fixture header\n")
        output = self.root / "llvm.tar.gz"
        version = subprocess.CompletedProcess([], 0, "clang version 20.1.8\nTarget: x86_64-pc-windows-msvc\n")
        with patch.object(pack_compiler, "run", return_value=version):
            pack_compiler.package(llvm, output)
            digest = build_tools.sha256(output)
            pack_compiler.package(llvm / "bin", output)
        self.assertEqual(build_tools.sha256(output), digest)
        with tarfile.open(output) as archive:
            self.assertTrue(archive.getmember("bin/clang++.exe").islnk())
            self.assertEqual(archive.extractfile("bin/clang++.exe").read(), b"same test binary")
            self.assertIn("licenses/LICENSE.LLVM", archive.getnames())
            self.assertNotIn(str(self.root), archive.extractfile("licenses/SOURCES.txt").read().decode())

    def test_bridge_ignores_unfinished_or_other_responses(self):
        control = self.root / "control"
        control.mkdir()
        (control / "response.txt").write_text("other\nok stale\n")
        errors = []

        def responder():
            try:
                deadline = time.monotonic() + 2
                while not (control / "command.txt").is_file():
                    if time.monotonic() >= deadline:
                        raise RuntimeError("Command was not published")
                    time.sleep(0.01)
                identifier, command = (control / "command.txt").read_text().splitlines()
                self.assertEqual(command, "get fps")
                (control / "response.txt").write_text(identifier + "\nok unfinished")
                time.sleep(0.05)
                (control / "response.txt").write_text(identifier + "\nok 60\n")
            except Exception as error:
                errors.append(error)

        thread = threading.Thread(target=responder)
        thread.start()
        try:
            self.assertEqual(test_control.request(control, "get fps", timeout=2), "ok 60")
        finally:
            thread.join(timeout=3)
        self.assertFalse(errors, errors)
        for command in ("", "get fps\nquit", "Ж" * 257):
            with self.assertRaises(ValueError):
                test_control.request(control, command)
        with self.assertRaisesRegex(RuntimeError, "timed out"):
            test_control.request(control, "get fps", timeout=0.05)
