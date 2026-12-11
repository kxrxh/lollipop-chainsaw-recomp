# Credits and third-party notices

## Project

Lollipop Chainsaw Recomp by [kxrxh](https://github.com/kxrxh).
Original code uses the [BSD-3-Clause license](LICENSE). Source and binary
redistributions must retain the copyright notice, license terms and disclaimer.

## Runtime and tools

| Component | Use | License / notice |
| --- | --- | --- |
| [ReXGlue SDK](https://github.com/rexglue/rexglue-sdk) | Recompilation, runtime and Xenos graphics | [BSD notice](patches/LICENSE.rexglue) |
| [ReXGlue command-line tool](https://github.com/rexglue/rexglue-sdk/tree/v0.14.0/src/rexglue) | Code generation with the GNU binutils PowerPC disassembler | [Tool notice](https://github.com/rexglue/rexglue-sdk/blob/v0.14.0/src/rexglue/NOTICE), [GPL 2.0 or later](https://github.com/rexglue/rexglue-sdk/blob/v0.14.0/docs/licenses/disasm/COPYING) |
| [Vulkan Headers](https://github.com/KhronosGroup/Vulkan-Headers/tree/9fbc2a782ee3f8a4db64e7d991e23da75e893f44) | SDK Vulkan backend | [Upstream notices](https://github.com/KhronosGroup/Vulkan-Headers/tree/9fbc2a782ee3f8a4db64e7d991e23da75e893f44/LICENSES) |
| [Vulkan Memory Allocator](https://github.com/GPUOpen-LibrariesAndSDKs/VulkanMemoryAllocator/tree/0f1a757da579831283413295cc7f3b47eb521c77) | SDK Vulkan backend | [MIT license](https://github.com/GPUOpen-LibrariesAndSDKs/VulkanMemoryAllocator/blob/0f1a757da579831283413295cc7f3b47eb521c77/LICENSE.txt) |
| [TLSF](https://github.com/mattconte/tlsf) | Guest memory allocator | [BSD notice in tlsf.h](https://github.com/mattconte/tlsf/blob/deff9ab509341f264addbd3c8ada533678591905/tlsf.h) |
| [Xenia](https://github.com/xenia-project/xenia) | ReXGlue foundations | Included in the ReXGlue notice |
| [libmspack](https://github.com/kyz/libmspack) | LZX decoding, with a separate XMem padding mode in the SDK patch | [LGPL 2.1 notice](patches/LICENSE.libmspack) |
| [PM.RAZOR / SSX-RexGlue](https://github.com/pmrazor/SSX-RexGlue) | Adapted texture-copy bounds and scaled-wrapper fixes | [BSD notice](patches/SSX-RexGlue-LICENSE.txt) |
| [LLVM 22.1.8](https://github.com/llvm/llvm-project/releases/tag/llvmorg-22.1.8) | Bundled minimal C++ toolchain | [LLVM notice](launcher/assets/LICENSE.LLVM), [Clang notice](launcher/assets/LICENSE.Clang), [LLD notice](launcher/assets/LICENSE.LLD) |
| [extract-xiso](https://github.com/XboxDev/extract-xiso) | Disc extraction | [Upstream license](https://github.com/XboxDev/extract-xiso/blob/master/LICENSE.TXT) |
| [Python](https://www.python.org/) | Build, packaging and development scripts | [Upstream license](https://docs.python.org/3/license.html) |
| [Fluent System Icons](https://github.com/microsoft/fluentui-system-icons/tree/a3de63245b4fa49c30e20d9838593a105affe774) | Launcher navigation and window icons | [MIT license](launcher/assets/LICENSE.Fluent), [notices](launcher/assets/NOTICES.Fluent) |
| [Inter 4.1](https://github.com/rsms/inter/releases/tag/v4.1) | Embedded launcher typeface on Windows, Linux and macOS | [SIL Open Font License 1.1](launcher/assets/fonts/LICENSE.txt) |
| [JetBrains Mono 2.304](https://github.com/JetBrains/JetBrainsMono/tree/v2.304) | Embedded launcher log and release-note code font | [SIL Open Font License 1.1](launcher/assets/fonts/LICENSE.JetBrainsMono) |
| [Slint 1.19.1](https://github.com/slint-ui/slint) | Rust launcher UI | [Royalty-free desktop license](launcher/assets/LICENSE.Slint), section 2(a); `AboutSlint` widget in **Help → About** |
| [pulldown-cmark](https://github.com/pulldown-cmark/pulldown-cmark) | Launcher release-note parsing | MIT; version recorded in `launcher/Cargo.lock` |
| [Microsoft C++ Build Tools](https://visualstudio.microsoft.com/downloads/) | C++ headers and x64 libraries, reused from an installed toolset or downloaded from official VSIX packages | [Microsoft terms](https://visualstudio.microsoft.com/license-terms/vs2022-ga-diagnosticbuildtools/) |
| [Windows SDK](https://www.nuget.org/packages/Microsoft.Windows.SDK.CPP/10.0.26100.7705) | Native headers, resource tools and x64 libraries, reused locally or downloaded as SDK NuGet packages | [SDK terms](https://aka.ms/WinSDKLicenseURL) |
| [Visual C++ Runtime](https://learn.microsoft.com/en-us/cpp/windows/redistributing-visual-cpp-files) | App-local runtime DLLs bundled with the SDK; older installations can also reuse a compatible installed runtime or download the official Microsoft runtime VSIX | Microsoft redistribution terms |

Tools and SDK dependencies retain their own licenses. Preserve their notices
when distributing them; the project license does not replace or restrict them.
The bundled SDK keeps its dependency notices under `licenses/`, with pinned source
revisions and the SDK patches used to produce it. It contains no game translations.

[Re-Cherry](https://github.com/MaxDeadBear/Re-Cherry) provided research leads;
its implementation was not copied.

## Game and artwork

The game uses [Recomp Achievements](https://github.com/elripalda/RecompAchievements),
Copyright (c) 2026 Ripalda, under the Recomp Achievements License 1.0, free for use
with games. It includes rcheevos (MIT, Copyright (c) 2018 RetroAchievements.org)
and cJSON (MIT, Copyright (c) 2009-2017 Dave Gamble and cJSON contributors).
The full notices are in `launcher/assets/LICENSE.RecompAchievements`,
`launcher/assets/LICENSE.rcheevos` and `launcher/assets/LICENSE.cJSON`, and accompany
the release archive. The pinned source is fetched by CMake.

Lollipop Chainsaw and Lollipop Chainsaw RePOP, their characters, logos and
game data belong to their respective rights holders. This is an unofficial
project and does not imply endorsement. Game code, game data, promotional artwork,
characters and trademarks are not covered by the project license.

The README banner is adapted from the supplied RePOP promotional artwork, with the
subtitle changed to RECOMP. The application icon follows the supplied game
logo's art style.
The launcher's title logo in `launcher/assets/title-logo.png` is adapted from the supplied
RECOMP banner logo. OpenAI image editing was used to isolate and upscale it with
a transparent background.

The Quit Game button uses letters, paper and animation from the player's disc at runtime.
The launcher illustration in `launcher/assets/hero.png` is unofficial fan artwork created
with OpenAI image generation using the
[original developer's gallery](https://www.grasshopper.co.jp/en/) and
[official RePOP promotional artwork](https://repop.lollipopchainsaw.com/en/) as references.

The banner, application icon, launcher title logo and installer character illustration are excluded
from the project code license.

Disc images, extracted game data, the original executable and generated
translations of the game code are not included in the repository or source kit. Users supply
their own game copy and generate the translations locally.
