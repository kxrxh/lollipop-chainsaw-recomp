"""Send one command to the running game's opt-in test bridge."""

import os
from pathlib import Path
import time
import uuid

from .build_tools import ROOT


def read_text(path):
    try:
        return Path(path).read_text(encoding="utf-8", errors="replace")
    except OSError:
        return ""


def request(directory, command, timeout=5):
    directory = Path(directory)
    if not directory.is_dir():
        raise RuntimeError("Launch python tools.py run with --lollipop_test_directory pointing to this directory first.")
    if not command or any(c in command for c in "\r\n\0") or len(command.encode("utf-8")) > 512:
        raise ValueError("Test commands must be one nonempty line of at most 512 UTF-8 bytes.")
    identifier = uuid.uuid4().hex
    temporary = directory / f"{identifier}.tmp"
    temporary.write_bytes(f"{identifier}\n{command}\n".encode("utf-8"))
    deadline = time.monotonic() + timeout
    try:
        while True:
            try:
                os.replace(temporary, directory / "command.txt")
                break
            except OSError:
                if time.monotonic() >= deadline:
                    raise
                time.sleep(0.02)
        while time.monotonic() < deadline:
            content = read_text(directory / "response.txt")
            lines = content.splitlines()
            if content.endswith("\n") and len(lines) >= 2 and lines[0] == identifier:
                if not lines[1].startswith("ok "):
                    raise RuntimeError(lines[1])
                return lines[1]
            time.sleep(0.02)
        raise RuntimeError("Test bridge timed out; verify that the matching test build is running.")
    finally:
        temporary.unlink(missing_ok=True)


def add_arguments(parser):
    parser.add_argument("command_text", help="Quote the full bridge command, for example 'get fps'.")
    parser.add_argument("--directory", type=Path, default=ROOT / "out/test-control")


def main(args):
    print(request(args.directory, args.command_text))
