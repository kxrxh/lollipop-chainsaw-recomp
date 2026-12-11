"""Build or test the native Rust launcher; optionally bundle the native game tools."""

import os
from pathlib import Path
import shutil
import tempfile
import tarfile
import zipfile

from .build import default_sdk
from .build_tools import ROOT, WINDOWS, executable, host_tag, publish_file, run
from . import pack_compiler, pack_sdk, rust_notices


def release_archive(program, directory, *, windows):
    version = (ROOT / "VERSION").read_text(encoding="utf-8").strip()
    name = f"Lollipop-Chainsaw-Recomp-{version}-{'Windows-x64.zip' if windows else 'Linux-x86_64.tar.gz'}"
    destination = directory / name
    entries = [(program, "Lollipop Chainsaw Launcher.exe" if windows else "lollipop-launcher"),
               (ROOT / "recomplauncher.json", "recomplauncher.json"),
               (ROOT / "LICENSE", "LICENSE"), (ROOT / "THIRD_PARTY.md", "THIRD_PARTY.md")]
    entries.extend((ROOT / "launcher/assets" / name, name)
                   for name in ("LICENSE.RecompAchievements", "LICENSE.rcheevos", "LICENSE.cJSON"))
    with tempfile.TemporaryDirectory(dir=directory) as stage:
        temporary = Path(stage) / name
        if windows:
            with zipfile.ZipFile(temporary, "w", compression=zipfile.ZIP_DEFLATED) as archive:
                for source, target in entries:
                    archive.write(source, target)
        else:
            with tarfile.open(temporary, "w:gz") as archive:
                for source, target in entries:
                    info = archive.gettarinfo(str(source), arcname=target)
                    info.mode = 0o755 if source == program else 0o644
                    with source.open("rb") as stream:
                        archive.addfile(info, stream)
        publish_file(temporary, destination)
    return destination


def add_arguments(parser):
    parser.add_argument("--output", type=Path)
    parser.add_argument("--sdk-directory", type=Path, default=default_sdk())
    parser.add_argument("--llvm-directory", type=Path)
    parser.add_argument("--tests", action="store_true")
    parser.add_argument("--main-source", action="store_true", help="Build a test launcher that fetches GitHub main on install and repair.")
    parser.add_argument("--package", action="store_true", help="Bundle the native game SDK for Windows or Linux x86-64.")


def main(args):
    manifest = ROOT / "launcher/Cargo.toml"
    target_directory = ROOT / "out/launcher/cargo"
    command = ["cargo", "test" if args.tests else "build", "--locked", "--target-dir", target_directory,
               "--manifest-path", manifest]
    if args.main_source:
        command += ["--features", "main-source"]
    environment = dict(os.environ)
    environment.pop("LOLLIPOP_BUNDLE_WINDOWS", None)
    environment.pop("LOLLIPOP_BUNDLE_LINUX", None)
    target = None
    if args.package:
        if host_tag() not in ("win-amd64", "linux-amd64"):
            raise RuntimeError("Player packages require x86-64 Windows or Linux.")
        target = "x86_64-pc-windows-msvc" if WINDOWS else "x86_64-unknown-linux-gnu"
        pack_sdk.package(args.sdk_directory, ROOT / "out/launcher/sdk.zip", linux=not WINDOWS)
        if WINDOWS:
            llvm = args.llvm_directory
            if llvm is None:
                compiler = shutil.which("clang++")
                if compiler is None:
                    raise RuntimeError("Supply --llvm-directory pointing to LLVM 22.1.8.")
                llvm = Path(compiler).parent
            pack_compiler.package(llvm, ROOT / "out/launcher/llvm.tar.gz")
        rust_notices.collect(ROOT / "out/launcher/NOTICES.Rust", target)
        environment["LOLLIPOP_BUNDLE_WINDOWS" if WINDOWS else "LOLLIPOP_BUNDLE_LINUX"] = "1"
        if WINDOWS:
            command += ["--target", target]
        else:
            target = None
    if not args.tests:
        command.append("--release")
    run(command, cwd=ROOT, env=environment)
    if args.tests:
        return
    source = target_directory / (target or "") / "release" / executable("lollipop-launcher")
    name = "Lollipop-Chainsaw-Launcher-linux-x86_64" if args.package and not WINDOWS else executable("Lollipop Chainsaw Launcher")
    destination = (args.output or ROOT / "out/launcher" / name).resolve()
    destination.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=destination.parent) as stage:
        temporary = Path(stage) / destination.name
        shutil.copy2(source, temporary)
        publish_file(temporary, destination)
    print(destination)
    if args.package:
        print(release_archive(destination, destination.parent, windows=WINDOWS))
