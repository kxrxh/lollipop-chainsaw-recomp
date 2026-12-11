"""Import and validate a supported Xbox 360 disc without replacing player data."""

from pathlib import Path
import shutil
import subprocess
import time
import uuid
from .build_tools import ROOT, executable, run, sha256

GAME_HASH = "a687f47d537b011600146c665e59f5d2b4d4243284799d84fee7da45cdd2df26"
JAPAN_GAME_HASH = "3af1746b8d8e42f8e964ab89c9aec2a7a387a0fca02fee068b1bb55a50dc86e7"


def validate_game(directory):
    directory = Path(directory)
    xex = directory / "default.xex"
    if not xex.is_file():
        raise RuntimeError("Missing default.xex. Choose the folder containing default.xex, AshGame and Engine.")
    digest = sha256(xex)
    if digest not in (GAME_HASH, JAPAN_GAME_HASH):
        raise RuntimeError("Unsupported default.xex. Use media ID 31BE13D9 (0.0.0.2) or Japan Premium 3759EFF2 (0.0.0.11).")
    for name in ("AshGame", "Engine"):
        if not (directory / name).is_dir():
            raise RuntimeError(f"Missing game directory: {name}.")
    return ROOT / ("lollipop_japan_manifest.toml" if digest == JAPAN_GAME_HASH else "lollipop_manifest.toml")


def import_game(source, destination, extractor=None):
    source, destination = Path(source).resolve(), Path(destination).resolve()
    if source.is_dir():
        validate_game(source)
        if source == destination:
            return destination
        if destination.is_relative_to(source):
            raise RuntimeError("The import staging directory cannot be inside the input directory.")
    elif not source.is_file() or source.suffix.lower() != ".iso":
        raise RuntimeError("Input must be an extracted game directory or an Xbox 360 .iso file. Unpack archives first.")
    if destination.exists():
        raise RuntimeError("The game directory already exists. It will not be overwritten.")
    if not source.is_dir():
        extractor = shutil.which(str(extractor or executable("extract-xiso")))
        if not extractor:
            raise RuntimeError("extract-xiso was not found. Supply --extract-xiso or use an extracted game directory.")
    destination.parent.mkdir(parents=True, exist_ok=True)
    stage = destination.parent / ("import-" + uuid.uuid4().hex)
    try:
        if source.is_dir():
            shutil.copytree(source, stage)
        else:
            run([extractor, "-x", "-s", "-d", stage, source])
        validate_game(stage)
        # A Windows reader can briefly block renaming a freshly copied tree.
        for attempt in range(6):
            if destination.exists():
                raise RuntimeError("The game directory already exists. It will not be overwritten.")
            try:
                stage.rename(destination)
                break
            except PermissionError as error:
                if getattr(error, "winerror", None) not in (5, 32, 33) or attempt == 5:
                    raise
                time.sleep(0.05 * (attempt + 1))
    except (OSError, RuntimeError, subprocess.CalledProcessError) as error:
        raise RuntimeError(f"Import failed. Original input is unchanged; partial files remain at {stage}. {error}") from error
    return destination


def add_arguments(parser):
    parser.add_argument("--input", type=Path, required=True)
    parser.add_argument("--destination", type=Path, default=ROOT / "game")
    parser.add_argument("--extract-xiso", type=Path)


def main(args):
    print(f"Game prepared at {import_game(args.input, args.destination, args.extract_xiso)}")
