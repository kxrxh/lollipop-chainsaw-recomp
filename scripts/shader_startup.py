"""Check cold and warm shader preparation in a new cache and save directory."""

import re
import struct

from .build_tools import WINDOWS
from .game_session import GameSession, new_output, test_arguments
from .test_control import read_text


def add_arguments(parser):
    test_arguments(parser, "shader-startup")
    parser.add_argument("--bindless", action="store_true")
    parser.add_argument("--prepare-only", action="store_true")


def verify_vulkan_library(cache, expected):
    data = (cache / "shaders/shareable/565707D0.xsh").read_bytes()
    if data[:8] != b"XESH\x20\x26\x10\x17":
        raise RuntimeError("The Vulkan driver rejected the shader library version.")
    offset, count = 8, 0
    while offset < len(data):
        words = struct.unpack_from("<I", data, offset + 8)[0] & 0x7fffffff
        if not words:
            raise RuntimeError("Found an empty Vulkan shader record.")
        offset += 12 + 4 * words
        count += 1
    if offset != len(data) or count < expected:
        raise RuntimeError(f"Vulkan retained {count} of {expected} prepared shaders.")


def main(args):
    root = new_output(args.output_directory)
    for name in ("cold", "warm"):
        log, report, control = root / f"{name}.log", root / f"{name}-progress.txt", root / f"{name}-control"
        arguments = [f"--game_data_root={args.game_directory.resolve()}", f"--user_data_root={root / 'user'}",
                     f"--cache_root={root / 'cache'}", f"--log_file={log}",
                     f"--lollipop_shader_progress={report}", f"--lollipop_test_directory={control}",
                     "--store_shaders=true", "--window_hidden=true", "--fullscreen=false", "--audio_mute=true"]
        if WINDOWS:
            arguments += ["--gpu.driver=d3d12", "--render_target_path_d3d12=rov", "--d3d12_pipeline_creation_threads=4"]
            arguments += ["--gpu.d3d12.debug=false", "--gpu.d3d12.debug_markers=false"]
            arguments.append("--gpu.d3d12.dred=" + ("true" if name == "cold" else "false"))
        else:
            arguments += ["--gpu.driver=vulkan"]
        if args.prepare_only:
            arguments += ["--ui.driver=none", "--apu.driver=none", "--hid.drivers=none",
                          "--lollipop_precompile_only=true"]
        if args.bindless and not WINDOWS:
            raise ValueError("--bindless selects the D3D12 binding mode on Windows.")
        if args.bindless:
            arguments += ["--gpu.d3d12.bindless=true"]
        with GameSession(args.build_directory, arguments, control, log) as game:
            def ready():
                status, text = read_text(report), read_text(log)
                complete = bool(re.fullmatch(r"([1-9]\d*) \1 0 Complete\n", status))
                if re.match(r"^\d+ \d+ [1-9]\d* ", status):
                    raise RuntimeError(f"Shader preparation failed; see {log}")
                exited = game.process.poll() is not None
                if exited and (not args.prepare_only or not complete):
                    raise RuntimeError(f"{name} launch exited before completion; see {log}")
                if args.prepare_only:
                    return complete and exited
                if not complete or not control.is_dir() or (WINDOWS and "Frame output" not in text):
                    return False
                try:
                    game.command("capture")
                except RuntimeError as error:
                    if "No guest output frame is available" in str(error):
                        return False
                    raise
                return True

            game.wait(ready, 600, f"{name} launch timed out", interval=0.25, allow_exit=args.prepare_only)
            text = read_text(log)
            if WINDOWS:
                diagnostics = "DRED (Device Removed Extended Data) enabled" in text or "Failed to enable DRED" in text
                if diagnostics != (name == "cold") or ("GPU debug markers enabled" in text) != (name == "cold"):
                    raise RuntimeError(f"Unexpected D3D12 diagnostics with the debug layer off; see {log}")
            if args.prepare_only:
                game.clean_exit()
                if not WINDOWS:
                    verify_vulkan_library(root / "cache", int(read_text(report).split()[0]))
                if re.search(r"SDL video driver:|Frame output|Original game settings imported", text):
                    raise RuntimeError(f"Background preparation opened the UI or started gameplay; see {log}")
                print(f"{name}: prepared shaders without opening a game window.")
                continue
            if WINDOWS and len(re.findall(r"Created \d+ graphics pipelines .*from the storage", text)) != 1:
                raise RuntimeError(f"Expected exactly one pipeline preparation before gameplay; see {log}")
            if "Initializing shader storage for title" in text:
                raise RuntimeError(f"Shader storage was initialized a second time; see {log}")
            if WINDOWS and game.command("get gpu.d3d12.bindless") != "ok " + str(args.bindless).lower():
                raise RuntimeError("Unexpected resource binding mode.")
            if game.command("get gpu.xenos.async_shader_compilation") != "ok false":
                raise RuntimeError("Missing pipelines did not finish before drawing.")
            game.command("quit")
            game.clean_exit()
            print(f"{name}: prepared shaders once, reached gameplay and captured a frame.")
    print(f"Evidence: {root}")
