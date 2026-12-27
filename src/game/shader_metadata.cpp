#include "shader_metadata.h"

#include <algorithm>
#include <limits>
#include <stdexcept>
#include <utility>

#include <rex/hash.h>
#include <rex/xenos/ucode.h>

#include "game/package_lzx.h"

namespace lollipop {
namespace {
constexpr size_t max_size = 512 * 1024 * 1024;
using bytes = std::span<const uint8_t>;

struct reader {
  bytes data;
  size_t position = 0;
  bytes take(size_t count) {
    if (position > data.size() || count > data.size() - position)
      throw std::runtime_error("Truncated cooked shader metadata");
    const auto result = data.subspan(position, count);
    position += count;
    return result;
  }
  uint32_t word() {
    const auto b = take(4);
    return uint32_t(b[0]) << 24 | uint32_t(b[1]) << 16 | uint32_t(b[2]) << 8 | b[3];
  }
  size_t count(size_t stride) {
    const size_t value = word();
    if (value > (data.size() - position) / stride)
      throw std::runtime_error("Invalid cooked shader metadata count");
    return value;
  }
  std::string string() {
    const auto length = int32_t(word());
    if (length == std::numeric_limits<int32_t>::min())
      throw std::runtime_error("Invalid cooked shader name length");
    const auto value = take(size_t(length < 0 ? -int64_t(length) * 2 : length));
    std::string result;
    const size_t stride = length < 0 ? 2 : 1;
    for (size_t i = 0; i < value.size(); i += stride) {
      const auto c = stride == 1 ? value[i] : uint32_t(value[i]) << 8 | value[i + 1];
      if (i + stride == value.size()) {
        if (c)
          throw std::runtime_error("Unterminated cooked shader name");
      } else {
        result += c < 128 ? char(c) : '?';
      }
    }
    return result;
  }
  std::array<uint8_t, 16> guid() {
    std::array<uint8_t, 16> result;
    std::ranges::copy(take(result.size()), result.begin());
    return result;
  }
};
uint32_t word(bytes data, size_t position) { return reader{data, position}.word(); }
void put(std::vector<uint8_t>& data, size_t position, uint32_t value) {
  for (unsigned i = 0; i < 4; ++i)
    data.at(position + i) = uint8_t(value >> (24 - i * 8));
}

std::vector<uint8_t> unpack_package(bytes data, const shader_package_chunks& decoded) {
  std::vector<uint8_t> result;
  const auto append = [&](size_t index, bytes packed, size_t limit) {
    const auto plain = decoded.find(index, packed);
    if (plain.empty()) {
      append_package_chunk(packed, result, limit);
      return;
    }
    if (result.size() > limit || plain.size() > limit - result.size())
      throw std::runtime_error("Invalid compressed package size");
    result.insert(result.end(), plain.begin(), plain.end());
  };
  if (word(data, 4) == 0x20000) {
    append(0, data, max_size);
    if (word(result, 0) != 0x9e2a83c1 || word(result, 4) != 0x0008032d)
      throw std::runtime_error("Unsupported compressed shader package version");
    return result;
  }
  if (word(data, 4) != 0x0008032d)
    throw std::runtime_error("Unsupported cooked shader package version");
  const size_t summary = 16ull + word(data, 12);
  const size_t compression = summary + 76ull + uint64_t(word(data, summary + 64)) * 12;
  reader chunks{data, compression};
  const auto method = chunks.word();
  const auto count = chunks.count(16);
  if (!method && !count)
    return {data.begin(), data.end()};
  if (method != 4 || !count)
    throw std::runtime_error("Unsupported cooked shader package compression");
  for (size_t i = 0; i < count; ++i) {
    const size_t offset = chunks.word(), size = chunks.word();
    const size_t packed_offset = chunks.word(), packed_size = chunks.word();
    if (offset > max_size || size > max_size - offset || (i && offset != result.size()))
      throw std::runtime_error("Invalid cooked shader chunk range");
    if (!i) {
      const auto header = reader{data}.take(offset);
      result.assign(header.begin(), header.end());
    }
    append(i, reader{data, packed_offset}.take(packed_size), offset + size);
    if (result.size() != offset + size)
      throw std::runtime_error("Incomplete cooked shader chunk");
  }
  return result;
}

void instructions(shader_interface& shader) {
  namespace u = rex::xenos::ucode;
  const auto& code = shader.program.code;
  size_t end = code.size() / 12;
  for (size_t i = 0; i < end; ++i) {
    const uint32_t words[]{word(code, i * 12), word(code, i * 12 + 4), word(code, i * 12 + 8)};
    u::ControlFlowInstruction flow[2];
    u::UnpackControlFlowInstructions(words, flow);
    for (const auto& instruction : flow) {
      if (!u::IsControlFlowOpcodeExec(instruction.GetOpcode()))
        continue;
      const auto address = instruction.exec.GetAddress(), count = instruction.exec.GetCount();
      if (!address || uint64_t(address) + count > code.size() / 12)
        throw std::runtime_error("Invalid shader instruction range");
      end = std::min(end, size_t(address));
      const auto sequence = instruction.exec.GetSequence();
      for (uint32_t j = 0; j < count; ++j) {
        const auto at = (address + j) * 12;
        if ((sequence >> (j * 2)) & 1) {
          if ((word(code, at) & 31) == 0)
            shader.fetches.push_back(address + j);
        } else if (const auto w = word(code, at);
                   (w & 0x8000) && (w & 63) < shader.semantics.size()) {
          shader.exports.push_back(address + j);
        }
      }
    }
  }
  std::ranges::sort(shader.fetches);
  shader.fetches.erase(std::unique(shader.fetches.begin(), shader.fetches.end()),
                       shader.fetches.end());
  std::ranges::sort(shader.exports);
  shader.exports.erase(std::unique(shader.exports.begin(), shader.exports.end()),
                       shader.exports.end());
}

shader_interface container(bytes data) {
  shader_interface result;
  const auto signature = word(data, 0);
  if (signature != 0x102a1100 && signature != 0x102a1101)
    throw std::runtime_error("Invalid cooked shader container");
  result.program.vertex = signature & 1;
  const size_t virtual_size = word(data, 4), physical_size = word(data, 8);
  reader{data}.take(virtual_size + physical_size);
  const size_t header = word(data, 24);
  const size_t offset = word(data, header), size = word(data, header + 4);
  if (!size || size % 12 || offset > physical_size || size > physical_size - offset)
    throw std::runtime_error("Invalid cooked shader code range");
  const auto code = reader{data, virtual_size + offset}.take(size);
  result.program.code.assign(code.begin(), code.end());
  result.program.hash = rex::HashXXH3(code);
  const size_t count = (word(data, header + 20) >> 5) & 31;
  if (count > 16)
    throw std::runtime_error("Unsupported shader interpolator count");
  const size_t table =
      header + (result.program.vertex
                    ? 36ull + 4ull * (uint64_t(word(data, header + 24)) + word(data, header + 28))
                    : 32);
  reader semantics{data.first(virtual_size), table};
  for (size_t i = 0; i < count; ++i) {
    const auto value = semantics.word();
    result.semantics.push_back(value);
    if (!result.program.vertex)
      result.pixel_modification |= uint64_t(1) << ((value >> 8) & 15);
  }
  if (!result.program.vertex) {
    const auto position = (word(data, header + 12) >> 8) & 255;
    if (position < 16 && (word(data, header + 16) & 0x20000))
      result.pixel_modification |= uint64_t(1 | (position << 1)) << 32;
  } else {
    instructions(result);
  }
  return result;
}

uint64_t binding_hash(const shader_interface& shader) {
  std::vector<uint8_t> data;
  const auto append = [&](uint64_t value, unsigned bytes) {
    for (unsigned i = 0; i < bytes; ++i)
      data.push_back(uint8_t(value >> (i * 8)));
  };
  append(shader.program.hash, 8);
  append(shader.program.vertex, 1);
  append(shader.pixel_modification, 8);
  for (const auto semantic : shader.semantics)
    append(semantic, 4);
  return rex::HashXXH3(data);
}

class cache_reader {
public:
  cache_reader(bytes data, const std::vector<std::string>& names, size_t base, bool global,
               shader_asset_metadata& result)
      : input_{data, global ? 13u : 17u}, names_(names), base_(base), global_(global),
        result_(result) {}

  void read() {
    const auto types = input_.count(global_ ? 8 : 12);
    material_shader_group globals{{}, "global", {}};
    for (size_t i = 0; i < types; ++i) {
      const auto type = name();
      const auto count = input_.count(24);
      struct location {
        std::array<uint8_t, 16> guid;
        uint32_t block, offset, size;
      };
      std::vector<location> locations;
      for (size_t j = 0; j < count; ++j) {
        const auto guid = input_.guid();
        const auto a = input_.word(), b = input_.word();
        locations.push_back({guid, a >> 16, (a << 16) | (b >> 16), b & 65535});
      }
      const auto blocks = input_.count(8);
      std::vector<std::vector<uint8_t>> decoded;
      size_t total = 0;
      for (size_t j = 0; j < blocks; ++j) {
        const auto size = input_.word(), packed = input_.word();
        if (!size || size > 0x20000 || total > max_size - size)
          throw std::runtime_error("Invalid compressed shader code size");
        std::vector<uint8_t> block(size);
        if (!decode_package_lzx(input_.take(packed), block))
          throw std::runtime_error("Could not decompress shader code metadata");
        total += size;
        decoded.push_back(std::move(block));
      }
      for (const auto& location : locations) {
        if (location.block >= decoded.size())
          throw std::runtime_error("Invalid shader code block index");
        const auto blob = reader{decoded[location.block], location.offset}.take(location.size);
        // The global memory-copy helper uses a different, non-graphics container flag.
        if (word(blob, 0) == 0x102a1111)
          continue;
        auto shader = container(blob);
        const auto hash = shader.program.hash;
        const auto binding = binding_hash(shader);
        references_.emplace(location.guid, material_shader_reference{hash, type, binding});
        result_.interfaces.try_emplace(binding, std::move(shader));
        if (global_)
          globals.shaders.push_back({hash, type, binding});
      }
    }
    if (global_) {
      result_.groups.push_back(std::move(globals));
      return;
    }
    const auto shaders = input_.count(48);
    for (size_t i = 0; i < shaders; ++i) {
      const size_t start = input_.position;
      input_.take(44);
      seek_end(input_.word(), start);
    }
    const auto materials = input_.count(48);
    for (size_t i = 0; i < materials; ++i) {
      const auto guid = input_.guid();
      for (size_t stride : {32u, 44u, 29u, 32u})
        input_.take(input_.count(stride) * stride);
      if (input_.word() != 813 || input_.word() != 8)
        throw std::runtime_error("Unsupported material shader map version");
      const auto end = input_.word();
      const auto global_references = references();
      if (!global_references.empty())
        result_.groups.push_back({guid, "material", global_references});
      const auto meshes = input_.count(12);
      for (size_t j = 0; j < meshes; ++j) {
        auto shaders = references();
        auto factory = name();
        result_.groups.push_back({guid, std::move(factory), std::move(shaders)});
      }
      seek_end(end, input_.position - 1);
    }
    if (input_.position != input_.data.size())
      throw std::runtime_error("Unexpected material shader cache tail");
  }

private:
  std::string name() {
    if (global_)
      return input_.string();
    const auto index = input_.word(), number = input_.word();
    if (index >= names_.size() || number)
      throw std::runtime_error("Invalid shader type or vertex factory name");
    return names_[index];
  }
  void seek_end(size_t end, size_t start) {
    if (end < base_ || end - base_ <= start || end - base_ < input_.position ||
        end - base_ > input_.data.size())
      throw std::runtime_error("Invalid shader metadata record end");
    input_.position = end - base_;
  }
  std::vector<material_shader_reference> references() {
    std::vector<material_shader_reference> result;
    const auto count = input_.count(32);
    for (size_t i = 0; i < count; ++i) {
      const auto type = name();
      const auto guid = input_.guid();
      const auto duplicate_type = name();
      const auto found = references_.find(guid);
      if (type != duplicate_type || found == references_.end() || found->second.type != type)
        throw std::runtime_error("Unresolved material shader reference");
      result.push_back(found->second);
    }
    return result;
  }
  reader input_;
  const std::vector<std::string>& names_;
  size_t base_;
  bool global_;
  shader_asset_metadata& result_;
  std::map<std::array<uint8_t, 16>, material_shader_reference> references_;
};
} // namespace

shader_package_chunks::shader_package_chunks(bytes source) {
  constexpr std::array<uint8_t, 8> tag{0x9e, 0x2a, 0x83, 0xc1, 0, 2, 0, 0};
  while (source.size() >= tag.size()) {
    const auto match = std::ranges::search(source, tag);
    if (match.empty())
      break;
    source = source.subspan(size_t(match.begin() - source.begin()));
    const auto start = data_.size();
    const auto consumed = append_package_chunk(source, data_, max_size);
    chunks_.push_back({source.first(consumed), start, data_.size() - start});
    source = source.subspan(consumed);
  }
}

std::span<const uint8_t> shader_package_chunks::find(size_t index, bytes packed) const {
  if (index >= chunks_.size())
    return {};
  const auto& chunk = chunks_[index];
  if (packed.data() != chunk.packed.data() || packed.size() != chunk.packed.size())
    return {};
  return data().subspan(chunk.offset, chunk.size);
}

shader_asset_metadata read_shader_metadata(std::span<const uint8_t> source,
                                           const shader_package_chunks& decoded) {
  shader_asset_metadata result;
  if (source.size() < 24)
    return result;
  if (word(source, 0) == 0x47534d42) {
    if (word(source, 4) != 813 || word(source, 8) != 8 || source[12] != 2)
      throw std::runtime_error("Unsupported global shader cache version");
    cache_reader(source, {}, 0, true, result).read();
    return result;
  }
  if (word(source, 0) != 0x9e2a83c1)
    return result;
  const auto unpacked = unpack_package(source, decoded);
  const bytes data = unpacked;
  const size_t summary = 16ull + word(data, 12);
  reader names_reader{data, word(data, summary + 8)};
  const size_t name_count = word(data, summary + 4);
  if (name_count > data.size() / 12)
    throw std::runtime_error("Invalid shader package name count");
  std::vector<std::string> names;
  for (size_t i = 0; i < name_count; ++i) {
    names.push_back(names_reader.string());
    names_reader.take(8);
  }
  const size_t import_count = word(data, summary + 20);
  reader imports_reader{data, word(data, summary + 24)};
  std::vector<std::string> imports;
  if (import_count > data.size() / 28)
    throw std::runtime_error("Invalid shader package import count");
  for (size_t i = 0; i < import_count; ++i) {
    imports_reader.take(20);
    const auto name = imports_reader.word();
    imports_reader.take(4);
    if (name >= names.size())
      throw std::runtime_error("Invalid shader package import name");
    imports.push_back(names[name]);
  }
  const size_t export_count = word(data, summary + 12);
  reader exports{data, word(data, summary + 16)};
  if (export_count > data.size() / 68)
    throw std::runtime_error("Invalid shader package export count");
  for (size_t i = 0; i < export_count; ++i) {
    const auto type = int32_t(exports.word());
    exports.take(28);
    const size_t size = exports.word(), offset = exports.word();
    exports.take(4);
    const auto net_objects = exports.word();
    exports.take(20);
    exports.take(uint64_t(net_objects) * 4);
    if (type >= 0)
      continue;
    const auto index = size_t(-int64_t(type) - 1);
    if (index >= imports.size())
      throw std::runtime_error("Invalid shader package export class");
    if (imports[index] != "ShaderCache")
      continue;
    const auto cache = reader{data, offset}.take(size);
    const auto none = word(cache, 4);
    if (none >= names.size() || names[none] != "None" || word(cache, 8) || cache.size() < 21 ||
        cache[16] != 2)
      throw std::runtime_error("Unsupported cooked shader cache properties");
    cache_reader(cache, names, offset, false, result).read();
  }
  return result;
}

shader_program link_shader_interfaces(const shader_interface& vertex, const shader_program& layout,
                                      const shader_interface& pixel) {
  if (!vertex.program.vertex || !layout.vertex || pixel.program.vertex ||
      layout.code.size() != vertex.program.code.size())
    throw std::runtime_error("Incompatible shader linking inputs");
  auto result = vertex.program;
  for (const auto index : vertex.fetches)
    for (size_t i = 0; i < 12; ++i)
      result.code.at(index * 12 + i) = layout.code.at(index * 12 + i);
  for (const auto index : vertex.exports) {
    const auto at = index * 12;
    const auto original = word(result.code, at);
    const auto semantic = vertex.semantics.at(original & 63) & 255;
    const auto found = std::ranges::find_if(pixel.semantics,
                                            [&](auto value) { return (value & 255) == semantic; });
    if (found == pixel.semantics.end()) {
      put(result.code, at, 0xc8000000);
      put(result.code, at + 4, 0);
      put(result.code, at + 8, 0x02000000);
    } else {
      put(result.code, at, (original & ~63u) | ((*found >> 8) & 15));
    }
  }
  result.hash = rex::HashXXH3(result.code);
  return result;
}
} // namespace lollipop
