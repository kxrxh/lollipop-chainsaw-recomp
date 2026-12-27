"""Require the launcher and exercise its Unicode game-path arguments."""

import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile


def stage_runtime(executable, binary):
    binary.mkdir(parents=True, exist_ok=True)
    for source in [executable, *executable.parent.glob("*.dll" if os.name == "nt" else "*.so*")]:
        try:
            os.link(source, binary / source.name)
        except OSError:
            shutil.copy2(source, binary / source.name)


def probe(executable, root, expected, extra=()):
    log = root / "probe.log"
    log.unlink(missing_ok=True)
    result = subprocess.run(
        [executable, "--lollipop.precompile_only=true", "--ui.driver=none",
         "--hid.drivers=none", "--apu.driver=none", "--gpu.driver=null",
         f"--app.user_root={root / 'user'}",
         f"--app.cache_root={root / 'cache'}", f"--log.file_name={log}", *extra],
        cwd=root.parent, capture_output=True, timeout=30)
    output = log.read_text(encoding="utf-8", errors="replace") if log.exists() else ""
    if result.returncode == 0 or expected not in output:
        raise RuntimeError(f"Unexpected direct launch at {executable} ({result.returncode}):\n"
                           + output + result.stderr.decode("utf-8", errors="replace"))


def probe_tools(executable, codegen, root):
    package = root / "package"
    package.mkdir(parents=True)
    inventory, recording, manifest = (root / name for name in ("inventory.txt", "recording.xpso", "manifest.toml"))
    inventory.write_text("lollipop-pipelines-v1 d3d12-rov 20261222\n", encoding="utf-8")
    recording.write_bytes(b"XEPSDXRO\xd0\x4c\x24\x44")
    recording.with_suffix(".observed").write_bytes(b"")
    manifest.write_text("", encoding="utf-8")
    for source, arguments, code, expected in [
        (executable.with_name("lollipop_shader_tool" + executable.suffix),
         ["discover", inventory, recording], 0, "Already covered: 0"),
        (executable.with_name("lollipop_dlc_tool" + executable.suffix),
         ["prepare", package, root / "staging"], 1, "no package found under"),
        (codegen, ["codegen", manifest], 1, "has no [project] section"),
    ]:
        binary = root / source.stem
        stage_runtime(source, binary)
        result = subprocess.run([binary / source.name, *arguments], cwd=root.parent,
                                capture_output=True, timeout=30)
        output = (result.stdout + result.stderr).decode("utf-8", errors="replace")
        if result.returncode != code or expected not in output:
            raise RuntimeError(f"Unicode path failed for {source.name} ({result.returncode}):\n{output}")
        if source == codegen:
            layout = root / "shader layout.toml"
            subprocess.run([binary / source.name, "shadergen", "layout", "--output", layout],
                           cwd=root.parent, check=True, timeout=30)
            if "[accuracy]" not in layout.read_text(encoding="utf-8"):
                raise RuntimeError("The installed SDK did not generate a Shadergen layout.")
        if source.stem == "lollipop_dlc_tool":
            usage = subprocess.run([binary / source.name], cwd=root.parent,
                                   capture_output=True, timeout=30)
            if usage.returncode != 64 or b"Usage:" not in usage.stderr:
                raise RuntimeError("The DLC tool did not report a command-line usage error.")


def main(executable, codegen):
    with tempfile.TemporaryDirectory(prefix="Мои игры ") as folder:
        sandbox = Path(folder)
        build = "win-amd64-release" if os.name == "nt" else "linux-amd64-release"
        for name, location, game in [
            ("installed", f"out/build/{build}", "game"),
            ("extracted", ".", "."),
            ("missing", ".", None),
        ]:
            root = sandbox / name
            binary = root / location
            stage_runtime(executable, binary)
            if game is not None:
                data = root / game
                data.mkdir(parents=True, exist_ok=True)
                (data / "default.xex").touch()
                (data / "AshGame").mkdir()
                (data / "Engine").mkdir()
            if name == "installed":
                (root / "out/launcher").mkdir()
                (root / "out/launcher/install.id").write_text("Lollipop Chainsaw Recomp v1")
            probe(binary / executable.name, root, "Please use the LAUNCHER")
            if name == "installed":
                for option in ("game_data_root", "title.game_root"):
                    probe(binary / executable.name, root, "This game build does not match default.xex",
                          [f"--{option}={root / 'game'}"])
                    probe(binary / executable.name, root, "This game build does not match default.xex",
                          [f"--{option}={root / 'game/default.xex'}"])
                    probe(binary / executable.name, root, "does not exist",
                          [f"--{option}={root / 'override'}"])
                (binary / "lollipop.toml").write_text(
                    "[title]\ngame_root = " + json.dumps((root / "override").as_posix(), ensure_ascii=False),
                    encoding="utf-8")
                probe(binary / executable.name, root, "does not exist")
        probe_tools(executable, codegen, sandbox / "tools")


if __name__ == "__main__":
    main(Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve())
