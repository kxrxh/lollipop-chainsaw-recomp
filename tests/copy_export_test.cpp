#include <array>
#include <bit>
#include <cstdint>
#include <initializer_list>
#include <iostream>
#include <limits>
#include <utility>

#include <rex/gpu/copy_export.h>

int main() {
  using namespace rex;
  using namespace rex::xenos;
  // Serialized register state for a 128-vertex, 8 KiB checkpoint copy.
  std::array<uint32_t, RegisterFile::kRegisterCount> words{};
  const auto fetch = std::to_underlying(Register::SHADER_CONSTANT_FETCH_00_0) + 95 * 2;
  const auto c = std::to_underlying(Register::SHADER_CONSTANT_000_X);
  words[fetch] = 0x155cc003;
  words[fetch + 1] = 0x10002002;
  words[c + 24] = 0x45ad5400;
  words[c + 25] = 0x4b000000;
  words[c + 26] = 0x4b021a01;
  words[c + 27] = 0x4b000400;
  words[c + 255 * 4 + 1] = std::bit_cast<uint32_t>(1.0f);
  words[c + 255 * 4 + 2] = std::bit_cast<uint32_t>(4.0f);
  words[c + 255 * 4 + 3] = std::bit_cast<uint32_t>(8.0f);
  words[std::to_underlying(Register::VGT_MAX_VTX_INDX)] = 0xffffff;
  auto matches = [&](uint32_t count) {
    return gpu::GetLollipopCopyExport(std::bit_cast<RegisterFile>(words), count, 0x05ad5400, 8192);
  };
  const auto full = matches(128);
  if (!full || full->source != 0x155cc000 || full->destination != 0x16b55000 ||
      full->length != 8192 || matches(0) || matches(129) || matches(UINT32_MAX))
    return 1;

  // Opening-level streaming copies one 4 KiB chunk at a time from a larger allocation.
  const auto first = matches(64);
  words[std::to_underlying(Register::VGT_INDX_OFFSET)] = 64;
  const auto second = matches(64);
  if (!first || !second || first->length != 4096 || second->length != 4096 ||
      second->source != first->source + 4096 || second->destination != first->destination + 4096)
    return 2;
  words[c + 7 * 4] = std::bit_cast<uint32_t>(64.0f);
  const auto rebased = matches(64);
  if (!rebased || rebased->source != second->source || rebased->destination != first->destination)
    return 3;
  for (float invalid : {64.5f, 65.0f, -1.0f, std::numeric_limits<float>::infinity(),
                        std::numeric_limits<float>::quiet_NaN()}) {
    words[c + 7 * 4] = std::bit_cast<uint32_t>(invalid);
    if (matches(64))
      return 4;
  }
  words[c + 7 * 4] = 0;
  words[std::to_underlying(Register::VGT_INDX_OFFSET)] = 65;
  if (matches(64))
    return 5;
  words[std::to_underlying(Register::VGT_INDX_OFFSET)] = 0;

  // A streaming draw writes 4 KiB even when its export stream covers 16 MiB.
  const auto stream = words[c + 27];
  words[c + 27] = 0x4b200000;
  words[std::to_underlying(Register::VGT_INDX_OFFSET)] = 64;
  const auto chunk = gpu::GetLollipopCopyExport(std::bit_cast<RegisterFile>(words), 64, 0x05ad5400,
                                                16 * 1024 * 1024);
  if (!chunk || chunk->destination != full->destination + 4096 || chunk->length != 4096)
    return 8;
  words[c + 27] = stream;
  words[std::to_underlying(Register::VGT_INDX_OFFSET)] = 0;

  words[fetch] = 0x1fffe003;
  if (!matches(128))
    return 6;
  words[fetch] = 0x20000003;
  if (matches(128))
    return 7;
  words[fetch] = 0x155cc003;

  // Each mutation independently invalidates the byte-for-byte copy.
  for (auto [index, mask] : std::initializer_list<std::pair<uint32_t, uint32_t>>{
           {fetch, 1},
           {fetch + 1, 1},
           {c + 24, 1},
           {c + 25, 1},
           {c + 26, 1},
           {c + 27, 1},
           {c + 7 * 4, 0x3f800000},
           {c + 255 * 4 + 3, 0x00800000},
           {std::to_underlying(Register::VGT_INDX_OFFSET), 1},
           {std::to_underlying(Register::VGT_MIN_VTX_INDX), 1},
           {std::to_underlying(Register::VGT_MAX_VTX_INDX), 0xffffff}}) {
    words[index] ^= mask;
    if (matches(128)) {
      std::cerr << "Unexpected copy match after changing register " << index << '\n';
      return 1;
    }
    words[index] ^= mask;
  }
}
