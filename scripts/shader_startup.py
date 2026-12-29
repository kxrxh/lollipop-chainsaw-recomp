"""Check cold and warm shader preparation in a new cache and save directory."""

import csv
import re
import struct

from .build_tools import WINDOWS
from .game_session import GameSession, new_output, test_arguments
from .run_game import launch_arguments
from .test_control import read_text


def add_arguments(parser):
    test_arguments(parser, "shader-startup")
    parser.add_argument("--bindless", action="store_true")
    parser.add_argument("--prepare-only", action="store_true")
    parser.add_argument("--switch-backends", action="store_true",
                        help="Exercise RTV and Vulkan replay in one isolated Windows cache")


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


def verify_d3d12_recording(data, api, preparation_log=None):
    # CombineVersions with the default fast vertex math and texture fetch modes.
    header = b"XEPS" + api + struct.pack(">I", (0x20261222 + 0x20261222) | 0x90000000)
    # Description hash, vertex and pixel program hashes and their modifications.
    record = struct.Struct("<5Q36x")
    if not data.startswith(header) or len(data) <= len(header) or (len(data) - len(header)) % record.size:
        raise RuntimeError("Missing, outdated or incomplete D3D12 pipeline records after shutdown.")
    keys, variants = set(), set()
    for key, vs, vs_mod, ps, ps_mod in record.iter_unpack(memoryview(data)[len(header):]):
        if key in keys:
            raise RuntimeError("Duplicated D3D12 pipeline records after shutdown.")
        keys.add(key)
        if preparation_log is not None:
            variants.add((vs, vs_mod))
            if ps:
                variants.add((ps, ps_mod))
    if preparation_log is not None:
        programs = len({shader for shader, _ in variants})
        expected = f"Queued {programs} shader programs, processed {len(variants)} variants (0 failed)"
        if expected not in preparation_log:
            raise RuntimeError(f"Shader preparation did not match saved pipelines. Expected '{expected}'.")


def verify_vulkan_workers(trace):
    # A cold run must queue work and still present complete frames.
    misses, immediate = 0, 0
    with trace.open(newline="") as stream:
        for row in csv.DictReader(stream):
            if int(row["async_placeholder_draws_skipped"]) or int(row["frames_skipped_incomplete"]):
                raise RuntimeError(f"Vulkan skipped work on frame {row['frame_index']}. See {trace}")
            misses += int(row["pipeline_cache_misses"])
            immediate += int(row["pipelines_created_on_gpu_thread"])
    if misses <= immediate:
        raise RuntimeError(f"No Vulkan pipelines reached the creation workers. See {trace}")


def check_renderer_switch(args, root):
    cache = root / "cache"
    shareable = cache / "shaders/shareable"
    rtv = shareable / "565707D0.rtv.d3d12.xpso"
    library = cache / "shaders/disc-library.xsh"
    trace = root / "vulkan-workers.csv"
    for name in ("rtv", "vulkan-workers", "vulkan", "rtv-return", "vulkan-repair", "rtv-retry"):
        vulkan = name.startswith("vulkan")
        workers = name == "vulkan-workers"
        asynchronous = "false" if workers else "true"
        log, progress, control = root / f"{name}.log", root / f"{name}.txt", root / name
        flags = [f"--log.file_name={log}", f"--lollipop.shader_progress={progress}",
                 f"--lollipop.test_directory={control}", "--gpu.xenos.store_shaders=true",
                 "--lollipop.window_hidden=true", "--ui.fullscreen=false", "--apu.mute=true",
                 f"--gpu.xenos.async_shader_compilation={asynchronous}"]
        if workers:
            flags.extend(["--gpu.vulkan.native_draws=true", "--gpu.vulkan.pipeline_creation_threads=2",
                          f"--perf.counters_csv={trace}"])
        if vulkan:
            flags.append("--gpu.driver=vulkan")
        else:
            flags.extend(["--gpu.driver=d3d12", "--gpu.d3d12.render_target_path=rtv",
                          "--gpu.d3d12.bindless=true"])
        if name == "vulkan-repair":
            # Drop one whole record. All remaining per-program checksums are still valid.
            words = struct.unpack_from("<I", original, 16)[0] & 0x7fffffff
            library.write_bytes(original[:8] + original[20 + 4 * words:])
        arguments = launch_arguments(args.game_directory, root / "user", cache, flags)
        with GameSession(args.build_directory, arguments, control, log) as game:
            def captured():
                if not control.is_dir() or not read_text(progress).strip().endswith(("Complete", "Unsupported")):
                    return False
                try:
                    return game.command("capture").startswith("ok ")
                except RuntimeError as error:
                    if "No guest output frame is available" in str(error):
                        return False
                    raise

            game.wait(captured, 600, "Renderer did not reach a frame", interval=0.25)
            if game.command("get gpu.xenos.async_shader_compilation") != f"ok {asynchronous}":
                raise RuntimeError(f"Unexpected shader compilation setting for {name}.")
            if workers:
                # The first frame can contain just one synchronous transfer.
                game.log_contains("LC native Vulkan color draws: 1", 60)
            if not vulkan and game.command("get gpu.d3d12.bindless") != "ok true":
                raise RuntimeError("D3D12 bindless rendering was not enabled.")
            game.command("quit")
            game.clean_exit()
        status = read_text(progress).strip()
        if vulkan:
            if not re.fullmatch(r"([1-9]\d*) \1 0 Complete", status):
                raise RuntimeError(f"Vulkan preparation failed. See {log}")
            verify_vulkan_library(cache, int(status.split()[0]))
            if workers:
                verify_vulkan_workers(trace)
                original = library.read_bytes()
            elif library.read_bytes() != original:
                raise RuntimeError("A changed disc shader library was not rebuilt.")
        elif status != "0 0 0 Unsupported":
            raise RuntimeError(f"Expected RTV without ROV preparation. See {log}")
        if name == "rtv":
            recording = rtv.read_bytes()
            verify_d3d12_recording(recording, b"DXRT")
        elif not rtv.read_bytes().startswith(recording):
            raise RuntimeError(f"Lost RTV recordings after {name}. See {log}")
        print(f"{name} passed with {status}")
    print(f"Evidence: {root}")


def main(args):
    if args.switch_backends:
        if not WINDOWS or args.prepare_only or args.bindless:
            raise ValueError("--switch-backends runs both renderers on Windows and sets its own binding mode.")
        return check_renderer_switch(args, new_output(args.output_directory))
    root = new_output(args.output_directory)
    for name in ("cold", "warm"):
        log, report, control = root / f"{name}.log", root / f"{name}-progress.txt", root / f"{name}-control"
        arguments = launch_arguments(args.game_directory, root / "user", root / "cache", [
            f"--log.file_name={log}", f"--lollipop.shader_progress={report}", f"--lollipop.test_directory={control}",
            "--gpu.xenos.store_shaders=true", "--lollipop.window_hidden=true", "--ui.fullscreen=false", "--apu.mute=true",
        ])
        if WINDOWS:
            arguments += ["--gpu.driver=d3d12"]
            arguments += ["--gpu.d3d12.debug=false", "--gpu.d3d12.debug_markers=false"]
            arguments.append("--gpu.d3d12.dred=" + ("true" if name == "cold" else "false"))
        else:
            arguments += ["--gpu.driver=vulkan"]
        if args.prepare_only:
            arguments += ["--ui.driver=none", "--apu.driver=none", "--hid.drivers=none",
                          "--lollipop.precompile_only=true"]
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
                if WINDOWS:
                    recording = root / "cache/shaders/shareable/565707D0.rov.d3d12.xpso"
                    verify_d3d12_recording(recording.read_bytes(), b"DXRO", text)
                else:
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
            if WINDOWS and name == "warm":
                # The first visit to a different scale should only build PSOs used by draws.
                scale = 2 if game.command("get resolution_scale") == "ok 1" else 1
                offset = len(text)
                game.command(f"set resolution_scale {scale}")
                game.log_contains(f"Live draw resolution scale applied: {scale}x{scale}", 60, offset)
                game.log_contains(f"Frame output {1280 * scale}x{720 * scale}", 30, offset)
                if re.search(r"Created \d+ graphics pipelines .*from the storage", read_text(log)[offset:]):
                    raise RuntimeError(f"Live scaling replayed the full pipeline library. See {log}")
                game.wait(lambda: game.command("capture") == f"ok {1280 * scale}x{720 * scale}",
                          30, "Guest frame did not reach the new resolution")
            game.command("quit")
            game.clean_exit()
            if WINDOWS:
                recording = root / "cache/shaders/shareable/565707D0.rov.d3d12.xpso"
                verify_d3d12_recording(recording.read_bytes(), b"DXRO")
            print(f"{name}: prepared shaders once, reached gameplay and captured a frame.")
    print(f"Evidence: {root}")
