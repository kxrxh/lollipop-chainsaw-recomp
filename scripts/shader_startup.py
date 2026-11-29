"""Check cold and warm shader preparation in a new cache and save directory."""

import re

from .game_session import GameSession, new_output, test_arguments
from .test_control import read_text


def add_arguments(parser):
    test_arguments(parser, "shader-startup")
    parser.add_argument("--bindless", action="store_true")
    parser.add_argument("--prepare-only", action="store_true")


def main(args):
    root = new_output(args.output_directory)
    for name in ("cold", "warm"):
        log, report, control = root / f"{name}.log", root / f"{name}-progress.txt", root / f"{name}-control"
        arguments = [f"--game_data_root={args.game_directory.resolve()}", f"--user_data_root={root / 'user'}",
                     f"--cache_root={root / 'cache'}", f"--log_file={log}",
                     f"--lollipop_shader_progress={report}", f"--lollipop_test_directory={control}",
                     "--gpu.driver=d3d12", "--render_target_path_d3d12=rov", "--store_shaders=true",
                     "--d3d12_pipeline_creation_threads=4", "--window_hidden=true", "--fullscreen=false", "--audio_mute=true"]
        if args.prepare_only:
            arguments += ["--ui.driver=none", "--lollipop_precompile_only=true"]
        if args.bindless:
            arguments += ["--gpu.d3d12.bindless=true"]
        with GameSession(args.build_directory, arguments, control, log) as game:
            def ready():
                status, text = read_text(report), read_text(log)
                complete = bool(re.fullmatch(r"\d+ \d+ 0 Complete\n", status))
                if re.match(r"^\d+ \d+ [1-9]\d* ", status):
                    raise RuntimeError(f"Shader preparation failed; see {log}")
                exited = game.process.poll() is not None
                if exited and (not args.prepare_only or not complete):
                    raise RuntimeError(f"{name} launch exited before completion; see {log}")
                return complete and (exited if args.prepare_only else "Frame output" in text)

            game.wait(ready, 600, f"{name} launch timed out", interval=0.25, allow_exit=args.prepare_only)
            text = read_text(log)
            if args.prepare_only:
                game.clean_exit()
                if re.search(r"SDL video driver:|Frame output|Original game settings imported", text):
                    raise RuntimeError(f"Background preparation opened the UI or started gameplay; see {log}")
                print(f"{name}: prepared shaders without opening a game window.")
                continue
            if len(re.findall(r"Created \d+ graphics pipelines .*from the storage", text)) != 1:
                raise RuntimeError(f"Expected exactly one pipeline preparation before gameplay; see {log}")
            if "Initializing shader storage for title" in text:
                raise RuntimeError(f"Shader storage was initialized a second time; see {log}")
            if game.command("get gpu.d3d12.bindless") != "ok " + str(args.bindless).lower():
                raise RuntimeError("Unexpected resource binding mode.")
            if game.command("get gpu.xenos.async_shader_compilation") != "ok false":
                raise RuntimeError("Missing pipelines did not finish before drawing.")
            game.command("capture")
            game.command("quit")
            game.clean_exit()
            print(f"{name}: prepared shaders once, reached gameplay and captured a frame.")
    print(f"Evidence: {root}")
