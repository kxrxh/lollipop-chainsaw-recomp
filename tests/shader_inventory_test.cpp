#include "game/package_lzx.h"
#include "game/shader_inventory.h"
#include "game/shader_metadata.h"

#include <algorithm>
#include <array>
#include <fstream>
#include <memory>
#include <sstream>
#include <stdexcept>
#include <string>
#include <thread>
#include <utility>
#include <vector>
#ifdef _WIN32
#include <windows.h>
#endif

#include <rex/hash.h>
#include <rex/xenos/ucode.h>

namespace {
void check(bool value, const char* message) {
  if (!value)
    throw std::runtime_error(message);
}
void be32(std::vector<uint8_t>& data, size_t offset, uint32_t value) {
  for (unsigned i = 0; i < 4; ++i)
    data[offset + i] = uint8_t(value >> (24 - i * 8));
}
void le32(std::vector<uint8_t>& data, uint32_t value) {
  for (unsigned i = 0; i < 4; ++i)
    data.push_back(uint8_t(value >> (i * 8)));
}
void le64(std::vector<uint8_t>& data, uint64_t value) {
  le32(data, uint32_t(value));
  le32(data, uint32_t(value >> 32));
}
void write(const std::filesystem::path& path, std::span<const uint8_t> data) {
  std::filesystem::create_directories(path.parent_path());
  std::ofstream file(path, std::ios::binary);
  file.write(reinterpret_cast<const char*>(data.data()), data.size());
  check(bool(file), "Write synthetic shader fixture");
}
template <class F> void rejects(F function) {
  try {
    function();
  } catch (const std::runtime_error&) {
    return;
  }
  throw std::runtime_error("Malformed shader data was accepted");
}
std::vector<uint8_t> container() {
  std::vector<uint8_t> data(88);
  be32(data, 0, 0x102a1101);
  be32(data, 4, 76);
  be32(data, 8, 12);
  be32(data, 24, 36);
  be32(data, 40, 12);
  for (unsigned i = 76; i < 88; ++i)
    data[i] = uint8_t(i);
  return data;
}
std::vector<uint8_t> compress(std::span<const uint8_t> input) {
  std::vector<uint8_t> stream;
  bool first = true;
  for (const auto part : {input.first(5), input.subspan(5)}) {
    const unsigned bits = first ? 28 : 27;
    const uint32_t header = ((3u << 24) | uint32_t(part.size())) << (32 - bits);
    stream.insert(stream.end(), {uint8_t(header >> 16), uint8_t(header >> 24), uint8_t(header),
                                 uint8_t(header >> 8)});
    for (int i = 0; i < 3; ++i)
      le32(stream, 1);
    stream.insert(stream.end(), part.begin(), part.end());
    first = false;
  }
  std::vector<uint8_t> result{0xff, uint8_t(input.size() >> 8), uint8_t(input.size()),
                              uint8_t(stream.size() >> 8), uint8_t(stream.size())};
  result.insert(result.end(), stream.begin(), stream.end());
  result.resize(result.size() + 9);
  return result;
}
std::vector<uint8_t> library(std::span<const uint8_t> code) {
  std::vector<uint8_t> data{'X', 'E', 'S', 'H', 0x20, 0x20, 0x12, 0x19};
  le64(data, rex::HashXXH3(code));
  le32(data, uint32_t(code.size() / 4));
  data.insert(data.end(), code.begin(), code.end());
  return data;
}
} // namespace

int main(int argc, char** argv) try {
  check(argc == 2, "Expected isolated test directory");
  {
    using namespace rex::xenos::ucode;
    static_assert(IsValidShaderSize(3) && IsValidShaderSize(UINT16_MAX));
    static_assert(!IsValidShaderSize(2) && !IsValidShaderSize(0x7fffffff));
    std::array<uint32_t, 6> words{0x1001, 0x2000, 0, 0, 0, 0};
    check(IsValidShaderCode(words), "Allow EXEC ending at the last complete instruction");
    check(!IsValidShaderCode(std::span(words).first(5)), "Reject a partial EXEC target");
    words[0] = 0x2001;
    check(!IsValidShaderCode(words), "Reject EXEC past the end of the shader");
    words = {0, 0x20010000, 0x20000000, 0, 0, 0};
    check(!IsValidShaderCode(words), "Check the second packed control-flow instruction");
  }
  const auto raw = container();
  const auto programs = lollipop::scan_shader_containers(raw);
  check(programs.size() == 1 && programs[0].vertex && programs[0].code.size() == 12,
        "Extract complete shader container");
  auto malformed = raw;
  be32(malformed, 24, 0xffffffff);
  check(lollipop::scan_shader_containers(malformed).empty(), "Reject out-of-range shader header");
  auto packed = compress(raw);
  std::vector<uint8_t> decoded(raw.size());
  check(lollipop::decode_package_lzx(packed, decoded) && decoded == raw,
        "XMem odd uncompressed blocks have no CAB padding");
  std::vector<uint8_t> serialized(8);
  be32(serialized, 0, uint32_t(raw.size()));
  be32(serialized, 4, uint32_t(packed.size()));
  serialized.insert(serialized.end(), packed.begin(), packed.end());
  check(lollipop::scan_shader_containers(serialized).size() == 1,
        "Extract individually compressed Unreal shaders");
  const auto valid_library = library(programs[0].code);
  {
    auto pixel = raw;
    be32(pixel, 0, 0x102a1100);
    be32(pixel, 48, 0x0700);
    be32(pixel, 52, 0x20000);
    be32(pixel, 56, 2 << 5);
    be32(pixel, 68, 0x0050);
    be32(pixel, 72, 0x0151);
    const auto code = compress(pixel);
    std::vector<uint8_t> global(17);
    be32(global, 0, 0x47534d42);
    be32(global, 4, 813);
    be32(global, 8, 8);
    global[12] = 2;
    be32(global, 13, 1);
    const std::string type = "FTestPixelShader";
    auto append_be = [&](uint32_t value) {
      const auto at = global.size();
      global.resize(at + 4);
      be32(global, at, value);
    };
    append_be(uint32_t(type.size() + 1));
    global.insert(global.end(), type.begin(), type.end());
    global.push_back(0);
    append_be(1);
    global.resize(global.size() + 16);
    append_be(0);
    append_be(uint32_t(pixel.size()));
    append_be(1);
    append_be(uint32_t(pixel.size()));
    append_be(uint32_t(code.size()));
    global.insert(global.end(), code.begin(), code.end());
    const auto metadata = lollipop::read_shader_metadata(global);
    check(metadata.interfaces.size() == 1 && metadata.groups.size() == 1 &&
              metadata.groups[0].factory == "global" &&
              metadata.groups[0].shaders[0].type == type &&
              metadata.interfaces.begin()->second.pixel_modification == (uint64_t(15) << 32 | 3),
          "Read compressed shader GUIDs, semantic inputs and pixel-position generation");
    auto alias_pixel = pixel;
    be32(alias_pixel, 68, 0x0051);
    const auto alias_code = compress(alias_pixel);
    auto aliases = global;
    be32(aliases, 13, 2);
    auto alias_word = [&](uint32_t value) {
      const auto at = aliases.size();
      aliases.resize(at + 4);
      be32(aliases, at, value);
    };
    const std::string alias_type = "FOtherPixelShader";
    alias_word(uint32_t(alias_type.size() + 1));
    aliases.insert(aliases.end(), alias_type.begin(), alias_type.end());
    aliases.push_back(0);
    alias_word(1);
    aliases.resize(aliases.size() + 16, 1);
    alias_word(0);
    alias_word(uint32_t(alias_pixel.size()));
    alias_word(1);
    alias_word(uint32_t(alias_pixel.size()));
    alias_word(uint32_t(alias_code.size()));
    aliases.insert(aliases.end(), alias_code.begin(), alias_code.end());
    const auto bindings = lollipop::read_shader_metadata(aliases);
    check(bindings.interfaces.size() == 2 &&
              bindings.groups[0].shaders[0].hash == bindings.groups[0].shaders[1].hash &&
              bindings.groups[0].shaders[0].binding != bindings.groups[0].shaders[1].binding,
          "Keep distinct semantic bindings when shader bytecode fingerprints are identical");
    for (size_t size = 24; size < global.size(); ++size)
      rejects([&] { lollipop::read_shader_metadata(std::span(global).first(size)); });
    auto broken = global;
    be32(broken, 13, 0xffffffff);
    rejects([&] { lollipop::read_shader_metadata(broken); });
    broken = global;
    be32(broken, 4, 814);
    rejects([&] { lollipop::read_shader_metadata(broken); });
    broken = global;
    broken.back() ^= 1;
    // The compressed tail has unused checksum bytes; corrupt the frame header instead.
    broken[global.size() - code.size()] ^= 1;
    rejects([&] { lollipop::read_shader_metadata(broken); });
    std::vector<uint8_t> cache(21);
    cache[16] = 2;
    be32(cache, 17, 1);
    auto add = [](std::vector<uint8_t>& data, uint32_t value) {
      const auto at = data.size();
      data.resize(at + 4);
      be32(data, at, value);
    };
    add(cache, 3);
    add(cache, 0);
    cache.insert(cache.end(), global.begin() + 21 + type.size() + 1, global.end());
    constexpr size_t cache_offset = 1024;
    add(cache, 1);
    const auto metadata_record = cache.size();
    cache.resize(cache.size() + 48);
    be32(cache, metadata_record + 44, uint32_t(cache_offset + cache.size()));
    add(cache, 1);
    cache.resize(cache.size() + 16);
    add(cache, 0);
    add(cache, 0);
    add(cache, 1);
    cache.resize(cache.size() + 29); // Normal compression setting occupies one byte.
    add(cache, 0);
    add(cache, 813);
    add(cache, 8);
    const auto map_end = cache.size();
    add(cache, 0);
    add(cache, 0);
    add(cache, 1);
    add(cache, 1);
    add(cache, 3);
    add(cache, 0);
    cache.resize(cache.size() + 16);
    add(cache, 3);
    add(cache, 0);
    add(cache, 2);
    add(cache, 0);
    be32(cache, map_end, uint32_t(cache_offset + cache.size()));
    std::vector<uint8_t> package(cache_offset);
    be32(package, 0, 0x9e2a83c1);
    be32(package, 4, 0x0008032d);
    be32(package, 12, 5);
    be32(package, 25, 4);
    be32(package, 29, 128);
    be32(package, 33, 1);
    be32(package, 37, 628);
    be32(package, 41, 1);
    be32(package, 45, 600);
    size_t cursor = 128;
    for (const auto& name : {std::string("None"), std::string("ShaderCache"),
                             std::string("FLocalVertexFactory"), type}) {
      be32(package, cursor, uint32_t(name.size() + 1));
      std::ranges::copy(name, package.begin() + cursor + 4);
      cursor += 4 + name.size() + 1 + 8;
    }
    be32(package, 620, 1);
    be32(package, 628, 0xffffffff);
    be32(package, 660, uint32_t(cache.size()));
    be32(package, 664, cache_offset);
    package.insert(package.end(), cache.begin(), cache.end());
    const auto material = lollipop::read_shader_metadata(package);
    check(
        material.interfaces.size() == 1 && material.groups.size() == 1 &&
            material.groups[0].factory == "FLocalVertexFactory" &&
            material.groups[0].shaders[0].hash == metadata.groups[0].shaders[0].hash,
        "Resolve material permutation GUIDs and vertex factories with byte-sized normal settings");
    auto wrap = [&] {
      const auto payload = compress(package);
      std::vector<uint8_t> outer(24);
      be32(outer, 0, 0x9e2a83c1);
      be32(outer, 4, 0x20000);
      be32(outer, 8, uint32_t(payload.size()));
      be32(outer, 12, uint32_t(package.size()));
      be32(outer, 16, uint32_t(payload.size()));
      be32(outer, 20, uint32_t(package.size()));
      outer.insert(outer.end(), payload.begin(), payload.end());
      return outer;
    };
    check(lollipop::read_shader_metadata(wrap()).groups.size() == 1,
          "Read fully compressed material shader metadata");
    be32(package, 4, 0x0008032e);
    rejects([&] { lollipop::read_shader_metadata(wrap()); });
    be32(package, 4, 0x0008032d);
    be32(package, cache_offset + map_end, uint32_t(package.size() + 1));
    rejects([&] { lollipop::read_shader_metadata(package); });
  }
  {
    lollipop::shader_interface vertex, pixel;
    vertex.program.vertex = true;
    vertex.program.code.resize(48);
    vertex.semantics = {0x0050, 0x0151};
    vertex.fetches = {1};
    vertex.exports = {2, 3};
    be32(vertex.program.code, 24, 0xc80f8000);
    be32(vertex.program.code, 28, 0x12345678);
    be32(vertex.program.code, 32, 0xe2000000);
    be32(vertex.program.code, 36, 0xc80f8001);
    auto layout = vertex.program;
    be32(layout.code, 12, 0x12345678);
    pixel.semantics = {0x0351};
    const auto linked = lollipop::link_shader_interfaces(vertex, layout, pixel);
    auto expected = layout.code;
    be32(expected, 24, 0xc8000000);
    be32(expected, 28, 0);
    be32(expected, 32, 0x02000000);
    be32(expected, 36, 0xc80f8003);
    check(linked.code == expected && linked.hash == rex::HashXXH3(expected),
          "Reuse the vertex layout, remove unread exports and relink semantic registers");
    pixel.program.vertex = true;
    rejects([&] { lollipop::link_shader_interfaces(vertex, layout, pixel); });
    pixel.program.vertex = false;
    layout.code.pop_back();
    rejects([&] { lollipop::link_shader_interfaces(vertex, layout, pixel); });
  }
  check(lollipop::read_shader_library(valid_library).size() == 1, "Read validated shader library");
  rejects([&] { lollipop::read_shader_library(library(std::array<uint8_t, 8>{})); });
  rejects([&] { lollipop::read_shader_library(library(std::vector<uint8_t>(65536 * 4))); });
  for (size_t size = 9; size < valid_library.size(); ++size)
    rejects([&] { lollipop::read_shader_library(std::span(valid_library).first(size)); });
  auto corrupt = valid_library;
  corrupt.back() ^= 1;
  rejects([&] { lollipop::read_shader_library(corrupt); });
  const std::filesystem::path root = argv[1];
  write(root / "game/AshGame/GlobalShaderCache-Xbox360.bin", serialized);
  const auto prepare = [&](std::string_view inventory) {
    lollipop::prepare_shader_inventory(
        root / "game", root / "cache", inventory, [](auto, auto completed, auto total) {
          check(completed <= total, "Progress uses real work counts");
        });
  };
  const std::string header = "lollipop-pipelines-v1 d3d12-rov 20260226\n";
  {
    std::vector<uint8_t> truncated(16);
    be32(truncated, 8, 0x9e2a83c1);
    be32(truncated, 12, 0x20000);
    write(root / "truncated/AshGame/broken.xxx", truncated);
    write(root / "truncated/AshGame/valid.xxx", serialized);
    rejects([&] {
      lollipop::prepare_shader_inventory(root / "truncated", root / "truncated-cache", header,
                                         [](auto, auto, auto) {});
    });
  }
  {
    const auto cache = root / "cancel-cache";
    const auto library = cache / "shaders/disc-library.xsh";
    const auto identity = cache / "shaders/disc-library.id";
    write(library, valid_library);
    std::ofstream(identity) << "previous-cache-identity";
    bool cancelled = false;
    rejects([&] {
      lollipop::prepare_shader_inventory(root / "game", cache, header,
                                         [&](auto stage, auto completed, auto) {
                                           if (stage == "Reading game shaders" && completed != 0) {
                                             cancelled = true;
                                             throw std::runtime_error("Preparation cancelled");
                                           }
                                         });
    });
    std::ifstream saved_library(library, std::ios::binary);
    const std::vector<uint8_t> bytes((std::istreambuf_iterator<char>(saved_library)), {});
    std::ifstream saved_identity(identity);
    std::string stamp;
    saved_identity >> stamp;
    check(cancelled && bytes == valid_library && stamp == "previous-cache-identity",
          "Cancelling a disc scan preserves the previous shader cache and identity");
  }
  {
    const auto cache = root / "vulkan-cache";
    const auto count = lollipop::prepare_shader_inventory(
        root / "game", cache, header, [](auto, auto, auto) {}, {}, false);
    std::ifstream file(cache / "shaders/shareable/565707D0.xsh", std::ios::binary);
    const std::vector<uint8_t> bytes((std::istreambuf_iterator<char>(file)), {});
    auto expected = valid_library;
    be32(expected, 4, 0x20261017);
    check(bytes == expected && count == 1 && lollipop::read_shader_library(bytes).size() == count,
          "Vulkan shader storage preserves the SDK version and microcode");
  }
  prepare(header);
  {
    const auto automatic = root / "cache/shaders/automatic.xpso";
    const auto identity = root / "cache/shaders/automatic.id";
    write(automatic, std::array<uint8_t, 1>{0});
    prepare(header);
    check(std::filesystem::file_size(automatic) == 12,
          "Rebuild a corrupt automatic pipeline cache before rendering");
    std::filesystem::remove(automatic);
    prepare(header);
    check(std::filesystem::file_size(automatic) == 12,
          "Rebuild missing predictions even when the cache identity matches");
    std::ifstream before_file(identity);
    const std::string before((std::istreambuf_iterator<char>(before_file)), {});
    before_file.close();
    prepare(header + "# Updated inventory\n");
    std::ifstream after_file(identity);
    const std::string after((std::istreambuf_iterator<char>(after_file)), {});
    check(before != after, "Invalidate predictions when the bundled inventory changes");
  }
#ifdef _WIN32
  {
    const auto path = root / "cache/shaders/shareable/565707D0.xsh";
    const auto handle = CreateFileW(path.c_str(), GENERIC_READ, FILE_SHARE_READ, nullptr,
                                    OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, nullptr);
    check(handle != INVALID_HANDLE_VALUE, "Hold cache file without delete sharing");
    std::unique_ptr<void, decltype(&CloseHandle)> held(handle, &CloseHandle);
    std::jthread release([held = std::move(held)]() mutable {
      Sleep(75);
      held.reset();
    });
    prepare(header);
  }
  {
    const auto path = root / "cache/shaders/shareable/565707D0.xsh";
    const auto handle = CreateFileW(path.c_str(), GENERIC_READ, FILE_SHARE_READ, nullptr,
                                    OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, nullptr);
    check(handle != INVALID_HANDLE_VALUE, "Keep cache locked through publication failure");
    std::unique_ptr<void, decltype(&CloseHandle)> held(handle, &CloseHandle);
    rejects([&] { prepare(header); });
    std::ifstream preserved(path, std::ios::binary);
    const std::vector<uint8_t> bytes((std::istreambuf_iterator<char>(preserved)), {});
    check(bytes == valid_library, "Failed publication preserves the original cache");
  }
#endif
  prepare(header);
  prepare("lollipop-pipelines-v1 d3d12-rov 20260226\r\n");
  rejects([&] { prepare(header + "not-a-pipeline\n"); });
  auto variant = programs[0].code;
  variant[5] ^= 3;
  write(root / "cache/shaders/shareable/565707D0.xsh", library(variant));
  std::vector<uint8_t> description(64);
  const auto hash = rex::HashXXH3(variant);
  for (unsigned i = 0; i < 8; ++i)
    description[i] = uint8_t(hash >> (i * 8));
  std::vector<uint8_t> pipelines{'X', 'E', 'P', 'S', 'D', 'X', 'R', 'O', 0x20, 0x26, 0x02, 0x26};
  le64(pipelines, rex::HashXXH3(description));
  pipelines.insert(pipelines.end(), description.begin(), description.end());
  write(root / "cache/shaders/shareable/565707D0.rov.d3d12.xpso", pipelines);
  const auto output = root / "collected.txt";
  {
    const auto automatic = root / "cache/shaders/automatic.xpso";
    write(automatic, pipelines);
    const auto candidates = root / "candidates-not-observed.txt";
    lollipop::collect_shader_inventory(root / "cache", candidates, "No observed additions");
    std::ifstream candidate_file(candidates);
    const std::string candidate_text((std::istreambuf_iterator<char>(candidate_file)), {});
    check(candidate_text.find("variant ") == std::string::npos &&
              std::ranges::count(candidate_text, '\n') == 2,
          "Do not turn unused automatic candidates into gameplay collection evidence");
    prepare(header + "# Changed prediction policy\n");
    check(std::filesystem::file_size(root / "cache/shaders/shareable/565707D0.rov.d3d12.xpso") ==
              12,
          "Retire old speculative pipelines when predictions are rebuilt");
    write(root / "cache/shaders/shareable/565707D0.rov.d3d12.xpso", pipelines);
  }
  lollipop::collect_shader_inventory(root / "cache", output, "Synthetic variant");
  lollipop::collect_shader_inventory(root / "cache", output, "Merged synthetic variant");
  std::ifstream file(output);
  const std::string inventory((std::istreambuf_iterator<char>(file)), {});
  check(inventory.find("variant ") != std::string::npos,
        "Collect reconstructable runtime variants");
  write(root / "cache/shaders/shareable/565707D0.xsh", valid_library);
  prepare(inventory);
  std::ifstream restored(root / "cache/shaders/shareable/565707D0.xsh", std::ios::binary);
  const std::vector<uint8_t> bytes((std::istreambuf_iterator<char>(restored)), {});
  restored.close();
  const auto rebuilt = lollipop::read_shader_library(bytes);
  check(std::ranges::any_of(rebuilt,
                            [&](const auto& p) { return p.hash == hash && p.code == variant; }),
        "Rebuild recorded variants from disc and metadata alone");
  rejects([&] { prepare(header + "variant 1 2 0 1 1\n"); });
  const auto cached_library = root / "cache/shaders/shareable/565707D0.xsh";
  const auto cached_pipelines = root / "cache/shaders/shareable/565707D0.rov.d3d12.xpso";
  {
    auto wrong_stage = description;
    for (unsigned i = 0; i < 8; ++i)
      wrong_stage[i] = wrong_stage[16 + i] = uint8_t(programs[0].hash >> (i * 8));
    auto cache = pipelines;
    cache.resize(12);
    le64(cache, rex::HashXXH3(wrong_stage));
    cache.insert(cache.end(), wrong_stage.begin(), wrong_stage.end());
    write(cached_pipelines, cache);
    prepare(header);
    check(std::filesystem::file_size(cached_pipelines) == 12,
          "Discard a recorded pipeline that binds a vertex shader as a pixel shader");
  }
  for (const auto& path :
       {root / "cache/shaders/disc-library.xsh", cached_library, cached_pipelines}) {
    write(path, std::array<uint8_t, 1>{0});
    prepare(header);
    check(std::filesystem::file_size(path) > 1, "Rebuild a damaged local cache");
  }
  auto partial_library = library(variant);
  partial_library.push_back(0);
  write(cached_library, partial_library);
  write(cached_pipelines, pipelines);
  prepare(header);
  check(std::filesystem::file_size(cached_library) == valid_library.size() &&
            std::filesystem::file_size(cached_pipelines) == 12,
        "Discard pipelines whose shader was lost in an interrupted cache write");
  auto partial_pipelines = pipelines;
  partial_pipelines.push_back(0);
  write(cached_pipelines, partial_pipelines);
  prepare(header);
  check(std::filesystem::file_size(cached_pipelines) == 12,
        "Rebuild a pipeline cache with an incomplete tail");
  std::string missing_shader = header;
  constexpr char hex[] = "0123456789abcdef";
  for (uint8_t byte : description) {
    missing_shader += hex[byte >> 4];
    missing_shader += hex[byte & 15];
  }
  rejects([&] { prepare(missing_shader + '\n'); });
  {
    const auto baseline = root / "discovery-inventory.txt";
    const auto recording = root / "discovery.xpso";
    auto other_state = missing_shader.substr(header.size());
    other_state[2 * 8 + 1] = '1';
    other_state[2 * 32 + 1] = '1';
    std::ofstream(baseline) << missing_shader << '\n' << other_state << '\n';
    auto cache = pipelines;
    auto add = [&](const auto& d) {
      le64(cache, rex::HashXXH3(d));
      cache.insert(cache.end(), d.begin(), d.end());
    };
    auto d = description;
    d[32] = 1; // Known shader forms and state, in a new combination.
    add(d);
    d[16] = 42; // Unknown pixel shader.
    add(d);
    d = description;
    d[8] = 2; // Unknown vertex shader modification.
    add(d);
    d = description;
    d[32] = 2; // Unknown fixed-function state.
    add(d);
    write(recording, cache);
    std::ostringstream report;
    lollipop::discover_shader_pipelines(baseline, std::array{recording, recording}, report);
    auto reusable = missing_shader.substr(header.size());
    reusable[2 * 32 + 1] = '1';
    std::istringstream lines(report.str());
    std::vector<std::string> additions;
    size_t unresolved = 0;
    for (std::string line; std::getline(lines, line);) {
      if (line.starts_with("# Needs full collection: "))
        ++unresolved;
      if (!line.starts_with('#'))
        additions.push_back(line);
    }
    check(
        additions == std::vector{reusable} && unresolved == 3 &&
            report.str().ends_with("# Already covered: 1, reusable: 1, need full collection: 3\n"),
        "Identify new combinations and deduplicate recordings");
    cache.back() ^= 1;
    const auto damaged = root / "damaged.xpso";
    write(damaged, cache);
    std::ostringstream partial;
    rejects([&] {
      lollipop::discover_shader_pipelines(baseline, std::array{recording, damaged}, partial);
    });
    check(partial.str().empty(), "Reject corrupt recordings before emitting any additions");
  }
  {
    const auto generated_cache = root / "generated-copy-cache";
    std::vector<uint8_t> copy_description(64);
    constexpr uint64_t copy_hash = 0x896985ccfaf3c47aull;
    for (unsigned i = 0; i < 8; ++i)
      copy_description[i] = uint8_t(copy_hash >> (i * 8));
    std::string copy_inventory = header;
    for (uint8_t byte : copy_description) {
      copy_inventory += hex[byte >> 4];
      copy_inventory += hex[byte & 15];
    }
    copy_inventory += '\n';
    lollipop::prepare_shader_inventory(root / "game", generated_cache, copy_inventory,
                                       [](auto, auto, auto) {});
    const auto generated_library = generated_cache / "shaders/shareable/565707D0.xsh";
    std::ifstream generated_file(generated_library, std::ios::binary);
    const std::vector<uint8_t> generated_bytes((std::istreambuf_iterator<char>(generated_file)),
                                               {});
    generated_file.close();
    const auto generated = lollipop::read_shader_library(generated_bytes);
    check(std::ranges::any_of(generated,
                              [](const auto& program) {
                                return program.hash == copy_hash && program.vertex &&
                                       program.code.size() == 336;
                              }),
          "Prepare the exact engine copy shader without any warm-up play");
    const auto collected_copy = root / "generated-copy-inventory.txt";
    lollipop::collect_shader_inventory(generated_cache, collected_copy, "Generated copy");
    std::ifstream collected_file(collected_copy);
    const std::string collected_text((std::istreambuf_iterator<char>(collected_file)), {});
    check(collected_text.find(copy_inventory.substr(header.size())) != std::string::npos,
          "Keep generated copy pipelines in portable inventories");
    write(generated_library, std::array<uint8_t, 1>{0});
    lollipop::prepare_shader_inventory(root / "game", generated_cache, collected_text,
                                       [](auto, auto, auto) {});
    check(std::filesystem::file_size(generated_library) == generated_bytes.size(),
          "Rebuild the engine copy shader from its recipe after cache loss");
  }
  return 0;
} catch (const std::exception& error) {
  fprintf(stderr, "%s\n", error.what());
  return 1;
}
