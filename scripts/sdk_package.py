"""Pinned SDK identity and shared player package manifest."""

import hashlib
import json
from .build_tools import ROOT, sha256

SDK = json.loads((ROOT / "patches/sdk.json").read_text(encoding="utf-8"))
SDK_VERSION = SDK["version"]
SDK_COMMIT = SDK["commit"]
SDK_PATCHES = SDK["patches"]
RUNTIME = SDK["windows"]["runtime"]
CPP_REQUIRED = SDK["windows"]["cpp_required"]
CPP_RUNTIME = CPP_REQUIRED + SDK["windows"]["cpp_optional"]


def sdk_identity(root=ROOT):
    parts = [SDK_COMMIT, *(sha256(root / "patches" / name) for name in SDK_PATCHES)]
    return hashlib.sha256("\n".join(parts).encode("utf-8")).hexdigest()[:16]
