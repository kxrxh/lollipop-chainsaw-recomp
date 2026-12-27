#pragma once

#include "game/languages.h"

#include <cstdint>
#include <filesystem>
#include <span>
#include <vector>

namespace rex {
namespace kernel {
class TitleRuntime;
}
namespace filesystem {
class IFileSystem;
}
} // namespace rex

namespace lollipop {

struct prompt_packages {
  std::vector<uint8_t> keyboard, gamepad;
};
prompt_packages make_prompt_packages(std::span<const uint8_t> startup);
struct prompt_variants {
  std::vector<uint8_t> keyboard, gamepad;
  uint64_t keyboard_hash, gamepad_hash;
};
std::vector<prompt_variants> make_prompt_variants(std::span<const uint8_t> keyboard,
                                                  std::span<const uint8_t> gamepad);
std::span<const uint8_t> select_prompt_artwork(std::span<const prompt_variants> variants,
                                               std::span<const uint8_t> texture, bool keyboard);
std::vector<uint8_t> make_keyboard_title(std::span<const uint8_t> coalesced);
std::vector<uint8_t> pack_keyboard_prompts(std::span<const uint8_t> package);
bool cache_keyboard_prompts(std::span<const uint8_t> package, const std::filesystem::path& cache);
void cache_ui_text(const std::filesystem::path& game_root, const std::filesystem::path& cache,
                   bool keyboard, const subtitle_files& subtitles);
void mount_game_ui_assets(rex::filesystem::IFileSystem& files, const std::filesystem::path& overlay,
                          const subtitle_files& subtitles = {});
void install_game_ui_assets(rex::kernel::TitleRuntime& runtime,
                            const std::filesystem::path& game_root,
                            const std::filesystem::path& cache_root,
                            const subtitle_files& subtitles);

} // namespace lollipop
