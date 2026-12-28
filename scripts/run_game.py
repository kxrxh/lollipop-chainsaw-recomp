"""Run the native game, or prepare shaders without starting gameplay."""

import argparse
import os
from pathlib import Path
import re
import subprocess
import time

from .build import default_build
from .build_tools import ROOT, WINDOWS, executable, run
from .test_control import read_text


# Names accepted by ReXGlue or the title for settings that this script supplies.
_DEFAULT_ALIASES = {
    "game_data_root": "title.game_root",
    "paths.game_data_root": "title.game_root",
    "user_data_root": "app.user_root",
    "paths.user_data_root": "app.user_root",
    "cache_root": "app.cache_root",
    "paths.cache_root": "app.cache_root",
    "log_file": "log.file_name",
    "d3d12_pipeline_creation_threads": "gpu.d3d12.pipeline_creation_threads",
    "xenos.d3d12_pipeline_creation_threads": "gpu.d3d12.pipeline_creation_threads",
    "render_target_path_d3d12": "gpu.d3d12.render_target_path",
    "xenos.d3d12_render_target_path": "gpu.d3d12.render_target_path",
    "vsync": "gpu.vsync",
    "resolution_scale": "lollipop.resolution_scale",
    "lollipop_resolution_scale": "lollipop.resolution_scale",
    "window_width": "ui.window_width",
    "window_height": "ui.window_height",
    "anisotropic_override": "gpu.anisotropic_override",
    "lollipop_film_grain": "lollipop.film_grain",
    "lollipop_fps": "lollipop.fps",
}


# Desktop-only launch overrides. Keep the saved profile and normal launcher unchanged.
_FAST_VULKAN_SCALES = {"1440p": 2, "4k": 3}
_FAST_VULKAN = {
    "gpu.driver": "vulkan",
    "lollipop.resolution_scale": 1,
    "lollipop.fps": 60,
    "lollipop.uncapped": "true",
    "gpu.frame_limit": 0,
    "gpu.vsync": "false",
    "gpu.vulkan.allow_present_mode_immediate": "false",
    "gpu.vulkan.native_render_targets": "true",
    "gpu.vulkan.native_draws": "true",
    "gpu.vulkan.submit_on_primary_buffer_end": "false",
    "gpu.xenos.clear_memory_page_state": "false",
    "gpu.xenos.exact_write_invalidation": "true",
    "gpu.xenos.occlusion_query_enable": "false",
}


def launch_arguments(game, user, cache, arguments, precompile=False, *, fast_vulkan=False):
    cache = Path(cache).resolve()
    defaults = {
        "title.game_root": Path(game).resolve(),
        "app.user_root": Path(user).resolve(),
        "app.cache_root": cache,
        "log.file_name": cache / "shader-precompile.log" if precompile else ROOT / "logs/lollipop.log",
    }
    if fast_vulkan:
        defaults.update(_FAST_VULKAN)
        if fast_vulkan is not True:
            scale = _FAST_VULKAN_SCALES[fast_vulkan]
            defaults["lollipop.resolution_scale"] = scale
            defaults["ui.window_width"] = 1280 * scale
            defaults["ui.window_height"] = 720 * scale
            # Use the material's sampler instead of forcing 16x filtering.
            defaults["gpu.anisotropic_override"] = -1
            if scale == 3:
                # The guest's grain pass adds red speckling to dark areas at 3x.
                defaults["lollipop.film_grain"] = "false"
    elif WINDOWS:
        defaults["gpu.d3d12.pipeline_creation_threads"] = 4
        defaults["gpu.d3d12.render_target_path"] = "rov"
    for argument in arguments:
        match = re.match(r"^--(?:no-)?([^=]+)(?:=|$)", argument)
        if match:
            defaults.pop(_DEFAULT_ALIASES.get(match[1], match[1]), None)
    return [f"--{key}={value}" for key, value in defaults.items()] + list(arguments)


def add_arguments(parser):
    parser.add_argument("--game-directory", type=Path, default=ROOT / "game")
    parser.add_argument("--user-directory", type=Path, default=ROOT / "user")
    parser.add_argument("--cache-directory", type=Path, default=ROOT / "cache")
    parser.add_argument("--build-directory", type=Path, default=default_build())
    parser.add_argument("--precompile-shaders", action="store_true")
    parser.add_argument("--fast-vulkan", nargs="?", const=True, default=False,
                        choices=tuple(_FAST_VULKAN_SCALES),
                        help="Run the experimental uncapped Vulkan profile at 720p by default.")
    parser.add_argument("game_arguments", nargs=argparse.REMAINDER, help="Runtime flags after --.")


def main(args):
    build = args.build_directory.resolve()
    program = build / executable("lollipop")
    if not program.is_file():
        raise RuntimeError("Game executable not found. Run python tools.py build first.")
    arguments = args.game_arguments
    if arguments[:1] == ["--"]:
        arguments = arguments[1:]
    arguments = launch_arguments(args.game_directory, args.user_directory, args.cache_directory,
                                 arguments, args.precompile_shaders, fast_vulkan=args.fast_vulkan)
    if not args.precompile_shaders:
        for argument in arguments:
            if argument.startswith(("--log.file_name=", "--log_file=")):
                Path(argument.partition("=")[2]).parent.mkdir(parents=True, exist_ok=True)
        run([program, *arguments])
        return
    if not (build / "shader-precompile-v1.ready").is_file():
        raise RuntimeError("Update or rebuild this installation before preparing shaders.")
    cache = args.cache_directory.resolve()
    cache.mkdir(parents=True, exist_ok=True)
    report = cache / "shader-precompile-progress.txt"
    report.write_bytes(b"")
    arguments += ["--lollipop.precompile_only=true", f"--lollipop.shader_progress={report}"]
    options = {"creationflags": subprocess.CREATE_NO_WINDOW} if WINDOWS else {}
    if (build / "shader-precompile-headless-v1.ready").is_file():
        arguments += ["--ui.driver=none"]
    else:
        arguments += ["--lollipop.window_hidden=true", "--ui.fullscreen=false"]
        if WINDOWS:
            options["env"] = {**os.environ, "SDL_VIDEO_DRIVER": "offscreen"}
    with subprocess.Popen([str(program), *arguments], **options) as process:
        previous = ""
        while process.poll() is None:
            status = read_text(report)
            if status != previous and re.fullmatch(r"\d+ \d+ \d+ [^\n]+\n", status):
                print("LollipopShaders " + status.strip(), flush=True)
                previous = status
            time.sleep(0.1)
        status = read_text(report)
        if not process.returncode and status == "0 0 0 Unsupported\n":
            print("Shader preparation skipped. D3D12 rasterizer ordered views are unavailable.")
            return
        if process.returncode or not re.fullmatch(r"([1-9]\d*) \1 0 Complete\n", status):
            print("\n".join(read_text(cache / "shader-precompile.log").splitlines()[-30:]))
            raise RuntimeError("Shader preparation did not finish. Check the runtime log before retrying.")
    print("Shaders ready")
