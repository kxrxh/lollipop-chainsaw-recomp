#!/usr/bin/env python3
"""Portable project commands; CMake and Cargo remain the build engines."""

import argparse
import importlib
from pathlib import Path
import subprocess
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))

def main():
    if sys.version_info < (3, 10):
        print("Python 3.10 or newer is required.", file=sys.stderr)
        return 1
    for stream in (sys.stdout, sys.stderr):
        stream.reconfigure(encoding="utf-8")
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    modules = {
        "sdk": "sdk_build", "build": "build", "run": "run_game",
        "android": "android_build", "android-deploy": "deploy_android",
        "import-game": "game", "launcher": "launcher_build",
        "pack-sdk": "pack_sdk", "pack-compiler": "pack_compiler",
        "rust-notices": "rust_notices", "package-macos": "pack_macos",
        "control": "test_control", "frames": "frames",
        "test-shaders": "shader_startup", "test-settings": "live_settings", "check": "check",
    }
    for name, module_name in modules.items():
        module = importlib.import_module(f"scripts.{module_name}")
        command = commands.add_parser(name, help=module.__doc__)
        module.add_arguments(command)
        command.set_defaults(handler=module.main)
    project = importlib.import_module("tests.project_paths_test")
    command = commands.add_parser("check-project", help=project.__doc__)
    project.add_arguments(command)
    command.set_defaults(handler=project.main)
    args = parser.parse_args()
    try:
        args.handler(args)
    except (OSError, RuntimeError, ValueError, subprocess.CalledProcessError) as error:
        print(f"error: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
