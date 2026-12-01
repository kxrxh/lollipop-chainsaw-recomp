#pragma once

#include <cstdint>
#include <filesystem>
#include <span>
#include <string_view>
#include <vector>

namespace lollipop {

std::vector<uint8_t> make_main_menu(std::span<const uint8_t> package, std::string_view language);
void cache_main_menu(const std::filesystem::path& game, const std::filesystem::path& cache,
                     std::string_view language);
std::vector<uint8_t> make_options_menu(std::span<const uint8_t> package);
void cache_options_menu(const std::filesystem::path& game, const std::filesystem::path& cache);

} // namespace lollipop
