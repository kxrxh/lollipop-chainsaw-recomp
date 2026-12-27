"""Check live display, effects, FPS and rollback behavior in an isolated game session."""

import csv
from pathlib import Path
import re
import shutil
import time

from .frames import measure
from .game_session import GameSession, new_output, test_arguments
from .run_game import launch_arguments
from .test_control import read_text, request


def add_arguments(parser):
    test_arguments(parser, "live-settings")
    parser.add_argument("--save-directory", type=Path)


def check_frame_rate(path, fps):
    # The Windows SDK and Python use the same performance counter. Skip the transition.
    start = time.perf_counter_ns() // 1000 + 500_000
    result = measure(path, start_host_us=start, end_host_us=start + 1_000_000)
    actual = result["EffectiveFPS"]
    if result["Samples"] < fps * 0.8 or abs(actual - fps) > fps * 0.15:
        raise RuntimeError(f"Expected {fps} FPS, measured {actual} FPS over {result['Samples']} swaps.")


def main(args):
    root = new_output(args.output_directory)
    lab = root / "d3d12"
    lab.mkdir()
    if args.save_directory:
        shutil.copytree(args.save_directory, lab / "user")
    control, log = lab / "control", lab / "game.log"
    frames = lab / "frames.csv"
    arguments = launch_arguments(args.game_directory, lab / "user", lab / "cache", [
        f"--log.file_name={log}", f"--lollipop.test_directory={control}", f"--lollipop.perf_log_csv={frames}",
        "--gpu.driver=d3d12", "--lollipop.resolution_scale=1", "--lollipop.window_hidden=true",
        "--ui.fullscreen=false", "--apu.mute=true", "--ui.window_width=1280", "--ui.window_height=720",
        "--lollipop.fps=60", "--gpu.xenos.swap_post_effect=none", "--gpu.xenos.present_dither=false",
        "--lollipop.shadow_resolution=0", "--lollipop.film_grain=true", "--lollipop.depth_of_field=true",
        "--lollipop.vignette=true", "--gpu.xenos.store_shaders=false",
    ])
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

        def wait_for_scale(scale):
            expected = f"ok {1280 * scale}x{720 * scale}"

            def capture_ready():
                try:
                    return command("capture") == expected
                except RuntimeError:
                    game.check()
                    return False

            game.wait(capture_ready, 180, f"Capture did not reach {expected}", interval=0.2)

        for scale in (1, 2, 3, 1, 2):
            command(f"set resolution_scale {scale}")
            wait_for_scale(scale)
            shutil.copy2(control / "capture.bmp", lab / f"scale-{scale}.bmp")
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
        time.sleep(2)
        # Startup movies present at their own cadence. Measure the interactive title menu.
        game.wait(lambda: frames.is_file() and frames.stat().st_size > 0, 10, "No frame counters")
        for fps in (30, 60, 30, 60):
            if command(f"set lollipop_fps {fps}") != f"ok {fps}" or command("get lollipop_fps") != f"ok {fps}":
                raise RuntimeError(f"The selected {fps} FPS cap was not applied.")
            if float(command("get video_mode_refresh_rate").removeprefix("ok ")) != 60:
                raise RuntimeError("Frame cap change altered the guest refresh rate.")
            check_frame_rate(frames, fps)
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
        command("input_device gamepad")
        for buttons in (2, 4096):
            command(f"input {buttons} 0 0 0 0 120")
            time.sleep(0.5)
        game.wait(lambda: "PC SETTINGS" in command("ui_state"), 5, "Settings did not open")
        time.sleep(0.5)
        # Entering a category must not also adjust its first setting.
        for buttons in (4096, 8192, 8192):
            command(f"input {buttons} 0 0 0 0 120")
            time.sleep(0.3)
        game.wait(lambda: command("get lollipop_pc_settings") == "ok false", 5,
                  "Entering a category changed a setting or Back did not close native Options")
        time.sleep(0.5)
        command("input 4096 0 0 0 0 120")
        game.wait(lambda: command("get lollipop_pc_settings") == "ok true", 5,
                  "Native Options did not reopen")

        def click(x, y):
            bounds = re.search(r"PC SETTINGS ([\d.-]+),([\d.-]+) ([\d.-]+)x([\d.-]+)",
                               command("ui_state"))
            if not bounds:
                raise RuntimeError("Settings mouse target is unavailable.")
            left, top, width, height = map(float, bounds.groups())
            x, y = round(left + x * width / 1280), round(top + y * height / 720)
            command(f"ui_mouse {x} {y} 1")
            time.sleep(0.12)
            command(f"ui_mouse {x} {y} 0")
            time.sleep(0.12)

        command("input_device keyboard")
        # Simulate the driver's rollback notification after a successful UI save.
        # No GPU exhaustion or device loss is needed to exercise the recovery path.
        profile = lab / "user/pc-settings.toml"
        failures = int(command("get gpu.d3d12.resolution_scale_failures").removeprefix("ok "))
        click(300, 240)
        click(940, 150)
        click(220, 630)
        game.wait(lambda: 'resolution_scale = "3"' in read_text(profile), 5,
                  "Render resolution was not saved")
        # The host menu can accept input while the guest is still rebuilding render targets.
        wait_for_scale(3)
        # A late notification with no change to the requested axes must not disarm recovery.
        command(f"set gpu.d3d12.resolution_scale_failures {failures + 1}")
        click(300, 240)
        if 'resolution_scale = "3"' not in read_text(profile):
            raise RuntimeError("A stale rollback replaced the current resolution.")
        command("set resolution_scale 2")
        command(f"set gpu.d3d12.resolution_scale_failures {failures + 2}")
        game.wait(lambda: 'resolution_scale = "2"' in read_text(profile), 5,
                  "The rejected render resolution remained in the saved profile")
        wait_for_scale(2)
        effects = ("lollipop_film_grain", "lollipop_depth_of_field", "lollipop_vignette")
        click(300, 510)
        for y in (150, 220, 290):
            click(940, y)
        click(220, 630)
        for effect in effects:
            if command(f"get {effect}") != "ok false":
                raise RuntimeError(f"Effects page did not disable {effect}.")
        click(470, 630)
        click(220, 630)
        for effect in effects:
            if command(f"get {effect}") != "ok true":
                raise RuntimeError(f"Defaults did not restore {effect}.")
        command("capture")
        shutil.copy2(control / "capture.bmp", lab / "native-effects.bmp")
        command("input_device gamepad")
        # From the first row, Up wraps to Back; Options has no Quit Game slot.
        for buttons in (256, 1, 4096):
            command(f"input {buttons} 0 0 0 0 120")
            time.sleep(0.3)
        game.wait(lambda: command("get lollipop_pc_settings") == "ok false", 5,
                  "Footer navigation did not wrap to Back")
        time.sleep(0.5)
        command("input 4096 0 0 0 0 120")
        game.wait(lambda: command("get lollipop_pc_settings") == "ok true", 5,
                  "Native Options did not reopen after Back")

        def display_preferences():
            return re.findall(r"^(?:window_width|window_height|fullscreen) = .*", read_text(profile), re.M)

        before_preview = display_preferences()
        command("input_device keyboard")
        click(300, 180)
        click(940, 150)
        command("input_device gamepad")
        # Back leaves the list first, then opens Discard; cancelling keeps the draft.
        for buttons in (8192, 8192, 8192):
            command(f"input {buttons} 0 0 0 0 120")
            time.sleep(0.3)
        if command("get lollipop_pc_settings") != "ok true":
            raise RuntimeError("Cancelling Discard closed native Options.")
        command("input_device keyboard")
        click(220, 630)
        game.wait(lambda: command("get window_width") == "ok 1600", 5, "Display preview did not start")
        command("set lollipop_cheats_menu true")
        game.wait(lambda: command("get window_width") == "ok 1280", 17, "Cheats blocked the display rollback timer")
        expected = {"window_height": "720", "fullscreen": "false", "lollipop_pc_settings": "true", "lollipop_cheats_menu": "true"}
        if any(command(f"get {key}") != f"ok {value}" for key, value in expected.items()) or "CHEATS" not in command("ui_state"):
            raise RuntimeError("Display rollback changed active menus or failed to restore the display.")
        command("set lollipop_cheats_menu false")
        game.wait(lambda: "CHEATS" not in command("ui_state") and
                  "PC SETTINGS 0,0 1280x720" in command("ui_state"), 5,
                  "Settings did not regain input after closing Cheats")
        click(940, 630)
        click(710, 310)
        game.wait(lambda: command("get lollipop_pc_settings") == "ok false", 5,
                  "Discard did not close native Options")

        def press(buttons):
            command(f"input {buttons} 0 0 0 0 120")
            time.sleep(0.3)

        def open_options():
            # The host flag closes before the next game tick unloads the native
            # Options movie. Allow the same transition as the first reopen.
            time.sleep(0.5)
            command("input_device gamepad")
            press(4096)
            game.wait(lambda: command("get lollipop_pc_settings") == "ok true", 5,
                      "Native Options failed to reopen")

        # Repeated device switches and held closing keys must not leak input to the game.
        for cycle in range(8):
            open_options()
            if cycle % 2:
                command("input_device keyboard")
                command("ui_key escape 1")
                time.sleep(0.6)
                command("ui_key escape 0")
            else:
                command("input 8192 0 0 0 0 600")
                time.sleep(0.7)
            game.wait(lambda: command("get lollipop_pc_settings") == "ok false", 5,
                      "Repeated or held Back failed to close Options")

        open_options()
        command("input_device keyboard")
        click(300, 510)
        click(940, 150)
        if command("get lollipop_film_grain") != "ok true":
            raise RuntimeError("An uncommitted draft changed the running game.")
        command("input_device gamepad")
        for _ in range(3):
            press(8192)  # Leave list, request discard, then cancel.
        command("input_device keyboard")
        click(220, 630)
        game.wait(lambda: command("get lollipop_film_grain") == "ok false", 5,
                  "Cancelling Discard lost the effects draft")
        if display_preferences() != before_preview:
            raise RuntimeError("Saving an effect after rollback persisted temporary display overrides.")
        click(470, 630)
        click(220, 630)
        game.wait(lambda: command("get lollipop_film_grain") == "ok true", 5,
                  "Effects Defaults failed after cancelling Discard")
        click(940, 150)
        command("input_device gamepad")
        press(8192)
        press(8192)
        command("input_device keyboard")
        click(710, 310)
        game.wait(lambda: command("get lollipop_pc_settings") == "ok false", 5,
                  "Discard confirmation failed")
        if command("get lollipop_film_grain") != "ok true":
            raise RuntimeError("Discard applied an effects draft.")

        open_options()
        command("input_device keyboard")
        click(300, 180)
        click(940, 150)
        click(220, 630)
        game.wait(lambda: command("get window_width") == "ok 1600", 5,
                  "Display confirmation preview did not start")
        click(710, 310)
        game.wait(lambda: 'window_width = "1600"' in display_preferences(), 5,
                  "Confirming an explicit display change did not replace the launch override")
        click(940, 150)
        click(220, 630)
        game.wait(lambda: command("get window_width") == "ok 1920", 5,
                  "A second display preview did not start")
        click(710, 395)
        game.wait(lambda: command("get window_width") == "ok 1600", 5,
                  "Rejecting the second preview did not restore the confirmed display")
        click(940, 630)
        click(710, 310)
        game.wait(lambda: command("get lollipop_pc_settings") == "ok false", 5,
                  "Discard after display rejection failed")
        command("quit")
        game.clean_exit()
        # The last Xenos and prompt counters were lost when the SDK ran out of slots.
        with frames.open(encoding="utf-8", newline="") as stream:
            missing = {"memexport_readback_bytes", "memexport_readback_failures",
                       "prompt_replacements", "prompt_hash_bytes", "prompt_candidates",
                       "prompt_match_ns"}.difference(next(csv.reader(stream), []))
        if missing:
            raise RuntimeError(f"Missing profiling counters: {', '.join(sorted(missing))}")
        print("d3d12 passed: live graphics, scale rollback notification, effects, repeated navigation, held Back, draft cancellation/discard, "
              "display confirmation/rejection and rollback with Cheats open.")
    print(f"Evidence: {root}")
