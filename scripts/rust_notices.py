"""Collect locked Rust dependency and runtime notices for distribution."""

import json
from pathlib import Path
import re

from .build_tools import ROOT, run, write_if_changed


def collect(output, target=None):
    command = ["cargo", "metadata", "--locked", "--format-version", "1",
               "--manifest-path", ROOT / "launcher/Cargo.toml"]
    if target:
        command += ["--filter-platform", target]
    packages = json.loads(run(command, cwd=ROOT, capture=True).stdout)["packages"]
    text = ["Rust launcher dependency notices",
            "Slint is used under the Slint Royalty-free Desktop, Mobile, and Web Applications License; see LICENSE.Slint, section 2(b), and the attribution badge on the public project README at https://github.com/kxrxh/lollipop-chainsaw-recomp#readme."]
    for package in sorted(packages, key=lambda p: (p["name"], p["version"])):
        if package["name"] == "lollipop-launcher":
            continue
        text += [f"\n{package['name']} {package['version']}",
                 f"License expression: {package.get('license') or ''}",
                 f"Source: {package.get('repository') or ''}"]
        directory = Path(package["manifest_path"]).parent
        files = {p for p in directory.iterdir() if p.is_file()
                 and re.match(r"^(LICENSE|LICENCE|COPYING|NOTICE|COPYRIGHT)([-._]|$)", p.name, re.I)}
        if package.get("license_file"):
            license_file = directory / package["license_file"]
            if license_file.is_file():
                files.add(license_file)
        for folder in ("LICENSES", "licenses"):
            if (directory / folder).is_dir():
                files.update(p for p in (directory / folder).rglob("*") if p.is_file())
        for path in sorted(files):
            text += [f"\n--- {path.name} ---", path.read_text(encoding="utf-8")]
    sysroot = Path(run(["rustc", "--print", "sysroot"], capture=True).stdout.strip())
    for name, current in (("COPYRIGHT", "COPYRIGHT.html"), ("LICENSE-MIT", "licenses/MIT.txt"),
                          ("LICENSE-APACHE", "licenses/Apache-2.0.txt")):
        path = next((sysroot / relative for relative in (f"share/doc/rust/{name}", name, f"share/doc/rust/{current}")
                     if (sysroot / relative).is_file()), None)
        if path is None:
            raise RuntimeError(f"Rust runtime notice is missing: {name}. Install the rust-docs component before packaging.")
        text += [f"\n--- Rust runtime / {name} ---", path.read_text(encoding="utf-8")]
    write_if_changed(output, "\n".join(text) + "\n")


def add_arguments(parser):
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--target")


def main(args):
    collect(args.output, args.target)
