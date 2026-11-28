pub const C_MAKE: Package = Package {
    name: "CMake",
    url: "https://github.com/Kitware/CMake/releases/download/v3.31.8/cmake-3.31.8-windows-x86_64.zip",
    hash: "81aa9964dbabd71fe02e7ec50472fd3ad56138c49944515ece9001efbff8d719",
    file: "cmake-3.31.8-windows-x86_64/bin/cmake.exe",
};
pub const NINJA: Package = Package {
    name: "Ninja",
    url: "https://github.com/ninja-build/ninja/releases/download/v1.12.1/ninja-win.zip",
    hash: "f550fec705b6d6ff58f2db3c374c2277a37691678d6aba463adcbb129108467a",
    file: "ninja.exe",
};
pub const HEADERS: Package = Package {
    name: "MSVCHeaders",
    url: "https://download.visualstudio.microsoft.com/download/pr/c610cd8c-801b-44b8-a80a-82cc382aeb43/852382a9aa73502b7849c1bcadfb603ba7175c4e8b60e6aba03c7de711d4ece5/Microsoft.VC.14.44.17.14.CRT.Headers.base.vsix",
    hash: "852382a9aa73502b7849c1bcadfb603ba7175c4e8b60e6aba03c7de711d4ece5",
    file: "Contents/VC/Tools/MSVC/14.44.35207/include/vector",
};
pub const LIBRARIES: Package = Package {
    name: "MSVCLibraries",
    url: "https://download.visualstudio.microsoft.com/download/pr/67cf767c-5e71-47c2-a54a-cd5631e28942/50d68caa9bba363d6209bf5fc8a572f013c9f370f6e203f36f04e3d84f5083ca/Microsoft.VC.14.44.17.14.CRT.x64.OneCore.Desktop.base.vsix",
    hash: "50d68caa9bba363d6209bf5fc8a572f013c9f370f6e203f36f04e3d84f5083ca",
    file: "Contents/VC/Tools/MSVC/14.44.35207/lib/onecore/x64/msvcrt.lib",
};
pub const SDK_HEADERS: Package = Package {
    name: "WindowsSDKHeaders",
    url: "https://api.nuget.org/v3-flatcontainer/microsoft.windows.sdk.cpp/10.0.26100.7705/microsoft.windows.sdk.cpp.10.0.26100.7705.nupkg",
    hash: "ff455660bee071a744715a9665666fa29c07681579d3d815959a9eec5a556424",
    file: "c/Include/10.0.26100.0/um/Windows.h",
};
pub const SDK_LIBRARIES: Package = Package {
    name: "WindowsSDKLibraries",
    url: "https://api.nuget.org/v3-flatcontainer/microsoft.windows.sdk.cpp.x64/10.0.26100.7705/microsoft.windows.sdk.cpp.x64.10.0.26100.7705.nupkg",
    hash: "ad6ce90ff94010699d29548b3c2b1e52c89eb81143e2199155d9a5c38001b52b",
    file: "c/um/x64/kernel32.Lib",
};
pub const RUNTIME: Package = Package {
    name: "CppRuntime",
    url: "https://download.visualstudio.microsoft.com/download/pr/45d3b8dd-bced-4b37-9974-142f748d710c/4aaf54db0bfc9435f7c3660e1a00237a4b556042bfeea64bde44c2e0194e6ee5/Microsoft.VC.14.44.17.14.CRT.Redist.X64.base.vsix",
    hash: "4aaf54db0bfc9435f7c3660e1a00237a4b556042bfeea64bde44c2e0194e6ee5",
    file: "Contents/VC/Redist/MSVC/14.44.35112/x64/Microsoft.VC143.CRT/msvcp140.dll",
};
