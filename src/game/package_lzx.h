#pragma once

#include <cstddef>
#include <cstdint>
#include <span>
#include <vector>

namespace lollipop {
bool decode_package_lzx(std::span<const uint8_t> packed, std::span<uint8_t> output);

// Append one UE3 chunk without exceeding the output limit. Return the input bytes consumed.
std::size_t append_package_chunk(std::span<const uint8_t> data, std::vector<uint8_t>& output,
                                 std::size_t limit);
} // namespace lollipop
