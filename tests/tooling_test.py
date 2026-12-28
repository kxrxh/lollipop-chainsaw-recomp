"""Portable path, packaging, subprocess and test-bridge regressions."""

import json
import os
from pathlib import Path
import re
import struct
import subprocess
import tarfile
import tempfile
import unittest
from unittest.mock import patch
import zipfile

from scripts import (build_tools, launcher_build, pack_compiler, pack_sdk, run_game, sdk_build,
                     sdk_package, shader_startup, test_control)


class ToolingTest(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory(prefix="lollipop-tooling-")
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name) / "relocated project [1] Ж"
        self.root.mkdir()

    def test_player_archives_include_the_launcher_profile_and_licenses(self):
        program = self.root / "launcher"
        program.write_bytes(b"launcher fixture")
        profile = (build_tools.ROOT / "recomplauncher.json").read_bytes()
        start = json.loads(profile)["start"]
        self.assertEqual(start["opens"], "game")
        self.assertEqual(start["args"][0], "--play")
        licenses = {f"LICENSE.{name}": (build_tools.ROOT / f"launcher/assets/LICENSE.{name}").read_bytes()
                    for name in ("RecompAchievements", "rcheevos", "cJSON")}
        for windows in (True, False):
            output = launcher_build.release_archive(program, self.root, windows=windows)
            name = "Lollipop Chainsaw Launcher.exe" if windows else "lollipop-launcher"
            self.assertIn(name, start["program"])
            expected = {name: b"launcher fixture", "recomplauncher.json": profile, **licenses}
            if windows:
                with zipfile.ZipFile(output) as archive:
                    actual = {key: archive.read(key) for key in expected}
            else:
                with tarfile.open(output) as archive:
                    self.assertEqual(archive.getmember(name).mode, 0o755)
                    actual = {key: archive.extractfile(key).read() for key in expected}
            self.assertEqual(actual, expected)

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

    def test_runtime_defaults_use_sdk_setting_names(self):
        root = self.root.resolve()
        for windows in (True, False):
            with patch.object(run_game, "WINDOWS", windows):
                arguments = run_game.launch_arguments(root, root / "user", root / "cache", [])
            expected = [f"--title.game_root={root}", f"--app.user_root={root / 'user'}",
                        f"--app.cache_root={root / 'cache'}", f"--log.file_name={build_tools.ROOT / 'logs/lollipop.log'}"]
            if windows:
                expected += ["--gpu.d3d12.pipeline_creation_threads=4", "--gpu.d3d12.render_target_path=rov"]
            self.assertCountEqual(arguments, expected)

    @patch.object(run_game, "WINDOWS", True)
    def test_runtime_overrides_do_not_duplicate_flags(self):
        for overrides in (
            ["--game_data_root=other [2]", "--user_data_root=user", "--cache_root=alternate",
             "--log_file=custom.log", "--d3d12_pipeline_creation_threads=2", "--no-render_target_path_d3d12"],
            ["--title.game_root", "other [2]", "--app.user_root=user", "--app.cache_root=alternate",
             "--log.file_name=custom.log", "--gpu.d3d12.pipeline_creation_threads=2", "--gpu.d3d12.render_target_path=rtv"],
            ["--paths.game_data_root=other", "--paths.user_data_root=user", "--paths.cache_root=alternate",
             "--log_file=custom.log", "--xenos.d3d12_pipeline_creation_threads=2", "--xenos.d3d12_render_target_path=rtv"],
        ):
            arguments = run_game.launch_arguments(self.root, self.root / "user", self.root / "cache", overrides)
            self.assertEqual(arguments, overrides)

    def test_game_creates_its_log_directory_and_shader_logs_stay_in_cache(self):
        with patch.object(run_game, "ROOT", self.root.resolve()):
            arguments = run_game.launch_arguments(self.root / "game", self.root / "user",
                                                  self.root / "cache", [], precompile=True)
            self.assertIn(f"--log.file_name={self.root.resolve() / 'cache/shader-precompile.log'}", arguments)
            build = self.root / "out/build"
            build.mkdir(parents=True)
            (build / build_tools.executable("lollipop")).write_bytes(b"fixture")
            parser = run_game.argparse.ArgumentParser()
            run_game.add_arguments(parser)
            with patch.object(run_game, "run") as run:
                run_game.main(parser.parse_args(["--build-directory", str(build)]))
            self.assertTrue((self.root / "logs").is_dir())
            self.assertIn(f"--log.file_name={self.root.resolve() / 'logs/lollipop.log'}", run.call_args.args[0])

    def test_d3d12_recordings_require_current_complete_unique_records(self):
        header = b"XEPSDXRO\xd0\x4c\x24\x44"
        record = bytes(76)
        shader_startup.verify_d3d12_recording(header + record + b"\x01" + record[1:], b"DXRO")
        for data in (header, header + bytes(72), header + record * 2,
                     b"XEPSDXRO\x20\x26\x12\x08" + record, b"XEPSDXRT" + header[8:] + record):
            with self.subTest(length=len(data), header=data[:12]), self.assertRaises(RuntimeError):
                shader_startup.verify_d3d12_recording(data, b"DXRO")

    def test_shader_preparation_only_queues_referenced_programs(self):
        data = (b"XEPSDXRO\xd0\x4c\x24\x44" + struct.pack("<5Q36x", 1, 25, 1, 0, 0)
                + struct.pack("<5Q36x", 2, 25, 2, 26, 1) + struct.pack("<5Q36x", 3, 25, 2, 26, 1))
        log = "Queued 2 shader programs, processed 3 variants (0 failed)"
        shader_startup.verify_d3d12_recording(data, b"DXRO", log)
        for invalid in ("", log.replace("2 shader", "3 shader"), log.replace("3 variants", "4 variants")):
            with self.subTest(log=invalid), self.assertRaises(RuntimeError):
                shader_startup.verify_d3d12_recording(data, b"DXRO", invalid)

    def test_shader_preparation_checks_the_final_counts(self):
        build = self.root / "build"
        build.mkdir()
        (build / build_tools.executable("lollipop")).touch()
        (build / "shader-precompile-v1.ready").touch()
        (build / "shader-precompile-headless-v1.ready").touch()
        parser = run_game.argparse.ArgumentParser()
        run_game.add_arguments(parser)
        args = parser.parse_args(["--build-directory", str(build), "--precompile-shaders",
                                  "--cache-directory", str(self.root / "cache")])
        with patch.object(run_game.subprocess, "Popen") as start, patch.object(run_game, "read_text") as read:
            process = start.return_value.__enter__.return_value
            process.poll.return_value = process.returncode = 0
            for record in ("1 1 0 Complete", "0 0 0 Unsupported"):
                read.return_value = record + "\n"
                run_game.main(args)
            for record in ("1 2 0 Complete", "0 0 0 Complete", "1 1 1 Complete", "1 1 0 Unsupported"):
                read.return_value = record + "\n"
                with self.assertRaises(RuntimeError):
                    run_game.main(args)
            process.returncode = 1
            read.return_value = "1 1 0 Complete\n"
            with self.assertRaises(RuntimeError):
                run_game.main(args)

    def test_pinned_sdk_patches_have_distinct_targets(self):
        owners = {}
        for patch_name in sdk_package.SDK_PATCHES:
            patch_text = (build_tools.ROOT / "patches" / patch_name).read_text(encoding="utf-8")
            for name in re.findall(r"^\+\+\+ b/(.+)$", patch_text, re.M):
                self.assertEqual(owners.setdefault(name, patch_name), patch_name, name)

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

    def test_linux_sdk_requires_player_libraries(self):
        sdk = self.sdk(pack_sdk.LINUX_REQUIRED)
        output = self.root / "linux.zip"
        pack_sdk.package(sdk, output, linux=True)
        for library in ("librexhid.so", "libSDL3.so.0"):
            path = sdk / "lib" / library
            path.unlink()
            with self.assertRaisesRegex(RuntimeError, re.escape(library)):
                pack_sdk.package(sdk, output, linux=True)
            path.write_text("fixture")

    def sdk(self, required=pack_sdk.REQUIRED):
        sdk = self.root / "SDK [3]"
        for name in required:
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
            self.assertIn("licenses/LICENSE", archive.namelist())
            self.assertIn("bin/rexglue-COPYING.txt", archive.namelist())
            self.assertIn("bin/rexglue-NOTICE.txt", archive.namelist())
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
        include = llvm / "lib/clang/22/include"
        include.mkdir(parents=True)
        (include / "stddef.h").write_text("// fixture header\n")
        output = self.root / "llvm.tar.gz"
        version = subprocess.CompletedProcess([], 0, "clang version 22.1.8\nTarget: x86_64-pc-windows-msvc\n")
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
        response = self.root / "response.txt"
        response.write_text("other\nok stale\n")
        replies = iter(["ok unfinished", "ok 60\n"])

        def respond(_):
            identifier, command = (self.root / "command.txt").read_text().splitlines()
            self.assertEqual(command, "get fps")
            response.write_text(f"{identifier}\n{next(replies)}")

        with patch.object(test_control.time, "sleep", side_effect=respond):
            self.assertEqual(test_control.request(self.root, "get fps"), "ok 60")

    def test_bridge_rejects_bad_commands_and_times_out(self):
        for command in ("", "get fps\nquit", "Ж" * 257):
            with self.assertRaises(ValueError):
                test_control.request(self.root, command)
        with self.assertRaisesRegex(RuntimeError, "timed out"):
            test_control.request(self.root, "get fps", timeout=0)
