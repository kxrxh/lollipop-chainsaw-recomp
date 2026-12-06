"""Build the pinned, patched ReXGlue SDK using the native compiler toolchain."""

from pathlib import Path
import re
import shutil
import sys
import tempfile
import uuid
from .build import default_sdk
from .build_tools import ROOT, WINDOWS, get_build_tools, host_tag, run, write_if_changed
from .sdk_package import SDK_COMMIT, SDK_PATCHES, sdk_identity

SUBMODULES = ("cli11", "libmspack", "FFmpeg", "tomlplusplus", "simde", "xxHash", "spdlog",
              "imgui", "sdl3", "tlsf", "excrypt", "glslang", "inja")
VULKAN_COMMIT = "409c16be502e39fe70dd6fe2d9ad4842ef2c9a53"
VMA_COMMIT = "1d8f600fd424278486eade7ed3e877c99f0846b1"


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
    parser.add_argument("--source-directory", type=Path, default=ROOT / "out/tools/rexglue-source-0.11.0")
    parser.add_argument("--install-directory", type=Path, default=default_sdk())
    parser.add_argument("--build-directory", type=Path, default=ROOT / "out/build" /
                        ("sdk-0.11.0" if WINDOWS else f"sdk-0.11.0-{host_tag()}"))
    parser.add_argument("--llvm-directory", type=Path)
    parser.add_argument("--jobs", type=int, default=6)


def main(args):
    if args.jobs < 1:
        raise ValueError("--jobs must be positive.")
    identity = sdk_identity()
    tools = get_build_tools(args.llvm_directory)
    source, install, build = (path.resolve() for path in
                              (args.source_directory, args.install_directory, args.build_directory))
    vulkan = ROOT / "out/tools/vulkan-headers-1.4.313"
    vma = ROOT / "out/tools/vulkan-memory-allocator-3.3.0"
    pinned_repository(source, "https://github.com/rexglue/rexglue-sdk.git", "v0.11.0", SDK_COMMIT)
    pinned_repository(vulkan, "https://github.com/KhronosGroup/Vulkan-Headers.git", "vulkan-sdk-1.4.313.0", VULKAN_COMMIT)
    pinned_repository(vma, "https://github.com/GPUOpen-LibrariesAndSDKs/VulkanMemoryAllocator.git", "v3.3.0", VMA_COMMIT)
    run(["git", "-C", source, "submodule", "update", "--init", "--progress", "--depth", "1", "--jobs", "8",
         *(f"thirdparty/{name}" for name in SUBMODULES)])
    apply_patches(source, [ROOT / "patches" / name for name in SDK_PATCHES])
    run([tools.cmake, "-S", source, "-B", build, "-G", "Ninja",
         f"-DCMAKE_MAKE_PROGRAM={tools.ninja}", f"-DCMAKE_C_COMPILER={tools.clang}",
         f"-DCMAKE_CXX_COMPILER={tools.clangxx}", f"-DCMAKE_INSTALL_PREFIX={install}",
         "-DCMAKE_BUILD_TYPE=Release", "-DREXGLUE_ENABLE_TRACY=OFF", "-DREXGLUE_BUILD_TESTS=OFF",
         "-DREXGLUE_REGISTER_PACKAGE=OFF", f"-DPYTHON_EXECUTABLE={sys.executable}",
         f"-DVulkan_INCLUDE_DIR={vulkan / 'include'}",
         f"-DREXGLUE_VMA_INCLUDE_DIR={vma / 'include'}"], env=tools.env)
    run([tools.cmake, "--build", build, "--target", "install", "--parallel", str(args.jobs)], env=tools.env)
    if WINDOWS:
        runtime = Path(tools.env["VCTOOLSREDISTDIR"]) / "x64/Microsoft.VC143.CRT"
        for name in ("msvcp140.dll", "msvcp140_atomic_wait.dll", "vcruntime140.dll", "vcruntime140_1.dll"):
            if not (runtime / name).is_file():
                raise RuntimeError(f"Missing redistributable runtime: {name}")
        for file in runtime.glob("*.dll"):
            shutil.copy2(file, install / "bin" / file.name)
    licenses = install / "licenses"
    (licenses / "rexglue").mkdir(parents=True, exist_ok=True)
    shutil.copy2(source / "LICENSE", licenses / "rexglue/LICENSE")
    for dependency in (source / "thirdparty").iterdir():
        if not dependency.is_dir():
            continue
        for file in dependency.iterdir():
            if file.is_file() and (re.match(r"^(LICENSE|COPYING|COPYRIGHT|UNLICENSE)", file.name)
                                   or (dependency.name == "tlsf" and file.name == "tlsf.h")):
                target = licenses / dependency.name / file.name
                target.parent.mkdir(parents=True, exist_ok=True)
                shutil.copy2(file, target)
    for dependency in (vulkan, vma):
        target = licenses / dependency.name
        target.mkdir(parents=True, exist_ok=True)
        for file in dependency.glob("LICENSE*"):
            if file.is_file():
                shutil.copy2(file, target / file.name)
        if (dependency / "LICENSES").is_dir():
            shutil.copytree(dependency / "LICENSES", target / "LICENSES", dirs_exist_ok=True)
    patch_licenses = licenses / "lollipop-patches"
    patch_licenses.mkdir(parents=True, exist_ok=True)
    for name in (*SDK_PATCHES, "LICENSE.rexglue", "LICENSE.libmspack", "SSX-RexGlue-LICENSE.txt"):
        shutil.copy2(ROOT / "patches" / name, patch_licenses / name)
    sources = ["ReXGlue SDK v0.11.0", f"Source: https://github.com/rexglue/rexglue-sdk/tree/{SDK_COMMIT}",
               f"Vulkan Headers: https://github.com/KhronosGroup/Vulkan-Headers/tree/{VULKAN_COMMIT}",
               f"Vulkan Memory Allocator: https://github.com/GPUOpen-LibrariesAndSDKs/VulkanMemoryAllocator/tree/{VMA_COMMIT}",
               "Local patches and their notices: licenses/lollipop-patches/",
               "Build instructions: https://github.com/kxrxh/lollipop-chainsaw-recomp/blob/main/docs/BUILDING.md"]
    if WINDOWS:
        sources.append("Microsoft runtime terms: https://visualstudio.microsoft.com/license-terms/vs2022-ga-diagnosticbuildtools/")
    sources.extend(["", "Pinned submodules:", run(["git", "-C", source, "submodule", "status"], capture=True).stdout.rstrip()])
    write_if_changed(licenses / "SOURCES.txt", "\n".join(sources) + "\n")
    if identity != sdk_identity():
        raise RuntimeError("SDK patches changed during the build. Rebuild before packaging.")
    write_if_changed(install / "lollipop-sdk.id", identity)
