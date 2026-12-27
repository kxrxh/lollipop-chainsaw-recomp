#include "shader_inventory.h"
#include "game/addresses.h"
#include "game/asset_file.h"

#include <algorithm>
#include <array>
#include <charconv>
#include <cstring>
#include <fstream>
#include <map>
#include <optional>
#include <set>
#include <sstream>
#include <stdexcept>
#include <string>
#include <tuple>

#include <rex/hash.h>
#include <rex/xenos/ucode.h>

#include "game/package_lzx.h"
#include "game/shader_metadata.h"

namespace lollipop {
namespace {
constexpr std::string_view legacy_inventory_header = "lollipop-pipelines-v1 d3d12-rov 20261208";
constexpr size_t legacy_description_size = 64;
constexpr size_t description_size = 68;
using pipeline_description = std::array<uint8_t, description_size>;
using fixed_state = std::array<uint8_t, description_size - 32>;
// DXBC 20261222 stores 2-bit alpha, MSAA, depth, formats and blending in bits 45-61.
constexpr uint64_t rov_state_mask = 0x1ffffull << 45;
constexpr size_t max_file_size = 512 * 1024 * 1024;
constexpr std::array<uint8_t, 8> shader_header{'X', 'E', 'S', 'H', 0x20, 0x20, 0x12, 0x19};
constexpr std::array<uint8_t, 8> vulkan_shader_header{'X', 'E', 'S', 'H', 0x20, 0x26, 0x10, 0x17};
constexpr std::array<uint8_t, 8> pipeline_magic{'X', 'E', 'P', 'S', 'D', 'X', 'R', 'O'};
// ReXGlue pipeline_storage::CombineVersions adds the two layout versions and marks fast modes.
constexpr uint32_t pipeline_version = 0x20261222u + 0x20261222u;
constexpr uint32_t fast_vertex_math = 0x80000000u;
constexpr uint32_t fast_texture_fetch = 0x10000000u;
constexpr size_t pipeline_header_size = pipeline_magic.size() + 4;
using descriptions = std::map<uint64_t, pipeline_description>;
constexpr uint64_t loading_copy_hash = 0x896985ccfaf3c47aull;

shader_program make_loading_copy_shader() {
  namespace u = rex::xenos::ucode;
  using instruction = std::array<uint32_t, 3>;
  std::array<instruction, 28> code{};
  const auto exec = [](uint32_t address, uint32_t count, uint32_t sequence = 0,
                       uint32_t fetches = 0, bool end = false) {
    const uint32_t cache = (1u << fetches) - 1;
    const uint32_t low = address | (count << 12) | (sequence << 16) | ((cache & 15) << 28);
    const uint32_t high =
        (uint32_t(end ? u::ControlFlowOpcode::kExecEnd : u::ControlFlowOpcode::kExec) << 12) |
        (1u << 9) | (cache >> 4);
    return uint64_t(low) | (uint64_t(high) << 32);
  };
  const auto alloc = [](u::AllocType type, uint32_t count = 0) {
    return uint64_t(count) | (uint64_t(type) << 41) |
           (uint64_t(u::ControlFlowOpcode::kAlloc) << 44);
  };
  // Five pairs of 48-bit control-flow instructions precede the fetch/ALU instructions.
  const std::array flow{exec(5, 6, 0x555, 6),
                        exec(11, 4, 0x25, 2),
                        alloc(u::AllocType::kMemory, 2),
                        exec(15, 6),
                        alloc(u::AllocType::kMemory, 2),
                        exec(21, 5),
                        alloc(u::AllocType::kVsPosition),
                        exec(26, 1),
                        alloc(u::AllocType::kVsInterpolators),
                        exec(5, 0, 0, 0, true)};
  for (size_t i = 0; i < flow.size(); i += 2)
    code[i / 2] = {uint32_t(flow[i]), uint32_t(flow[i] >> 32) | (uint32_t(flow[i + 1]) << 16),
                   uint32_t(flow[i + 1] >> 16)};
  // Load eight 64-bit elements per vertex from fetch constant 95, undoing 8-in-32 swapping.
  constexpr uint32_t yxwz = 1 | (3 << 6) | (2 << 9);
  for (uint32_t i = 0; i < 8; ++i) {
    const bool full = i % 4 == 0;
    code[5 + i] = {(8 - i) << 12 | (1 << 19) | (31 << 20) | (2 << 25) | (full ? 7u << 27 : 0),
                   yxwz | (1 << 13) | (26 << 16) | (full ? 0 : 1u << 30), 16 | (i * 2 << 8)};
  }
  constexpr uint32_t temp1 = 1u << 31, temp2 = 1u << 30, temp3 = 1u << 29;
  constexpr uint32_t xxxx = (3 << 2) | (2 << 4) | (1 << 6);
  const auto alu = [](u::AluVectorOpcode op, uint32_t destination, uint32_t sources,
                      uint32_t swizzles = 0, bool exporting = true, uint32_t mask = 15) {
    return instruction{destination | (uint32_t(exporting) << 15) | (mask << 16) |
                           (uint32_t(u::AluScalarOpcode::kRetainPrev) << 26),
                       swizzles, sources | (uint32_t(op) << 24)};
  };
  // Rebase the export index by c7.x, then emit two groups of four memory exports.
  code[13] = alu(u::AluVectorOpcode::kAdd, 0, (7 << 8) | temp1 | temp3,
                 (xxxx << 16) | (xxxx << 8) | (1 << 25), false, 1);
  code[14] = {1 << 20 | uint32_t(u::AluScalarOpcode::kMulsc0) << 26, 0,
              255 | uint32_t(u::AluVectorOpcode::kMax) << 24 | temp1 | temp2};
  for (uint32_t group = 0; group < 2; ++group) {
    const uint32_t first = 15 + group * 6;
    code[first] =
        alu(u::AluVectorOpcode::kMad, 32, 6 | (255 << 8) | temp1, (xxxx << 16) | (0x60 << 8));
    for (uint32_t i = 0; i < 4; ++i) {
      const uint32_t source = 8 - group * 4 - i;
      code[first + 1 + i] = alu(u::AluVectorOpcode::kMax, 33 + i,
                                (source << 16) | (source << 8) | temp1 | temp2 | temp3);
    }
  }
  code[20] = {1 << 20 | uint32_t(u::AluScalarOpcode::kAddsc0) << 26, 3 << 6,
              255 | uint32_t(u::AluVectorOpcode::kMax) << 24 | temp1 | temp2};
  code[26] = alu(u::AluVectorOpcode::kSgt, 62, (128 << 16) | (255 << 8) | temp1 | temp3,
                 (xxxx << 16) | (xxxx << 8) | (1 << 26));
  shader_program program{loading_copy_hash, true, {}};
  for (const auto& instruction : code)
    for (uint32_t word : instruction)
      for (unsigned byte = 0; byte < 4; ++byte)
        program.code.push_back(uint8_t(word >> (24 - byte * 8)));
  if (rex::HashXXH3(program.code) != loading_copy_hash)
    throw std::runtime_error("Generated loading copy shader fingerprint mismatch");
  return program;
}

bool read_line(std::istream& file, std::string& line) {
  if (!std::getline(file, line))
    return false;
  if (line.ends_with('\r'))
    line.pop_back();
  return true;
}

uint32_t be32(std::span<const uint8_t> data, size_t offset) {
  return uint32_t(data[offset]) << 24 | uint32_t(data[offset + 1]) << 16 |
         uint32_t(data[offset + 2]) << 8 | data[offset + 3];
}
void validate_shader_code(std::span<const uint8_t> code, std::vector<uint32_t>& words) {
  words.resize(code.size() / 4);
  for (size_t i = 0; i < words.size(); ++i)
    words[i] = be32(code, i * 4);
  if (!rex::xenos::ucode::IsValidShaderCode(words))
    throw std::runtime_error("Invalid control flow in shader library");
}
uint32_t le32(std::span<const uint8_t> data, size_t offset) {
  return uint32_t(data[offset]) | uint32_t(data[offset + 1]) << 8 |
         uint32_t(data[offset + 2]) << 16 | uint32_t(data[offset + 3]) << 24;
}
uint64_t le64(std::span<const uint8_t> data, size_t offset) {
  return uint64_t(le32(data, offset)) | uint64_t(le32(data, offset + 4)) << 32;
}
void append32(std::vector<uint8_t>& data, uint32_t word) {
  for (unsigned i = 0; i < 4; ++i)
    data.push_back(uint8_t(word >> (8 * i)));
}
void append64(std::vector<uint8_t>& data, uint64_t word) {
  append32(data, uint32_t(word));
  append32(data, uint32_t(word >> 32));
}
std::vector<uint8_t> read_file(const std::filesystem::path& path) {
  std::ifstream file(path, std::ios::binary);
#ifdef _MSC_VER
  // MSVC splits stream reads into 4 KiB chunks. Buffer the sequential package scan.
  file.rdbuf()->pubsetbuf(nullptr, 256 * 1024);
#endif
  const auto size = file.seekg(0, std::ios::end).tellg();
  if (!file || size < 0 || uint64_t(size) > max_file_size)
    throw std::runtime_error("Could not read shader input: " + path.string());
  std::vector<uint8_t> data(static_cast<size_t>(size));
  file.seekg(0);
  if (!file.read(reinterpret_cast<char*>(data.data()), data.size()))
    throw std::runtime_error("Incomplete shader input: " + path.string());
  return data;
}
void add_programs(std::map<uint64_t, shader_program>& programs,
                  std::vector<shader_program> additions) {
  for (auto& program : additions) {
    const auto found = programs.find(program.hash);
    if (found != programs.end()) {
      if (found->second.vertex != program.vertex || found->second.code != program.code)
        throw std::runtime_error("Shader fingerprint collision");
    } else {
      programs.emplace(program.hash, std::move(program));
    }
  }
}
std::vector<uint8_t> serialize_programs(const std::map<uint64_t, shader_program>& programs,
                                        std::span<const uint8_t, 8> header = shader_header) {
  std::vector<uint8_t> data(header.begin(), header.end());
  for (const auto& [hash, program] : programs) {
    append64(data, hash);
    append32(data, uint32_t(program.code.size() / 4) | (uint32_t(!program.vertex) << 31));
    data.insert(data.end(), program.code.begin(), program.code.end());
  }
  return data;
}
std::vector<uint8_t> serialize_pipelines(const descriptions& pipelines, bool exact_vertex_math,
                                         bool exact_texture_fetch) {
  const uint32_t version = pipeline_version | (exact_vertex_math ? 0u : fast_vertex_math) |
                           (exact_texture_fetch ? 0u : fast_texture_fetch);
  std::vector<uint8_t> data(pipeline_magic.begin(), pipeline_magic.end());
  data.reserve(pipeline_header_size + pipelines.size() * (description_size + 8));
  for (unsigned i = 0; i < 4; ++i)
    data.push_back(uint8_t(version >> (24 - 8 * i)));
  for (const auto& [hash, description] : pipelines) {
    append64(data, hash);
    data.insert(data.end(), description.begin(), description.end());
  }
  return data;
}
descriptions read_pipelines(std::span<const uint8_t> data) {
  descriptions result;
  // Accuracy changes the generated code, but the recorded draw keys are portable across modes.
  if (data.size() < pipeline_header_size ||
      !std::ranges::equal(data.first(pipeline_magic.size()), pipeline_magic) ||
      (be32(data, 8) & ~(fast_vertex_math | fast_texture_fetch)) != pipeline_version ||
      (data.size() - pipeline_header_size) % (description_size + 8))
    throw std::runtime_error("Unsupported or incomplete D3D12 ROV pipeline cache");
  for (size_t offset = pipeline_header_size; offset < data.size(); offset += description_size + 8) {
    const auto description = data.subspan(offset + 8, description_size);
    const auto hash = rex::HashXXH3(description);
    if (hash != le64(data, offset))
      throw std::runtime_error("Pipeline cache checksum mismatch");
    std::ranges::copy(description, result[hash].begin());
  }
  return result;
}
std::string encode_description(const pipeline_description& description) {
  constexpr char hex[] = "0123456789abcdef";
  std::string line;
  line.reserve(description_size * 2 + 1);
  for (uint8_t byte : description) {
    line += hex[byte >> 4];
    line += hex[byte & 15];
  }
  line += '\n';
  return line;
}

bool generic_pipeline(std::span<const uint8_t> description) {
  return le64(description, 16) && !(le64(description, 24) & rov_state_mask);
}

void upgrade_legacy_description(pipeline_description& d) {
  // The ROV fields above MSAA moved down two bits when RTV flags moved to a separate view.
  // Leave the new alpha, flat interpolation and provoking-vertex flags clear.
  const auto pixel = le64(d, 24);
  if (pixel & ((1ull << 45) | (3ull << 48)))
    throw std::runtime_error("Unsupported legacy ROV shader modification");
  d[30] = uint8_t(pixel >> 50);
  d[31] = uint8_t(pixel >> 58);
  // Insert provoking_vertex_last at bit 6 of the first packed rasterizer word.
  auto raster = le32(d, 40);
  // ReXGlue 0.16 clamps rectangle-list depth and ignores user clip planes for these draws.
  if (((raster >> 4) & 3) == 2) {
    raster &= ~(1u << 10);
    d[10] &= 0xf0;
  }
  const auto shifted = (raster & 0x3f) | ((raster & 0x07ffffc0) << 1);
  for (unsigned i = 0; i < 4; ++i)
    d[40 + i] = uint8_t(shifted >> (8 * i));
  // Older descriptions used the front masks for both faces. The new pair takes a packed u32.
  std::ranges::copy_backward(std::span(d).subspan<48, 16>(), d.end());
  d[48] = uint8_t(raster >> 19);
  d[49] = d[44];
  d[50] = d[51] = 0;
}

descriptions parse_inventory(std::string_view text, std::set<uint64_t>* inferred = nullptr,
                             std::set<uint64_t>* recorded = nullptr,
                             std::string* normalized = nullptr) {
  std::istringstream file{std::string(text)};
  std::string line;
  if (!read_line(file, line) ||
      (line != pipeline_inventory_header && line != legacy_inventory_header))
    throw std::runtime_error("Unsupported pipeline inventory");
  const bool legacy = line == legacy_inventory_header;
  const auto size = legacy ? legacy_description_size : description_size;
  if (normalized)
    *normalized = std::string(pipeline_inventory_header) + '\n';
  descriptions result;
  bool guessing = false;
  bool recording = false;
  while (read_line(file, line)) {
    if (line == "# [inferred]" ||
        line.starts_with("# Legacy draw records with ROV modes inferred") ||
        line.starts_with("# Automatically inferred candidates")) {
      guessing = true;
      recording = false;
    }
    if (line == "# [recorded]" || line == "# [generic]") {
      guessing = false;
      recording = line == "# [recorded]";
    }
    if (line.empty() || line.starts_with('#') || line.starts_with("variant ") ||
        line.starts_with("executable ")) {
      if (normalized)
        *normalized += line + '\n';
      continue;
    }
    if (line.size() != size * 2)
      throw std::runtime_error("Invalid pipeline inventory record");
    pipeline_description description{};
    for (size_t i = 0; i < size; ++i) {
      unsigned value = 0;
      const char* begin = line.data() + i * 2;
      const auto [end, error] = std::from_chars(begin, begin + 2, value, 16);
      if (error != std::errc{} || end != begin + 2)
        throw std::runtime_error("Invalid pipeline inventory encoding");
      description[i] = uint8_t(value);
    }
    if (legacy)
      upgrade_legacy_description(description);
    if (normalized)
      *normalized += encode_description(description);
    const auto hash = rex::HashXXH3(description);
    if (recorded && recording)
      recorded->insert(hash);
    if (result.emplace(hash, description).second && inferred && guessing &&
        !generic_pipeline(description))
      inferred->insert(hash);
  }
  return result;
}

std::set<uint64_t> observed_draws(std::filesystem::path path, bool required) {
  path.replace_extension(".observed");
  std::set<uint64_t> draws;
  if (std::filesystem::is_regular_file(path)) {
    const auto data = read_file(path);
    // A crash may leave an incomplete last hash. The SDK repairs it on open.
    for (size_t i = 0; i + 8 <= data.size(); i += 8)
      draws.insert(le64(data, i));
  } else if (required) {
    throw std::runtime_error("Missing draw log " + path.string() + ". Copy it with the recording.");
  }
  return draws;
}

descriptions bundled_pipelines(const std::filesystem::path& path, std::set<uint64_t>& inferred) {
  const auto bytes = read_file(path);
  return parse_inventory(
      std::string_view(reinterpret_cast<const char*>(bytes.data()), bytes.size()), &inferred);
}

struct executable_location {
  size_t offset;
  size_t size;
  unsigned flags;
};
using executable_locations = std::map<uint64_t, executable_location>;

executable_locations read_locations(std::string_view text) {
  executable_locations locations;
  std::istringstream file{std::string(text)};
  std::string line;
  while (read_line(file, line)) {
    if (!line.starts_with("executable "))
      continue;
    std::istringstream fields(line);
    std::string tag;
    uint64_t hash = 0;
    executable_location location{};
    fields >> tag >> std::hex >> hash >> location.offset >> location.size >> location.flags;
    if (!fields || !(fields >> std::ws).eof() || location.flags > 3 || location.size % 4 ||
        !rex::xenos::ucode::IsValidShaderSize(location.size / 4) ||
        !locations.emplace(hash, location).second)
      throw std::runtime_error("Invalid executable shader location");
  }
  return locations;
}

std::string encode_locations(const executable_locations& locations) {
  std::ostringstream records;
  for (const auto& [hash, location] : locations)
    records << "executable " << std::hex << hash << ' ' << location.offset << ' ' << location.size
            << ' ' << location.flags << '\n';
  return std::move(records).str();
}

shader_program executable_shader(uint64_t hash, executable_location location,
                                 std::span<const uint8_t> image) {
  auto [offset, size, flags] = location;
  // The bundled executable shader records move together in the Japanese image.
  if (offset == 0x7c554 || offset == 0x7c920 || offset == 0x7c9b0)
    offset = guest_address(uint32_t(offset), uint32_t(offset + 0x100));
  if (offset > image.size() || size > image.size() - offset)
    throw std::runtime_error("Invalid executable shader location");
  const auto source = image.subspan(offset, size);
  std::vector<uint8_t> code(source.begin(), source.end());
  if (flags & 2)
    for (size_t i = 0; i < code.size(); i += 4)
      std::reverse(code.begin() + i, code.begin() + i + 4);
  if (rex::HashXXH3(code) != hash)
    throw std::runtime_error("Executable shader does not match the supported disc");
  std::vector<uint32_t> words;
  validate_shader_code(code, words);
  return {hash, bool(flags & 1), std::move(code)};
}

void merge_recorded_shaders(const std::filesystem::path& library,
                            std::span<const uint8_t> executable,
                            std::map<uint64_t, shader_program>& programs,
                            executable_locations& locations, const shader_progress& progress) {
  if (!std::filesystem::is_regular_file(library))
    return;
  auto merged = programs;
  try {
    add_programs(merged, read_shader_library(read_file(library)));
  } catch (const std::runtime_error&) {
    progress("Rebuilding recorded shader cache", 0, 0);
    return;
  }
  // Only runtime additions need an image search. Bundled variants and automatic
  // predictions are already reproducible, even when a prior run wrote them to XSH.
  for (const auto& [hash, program] : merged) {
    if (executable.empty() || programs.contains(hash))
      continue;
    auto found = std::ranges::search(executable, program.code);
    bool swapped = false;
    if (found.empty()) {
      auto code = program.code;
      for (size_t i = 0; i < code.size(); i += 4)
        std::reverse(code.begin() + i, code.begin() + i + 4);
      found = std::ranges::search(executable, code);
      swapped = true;
    }
    if (found.empty())
      continue;
    const auto offset = size_t(found.begin() - executable.begin());
    locations[hash] = {offset, program.code.size(),
                       unsigned(program.vertex) | (unsigned(swapped) << 1)};
  }
  programs = std::move(merged);
}

using variant_sources = std::map<uint64_t, uint64_t>;

variant_sources apply_variants(std::string_view text,
                               std::map<uint64_t, shader_program>& programs) {
  variant_sources origins;
  std::vector<uint32_t> words;
  std::istringstream file{std::string(text)};
  std::string line;
  while (read_line(file, line)) {
    if (!line.starts_with("variant "))
      continue;
    std::istringstream fields(line);
    std::string tag;
    uint64_t target = 0, source = 0;
    fields >> tag >> std::hex >> target >> source;
    if (!fields || !target || !programs.contains(source))
      throw std::runtime_error("Missing base shader for recorded variant");
    auto variant = programs.at(source);
    variant.hash = target;
    uint32_t index, mask, bits;
    size_t previous = 0, count = 0;
    while (fields >> std::ws && !fields.eof()) {
      if (!(fields >> index >> mask >> bits) || index >= variant.code.size() / 4 ||
          (count && index <= previous) || !mask || (bits & ~mask))
        throw std::runtime_error("Invalid shader variant patch");
      const uint32_t word = (be32(variant.code, index * 4) & ~mask) | bits;
      for (unsigned byte = 0; byte < 4; ++byte)
        variant.code[index * 4 + byte] = uint8_t(word >> (24 - byte * 8));
      previous = index;
      ++count;
    }
    if (!count || count > variant.code.size() / 8 || rex::HashXXH3(variant.code) != target)
      throw std::runtime_error("Shader variant checksum mismatch");
    validate_shader_code(variant.code, words);
    add_programs(programs, {std::move(variant)});
    origins.emplace(target, source);
  }
  return origins;
}
std::vector<std::filesystem::path> shader_files(const std::filesystem::path& game) {
  std::vector<std::filesystem::path> files;
  for (const auto& entry : std::filesystem::recursive_directory_iterator(game / "AshGame"))
    if (entry.is_regular_file() && (entry.path().extension() == ".xxx" ||
                                    entry.path().filename() == "GlobalShaderCache-Xbox360.bin"))
      files.push_back(entry.path());
  std::ranges::sort(files);
  return files;
}

std::string shader_family(std::string type) {
  if (type.starts_with("FUber"))
    while (!type.empty() && type.back() >= '0' && type.back() <= '9')
      type.pop_back();
  return type;
}

std::string encode_variant(const shader_program& variant,
                           const std::map<uint64_t, shader_program>& disc) {
  const shader_program* base = nullptr;
  size_t differences = variant.code.size() / 8 + 1;
  for (const auto& [hash, candidate] : disc) {
    if (candidate.vertex != variant.vertex || candidate.code.size() != variant.code.size())
      continue;
    size_t changed = 0;
    for (size_t offset = 0; offset < variant.code.size(); offset += 4)
      changed += be32(variant.code, offset) != be32(candidate.code, offset);
    if (changed < differences) {
      differences = changed;
      base = &candidate;
    }
  }
  if (!base || differences > variant.code.size() / 8)
    throw std::runtime_error("Cannot reconstruct recorded shader " + std::to_string(variant.hash) +
                             " from this disc");
  std::ostringstream record;
  record << "variant " << std::hex << variant.hash << ' ' << base->hash;
  for (size_t offset = 0; offset < variant.code.size(); offset += 4) {
    const uint32_t word = be32(variant.code, offset), original = be32(base->code, offset);
    if (word != original)
      record << ' ' << offset / 4 << ' ' << (word ^ original) << ' ' << (word & (word ^ original));
  }
  return record.str() + '\n';
}

struct prediction {
  descriptions pipelines;
  std::map<uint64_t, shader_program> programs;
};

struct material_inventory {
  shader_asset_metadata assets;
  size_t skipped = 0;

  void add(const std::filesystem::path& path, std::ostream& report,
           std::optional<std::span<const uint8_t>> data = {},
           const shader_package_chunks& decoded = {}) {
    try {
      auto package =
          data ? read_shader_metadata(*data, decoded) : read_shader_metadata(read_file(path));
      assets.interfaces.merge(package.interfaces);
      assets.groups.insert(assets.groups.end(), std::make_move_iterator(package.groups.begin()),
                           std::make_move_iterator(package.groups.end()));
    } catch (const std::runtime_error& error) {
      ++skipped;
      report << "# Skipped metadata " << path.filename().string() << ": " << error.what() << '\n';
    }
  }
};

void scan_package(const std::filesystem::path& path, std::map<uint64_t, shader_program>& programs,
                  material_inventory* materials, std::ostream& report) {
  const auto data = read_file(path);
  add_programs(programs, scan_shader_containers(data));
  const shader_package_chunks decoded(data);
  add_programs(programs, scan_shader_containers(decoded.data()));
  if (materials)
    materials->add(path, report, data, decoded);
}

prediction predict(const material_inventory& materials, const descriptions& known,
                   const variant_sources& origins,
                   const std::map<uint64_t, shader_program>& available,
                   const shader_progress& progress, std::ostream& report,
                   bool all_candidates = false) {
  const auto& assets = materials.assets;
  // Metadata may supply additional programs. Borrow both sets of bytecode for prediction.
  std::map<uint64_t, const shader_program*> programs;
  for (const auto& [hash, program] : available)
    programs.emplace_hint(programs.end(), hash, &program);
  std::map<uint64_t, const shader_interface*> originals;
  for (const auto& [binding, shader] : assets.interfaces) {
    originals.try_emplace(shader.program.hash, &shader);
    const auto [it, inserted] = programs.try_emplace(shader.program.hash, &shader.program);
    if (!inserted &&
        (it->second->vertex != shader.program.vertex || it->second->code != shader.program.code))
      throw std::runtime_error("Shader fingerprint collision in material metadata");
  }
  const auto origin = [&](uint64_t hash) {
    const auto it = origins.find(hash);
    return it == origins.end() ? hash : it->second;
  };
  using state = std::pair<uint64_t, fixed_state>;
  using pass = std::tuple<std::string, std::string, std::string>;
  using key = std::tuple<uint64_t, uint64_t, std::string, std::string, std::string>;
  std::map<std::pair<uint64_t, uint64_t>, std::vector<pipeline_description>> observed;
  std::map<uint64_t, std::map<std::vector<uint8_t>, size_t>> layouts;
  std::map<uint64_t, std::set<uint64_t>> bound_vertices;
  std::set<uint64_t> known_vertices, known_pixels;
  const auto layout_key = [&](uint64_t source, uint64_t bound) {
    std::vector<uint8_t> result;
    if (originals.contains(source) && programs.contains(bound))
      for (const auto i : originals.at(source)->fetches) {
        const auto fetch = std::span(programs.at(bound)->code).subspan(i * 12, 12);
        result.insert(result.end(), fetch.begin(), fetch.end());
      }
    return result;
  };
  for (const auto& [hash, d] : known) {
    const auto v = le64(d, 0), p = le64(d, 16), source = origin(v);
    known_vertices.insert(v);
    known_pixels.insert(p);
    if (le64(d, 8) & ~uint64_t(65535))
      continue;
    observed[{source, p}].push_back(d);
    bound_vertices[source].insert(v);
    ++layouts[source][layout_key(source, v)];
  }
  std::map<uint64_t, std::vector<uint8_t>> preferred;
  for (const auto& [source, choices] : layouts) {
    const auto best =
        std::ranges::max_element(choices, {}, [](const auto& item) { return item.second; });
    preferred.emplace(source, best->first);
  }
  std::map<key, std::set<uint64_t>> seeds, declarations;
  std::map<pass, std::set<state>> states;
  std::set<std::pair<key, uint64_t>> learned;
  for (const auto& group : assets.groups)
    for (const auto& v : group.shaders) {
      const auto& vertex = assets.interfaces.at(v.binding);
      if (!vertex.program.vertex)
        continue;
      for (const auto& p : group.shaders) {
        const auto& pixel = assets.interfaces.at(p.binding);
        if (pixel.program.vertex)
          continue;
        const auto found = observed.find({v.hash, p.hash});
        if (found == observed.end())
          continue;
        const auto family = shader_family(p.type);
        const key k{v.hash, v.binding, v.type, family, group.factory};
        if (!learned.emplace(k, p.binding).second)
          continue;
        for (const auto& d : found->second) {
          const auto modification = le64(d, 24);
          // Legacy records lack draw state. Avoid predicting generic PSOs that cannot match.
          if (!(modification & rov_state_mask) ||
              (modification & ~rov_state_mask) != pixel.pixel_modification ||
              le64(d, 8) != (pixel.pixel_modification & 65535) ||
              link_shader_interfaces(vertex, *programs.at(le64(d, 0)), pixel).hash != le64(d, 0))
            continue;
          fixed_state fixed;
          std::ranges::copy(std::span(d).subspan<32>(), fixed.begin());
          states[{v.type, family, group.factory}].emplace(modification & rov_state_mask, fixed);
          seeds[k].insert(p.hash);
          declarations[k].insert(le64(d, 0));
        }
      }
    }
  std::map<pipeline_description, double> candidates;
  prediction result;
  std::set<std::pair<key, uint64_t>> visited;
  size_t relationships = 0;
  for (size_t i = 0; i < assets.groups.size(); ++i) {
    const auto& group = assets.groups[i];
    progress("Predicting graphics pipelines", uint32_t(i), uint32_t(assets.groups.size()));
    for (const auto& v : group.shaders) {
      const auto& vertex = assets.interfaces.at(v.binding);
      if (!vertex.program.vertex || !bound_vertices.contains(v.hash))
        continue;
      for (const auto& p : group.shaders) {
        const auto& pixel = assets.interfaces.at(p.binding);
        if (pixel.program.vertex)
          continue;
        const auto family = shader_family(p.type);
        const key k{v.hash, v.binding, v.type, family, group.factory};
        const auto state_it = states.find({v.type, family, group.factory});
        if (state_it == states.end())
          continue;
        auto choices = declarations.find(k);
        const bool depth = v.type.starts_with("TDepthOnlyVertexShader");
        if (choices == declarations.end() && !depth)
          continue;
        if (!visited.emplace(k, p.binding).second)
          continue;
        ++relationships;
        const auto& variants = depth ? bound_vertices.at(v.hash) : choices->second;
        double distance = 1;
        if (const auto found = seeds.find(k); found != seeds.end())
          for (const auto seed : found->second) {
            const auto& a = pixel.program.code;
            const auto& b = programs.at(seed)->code;
            size_t different = std::max(a.size(), b.size()) - std::min(a.size(), b.size());
            for (size_t j = 0; j < std::min(a.size(), b.size()); ++j)
              different += a[j] != b[j];
            distance = std::min(distance, double(different) / double(std::max(a.size(), b.size())));
          }
        std::set<std::vector<uint8_t>> used_layouts;
        for (const auto bound : variants) {
          const auto layout = layout_key(v.hash, bound);
          if (!programs.contains(bound) ||
              (!known_pixels.contains(p.hash) && layout != preferred.at(v.hash)) ||
              !used_layouts.insert(layout).second)
            continue;
          auto linked = link_shader_interfaces(vertex, *programs.at(bound), pixel);
          if (known_pixels.contains(p.hash) && !known_vertices.contains(linked.hash))
            continue;
          for (const auto& [rov, fixed] : state_it->second) {
            std::vector<uint8_t> encoded;
            append64(encoded, linked.hash);
            append64(encoded, pixel.pixel_modification & 65535);
            append64(encoded, p.hash);
            append64(encoded, pixel.pixel_modification | rov);
            encoded.insert(encoded.end(), fixed.begin(), fixed.end());
            pipeline_description description;
            std::ranges::copy(encoded, description.begin());
            if (known.contains(rex::HashXXH3(description)))
              continue;
            const auto [it, inserted] = candidates.emplace(description, distance);
            if (!inserted)
              it->second = std::min(it->second, distance);
          }
          result.programs.try_emplace(linked.hash, std::move(linked));
          result.programs.try_emplace(p.hash, pixel.program);
        }
      }
    }
  }
  std::vector<std::pair<pipeline_description, double>> ranked(candidates.begin(), candidates.end());
  std::ranges::sort(ranked, [&](const auto& a, const auto& b) {
    return std::tuple(known_pixels.contains(le64(a.first, 16)), a.second, a.first) <
           std::tuple(known_pixels.contains(le64(b.first, 16)), b.second, b.first);
  });
  // shortcut: limit speculative driver work, expand only when held-out coverage and cold costs
  // justify it.
  constexpr size_t budget = 4096, known_budget = 256;
  size_t new_count = 0, known_count = 0;
  for (const auto& [description, distance] : ranked) {
    auto& count = known_pixels.contains(le64(description, 16)) ? known_count : new_count;
    const auto limit =
        known_pixels.contains(le64(description, 16)) ? known_budget : budget - known_budget;
    if (!all_candidates && count++ >= limit)
      continue;
    result.pipelines.emplace(rex::HashXXH3(description), description);
  }
  std::set<uint64_t> needed;
  for (const auto& [hash, d] : result.pipelines) {
    needed.insert(le64(d, 0));
    needed.insert(le64(d, 16));
  }
  std::erase_if(result.programs, [&](const auto& item) { return !needed.contains(item.first); });
  std::vector<uint32_t> words;
  for (const auto& [hash, program] : result.programs)
    if (!available.contains(hash))
      validate_shader_code(program.code, words);
  report << "# Material groups: " << assets.groups.size()
         << ", shader programs: " << originals.size()
         << ", shader interfaces: " << assets.interfaces.size()
         << ", compatible relationships: " << relationships
         << ", skipped packages: " << materials.skipped << '\n'
         << "# Pipeline candidates: " << candidates.size()
         << ", selected: " << result.pipelines.size()
         << ", shader programs: " << result.programs.size() << '\n';
  return result;
}
} // namespace

static std::vector<shader_program> scan_raw_containers(std::span<const uint8_t> data,
                                                       std::vector<uint32_t>& words) {
  std::vector<shader_program> programs;
  for (size_t offset = 0; offset + 28 <= data.size(); ++offset) {
    const uint32_t signature = be32(data, offset);
    if (signature != 0x102a1100 && signature != 0x102a1101)
      continue;
    const auto bytes = data.subspan(offset);
    const size_t virtual_size = be32(bytes, 4), physical_size = be32(bytes, 8);
    const size_t header = be32(bytes, 24);
    const bool vertex = (signature & 1) != 0;
    if (virtual_size > bytes.size() || physical_size > bytes.size() - virtual_size ||
        header > virtual_size || (vertex ? 40u : 32u) > virtual_size - header)
      continue;
    const size_t start = be32(bytes, header), length = be32(bytes, header + 4);
    if (length % 4 || !rex::xenos::ucode::IsValidShaderSize(length / 4) || start > physical_size ||
        length > physical_size - start)
      continue;
    const auto code = bytes.subspan(virtual_size + start, length);
    validate_shader_code(code, words);
    programs.push_back(
        {rex::HashXXH3(code), vertex, std::vector<uint8_t>(code.begin(), code.end())});
  }
  return programs;
}

std::vector<shader_program> scan_shader_containers(std::span<const uint8_t> data) {
  std::vector<uint32_t> words;
  auto programs = scan_raw_containers(data, words);
  for (size_t offset = 0; offset + 22 <= data.size(); ++offset) {
    if (data[offset + 8] != 0xff)
      continue;
    const size_t decoded = be32(data, offset), packed = be32(data, offset + 4);
    if (decoded < 64 || decoded > 0x8000 || packed < 14 || packed > data.size() - offset - 8 ||
        decoded != (size_t(data[offset + 9]) << 8 | data[offset + 10]) ||
        packed != (size_t(data[offset + 11]) << 8 | data[offset + 12]) + 14)
      continue;
    std::vector<uint8_t> container(decoded);
    if (!decode_package_lzx(data.subspan(offset + 8, packed), container))
      continue;
    auto found = scan_raw_containers(container, words);
    programs.insert(programs.end(), std::make_move_iterator(found.begin()),
                    std::make_move_iterator(found.end()));
  }
  return programs;
}

std::vector<shader_program> read_shader_library(std::span<const uint8_t> data) {
  if (data.size() < shader_header.size() ||
      (!std::ranges::equal(data.first(shader_header.size()), shader_header) &&
       !std::ranges::equal(data.first(shader_header.size()), vulkan_shader_header)))
    throw std::runtime_error("Unsupported shader library");
  std::vector<shader_program> programs;
  std::vector<uint32_t> words;
  size_t offset = shader_header.size();
  while (offset < data.size()) {
    if (data.size() - offset < 12)
      throw std::runtime_error("Incomplete shader library record");
    const auto hash = le64(data, offset);
    const uint32_t count_type = le32(data, offset + 8);
    const uint64_t length = uint64_t(count_type & 0x7fffffff) * 4;
    offset += 12;
    if (!rex::xenos::ucode::IsValidShaderSize(length / 4) || length > data.size() - offset)
      throw std::runtime_error("Invalid shader library size");
    const auto code = data.subspan(offset, size_t(length));
    if (rex::HashXXH3(code) != hash)
      throw std::runtime_error("Shader library checksum mismatch");
    validate_shader_code(code, words);
    programs.push_back(
        {hash, (count_type >> 31) == 0, std::vector<uint8_t>(code.begin(), code.end())});
    offset += size_t(length);
  }
  return programs;
}

uint32_t prepare_shader_inventory(const std::filesystem::path& game,
                                  const std::filesystem::path& cache, std::string_view inventory,
                                  const shader_progress& progress,
                                  std::span<const uint8_t> executable, bool d3d12_pipelines,
                                  bool exact_vertex_math, bool exact_texture_fetch) {
  const auto directory = cache / "shaders/shareable";
  const auto library = cache / "shaders/disc-library.xsh";
  const auto identity = cache / "shaders/disc-library.id";
  const auto files = shader_files(game);
  std::string fingerprint =
      "lollipop-disc-shaders-v3\n" + std::to_string(rex::HashXXH3(executable)) + '\n';
  for (const auto& path : files)
    fingerprint +=
        path.lexically_relative(game).generic_string() + ':' +
        std::to_string(std::filesystem::file_size(path)) + ':' +
        std::to_string(std::filesystem::last_write_time(path).time_since_epoch().count()) + '\n';
  const auto stamp = std::to_string(
      rex::HashXXH3({reinterpret_cast<const uint8_t*>(fingerprint.data()), fingerprint.size()}));
  std::map<uint64_t, shader_program> programs;
  std::ifstream stamp_file(identity);
  std::string previous;
  uint64_t expected_hash = 0;
  stamp_file >> previous >> expected_hash;
  stamp_file.close();
  if (previous == stamp && std::filesystem::is_regular_file(library)) {
    try {
      const auto bytes = read_file(library);
      if (rex::HashXXH3(bytes) != expected_hash)
        throw std::runtime_error("Disc shader cache changed");
      add_programs(programs, read_shader_library(bytes));
    } catch (const std::runtime_error&) {
      programs.clear();
      progress("Rebuilding disc shader cache", 0, 0);
    }
  }
  material_inventory materials;
  std::ostringstream report;
  const bool scan_disc = programs.empty();
  if (scan_disc) {
    uint32_t completed = 0;
    progress("Reading game shaders", completed, uint32_t(files.size()));
    for (const auto& path : files) {
      try {
        scan_package(path, programs, d3d12_pipelines ? &materials : nullptr, report);
      } catch (const std::exception& error) {
        throw std::runtime_error(path.filename().string() + ": " + error.what());
      }
      progress("Reading game shaders", ++completed, uint32_t(files.size()));
    }
    if (programs.empty())
      throw std::runtime_error("No supported shaders were found on this disc");
    // Only cache programs that a fresh installation can find without location records.
    add_programs(programs, scan_shader_containers(executable));
    const auto bytes = serialize_programs(programs);
    const auto id = stamp + " " + std::to_string(rex::HashXXH3(bytes));
    publish_file(library, bytes);
    publish_file(identity, {reinterpret_cast<const uint8_t*>(id.data()), id.size()});
  }
  const auto locations_path = cache / "shaders/executable-inventory.txt";
  auto locations = read_locations(inventory);
  for (const auto& [hash, location] : locations)
    add_programs(programs, {executable_shader(hash, location, executable)});
  std::string cached_locations;
  if (previous == stamp && std::filesystem::is_regular_file(locations_path)) {
    try {
      const auto bytes = read_file(locations_path);
      cached_locations.assign(bytes.begin(), bytes.end());
      for (const auto& [hash, location] : read_locations(cached_locations)) {
        if (programs.contains(hash))
          continue;
        add_programs(programs, {executable_shader(hash, location, executable)});
        locations.emplace(hash, location);
      }
    } catch (const std::runtime_error&) {
      progress("Rebuilding executable shader locations", 0, 0);
    }
  }
  const auto runtime_library = directory / "565707D0.xsh";
  const auto merge_recordings = [&] {
    merge_recorded_shaders(runtime_library, executable, programs, locations, progress);
    const auto text = encode_locations(locations);
    if (previous != stamp || text != cached_locations)
      publish_file(locations_path, {reinterpret_cast<const uint8_t*>(text.data()), text.size()});
  };
  auto pipelines = parse_inventory(inventory);
  if (std::ranges::any_of(
          pipelines, [](const auto& entry) { return le64(entry.second, 0) == loading_copy_hash; }))
    add_programs(programs, {make_loading_copy_shader()});
  const auto origins = apply_variants(inventory, programs);
  if (!d3d12_pipelines) {
    merge_recordings();
    publish_file(runtime_library, serialize_programs(programs, vulkan_shader_header));
    progress("Loaded game shaders", uint32_t(programs.size()), uint32_t(programs.size()));
    return uint32_t(programs.size());
  }
  const auto predicted_identity = cache / "shaders/automatic.id";
  const auto predicted_library = cache / "shaders/automatic.xsh";
  const auto predicted_pipelines = cache / "shaders/automatic.xpso";
  descriptions previous_predictions;
  bool previous_predictions_valid = true;
  const bool have_predictions = std::filesystem::is_regular_file(predicted_pipelines);
  if (have_predictions) {
    try {
      previous_predictions = read_pipelines(read_file(predicted_pipelines));
    } catch (const std::runtime_error&) {
      previous_predictions_valid = false;
    }
  }
  const auto predicted_stamp =
      stamp + ":4:" +
      std::to_string(
          rex::HashXXH3({reinterpret_cast<const uint8_t*>(inventory.data()), inventory.size()}));
  prediction predicted;
  const auto valid_stages = [](const auto& shaders, const auto& description) {
    const auto vertex = shaders.find(le64(description, 0));
    const auto pixel_hash = le64(description, 16);
    const auto pixel = shaders.find(pixel_hash);
    return vertex != shaders.end() && vertex->second.vertex &&
           (!pixel_hash || (pixel != shaders.end() && !pixel->second.vertex));
  };
  bool predictions_ready = false;
  {
    std::ifstream file(predicted_identity);
    std::string id;
    file >> id;
    if (id == predicted_stamp && have_predictions && previous_predictions_valid) {
      try {
        add_programs(predicted.programs, read_shader_library(read_file(predicted_library)));
        for (const auto& [hash, d] : previous_predictions)
          if (!le64(d, 16) || !valid_stages(predicted.programs, d))
            throw std::runtime_error("Incomplete automatic shader cache");
        // Current predictions win on merge. Only retired predictions need filtering below.
        predicted.pipelines = std::move(previous_predictions);
        predictions_ready = true;
      } catch (const std::runtime_error&) {
        predicted = {};
      }
    }
  }
  if (!predictions_ready) {
    if (!scan_disc) {
      for (size_t i = 0; i < files.size(); ++i) {
        progress("Reading material shader relationships", uint32_t(i), uint32_t(files.size()));
        materials.add(files[i], report);
      }
    }
    predicted = predict(materials, pipelines, origins, programs, progress, report);
    publish_file(predicted_library, serialize_programs(predicted.programs));
    publish_file(predicted_pipelines,
                 serialize_pipelines(predicted.pipelines, exact_vertex_math, exact_texture_fetch));
    const auto text = report.str();
    publish_file(cache / "shaders/automatic-report.txt",
                 {reinterpret_cast<const uint8_t*>(text.data()), text.size()});
    publish_file(predicted_identity, {reinterpret_cast<const uint8_t*>(predicted_stamp.data()),
                                      predicted_stamp.size()});
  }
  std::vector<shader_program> inferred;
  for (auto& [hash, program] : predicted.programs)
    inferred.push_back(std::move(program));
  add_programs(programs, std::move(inferred));
  merge_recordings();
  pipelines.merge(predicted.pipelines);
  const auto invalid_pipeline = [&](const auto& entry) {
    return !valid_stages(programs, entry.second);
  };
  if (std::ranges::any_of(pipelines, invalid_pipeline))
    throw std::runtime_error("Pipeline inventory has a missing or mismatched shader stage");
  const auto pipeline_file = directory / "565707D0.rov.d3d12.xpso";
  const auto bundled = cache / "shaders/bundled-inventory.txt";
  if (std::filesystem::is_regular_file(pipeline_file)) {
    const auto draws = observed_draws(pipeline_file, false);
    std::set<uint64_t> old_guesses;
    if (std::filesystem::is_regular_file(bundled)) {
      try {
        bundled_pipelines(bundled, old_guesses);
      } catch (const std::runtime_error&) {
        progress("Rebuilding bundled pipeline history", 0, 0);
      }
    }
    try {
      auto cached = read_pipelines(read_file(pipeline_file));
      std::erase_if(cached, invalid_pipeline);
      std::erase_if(cached, [&](const auto& entry) {
        return !draws.contains(entry.first) &&
               (!previous_predictions_valid || previous_predictions.contains(entry.first) ||
                old_guesses.contains(entry.first));
      });
      pipelines.merge(cached);
    } catch (const std::runtime_error&) {
      progress("Rebuilding recorded pipeline cache", 0, 0);
    }
  }
  // Keep the legacy inventory for its shader relationships. Only specialized pixel
  // pipelines can match a draw, while vertex-only draws have no ROV state.
  std::erase_if(pipelines, [](const auto& entry) { return generic_pipeline(entry.second); });
  publish_file(runtime_library, serialize_programs(programs));
  publish_file(pipeline_file,
               serialize_pipelines(pipelines, exact_vertex_math, exact_texture_fetch));
  publish_file(bundled, {reinterpret_cast<const uint8_t*>(inventory.data()), inventory.size()});
  progress("Game shader inventory ready", uint32_t(programs.size()), uint32_t(programs.size()));
  return uint32_t(programs.size());
}

void collect_shader_inventory(const std::filesystem::path& cache,
                              const std::filesystem::path& output, std::string_view coverage) {
  if (coverage.empty() || coverage.find_first_of("\r\n") != std::string_view::npos)
    throw std::runtime_error("Describe the scenes covered by this collection");
  const auto source = cache / "shaders/shareable/565707D0.rov.d3d12.xpso";
  auto pipelines = read_pipelines(read_file(source));
  const auto draws = observed_draws(source, true);
  std::set<uint64_t> inferred;
  const auto bundled = cache / "shaders/bundled-inventory.txt";
  if (!std::filesystem::is_regular_file(bundled))
    throw std::runtime_error("Missing bundled inventory snapshot. Copy it with the recording.");
  // A cache contains preloaded candidates even when the automatic inventory is absent.
  // Import additions only if a draw actually selected them.
  std::erase_if(pipelines, [&](const auto& entry) { return !draws.contains(entry.first); });
  pipelines.merge(bundled_pipelines(bundled, inferred));
  std::string previous_text;
  if (std::filesystem::is_regular_file(output)) {
    const auto previous = read_file(output);
    previous_text.assign(reinterpret_cast<const char*>(previous.data()), previous.size());
    std::set<uint64_t> recorded;
    auto prior = parse_inventory(previous_text, nullptr, &recorded);
    for (const auto& [hash, description] : prior) {
      if (recorded.contains(hash)) {
        inferred.erase(hash);
        pipelines.emplace(hash, description);
      } else if (generic_pipeline(description)) {
        pipelines.emplace(hash, description);
      }
    }
  }
  std::map<uint64_t, shader_program> disc;
  add_programs(disc, read_shader_library(read_file(cache / "shaders/disc-library.xsh")));
  add_programs(disc, {make_loading_copy_shader()});
  auto observed = disc;
  add_programs(observed, read_shader_library(read_file(cache / "shaders/shareable/565707D0.xsh")));
  apply_variants(previous_text, observed);
  std::string text(pipeline_inventory_header);
  text += "\n# Coverage: " + std::string(coverage) + '\n';
  {
    std::istringstream previous(previous_text);
    std::string line;
    while (read_line(previous, line))
      if (line.starts_with("# Coverage: ") && line != "# Coverage: " + std::string(coverage))
        text += line + '\n';
  }
  const auto locations_path = cache / "shaders/executable-inventory.txt";
  if (std::filesystem::is_regular_file(locations_path)) {
    const auto bytes = read_file(locations_path);
    const auto locations = read_locations(std::string(bytes.begin(), bytes.end()));
    for (const auto& [hash, location] : locations) {
      const auto it = observed.find(hash);
      if (it == observed.end() || it->second.code.size() != location.size ||
          it->second.vertex != bool(location.flags & 1))
        throw std::runtime_error("Executable shader record does not match the recorded program");
      disc.emplace(hash, it->second);
    }
    text += encode_locations(locations);
  }
  std::set<uint64_t> needed;
  for (const auto& [hash, description] : pipelines)
    for (size_t offset : {size_t(0), size_t(16)})
      if (const auto shader = le64(description, offset))
        needed.insert(shader);
  for (const auto hash : needed) {
    if (disc.contains(hash))
      continue;
    if (!observed.contains(hash))
      throw std::runtime_error("Recorded pipeline has no shader program");
    text += encode_variant(observed.at(hash), disc);
  }
  std::array<std::string, 3> groups;
  for (const auto& [hash, description] : pipelines) {
    const bool guess = inferred.contains(hash) && !draws.contains(hash);
    groups[generic_pipeline(description) ? 2 : guess ? 1 : 0] += encode_description(description);
  }
  constexpr std::array labels{"# [recorded]\n", "# [inferred]\n", "# [generic]\n"};
  for (size_t i = 0; i < groups.size(); ++i)
    if (!groups[i].empty()) {
      text += labels[i];
      text += groups[i];
    }
  publish_file(output, {reinterpret_cast<const uint8_t*>(text.data()), text.size()});
}

void discover_shader_pipelines(const std::filesystem::path& inventory,
                               std::span<const std::filesystem::path> recordings,
                               std::ostream& report) {
  const auto bytes = read_file(inventory);
  const auto known = parse_inventory(std::string(bytes.begin(), bytes.end()));
  descriptions observed;
  for (const auto& path : recordings) {
    try {
      auto records = read_pipelines(read_file(path));
      const auto draws = observed_draws(path, true);
      std::erase_if(records, [&](const auto& entry) { return !draws.contains(entry.first); });
      observed.merge(records);
    } catch (const std::runtime_error& error) {
      throw std::runtime_error(path.string() + ": " + error.what());
    }
  }

  // The ROV record stores two shader hash/modification pairs followed by fixed-function state.
  using shader_key = std::pair<uint64_t, uint64_t>;
  std::set<shader_key> vertices, pixels;
  std::set<fixed_state> states;
  const auto state_key = [](const pipeline_description& description) {
    fixed_state state;
    std::ranges::copy(std::span(description).subspan<32>(), state.begin());
    return state;
  };
  for (const auto& [hash, d] : known) {
    vertices.emplace(le64(d, 0), le64(d, 8));
    pixels.emplace(le64(d, 16), le64(d, 24));
    states.insert(state_key(d));
  }
  size_t existing = 0, reusable = 0, capture = 0;
  for (const auto& [hash, d] : observed) {
    if (known.contains(hash)) {
      ++existing;
      continue;
    }
    if (vertices.contains({le64(d, 0), le64(d, 8)}) &&
        pixels.contains({le64(d, 16), le64(d, 24)}) && states.contains(state_key(d))) {
      ++reusable;
    } else {
      ++capture;
      report << "# Needs full collection: ";
    }
    report << encode_description(d);
  }
  report << "# Already covered: " << existing << ", reusable: " << reusable
         << ", need full collection: " << capture << '\n';
}

void predict_shader_inventory(const std::filesystem::path& game,
                              const std::filesystem::path& inventory,
                              const std::filesystem::path& output, std::ostream& report,
                              bool all_candidates) {
  const auto bytes = read_file(inventory);
  std::string text;
  const auto known =
      parse_inventory(std::string(bytes.begin(), bytes.end()), nullptr, nullptr, &text);
  const auto files = shader_files(game);
  std::map<uint64_t, shader_program> disc;
  material_inventory materials;
  for (const auto& path : files)
    scan_package(path, disc, &materials, report);
  auto available = disc;
  const auto origins = apply_variants(text, available);
  auto predicted = predict(
      materials, known, origins, available, [](auto, auto, auto) {}, report, all_candidates);
  text += "# [inferred]\n";
  for (const auto& [hash, program] : predicted.programs)
    if (!available.contains(hash))
      text += encode_variant(program, disc);
  for (const auto& [hash, description] : predicted.pipelines)
    text += encode_description(description);
  publish_file(output, {reinterpret_cast<const uint8_t*>(text.data()), text.size()});
}
} // namespace lollipop
