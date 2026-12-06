"""Pinned SDK identity and Windows runtime manifest."""

import hashlib
from .build_tools import ROOT, sha256

SDK_COMMIT = "a3e1d82678ca20d68d4837a8e9ee4652ff073745"
SDK_PATCHES = (
    "rexglue-fixes.patch", "rexglue-shader-precompile.patch", "rexglue-live-settings.patch",
    "rexglue-input.patch", "rexglue-game.patch", "rexglue-unicode.patch",
    "rexglue-shader-cancel.patch", "rexglue-readback-lifetime.patch",
    "rexglue-descriptor-heaps.patch", "rexglue-dred.patch", "rexglue-dxbc-bounds.patch",
    "rexglue-achievement-toast.patch",
    "rexglue-native-pso-cache.patch",
    "rexglue-shader-validation.patch",
    "rexglue-shader-packets.patch",
    "rexglue-memexport-ranges.patch",
)
RUNTIME = (
    "rexapp.dll", "rexapu.dll", "rexapu-sdl3.dll", "rexbase.dll", "rexfilesystem.dll",
    "rexgpu.dll", "rexgpu-xenos-d3d12.dll", "rexgpu-xenos-null.dll", "rexgpu-xenos-vulkan.dll",
    "rexhid.dll", "rexhid-sdl3.dll", "rexhid-xinput.dll", "rexkernel.dll", "rexppc.dll",
    "rexui.dll", "rexui-sdl3.dll", "rexxam.dll", "rexxbdm.dll", "SDL3.dll",
)
CPP_RUNTIME = (
    "msvcp140.dll", "msvcp140_1.dll", "msvcp140_2.dll", "msvcp140_atomic_wait.dll",
    "msvcp140_codecvt_ids.dll", "vcruntime140.dll", "vcruntime140_1.dll",
    "vcruntime140_threads.dll", "vccorlib140.dll", "concrt140.dll",
)


def sdk_identity(root=ROOT):
    parts = [SDK_COMMIT, *(sha256(root / "patches" / name) for name in SDK_PATCHES)]
    return hashlib.sha256("\n".join(parts).encode("utf-8")).hexdigest()[:16]
