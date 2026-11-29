"""Shared process ownership and polling for isolated in-game regression checks."""

from pathlib import Path
import subprocess
import time
import uuid

from .build import default_build
from .build_tools import ROOT, WINDOWS, executable
from .test_control import read_text, request


def test_arguments(parser, name):
    parser.add_argument("--game-directory", type=Path, default=ROOT / "game")
    parser.add_argument("--build-directory", type=Path, default=default_build())
    parser.add_argument("--output-directory", type=Path, default=ROOT / "out" / f"{name}-{uuid.uuid4().hex}")


def new_output(path):
    path = Path(path).resolve()
    path.mkdir(parents=True, exist_ok=False)
    return path


class GameSession:
    def __init__(self, build, arguments, control, log):
        self.control, self.log = Path(control), Path(log)
        options = {"creationflags": subprocess.CREATE_NO_WINDOW} if WINDOWS else {}
        self.process = subprocess.Popen([str(Path(build).resolve() / executable("lollipop")), *arguments], **options)

    def __enter__(self):
        return self

    def __exit__(self, *exception):
        if self.process.poll() is None:
            self.process.terminate()
            try:
                self.process.wait(timeout=5)
            except subprocess.TimeoutExpired:
                self.process.kill()
                self.process.wait()

    def check(self):
        if self.process.poll() is not None:
            raise RuntimeError(f"Game exited unexpectedly ({self.process.returncode}); see {self.log}")

    def command(self, text):
        self.check()
        return request(self.control, text)

    def wait(self, predicate, timeout, message, interval=0.1, allow_exit=False):
        deadline = time.monotonic() + timeout
        while not predicate():
            if not allow_exit:
                self.check()
            if time.monotonic() >= deadline:
                raise RuntimeError(f"{message}; see {self.log}")
            time.sleep(interval)

    def log_contains(self, text, timeout, offset=0):
        self.wait(lambda: text in read_text(self.log)[offset:], timeout, f"Missing runtime message: {text}")

    def clean_exit(self):
        try:
            code = self.process.wait(timeout=10)
        except subprocess.TimeoutExpired as error:
            raise RuntimeError(f"Game did not close cleanly; see {self.log}") from error
        if code:
            raise RuntimeError(f"Game exited with code {code}; see {self.log}")
