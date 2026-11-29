"""Create the macOS launcher application bundle using the native icon tools."""

import os
from pathlib import Path
import platform
import plistlib
import shutil
import tempfile

from .build_tools import ROOT, run


def add_arguments(parser):
    parser.add_argument("--executable", type=Path, default=ROOT / "out/launcher/cargo/release/lollipop-launcher")
    parser.add_argument("--output", type=Path, default=ROOT / "out/launcher/Lollipop Chainsaw Launcher.app")


def main(args):
    if platform.system() != "Darwin":
        raise RuntimeError("macOS packaging requires sips and iconutil on macOS.")
    source, app = args.executable.resolve(), args.output.resolve()
    if not source.is_file():
        raise RuntimeError(f"Build the release launcher first: {source}")
    resources, binaries = app / "Contents/Resources", app / "Contents/MacOS"
    for directory in (resources, binaries, ROOT / "out/launcher"):
        directory.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="macos-package-", dir=ROOT / "out/launcher") as temporary:
        work = Path(temporary)
        icons = work / "lollipop.iconset"
        icons.mkdir()
        for size in (16, 32, 128, 256, 512):
            for scale in (1, 2):
                name = f"icon_{size}x{size}" + ("@2x" if scale == 2 else "") + ".png"
                run(["sips", "-z", size * scale, size * scale, ROOT / "launcher/assets/lollipop.png", "--out", icons / name], capture=True)
        run(["iconutil", "-c", "icns", icons, "-o", resources / "lollipop.icns"])
        version = (ROOT / "launcher/VERSION").read_text().strip()
        info = {"CFBundleName": "Lollipop Chainsaw Launcher", "CFBundleDisplayName": "Lollipop Chainsaw Launcher",
                "CFBundleIdentifier": "dev.kxrxh.lollipop-launcher", "CFBundleExecutable": "lollipop-launcher",
                "CFBundlePackageType": "APPL", "CFBundleIconFile": "lollipop.icns",
                "CFBundleShortVersionString": version, "CFBundleVersion": version, "NSHighResolutionCapable": True}
        with (work / "Info.plist").open("wb") as stream:
            plistlib.dump(info, stream)
        run(["plutil", "-lint", work / "Info.plist"], capture=True)
        os.replace(work / "Info.plist", app / "Contents/Info.plist")
        target = binaries / "lollipop-launcher.new"
        shutil.copy2(source, target)
        os.replace(target, binaries / "lollipop-launcher")
    app.touch()
    print(app)
