#pragma once

#include <cstdint>

namespace lollipop {

// Host hooks use the matching disc's function and global-variable addresses.
constexpr uint32_t guest_address(uint32_t original, uint32_t japan) {
#ifdef LOLLIPOP_JAPAN_PREMIUM
  return japan;
#else
  return original;
#endif
}

} // namespace lollipop
