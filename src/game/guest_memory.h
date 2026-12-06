#pragma once

#include "game/addresses.h"

#include <cstdint>
#include <rex/memory.h>
#include <string_view>

namespace lollipop::guest_memory {
inline bool valid(uint32_t address, uint32_t size) {
  return address >= 0x10000 && size <= 0xC0000000 && address <= 0xC0000000 - size;
}

inline uint32_t read(const uint8_t* memory, uint32_t address) {
  return rex::memory::load_and_swap<uint32_t>(memory + address);
}

inline bool named(const uint8_t* memory, uint32_t object, std::string_view name) {
  if (!valid(object, 52))
    return false;
  const auto index = read(memory, object + 44);
  const auto names = read(memory, guest_address(0x83367208, 0x833672C8));
  const auto count = read(memory, guest_address(0x8336720C, 0x833672CC));
  if (index >= count || count > 1000000 || !valid(names, count * 4))
    return false;
  const auto entry = read(memory, names + index * 4);
  if (!valid(entry, 8 + uint32_t(name.size() + 1) * 2))
    return false;
  const bool wide = (read(memory, entry) & 1) != 0;
  for (size_t i = 0; i <= name.size(); ++i) {
    const auto actual = wide ? rex::memory::load_and_swap<uint16_t>(memory + entry + 8 + i * 2)
                             : memory[entry + 8 + i];
    if (actual != (i == name.size() ? 0 : uint8_t(name[i])))
      return false;
  }
  return true;
}
} // namespace lollipop::guest_memory
