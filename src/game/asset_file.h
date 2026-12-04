#pragma once

#include <array>
#include <cstdint>
#include <filesystem>
#include <span>

namespace lollipop {
bool sha256(std::span<const uint8_t> bytes, std::array<uint8_t, 32>& digest);
std::filesystem::path temporary_asset_path(const std::filesystem::path& target);
} // namespace lollipop
