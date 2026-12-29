"""Portable path, packaging, subprocess and test-bridge regressions."""

import argparse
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

from scripts import (android_build, build_tools, launcher_build, pack_compiler, pack_sdk, run_game, sdk_build,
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

    def test_android_cross_build_uses_native_codegen_and_separate_outputs(self):
        parser = argparse.ArgumentParser()
        android_build.add_arguments(parser)
        paths = {name: self.root.resolve() / name for name in (
            "android-home", "ndk-directory", "source-directory", "host-sdk-directory",
            "build-directory", "runtime-build-directory", "sdk-directory", "game-directory")}
        args = parser.parse_args([item for name, path in paths.items() for item in ("--" + name, str(path))])
        generator = args.host_sdk_directory / "bin" / build_tools.executable("rexglue")
        for path in (generator, args.source_directory / "CMakeLists.txt",
                     args.android_home / "platforms/android-34/android.jar",
                     args.ndk_directory / "build/cmake/android.toolchain.cmake"):
            path.parent.mkdir(parents=True, exist_ok=True)
            path.touch()
        stamp = args.host_sdk_directory / "lollipop-sdk.id"
        tools = build_tools.BuildTools(Path("cmake"), Path("ctest"), Path("ninja"),
                                       Path("clang"), Path("clang++"), {})
        with patch.object(android_build, "validate_game", return_value=build_tools.ROOT / "lollipop_manifest.toml"), \
                patch.object(android_build, "get_build_tools", return_value=tools), \
                patch.object(android_build, "run") as run:
            with self.assertRaisesRegex(RuntimeError, "tools.py sdk"):
                android_build.main(args)
            run.assert_not_called()
            stamp.write_text(sdk_package.sdk_identity())
            run.return_value.stdout = sdk_package.SDK_COMMIT
            android_build.main(args)
        commands = [call.args[0] for call in run.call_args_list]
        configure = [cmd for cmd in commands if "-S" in cmd]
        self.assertEqual(len(configure), 2)
        for cmd in configure:
            self.assertIn("-DANDROID_ABI=arm64-v8a", cmd)
            self.assertIn("-DANDROID_PLATFORM=android-34", cmd)
        self.assertIn(f"-DREXGLUE_HOST_TOOL:FILEPATH={generator}", configure[0])
        self.assertIn(f"-DCMAKE_INSTALL_PREFIX={args.sdk_directory}", configure[0])
        self.assertIn([generator, "codegen", args.build_directory / "codegen.toml"], commands)
        self.assertIn(f"-DLOLLIPOP_GENERATED_DIR={args.build_directory / 'generated'}", configure[1])
        self.assertEqual(commands[-1][-2:], ["--target", "lollipop_android"])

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

    @patch.object(run_game, "WINDOWS", True)
    def test_fast_vulkan_is_temporary_and_respects_explicit_flags(self):
        parser = argparse.ArgumentParser()
        run_game.add_arguments(parser)
        self.assertFalse(parser.parse_args([]).fast_vulkan)
        self.assertTrue(parser.parse_args(["--fast-vulkan"]).fast_vulkan)
        overrides = ["--vsync=true", "--gpu.vulkan.native_draws=false", "--resolution_scale=2"]
        args = run_game.launch_arguments(self.root, self.root / "user", self.root / "cache",
                                         overrides, fast_vulkan=True)
        self.assertIn("--gpu.driver=vulkan", args)
        self.assertIn("--lollipop.uncapped=true", args)
        self.assertIn("--gpu.xenos.exact_write_invalidation=true", args)
        self.assertFalse(any(arg.startswith("--gpu.d3d12.") for arg in args))
        self.assertNotIn("--gpu.vsync=false", args)
        self.assertNotIn("--lollipop.resolution_scale=1", args)
        self.assertNotIn("--gpu.vulkan.native_draws=true", args)
        self.assertEqual(args[-len(overrides):], overrides)
        fresh = run_game.launch_arguments(self.root, self.root / "user", self.root / "cache",
                                         [], fast_vulkan=True)
        self.assertIn("--gpu.vulkan.native_draws=true", fresh)
        self.assertIn("--lollipop.resolution_scale=1", fresh)
        self.assertFalse(any(arg.startswith("--ui.window_") for arg in fresh))

    def test_fast_vulkan_resolution_presets_and_overrides(self):
        parser = argparse.ArgumentParser()
        run_game.add_arguments(parser)
        for preset, scale, width, height in (("1440p", 2, 2560, 1440), ("4k", 3, 3840, 2160)):
            with self.subTest(preset=preset):
                parsed = parser.parse_args(["--fast-vulkan", preset])
                args = run_game.launch_arguments(self.root, self.root / "user", self.root / "cache",
                                                 [], fast_vulkan=parsed.fast_vulkan)
                self.assertIn("--gpu.driver=vulkan", args)
                self.assertIn(f"--lollipop.resolution_scale={scale}", args)
                self.assertIn(f"--ui.window_width={width}", args)
                self.assertIn(f"--ui.window_height={height}", args)
                self.assertIn("--gpu.anisotropic_override=-1", args)
                self.assertFalse(any(arg.startswith("--lollipop.film_grain=") for arg in args))
        overrides = ["--lollipop_film_grain=true", "--anisotropic_override=5"]
        args = run_game.launch_arguments(self.root, self.root / "user", self.root / "cache",
                                         overrides, fast_vulkan="4k")
        self.assertNotIn("--lollipop.film_grain=false", args)
        self.assertNotIn("--gpu.anisotropic_override=-1", args)
        for overrides in (["--resolution_scale=1", "--window_width=1600", "--window_height=900"],
                          ["--lollipop_resolution_scale=1", "--ui.window_width", "1600",
                           "--ui.window_height=900"],
                          ["--lollipop.resolution_scale=1", "--ui.window_width=1600",
                           "--window_height", "900"]):
            with self.subTest(overrides=overrides):
                parsed = parser.parse_args(["--fast-vulkan", "4k", "--", *overrides])
                self.assertEqual(parsed.game_arguments, ["--", *overrides])
                args = run_game.launch_arguments(self.root, self.root / "user", self.root / "cache",
                                                 overrides, fast_vulkan=parsed.fast_vulkan)
                self.assertEqual(args[-len(overrides):], overrides)
                self.assertNotIn("--lollipop.resolution_scale=3", args)
                self.assertNotIn("--ui.window_width=3840", args)
                self.assertNotIn("--ui.window_height=2160", args)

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

    def test_vulkan_workers_require_queued_work_and_complete_frames(self):
        trace = self.root / "vulkan-workers.csv"
        header = ("frame_index,pipeline_cache_misses,pipelines_created_on_gpu_thread,"
                  "async_placeholder_draws_skipped,frames_skipped_incomplete\n")
        trace.write_text(header + "0,1,1,0,0\n1,3,1,0,0\n")
        shader_startup.verify_vulkan_workers(trace)
        for row in ("", "1,2,2,0,0", "1,2,1,1,0", "1,2,1,0,1"):
            trace.write_text(header + row)
            with self.subTest(row=row), self.assertRaises(RuntimeError):
                shader_startup.verify_vulkan_workers(trace)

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

    def test_native_vulkan_patch_uses_shared_sdk_shaders(self):
        name = "rexglue-native-vulkan.patch"
        self.assertEqual(sdk_package.SDK_PATCHES.count(name), 1)
        patch_text = (build_tools.ROOT / "patches" / name).read_text(encoding="utf-8")
        additions = {}
        path = None
        for line in patch_text.splitlines():
            if line.startswith("+++ b/"):
                path = line.removeprefix("+++ b/")
                self.assertNotIn(path, additions.keys())
                additions[path] = []
            elif path and line.startswith("+"):
                additions[path].append(line[1:].strip())

        base = "src/gpu/xenos/"
        cmake = "\n".join(additions[base + "CMakeLists.txt"])
        for source in ("vulkan/native_resolve_pipeline.cpp", "vulkan/lc_renderer.cpp"):
            self.assertIn(base + source, additions.keys())
            self.assertIn(source, cmake.splitlines())
        self.assertNotRegex(cmake, r"(?i)\b(?:glslc|CMAKE_ANDROID_NDK|ANDROID_NDK)\b")
        entries = re.findall(r"\bshaders/(\w+\.[vpc]s)=(\w+)", cmake)
        # Every stage in the patch must be compiled exactly once, including any new stages.
        self.assertCountEqual(
            [path for path in additions if path.endswith((".hlsl", ".vert", ".frag"))],
            [f"{base}shaders/{shader}.hlsl" for shader, _ in entries])
        shaders = {
            "native_resolve.ps": "kNativeResolvePS",
            "lc_draw.vs": "kLCDrawVS",
            "lc_video.ps": "kLCVideoPS",
            "lc_color.ps": "kLCColorPS",
            "lc_geometry.ps": "kLCGeometryPS",
        }
        for shader, symbol in shaders.items():
            with self.subTest(shader=shader):
                self.assertIn((shader, symbol), entries)
                source = "\n".join(additions[f"{base}shaders/{shader}.hlsl"])
                self.assertRegex(source, r"\bvoid\s+main\s*\(")
                # The SDK's host compiler supplies the GLSL version for both platforms.
                self.assertNotRegex(source, r"(?m)^#version\b")
                for include in re.findall(r'(?m)^#include\s+"(lc_\w+\.hlsli)"', source):
                    self.assertIn(f"{base}shaders/{include}", additions.keys())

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
