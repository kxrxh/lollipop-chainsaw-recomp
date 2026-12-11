#pragma once

#include <array>
#include <cstdint>
#include <filesystem>
#include <span>

namespace lollipop {
// Only the overlay is mounted on game:. Keep validation stamps outside the guest tree.
inline std::filesystem::path ui_packages(const std::filesystem::path& cache) {
  return cache / "overlay/AshGame/CookedXbox360";
}

bool sha256(std::span<const uint8_t> bytes, std::array<uint8_t, 32>& digest);
void publish_file(const std::filesystem::path& path, std::span<const uint8_t> data);
} // namespace lollipop
