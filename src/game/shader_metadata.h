#pragma once

#include <array>
#include <cstddef>
#include <cstdint>
#include <map>
#include <span>
#include <string>
#include <vector>

#include "game/shader_inventory.h"

namespace lollipop {
struct shader_interface {
  shader_program program;
  std::vector<uint32_t> semantics;
  std::vector<uint32_t> fetches;
  std::vector<uint32_t> exports;
  uint64_t pixel_modification = 0;
};
struct material_shader_reference {
  uint64_t hash = 0;
  std::string type;
  uint64_t binding = 0;
};
struct material_shader_group {
  std::array<uint8_t, 16> material{};
  std::string factory;
  std::vector<material_shader_reference> shaders;
};
struct shader_asset_metadata {
  // Identical bytecode can have different semantic declarations.
  std::map<uint64_t, shader_interface> interfaces;
  std::vector<material_shader_group> groups;
};

// The bytecode scan searches all chunks, including those outside the UE3 table.
// Keep their source ranges so the metadata reader can reuse matching chunks.
class shader_package_chunks {
public:
  shader_package_chunks() = default;
  explicit shader_package_chunks(std::span<const uint8_t> source);
  std::span<const uint8_t> data() const { return data_; }
  std::span<const uint8_t> find(size_t index, std::span<const uint8_t> packed) const;

private:
  struct chunk {
    std::span<const uint8_t> packed;
    size_t offset, size;
  };
  std::vector<chunk> chunks_;
  std::vector<uint8_t> data_;
};

// Reads cooked UE3 813/8 metadata. Unsupported formats are rejected before use.
shader_asset_metadata read_shader_metadata(std::span<const uint8_t> data,
                                           const shader_package_chunks& decoded = {});
shader_program link_shader_interfaces(const shader_interface& vertex, const shader_program& layout,
                                      const shader_interface& pixel);
} // namespace lollipop
