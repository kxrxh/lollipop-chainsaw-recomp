"""Package the player SDK with its licenses and relocatable CMake files."""

import fnmatch
from pathlib import Path
import re
import shutil
import stat
import sys
import tempfile
import zipfile

from .build import default_sdk
from .build_tools import publish_file
from .sdk_package import CPP_RUNTIME, RUNTIME, sdk_identity

REQUIRED = (
    "lollipop-sdk.id", "bin/rexglue.exe", "bin/msvcp140.dll",
    "bin/msvcp140_atomic_wait.dll", "bin/vcruntime140.dll", "bin/vcruntime140_1.dll",
    "include/rex/app/title_app.h", "include/renderdoc_app.h",
    "lib/rexapp.lib", "lib/rexfilesystem.lib", "lib/rexgpu.lib", "lib/rexhid.lib", "lib/rexui.lib",
    "lib/cmake/rexglue/rexglueConfig.cmake", "lib/cmake/rexglue/rexglueTargets-release.cmake",
    "lib/cmake/rexglue/rexglueModules-Release.cmake", "cmake/SDL3Config.cmake",
    "cmake/SDL3sharedTargets-release.cmake", "licenses/rexglue/LICENSE", "licenses/SOURCES.txt",
) + tuple("bin/" + name for name in RUNTIME)


LINUX_REQUIRED = ("lollipop-sdk.id", "bin/rexglue", "include/rex/app/title_app.h",
                  "include/renderdoc_app.h", "lib/librexapp.so", "lib/librexgpu-xenos-vulkan.so",
                  "lib/cmake/rexglue/rexglueConfig.cmake", "licenses/rexglue/LICENSE", "licenses/SOURCES.txt")


def regular_files(directory, link_root=None):
    for path in sorted(directory.iterdir()):
        reparse = getattr(path.lstat(), "st_file_attributes", 0) & getattr(stat, "FILE_ATTRIBUTE_REPARSE_POINT", 0)
        if path.is_symlink() and link_root and path.resolve().is_relative_to(link_root) and path.is_file():
            yield path
            continue
        if path.is_symlink() or reparse:
            raise RuntimeError(f"Package inputs must be regular files: {path}")
        if path.is_dir():
            yield from regular_files(path, link_root)
        elif path.is_file():
            yield path


def cmake_imports(path):
    text = path.read_text(encoding="utf-8")
    if re.search(r"(?<![A-Za-z])[A-Za-z]:[/\\]|/home/|/Users/", text):
        raise RuntimeError(f"SDK CMake package contains an absolute machine path: {path.name}")

    def imports(match):
        names = sorted(p.name for p in path.parent.iterdir()
                       if p.is_file() and fnmatch.fnmatchcase(p.name, match[2]))
        return "set(" + match[1] + " " + " ".join(
            '"${CMAKE_CURRENT_LIST_DIR}/' + name + '"' for name in names) + ")"

    # Generated glob imports interpret brackets in the player's installation path.
    return re.sub(r'file\(GLOB (_cmake_config_files|_rexglue_module_files) "\$\{CMAKE_CURRENT_LIST_DIR\}/([^"\r\n]+)"\)',
                  imports, text).encode("utf-8")


def package(sdk, output, linux=False):
    sdk, output = Path(sdk).resolve(), Path(output).resolve()
    if output.is_relative_to(sdk):
        raise ValueError("Write the SDK package outside the SDK installation.")
    for name in LINUX_REQUIRED if linux else REQUIRED:
        if not (sdk / name).is_file():
            raise RuntimeError(f"SDK package is missing {name}. Run python tools.py sdk first.")
    if (sdk / "lollipop-sdk.id").read_text(encoding="utf-8") != sdk_identity():
        raise RuntimeError("The SDK revision or patches changed. Run python tools.py sdk before packaging.")
    binaries = {"bin/" + name for name in (*RUNTIME, *CPP_RUNTIME, "vccorlib140.dll", "rexglue.exe")}
    files = []
    if linux:
        binaries = {"bin/rexglue"}
    for path in regular_files(sdk, sdk if linux else None):
        name = path.relative_to(sdk).as_posix()
        if re.fullmatch(r"bin/logs/rexglue_[0-9]+\.log", name) or path.suffix.lower() in (".pdb", ".ilk", ".exp", ".pc") or re.match(r"SDL(_|3[-_])test", path.name):
            continue
        if name != "lollipop-sdk.id" and path.relative_to(sdk).parts[0] not in ("bin", "cmake", "include", "lib", "licenses", "share"):
            raise RuntimeError(f"Unexpected SDK package file: {name}")
        if (re.search(r"\.(xex|iso|obj|o)$|(^|/)sources\.cmake$|lollipop_(recomp|init|register|pch)", name, re.I)
                or (name.startswith("bin/") and name not in binaries)
                or (path.suffix.lower() == ".exe" and name != "bin/rexglue.exe")):
            raise RuntimeError(f"Build output or game code is not allowed in the SDK package: {name}")
        files.append((path, name, cmake_imports(path) if path.suffix == ".cmake" else None))
    output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile(dir=output.parent, suffix=".tmp", delete=False) as stream:
        temporary = Path(stream.name)
    try:
        with zipfile.ZipFile(temporary, "w", compression=zipfile.ZIP_DEFLATED) as archive:
            for path, name, contents in files:
                info = zipfile.ZipInfo(name, date_time=(2000, 1, 1, 0, 0, 0))
                info.compress_type = zipfile.ZIP_DEFLATED
                info.external_attr = 0o100644 << 16
                with archive.open(info, "w") as target:
                    if contents is not None:
                        target.write(contents)
                    else:
                        with path.open("rb") as source:
                            shutil.copyfileobj(source, target)
        publish_file(temporary, output)
    finally:
        temporary.unlink(missing_ok=True)
    print(output)


def add_arguments(parser):
    parser.add_argument("--sdk-directory", type=Path, default=default_sdk())
    parser.add_argument("--output", type=Path, required=True)


def main(args):
    package(args.sdk_directory, args.output, linux=sys.platform.startswith("linux"))
