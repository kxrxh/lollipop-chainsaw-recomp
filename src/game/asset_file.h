#pragma once

#include <array>
#include <cstdint>
#include <filesystem>
#include <span>

namespace lollipop {
bool sha256(std::span<const uint8_t> bytes, std::array<uint8_t, 32>& digest);
void publish_file(const std::filesystem::path& path, std::span<const uint8_t> data);
} // namespace lollipop
