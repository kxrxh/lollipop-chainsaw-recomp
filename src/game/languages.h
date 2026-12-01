#pragma once

#include <filesystem>
#include <map>
#include <string>
#include <string_view>

namespace rex::kernel {
class TitleRuntime;
}

namespace lollipop {
class game_bridge;

bool language_available(const std::filesystem::path& game, std::string_view setting,
                        std::string_view value);
std::string voice_language(std::string_view native, std::string_view selected);
using subtitle_files = std::map<std::string, std::filesystem::path>;
subtitle_files movie_subtitles(const std::filesystem::path& game, std::string_view text,
                               std::string_view voice);
subtitle_files configure_languages(const std::filesystem::path& game);
void install_voice_language(game_bridge& guest, rex::kernel::TitleRuntime& runtime);
} // namespace lollipop
