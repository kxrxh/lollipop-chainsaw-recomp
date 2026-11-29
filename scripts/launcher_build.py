"""Build or test the native Rust launcher; optionally bundle Windows game tools."""

import os
from pathlib import Path
import shutil

from .build import default_sdk
from .build_tools import ROOT, WINDOWS, executable, host_tag, run
from . import pack_compiler, pack_sdk, rust_notices


def add_arguments(parser):
    parser.add_argument("--output", type=Path)
    parser.add_argument("--sdk-directory", type=Path, default=default_sdk())
    parser.add_argument("--llvm-directory", type=Path)
    parser.add_argument("--tests", action="store_true")
    parser.add_argument("--package", action="store_true", help="Bundle game setup tools (Windows x64 only).")


def main(args):
    manifest = ROOT / "launcher/Cargo.toml"
    target_directory = ROOT / "out/launcher/cargo"
    command = ["cargo", "test" if args.tests else "build", "--locked", "--target-dir", target_directory,
               "--manifest-path", manifest]
    environment = dict(os.environ)
    environment.pop("LOLLIPOP_BUNDLE_WINDOWS", None)
    target = None
    if args.package:
        if not WINDOWS or host_tag() != "win-amd64":
            raise RuntimeError("Bundled game setup currently requires Windows x64. Omit --package to build the native launcher.")
        target = "x86_64-pc-windows-msvc"
        llvm = args.llvm_directory
        if llvm is None:
            compiler = shutil.which("clang++")
            if compiler is None:
                raise RuntimeError("Supply --llvm-directory pointing to LLVM 20.1.8.")
            llvm = Path(compiler).parent
        pack_sdk.package(args.sdk_directory, ROOT / "out/launcher/sdk.zip")
        pack_compiler.package(llvm, ROOT / "out/launcher/llvm.tar.gz")
        rust_notices.collect(ROOT / "out/launcher/NOTICES.Rust", target)
        environment["LOLLIPOP_BUNDLE_WINDOWS"] = "1"
        command += ["--target", target]
    if not args.tests:
        command.append("--release")
    run(command, cwd=ROOT, env=environment)
    if args.tests:
        return
    source = target_directory / (target or "") / "release" / executable("lollipop-launcher")
    destination = (args.output or ROOT / "out/launcher" / executable("Lollipop Chainsaw Launcher")).resolve()
    destination.parent.mkdir(parents=True, exist_ok=True)
    shutil.copy2(source, destination)
    print(destination)
