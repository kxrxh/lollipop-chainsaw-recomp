"""Install and start LC on Android, optionally copying a disc on first install."""

import os
from pathlib import Path
import subprocess
import uuid

from .build_tools import ROOT, executable, run
from .game import validate_game

PACKAGE = "org.lcrecomp.lollipop"
FILES = f"/storage/emulated/0/Android/data/{PACKAGE}/files"
GAME = f"{FILES}/game"


def add_arguments(parser):
    sdk = Path(os.environ.get("ANDROID_HOME", ROOT / "out/tools/android"))
    adb = sdk / "platform-tools" / executable("adb")
    parser.add_argument("--adb", default=adb if adb.is_file() else "adb")
    parser.add_argument("--serial", help="ADB device serial when more than one device is connected.")
    parser.add_argument("--apk", type=Path, default=ROOT / "out/android/lollipop_android/Release/lollipop_android.apk")
    parser.add_argument("--game-directory", type=Path,
                        help="Copy this extracted disc only if the device has no game directory.")
    parser.add_argument("--no-start", action="store_true", help="Install without launching the game.")


def copy_game(adb, source):
    # Keep local paths out of the device shell and never transfer PC saves or caches.
    disc = [source / name for name in ("default.xex", "AshGame", "Engine")]
    if (source / "nxeart").is_file():
        disc.append(source / "nxeart")
    stage = f"{FILES}/import-{uuid.uuid4().hex}"
    run([*adb, "shell", f"if [ -e {GAME} ] || [ -L {GAME} ]; then "
         "echo 'Game already exists. Omit --game-directory to update the APK only.' >&2; exit 1; fi; "
         f"mkdir -p {FILES} && mkdir {stage}"])
    try:
        run([*adb, "push", *disc, stage])
        # ADB skips empty directories. Some discs have an entirely empty Engine tree.
        # -nT refuses to overwrite a game or move the staging folder inside one.
        # Some mv implementations report success when -n skips a move.
        run([*adb, "shell", f"mkdir -p {stage}/Engine/Splash/Xbox360 && chmod -R a+rX {stage} && "
             f"mv -nT {stage} {GAME} && test ! -e {stage}"])
    except (OSError, subprocess.CalledProcessError) as error:
        raise RuntimeError(f"Disc copy failed. Check {stage} for partial files. {error}") from error


def main(args):
    if not args.apk.is_file():
        raise RuntimeError(f"Build the Android APK first or specify --apk. Missing {args.apk}")
    if args.game_directory is not None:
        validate_game(args.game_directory)
    adb = [args.adb]
    if args.serial:
        adb.extend(["-s", args.serial])
    run([*adb, "install", "-r", "--user", "0", args.apk.resolve()])
    if args.game_directory is not None:
        copy_game(adb, args.game_directory.resolve())
    if not args.no_start:
        # A package update can return while the old singleInstance activity is
        # still exiting. Force a fresh launch so it cannot consume the intent.
        run([*adb, "shell", "am", "start", "--user", "0", "-S", "-W", "-n",
             f"{PACKAGE}/dev.rexglue.app.ReXActivity"])
