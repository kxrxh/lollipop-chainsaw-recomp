"""Check live display, effects, FPS and rollback behavior in an isolated game session."""

from pathlib import Path
import re
import shutil
import time

from .game_session import GameSession, new_output, test_arguments
from .test_control import read_text, request


def add_arguments(parser):
    test_arguments(parser, "live-settings")
    parser.add_argument("--save-directory", type=Path)


def main(args):
    root = new_output(args.output_directory)
    lab = root / "d3d12"
    lab.mkdir()
    if args.save_directory:
        shutil.copytree(args.save_directory, lab / "user")
    control, log = lab / "control", lab / "game.log"
    arguments = [f"--game_data_root={args.game_directory.resolve()}", f"--user_data_root={lab / 'user'}",
                 f"--cache_root={lab / 'cache'}", f"--log_file={log}", f"--lollipop_test_directory={control}",
                 "--lollipop_gpu_backend=d3d12", "--resolution_scale=1", "--window_hidden=true",
                 "--fullscreen=false", "--audio_mute=true", "--window_width=1280", "--window_height=720",
                 "--lollipop_fps=60", "--swap_post_effect=none", "--present_dither=false", "--lollipop_shadow_resolution=0",
                 "--lollipop_film_grain=true", "--lollipop_depth_of_field=true", "--lollipop_vignette=true",
                 "--store_shaders=false", "--render_target_path_d3d12=rov", "--d3d12_pipeline_creation_threads=4"]
    with GameSession(args.build_directory, arguments, control, log) as game:
        def bridge_ready():
            if not control.is_dir() or "Frame output" not in read_text(log):
                return False
            try:
                return request(control, "get lollipop_fps", timeout=0.5) == "ok 60"
            except RuntimeError:
                return False

        # The bridge deliberately ignores a command present on its first poll.
        game.wait(bridge_ready, 240, "Test bridge did not start")
        command = game.command
        for scale in (1, 2, 3, 1, 2):
            command(f"set resolution_scale {scale}")
            expected = f"ok {1280 * scale}x{720 * scale}"

            def capture_ready():
                try:
                    return command("capture") == expected
                except RuntimeError:
                    game.check()
                    return False

            game.wait(capture_ready, 180, f"Capture did not reach {expected}", interval=0.2)
            shutil.copy2(control / "capture.bmp", lab / f"scale-{scale}.bmp")
        for fps in (30, 60, 30, 60):
            if command(f"set lollipop_fps {fps}") != f"ok {fps}" or command("get lollipop_fps") != f"ok {fps}":
                raise RuntimeError(f"The selected {fps} FPS cap was not applied.")
            if float(command("get video_mode_refresh_rate").removeprefix("ok ")) != 60:
                raise RuntimeError("Frame cap change did not update the guest refresh.")
            game.log_contains("Guest refresh rate applied live: 60 Hz", 5)
        for fps in (90, 120):
            try:
                command(f"set lollipop_fps {fps}")
            except RuntimeError as error:
                if str(error) != "error invalid value":
                    raise
            else:
                raise RuntimeError(f"The retired {fps} FPS cap was accepted.")
            if command("get lollipop_fps") != "ok 60":
                raise RuntimeError("Rejecting a retired FPS cap changed the current cap.")
        for effect in ("fxaa", "fxaa_extreme", "none"):
            command(f"set swap_post_effect {effect}")
            game.wait(lambda: re.search(rf"Live anti-aliasing applied: {effect}(?:\n|$)", read_text(log)),
                      30, f"Live anti-aliasing did not apply {effect}")
        for value in ("true", "false"):
            command(f"set present_dither {value}")
            game.wait(lambda: command("presentation_state") == f"ok dither={value}",
                      5, "Presenter dithering state did not update")
        for shadow in (1024, 256, 512, 0, 1024, 0):
            offset = len(read_text(log))
            if command(f"set lollipop_shadow_resolution {shadow}") != f"ok {shadow}":
                raise RuntimeError("Live shadow resolution change was rejected.")
            game.log_contains(f"Character shadow resolution applied: {shadow or 128},", 15, offset)
            command("capture")
            shutil.copy2(control / "capture.bmp", lab / f"shadows-{shadow}.bmp")
        if "Live draw resolution scale applied: 3x3" not in read_text(log):
            raise RuntimeError("The live resolution scale change was not recorded.")

        def settings_ready():
            if command("game_settings_state").startswith("ok ready "):
                return True
            command("input 16 0 0 0 0 100")
            return False

        game.wait(settings_ready, 90, "Native options did not become ready", interval=0.25)
        command("set lollipop_pc_settings true")
        game.wait(lambda: "PC SETTINGS" in command("ui_state"), 5, "Settings did not open")

        def click(x, y):
            command(f"ui_mouse {x} {y} 1")
            time.sleep(0.12)
            command(f"ui_mouse {x} {y} 0")
            time.sleep(0.12)

        effects = ("lollipop_film_grain", "lollipop_depth_of_field", "lollipop_vignette")
        command("input_device keyboard")
        click(1080, 189)
        for y in (252, 293, 334):
            click(940, y)
        click(180, 592)
        for effect in effects:
            if command(f"get {effect}") != "ok false":
                raise RuntimeError(f"Effects page did not disable {effect}.")
        click(485, 592)
        click(180, 592)
        for effect in effects:
            if command(f"get {effect}") != "ok true":
                raise RuntimeError(f"Defaults did not restore {effect}.")
        click(155, 189)
        command("ui_key right 1")
        time.sleep(0.1)
        command("ui_key right 0")
        command("ui_mouse 180 590 1")
        time.sleep(0.1)
        command("ui_mouse 180 590 0")
        game.wait(lambda: command("get window_width") == "ok 1600", 5, "Display preview did not start")
        command("set lollipop_cheats_menu true")
        game.wait(lambda: command("get window_width") == "ok 1280", 17, "Cheats blocked the display rollback timer")
        expected = {"window_height": "720", "fullscreen": "false", "lollipop_pc_settings": "true", "lollipop_cheats_menu": "true"}
        if any(command(f"get {key}") != f"ok {value}" for key, value in expected.items()) or "CHEATS" not in command("ui_state"):
            raise RuntimeError("Display rollback changed active menus or failed to restore the display.")
        command("set lollipop_cheats_menu false")
        command("quit")
        game.clean_exit()
        print("d3d12 passed: live resolution, FPS, FXAA, dithering, shadows, effects and display rollback with Cheats open.")
    print(f"Evidence: {root}")
