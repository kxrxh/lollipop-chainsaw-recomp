"""Package the pinned Windows LLVM compiler and builtin headers for players."""

import gzip
import io
from pathlib import Path
import re
import tarfile
import tempfile

from .build_tools import ROOT, publish_file, run, sha256
from .pack_sdk import regular_files

BINARIES = ("clang.exe", "clang++.exe", "lld-link.exe", "llvm-ar.exe", "llvm-lib.exe", "llvm-ranlib.exe")
LICENSE_HASHES = {
    "LLVM": "8d85c1057d742e597985c7d4e6320b015a9139385cff4cbae06ffc0ebe89afee",
    "Clang": "ebcd9bbf783a73d05c53ba4d586b8d5813dcdf3bbec50265860ccc885e606f47",
    "LLD": "f7891568956e34643eb6a0db1462db30820d40d7266e2a78063f2fe233ece5a0",
}


def package(llvm, output):
    llvm, output = Path(llvm).resolve(), Path(output).resolve()
    if (llvm / "clang++.exe").is_file():
        llvm = llvm.parent
    if output.is_relative_to(llvm):
        raise ValueError("Write the compiler package outside the LLVM installation.")
    for name in BINARIES:
        if not (llvm / "bin" / name).is_file():
            raise RuntimeError(f"LLVM package is missing bin/{name}")
    version = run([llvm / "bin/clang++.exe", "--version"], capture=True).stdout
    if not re.search(r"clang version 22\.1\.8\b", version) or "Target: x86_64-pc-windows-msvc" not in version:
        raise RuntimeError("Package LLVM 22.1.8 for Windows x64, matching the SDK compiler.")
    include = llvm / "lib/clang/22/include"
    if not (include / "stddef.h").is_file():
        raise RuntimeError("LLVM builtin headers are missing.")
    files = [(llvm / "bin" / name, "bin/" + name) for name in BINARIES]
    files.extend((path, path.relative_to(llvm).as_posix()) for path in regular_files(include))
    builtins = llvm / "lib/clang/22/lib/windows/clang_rt.builtins-x86_64.lib"
    if builtins.is_file():
        files.append((builtins, builtins.relative_to(llvm).as_posix()))
    for part, digest in LICENSE_HASHES.items():
        path = ROOT / f"launcher/assets/LICENSE.{part}"
        if sha256(path) != digest:
            raise RuntimeError(f"The pinned LLVM 22.1.8 notice changed: {part}")
        files.append((path, f"licenses/LICENSE.{part}"))
    sources = ["LLVM 22.1.8; Windows x64; player-side C++ compiler",
               "Upstream: https://github.com/llvm/llvm-project/releases/tag/llvmorg-22.1.8",
               "Official archive: clang+llvm-22.1.8-x86_64-pc-windows-msvc.tar.xz",
               "Official archive SHA-256: d96c2cc1736f4eb7fa43cb9bbdf56d93551a9ae0a9aadb9c99c3c3b2b712a234",
               "Profile: clang, clang++, lld-link, llvm-ar, llvm-lib, llvm-ranlib, builtin headers and x64 builtins.",
               "", "Input binary SHA-256:"]
    hashes = {"bin/" + name: sha256(llvm / "bin" / name) for name in BINARIES}
    sources.extend(f"{digest}  {name}" for name, digest in hashes.items())
    output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile(dir=output.parent, suffix=".tmp", delete=False) as stream:
        temporary = Path(stream.name)
    try:
        with temporary.open("wb") as stream, gzip.GzipFile(filename="", mode="wb", fileobj=stream, mtime=0) as compressed, tarfile.open(fileobj=compressed, mode="w|", format=tarfile.PAX_FORMAT) as archive:
            copies = {}
            for path, name in files + [(None, "licenses/SOURCES.txt")]:
                info = tarfile.TarInfo(name)
                info.mtime = 946684800
                info.mode = 0o755 if name.startswith("bin/") else 0o644
                digest = hashes.get(name)
                if digest and digest in copies:
                    info.type = tarfile.LNKTYPE
                    info.linkname = copies[digest]
                    archive.addfile(info)
                elif path is None:
                    data = ("\n".join(sources) + "\n").encode("utf-8")
                    info.size = len(data)
                    archive.addfile(info, io.BytesIO(data))
                else:
                    if path.is_symlink():
                        raise RuntimeError(f"Compiler inputs must be regular files: {name}")
                    info.size = path.stat().st_size
                    with path.open("rb") as contents:
                        archive.addfile(info, contents)
                    if digest:
                        copies[digest] = name
        publish_file(temporary, output)
    finally:
        temporary.unlink(missing_ok=True)
    print(output)


def add_arguments(parser):
    parser.add_argument("--llvm-directory", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)


def main(args):
    package(args.llvm_directory, args.output)
