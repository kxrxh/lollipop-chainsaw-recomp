# Credits and notices

Lollipop Chainsaw Recomp © 2026 [kxrxh](https://github.com/kxrxh).
Keep the [BSD-3-Clause](LICENSE) copyright notice, terms and disclaimer
with source and binary redistributions. Each dependency retains its own
license and notices.

## Runtime and tools

| Component | Use | Notice |
| --- | --- | --- |
| [ReXGlue SDK](https://github.com/rexglue/rexglue-sdk) | Recompilation, runtime and Xenos graphics | [BSD notice](patches/LICENSE.rexglue) |
| [Xenia](https://github.com/xenia-project/xenia) | Basis of ReXGlue | Included in the ReXGlue notice |
| [ReXGlue command-line tool](https://github.com/rexglue/rexglue-sdk/tree/v0.14.0/src/rexglue) | Code generation and GNU binutils PowerPC disassembly | [Tool notice](https://github.com/rexglue/rexglue-sdk/blob/v0.14.0/src/rexglue/NOTICE), [GPL 2.0 or later](https://github.com/rexglue/rexglue-sdk/blob/v0.14.0/docs/licenses/disasm/COPYING) |
| [Vulkan Headers](https://github.com/KhronosGroup/Vulkan-Headers/tree/9fbc2a782ee3f8a4db64e7d991e23da75e893f44) | SDK Vulkan backend | [Upstream notices](https://github.com/KhronosGroup/Vulkan-Headers/tree/9fbc2a782ee3f8a4db64e7d991e23da75e893f44/LICENSES) |
| [Vulkan Memory Allocator](https://github.com/GPUOpen-LibrariesAndSDKs/VulkanMemoryAllocator/tree/0f1a757da579831283413295cc7f3b47eb521c77) | SDK Vulkan backend | [MIT license](https://github.com/GPUOpen-LibrariesAndSDKs/VulkanMemoryAllocator/blob/0f1a757da579831283413295cc7f3b47eb521c77/LICENSE.txt) |
| [TLSF](https://github.com/mattconte/tlsf) | Guest memory allocator | [BSD notice in tlsf.h](https://github.com/mattconte/tlsf/blob/deff9ab509341f264addbd3c8ada533678591905/tlsf.h) |
| [libmspack](https://github.com/kyz/libmspack) | LZX decoding with patched XMem padding | [LGPL 2.1 notice](patches/LICENSE.libmspack) |
| [PM.RAZOR / SSX-RexGlue](https://github.com/pmrazor/SSX-RexGlue) | Texture-copy bounds and scaled-wrapper fixes | [BSD notice](patches/SSX-RexGlue-LICENSE.txt) |
| [LLVM 22.1.8](https://github.com/llvm/llvm-project/releases/tag/llvmorg-22.1.8) | Bundled C++ toolchain | [LLVM notice](launcher/assets/LICENSE.LLVM), [Clang notice](launcher/assets/LICENSE.Clang), [LLD notice](launcher/assets/LICENSE.LLD) |
| [extract-xiso](https://github.com/XboxDev/extract-xiso) | Disc extraction | [Upstream license](https://github.com/XboxDev/extract-xiso/blob/master/LICENSE.TXT) |
| [Python](https://www.python.org/) | Build and packaging | [Upstream license](https://docs.python.org/3/license.html) |

The SDK bundles dependency notices, source revisions and patches under `licenses/`.
[Re-Cherry](https://github.com/MaxDeadBear/Re-Cherry) provided research leads only.

## Launcher

| Component | Use | Notice |
| --- | --- | --- |
| [Slint 1.19.1](https://github.com/slint-ui/slint) | Launcher UI | [Royalty-free desktop license](launcher/assets/LICENSE.Slint), section 2(a). See `AboutSlint` in **Help → About**. |
| [Fluent System Icons](https://github.com/microsoft/fluentui-system-icons/tree/a3de63245b4fa49c30e20d9838593a105affe774) | Navigation and window icons | [MIT license](launcher/assets/LICENSE.Fluent), [notices](launcher/assets/NOTICES.Fluent) |
| [Inter 4.1](https://github.com/rsms/inter/releases/tag/v4.1) | Interface font | [SIL Open Font License 1.1](launcher/assets/fonts/LICENSE.txt) |
| [JetBrains Mono 2.304](https://github.com/JetBrains/JetBrainsMono/tree/v2.304) | Logs and code in release notes | [SIL Open Font License 1.1](launcher/assets/fonts/LICENSE.JetBrainsMono) |
| [pulldown-cmark](https://github.com/pulldown-cmark/pulldown-cmark) | Release notes | MIT ([version](launcher/Cargo.lock)) |

## Windows dependencies

| Component | Use | Notice |
| --- | --- | --- |
| [Microsoft C++ Build Tools](https://visualstudio.microsoft.com/downloads/) | C++ headers and x64 libraries (installed tools or VSIX) | [Microsoft terms](https://visualstudio.microsoft.com/license-terms/vs2022-ga-diagnosticbuildtools/) |
| [Windows SDK](https://www.nuget.org/packages/Microsoft.Windows.SDK.CPP/10.0.26100.7705) | Headers, resource tools and x64 libraries (installed SDK or NuGet) | [SDK terms](https://aka.ms/WinSDKLicense) |
| [Visual C++ Runtime](https://learn.microsoft.com/en-us/cpp/windows/redistributing-visual-cpp-files) | Runtime DLLs bundled with the SDK | Microsoft redistribution terms |

Older installations can reuse an installed Visual C++ runtime or download
Microsoft's runtime VSIX.

## Achievements

Recomp Achievements is free for use with games. The release includes all three notices.

| Component | Copyright | License |
| --- | --- | --- |
| [Recomp Achievements](https://github.com/elripalda/RecompAchievements) | Copyright (c) 2026 Ripalda | [Recomp Achievements 1.0](launcher/assets/LICENSE.RecompAchievements) |
| rcheevos | Copyright (c) 2018 RetroAchievements.org | [MIT](launcher/assets/LICENSE.rcheevos) |
| cJSON | Copyright (c) 2009-2017 Dave Gamble and cJSON contributors | [MIT](launcher/assets/LICENSE.cJSON) |

## Game and artwork

This unofficial project implies no endorsement. Lollipop Chainsaw and Lollipop
Chainsaw RePOP game code, data, characters, logos, trademarks and promotional
art belong to their respective owners. The project license excludes these
materials and the artwork below.

- **Banner and icon.** The README banner adapts RePOP promotional art with a RECOMP subtitle. The icon follows the game logo's style.
- **Launcher logo.** OpenAI image editing isolated the logo from the RECOMP banner and upscaled it on a transparent background (`launcher/assets/title-logo.png`).
- **Launcher illustration.** `launcher/assets/hero.png` is fan art generated with OpenAI using the [developer's gallery](https://www.grasshopper.co.jp/en/) and [RePOP promotional art](https://repop.lollipopchainsaw.com/en/) as references.
- **Quit Game button.** The game loads the letters, paper and animation from the player's disc at runtime.

Players supply the disc and generate translations locally. The repository and
source kit exclude disc images, extracted game data, the original executable
and generated translations.
