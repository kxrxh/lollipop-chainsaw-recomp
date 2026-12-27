"""Build the pinned, patched ReXGlue SDK using the native compiler toolchain."""

from pathlib import Path
import re
import shutil
import sys
import tempfile
import uuid
from .build import default_sdk
from .build_tools import ROOT, WINDOWS, get_build_tools, run, write_if_changed
from .sdk_package import CPP_REQUIRED, SDK_COMMIT, SDK_PATCHES, SDK_VERSION, sdk_identity

SUBMODULES = ("cli11", "libmspack", "FFmpeg", "tomlplusplus", "simde", "xxHash", "spdlog",
              "imgui", "sdl3", "tlsf", "excrypt", "glslang", "inja", "Vulkan-Headers", "VulkanMemoryAllocator",
              "zstd", "smol-v")


def pinned_repository(directory, url, tag, commit):
    if not directory.exists():
        directory.parent.mkdir(parents=True, exist_ok=True)
        stage = directory.parent / ("sdk-clone-" + uuid.uuid4().hex)
        run(["git", "clone", "--progress", "--branch", tag, "--depth", "1", url, stage])
        if run(["git", "-C", stage, "rev-parse", "HEAD"], capture=True).stdout.strip() != commit:
            raise RuntimeError(f"Unexpected revision for {url} at {tag}; checkout retained at {stage}.")
        stage.rename(directory)
    if run(["git", "-C", directory, "rev-parse", "HEAD"], capture=True).stdout.strip() != commit:
        raise RuntimeError(f"{directory} must be checked out at {tag} ({commit}).")


def apply_patches(source, patches):
    # Later patches edit earlier hunks. Unwind a scratch copy to identify applied patches.
    with tempfile.TemporaryDirectory(dir=source.parent) as temporary:
        scratch = Path(temporary)
        run(["git", "init", "-q", scratch])
        for patch in patches:
            for name in re.findall(r"^\+\+\+ b/(.+)$", patch.read_text(encoding="utf-8"), re.M):
                if Path(name).anchor or ".." in Path(name).parts:
                    raise ValueError(f"Invalid patch path: {name}")
                target = scratch / name
                if (source / name).is_file() and not target.exists():
                    target.parent.mkdir(parents=True, exist_ok=True)
                    target.write_bytes((source / name).read_bytes().replace(b"\r\n", b"\n"))
        missing = [patch for patch in reversed(patches)
                   if run(["git", "-C", scratch, "apply", "--reverse", patch],
                          capture=True, check=False).returncode]
    for patch in reversed(missing):
        run(["git", "-C", source, "apply", patch])


def add_arguments(parser):
    parser.add_argument("--source-directory", type=Path, default=ROOT / f"out/tools/rexglue-source-{SDK_VERSION}")
    parser.add_argument("--install-directory", type=Path, default=default_sdk())
    parser.add_argument("--build-directory", type=Path, default=ROOT / "out/build" / default_sdk().name)
    parser.add_argument("--llvm-directory", type=Path)
    parser.add_argument("--jobs", type=int, default=6)


def main(args):
    if args.jobs < 1:
        raise ValueError("--jobs must be positive.")
    identity = sdk_identity()
    tools = get_build_tools(args.llvm_directory)
    source, install, build = (path.resolve() for path in
                              (args.source_directory, args.install_directory, args.build_directory))
    pinned_repository(source, "https://github.com/rexglue/rexglue-sdk.git", f"v{SDK_VERSION}", SDK_COMMIT)
    run(["git", "-C", source, "submodule", "update", "--init", "--progress", "--depth", "1", "--jobs", "8",
         *(f"thirdparty/{name}" for name in SUBMODULES)])
    apply_patches(source, [ROOT / "patches" / name for name in SDK_PATCHES])
    run([tools.cmake, "-S", source, "-B", build, "-G", "Ninja",
         f"-DCMAKE_MAKE_PROGRAM={tools.ninja}", f"-DCMAKE_C_COMPILER={tools.clang}",
         f"-DCMAKE_CXX_COMPILER={tools.clangxx}", f"-DCMAKE_INSTALL_PREFIX={install}",
         "-DCMAKE_BUILD_TYPE=Release", "-DREXGLUE_ENABLE_TRACY=OFF", "-DREXGLUE_BUILD_TESTS=OFF",
         f"-DPYTHON_EXECUTABLE={sys.executable}"], env=tools.env)
    run([tools.cmake, "--build", build, "--target", "install", "--parallel", str(args.jobs)], env=tools.env)
    if WINDOWS:
        runtime = Path(tools.env["VCTOOLSREDISTDIR"]) / "x64/Microsoft.VC143.CRT"
        for name in CPP_REQUIRED:
            if not (runtime / name).is_file():
                raise RuntimeError(f"Missing redistributable runtime: {name}")
        for file in runtime.glob("*.dll"):
            shutil.copy2(file, install / "bin" / file.name)
    licenses = install / "licenses"
    patch_licenses = licenses / "lollipop-patches"
    patch_licenses.mkdir(parents=True, exist_ok=True)
    for name in (*SDK_PATCHES, "LICENSE.rexglue", "LICENSE.libmspack", "SSX-RexGlue-LICENSE.txt"):
        shutil.copy2(ROOT / "patches" / name, patch_licenses / name)
    sources = [f"ReXGlue SDK v{SDK_VERSION}", f"Source: https://github.com/rexglue/rexglue-sdk/tree/{SDK_COMMIT}",
               "Local patches and their notices: licenses/lollipop-patches/",
               "Build instructions: https://github.com/kxrxh/lollipop-chainsaw-recomp/blob/main/docs/BUILDING.md"]
    if WINDOWS:
        sources.append("Microsoft runtime terms: https://visualstudio.microsoft.com/license-terms/vs2022-ga-diagnosticbuildtools/")
    sources.extend(["", "Pinned submodules:", run(["git", "-C", source, "submodule", "status"], capture=True).stdout.rstrip()])
    write_if_changed(licenses / "SOURCES.txt", "\n".join(sources) + "\n")
    if identity != sdk_identity():
        raise RuntimeError("SDK patches changed during the build. Rebuild before packaging.")
    write_if_changed(install / "lollipop-sdk.id", identity)
