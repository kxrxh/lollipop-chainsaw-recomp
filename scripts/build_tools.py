"""Tool discovery and process execution shared by the project commands."""

from dataclasses import dataclass
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import shlex
import shutil
import subprocess

ROOT = Path(__file__).resolve().parents[1]
WINDOWS = os.name == "nt"


def host_tag():
    system = {"Windows": "win", "Darwin": "macos"}.get(platform.system(), "linux")
    arch = platform.machine().lower()
    arch = {"x86_64": "amd64", "aarch64": "arm64"}.get(arch, arch)
    return f"{system}-{arch}"


def executable(name):
    return name + (".exe" if WINDOWS else "")


def run(arguments, *, cwd=None, env=None, capture=False, check=True):
    arguments = [str(value) for value in arguments]
    print("+ " + shlex.join(arguments), flush=True)
    return subprocess.run(arguments, cwd=cwd, env=env, check=check, text=True,
                          encoding="utf-8", errors="replace", capture_output=capture)


def sha256(path):
    digest = hashlib.sha256()
    with Path(path).open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def publish_file(temporary, destination):
    temporary, destination = Path(temporary), Path(destination)
    if destination.is_file() and temporary.stat().st_size == destination.stat().st_size:
        if sha256(temporary) == sha256(destination):
            temporary.unlink()
            return
    os.replace(temporary, destination)


def write_if_changed(path, text):
    path = Path(path)
    if path.is_file() and path.read_bytes() == text.encode("utf-8"):
        return
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(text.encode("utf-8"))


def write_manifest(template, output, game, generated):
    text = Path(template).read_text(encoding="utf-8")
    for key, path in {"game_root": game, "file_path": Path(game) / "default.xex",
                      "out_directory_path": generated}.items():
        value = json.dumps(Path(path).resolve().as_posix(), ensure_ascii=False)
        text = re.sub(rf"(?m)^{key}\s*=.*$", lambda match: f"{key} = {value}", text)
    write_if_changed(output, text)


def configure_options(source, build, compiler):
    cache = Path(build) / "CMakeCache.txt"
    if cache.is_file():
        for line in cache.read_text(encoding="utf-8").splitlines():
            name, separator, value = line.partition("=")
            expected = None
            if name == "CMAKE_HOME_DIRECTORY:INTERNAL":
                expected = source
            elif name.startswith("CMAKE_CXX_COMPILER:"):
                expected = compiler
            if separator and expected is not None and Path(value).resolve() != Path(expected).resolve():
                return ["--fresh"]
    for metadata in (Path(build) / "CMakeFiles").glob("*/CMakeCXXCompiler.cmake"):
        if 'set(CMAKE_CXX_COMPILER_ID "")' in metadata.read_text(encoding="utf-8").splitlines():
            return ["--fresh"]
    return []


@dataclass
class BuildTools:
    cmake: Path
    ctest: Path
    ninja: Path
    clang: Path
    clangxx: Path
    env: dict


def get_build_tools(llvm_directory=None):
    environment = dict(os.environ)
    fallbacks = []
    if WINDOWS:
        finder = Path(environment.get("PROGRAMFILES(X86)", "C:/Program Files (x86)")) / "Microsoft Visual Studio/Installer/vswhere.exe"
        if not finder.is_file():
            raise RuntimeError("Install Visual Studio C++ Build Tools on Windows.")
        studio = Path(run([finder, "-products", "*", "-latest", "-requires",
                           "Microsoft.VisualStudio.Component.VC.Tools.x86.x64",
                           "-property", "installationPath"], capture=True).stdout.strip())
        vcvars = studio / "VC/Auxiliary/Build/vcvars64.bat"
        if not vcvars.is_file():
            raise RuntimeError("Visual Studio x64 C++ tools were not found.")
        environment["LOLLIPOP_VCVARS"] = str(vcvars)
        command = f'"{environment.get("COMSPEC", str(Path("C:/Windows/System32/cmd.exe")))}" /d /u /s /c ""%LOLLIPOP_VCVARS%" >nul && set"'
        result = subprocess.run(command, env=environment, capture_output=True)
        if result.returncode:
            raise RuntimeError("Visual C++ environment setup failed: " + result.stderr.decode("oem", errors="replace"))
        for line in result.stdout.decode("utf-16-le").splitlines():
            key, separator, value = line.partition("=")
            if separator and key:
                environment[key.upper()] = value
        environment.pop("LOLLIPOP_VCVARS", None)
        fallbacks = [studio / "Common7/IDE/CommonExtensions/Microsoft/CMake/CMake/bin",
                     studio / "Common7/IDE/CommonExtensions/Microsoft/CMake/Ninja"]
    if llvm_directory:
        folder = Path(llvm_directory).resolve()
        if (folder / "bin" / executable("clang++")).is_file():
            folder /= "bin"
        environment["PATH"] = str(folder) + os.pathsep + environment.get("PATH", "")
    else:
        folder = None

    def locate(name):
        filename = executable(name)
        found = shutil.which(filename, path=environment.get("PATH", ""))
        if not found:
            found = next((str(path / filename) for path in fallbacks if (path / filename).is_file()), None)
        if not found:
            raise RuntimeError(f"{filename} was not found. Install the native build dependencies or supply --llvm-directory.")
        return Path(found).resolve()

    clangxx = (folder / executable("clang++")) if folder else locate("clang++")
    clang = (folder / executable("clang")) if folder else locate("clang")
    version = run([clangxx, "--version"], env=environment, capture=True).stdout
    required = "22.1.8" if WINDOWS else "20.1.8"
    if not re.search(rf"clang version {re.escape(required)}\b", version):
        raise RuntimeError(f"This project requires LLVM {required}.")
    return BuildTools(locate("cmake"), locate("ctest"), locate("ninja"), clang, clangxx, environment)
