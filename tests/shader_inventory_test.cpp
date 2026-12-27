#include "game/package_lzx.h"
#include "game/shader_inventory.h"
#include "game/shader_metadata.h"

#include <algorithm>
#include <array>
#include <chrono>
#include <fstream>
#include <initializer_list>
#include <memory>
#include <sstream>
#include <stdexcept>
#include <string>
#include <string_view>
#include <thread>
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
void append_be32(std::vector<uint8_t>& data, std::initializer_list<uint32_t> words) {
  for (uint32_t value : words) {
    const auto at = data.size();
    data.resize(at + 4);
    be32(data, at, value);
  }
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
std::vector<uint8_t> read_bytes(const std::filesystem::path& path) {
  std::ifstream file(path, std::ios::binary);
  check(bool(file), "Read shader cache");
  return {std::istreambuf_iterator<char>(file), {}};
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
  // Both control-flow opcodes are NOPs. Keep the payload distinct from the zero vertex fixture.
  data[82] = data[84] = 0;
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
std::string pipeline_record(std::span<const uint8_t> description) {
  constexpr char hex[] = "0123456789abcdef";
  std::string record;
  for (uint8_t byte : description) {
    record += hex[byte >> 4];
    record += hex[byte & 15];
  }
  return record;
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
  check(programs.size() == 1 && programs[0].vertex &&
            std::ranges::equal(programs[0].code, std::span(raw).last(12)),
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
  const auto root = std::filesystem::path(argv[1]) /
                    std::to_string(std::chrono::steady_clock::now().time_since_epoch().count());
  check(std::filesystem::create_directories(root), "Create an isolated shader fixture");
  const std::string header = "lollipop-pipelines-v1 d3d12-rov 20261222\n";
  const std::string legacy_header = "lollipop-pipelines-v1 d3d12-rov 20261208\n";
  {
    auto pixel = raw;
    be32(pixel, 0, 0x102a1100);
    be32(pixel, 48, 0x0700);
    be32(pixel, 52, 0x20000);
    be32(pixel, 56, 2 << 5);
    be32(pixel, 68, 0x0050);
    be32(pixel, 72, 0x0151);
    std::vector<uint8_t> global(17);
    be32(global, 0, 0x47534d42);
    be32(global, 4, 813);
    be32(global, 8, 8);
    global[12] = 2;
    be32(global, 13, 1);
    const std::string type = "FTestPixelShader";
    auto add_shader = [](std::vector<uint8_t>& data, std::string_view name,
                         std::span<const uint8_t> shader, uint8_t guid) {
      append_be32(data, {uint32_t(name.size() + 1)});
      data.insert(data.end(), name.begin(), name.end());
      data.push_back(0);
      append_be32(data, {1});
      data.resize(data.size() + 16, guid);
      const auto code = compress(shader);
      append_be32(data,
                  {0, uint32_t(shader.size()), 1, uint32_t(shader.size()), uint32_t(code.size())});
      const auto offset = data.size();
      data.insert(data.end(), code.begin(), code.end());
      return offset;
    };
    const auto code_offset = add_shader(global, type, pixel, 0);
    const auto metadata = lollipop::read_shader_metadata(global);
    check(metadata.interfaces.size() == 1 && metadata.groups.size() == 1 &&
              metadata.groups[0].factory == "global" &&
              metadata.groups[0].shaders[0].type == type &&
              metadata.interfaces.begin()->second.pixel_modification == (uint64_t(15) << 32 | 3),
          "Read compressed shader GUIDs, semantic inputs and pixel-position generation");
    {
      auto shaders = global;
      be32(shaders, 13, 3);
      auto vertex = raw;
      std::fill(vertex.begin() + 76, vertex.end(), 0);
      add_shader(shaders, "FTestVertexShader", vertex, 1);
      auto sibling = pixel;
      sibling.back() ^= 1;
      be32(sibling, 48, 0x0200); // A different pixel-position register.
      add_shader(shaders, type, sibling, 2);
      write(root / "prediction/AshGame/GlobalShaderCache-Xbox360.bin", shaders);
      const auto record = [&](const auto& shader, uint64_t position, uint64_t rov) {
        std::vector<uint8_t> d;
        le64(d, rex::HashXXH3(std::span(vertex).last(12)));
        le64(d, 3);
        le64(d, rex::HashXXH3(std::span(shader).last(12)));
        le64(d, rov | (position << 32) | 3);
        d.resize(68);
        d[40] = 8;
        return d;
      };
      constexpr uint64_t rov = 0x2011400000000000ull; // 1x MSAA, RGBA8, no depth or blending.
      const auto observed = pipeline_record(record(pixel, 15, rov));
      const auto generic = pipeline_record(record(pixel, 15, 0));
      const auto expected = record(sibling, 5, rov);
      const auto input = root / "seed.txt";
      const auto output = root / "predictions.txt";
      std::ofstream(input, std::ios::binary) << header << observed;
      std::ostringstream report;
      lollipop::predict_shader_inventory(root / "prediction", input, output, report);
      const auto bytes = read_bytes(output);
      check(std::string(bytes.begin(), bytes.end()) ==
                header + observed + "\n# [inferred]\n" + pipeline_record(expected) + '\n',
            "Separate predictions from a final record without a newline");
      const auto seed_inventory = header + observed + '\n' + generic + '\n';
      const auto package = root / "prediction/AshGame/GlobalShaderCache-Xbox360.bin";
      const auto held = root / "scanned.bin";
      lollipop::prepare_shader_inventory(
          root / "prediction", root / "predicted-cache", seed_inventory,
          [&](std::string_view stage, uint32_t done, uint32_t total) {
            // A cold launch must already have the metadata when it finishes the disc scan.
            if (stage == "Reading game shaders" && done == total)
              std::filesystem::rename(package, held);
          });
      std::filesystem::rename(held, package);
      const auto predicted = read_bytes(root / "predicted-cache/shaders/automatic.xpso");
      check(predicted.size() == 12 + 8 + expected.size() &&
                std::ranges::equal(std::span(predicted).subspan(20), expected),
            "Predict only the specialized ROV state with a different shader interface");
      const auto prepared = root / "predicted-cache/shaders/shareable/565707D0.rov.d3d12.xpso";
      check(std::filesystem::file_size(prepared) == 12 + 2 * (8 + expected.size()),
            "Precompile the recorded and predicted specializations without the generic PSO");
      const auto cache = root / "predicted-cache";
      std::filesystem::remove(cache / "shaders/automatic.xpso");
      lollipop::prepare_shader_inventory(root / "prediction", cache, seed_inventory,
                                         [](auto, auto, auto) {});
      check(read_bytes(cache / "shaders/automatic.xpso") == predicted,
            "Rebuild identical predictions when only the disc shader cache is warm");
      const auto guessed = record(pixel, 15, rov ^ (1ull << 52));
      const auto other = record(pixel, 15, rov ^ (1ull << 53));
      const auto seed = header + "# [recorded]\n" + observed + "\n# [inferred]\n" +
                        pipeline_record(guessed) + "\n# [generic]\n" + generic + '\n';
      const auto prepare = [&](const std::string& inventory) {
        lollipop::prepare_shader_inventory(root / "prediction", cache, inventory,
                                           [](auto, auto, auto) {});
      };
      const auto collect = [&](const char* name) {
        const auto output = cache / name;
        lollipop::collect_shader_inventory(cache, output, "Test");
        const auto bytes = read_bytes(output);
        return std::string(bytes.begin(), bytes.end());
      };
      {
        auto legacy = record(pixel, 15, 0x8044400000000000ull);
        legacy.resize(64);
        legacy[40] = 0x34;
        legacy[41] = 7;
        auto converted = record(pixel, 15, rov);
        converted[40] = 0x34;
        converted[41] = 14;
        auto predicted_sibling = expected;
        predicted_sibling[40] = 0x34;
        predicted_sibling[41] = 14;
        const auto old_text = legacy_header + "# [recorded]\n" + pipeline_record(legacy) + '\n';
        const auto new_text = header + "# [recorded]\n" + pipeline_record(converted) + '\n';
        std::ofstream(input, std::ios::binary) << old_text;
        lollipop::predict_shader_inventory(root / "prediction", input, output, report);
        const auto migrated = read_bytes(output);
        check(std::string(migrated.begin(), migrated.end()) ==
                  new_text + "# [inferred]\n" + pipeline_record(predicted_sibling) + '\n',
              "Upgrade bundled ROV state and fixed-function bits before appending predictions");
        rejects([&] { prepare(header + pipeline_record(legacy)); });
        rejects([&] { prepare(legacy_header + pipeline_record(converted)); });
        auto invalid = legacy;
        invalid[30] |= 1;
        rejects([&] { prepare(legacy_header + pipeline_record(invalid)); });
        auto rectangle = legacy;
        rectangle[10] = 9;
        rectangle[40] = 0x28;
        rectangle[41] = 4;
        auto clamped = converted;
        clamped[40] = 0x28;
        clamped[41] = 0;
        std::ofstream(input, std::ios::binary) << legacy_header << pipeline_record(rectangle);
        lollipop::predict_shader_inventory(root / "prediction", input, output, report);
        const auto rectangles = read_bytes(output);
        check(std::string(rectangles.begin(), rectangles.end())
                  .starts_with(header + pipeline_record(clamped) + '\n'),
              "Use 0.16 depth clamping and clear user clip planes for rectangle lists");
        const auto upgrade = root / "migrated-cache";
        const auto file = upgrade / "shaders/shareable/565707D0.rov.d3d12.xpso";
        for (bool exact_vertex : {false, true})
          for (bool exact_texture : {false, true}) {
            lollipop::prepare_shader_inventory(
                root / "prediction", upgrade, old_text, [](auto, auto, auto) {}, {}, true,
                exact_vertex, exact_texture);
            const auto data = read_bytes(file);
            const auto version = 0x404c2444u | (exact_vertex ? 0u : 0x80000000u) |
                                 (exact_texture ? 0u : 0x10000000u);
            std::vector<uint8_t> prefix{'X', 'E', 'P', 'S', 'D', 'X', 'R', 'O'};
            append_be32(prefix, {version});
            check(data.size() == 12 + 2 * 76 &&
                      std::ranges::equal(std::span(data).first(12), prefix),
                  "Match D3D12 pipeline layout and the selected accuracy flags");
            check(std::ranges::equal(std::span(data).subspan(20, 68), converted) ||
                      std::ranges::equal(std::span(data).subspan(96, 68), converted),
                  "Replay migrated pipelines with the SDK's current packed layout");
          }
        write(upgrade / "shaders/shareable/565707D0.rov.d3d12.observed", {});
        const auto exported = upgrade / "export.txt";
        lollipop::collect_shader_inventory(upgrade, exported, "Migration");
        const auto bytes = read_bytes(exported);
        check(std::string(bytes.begin(), bytes.end()) ==
                  header + "# Coverage: Migration\n# [recorded]\n" + pipeline_record(converted) +
                      '\n',
              "Export upgraded pipelines with the current header and preserve provenance");
      }
      prepare(seed);
      const auto log = prepared.parent_path() / "565707D0.rov.d3d12.observed";
      rejects([&] { collect("unpaired.txt"); });
      write(log, {});
      const auto first = collect("cold.txt");
      check(first.contains("# [recorded]\n" + observed + "\n# [inferred]\n" +
                           pipeline_record(guessed) + "\n# [generic]\n" + generic + '\n') &&
                !first.contains(pipeline_record(expected)),
            "Preserve bundled provenance without promoting unplayed predictions");
      check(collect("cold.txt") == first, "A repeated collection keeps inferred modes separate");
      for (auto marker :
           {"# Automatically inferred candidates; not observed draw records.", "# [inferred]"}) {
        std::ofstream(cache / "predicted.txt") << seed << marker << '\n'
                                               << pipeline_record(expected) << '\n';
        check(collect("predicted.txt") == first && collect("predicted.txt") == first,
              "Predictions cannot become recordings by collecting twice");
      }
      std::filesystem::remove(cache / "shaders/bundled-inventory.txt");
      rejects([&] { collect("incomplete.txt"); });
      prepare(seed);
      std::ofstream(cache / "legacy.txt") << header << observed << '\n'
                                          << pipeline_record(guessed) << '\n'
                                          << pipeline_record(other) << '\n';
      check(collect("legacy.txt") == first, "A flat legacy collection cannot promote guesses");
      write(cache / "shaders/bundled-inventory.txt", std::array<uint8_t, 1>{0});
      prepare(seed);
      check(collect("repaired.txt") == first, "Repair a damaged inventory snapshot at startup");
      std::ostringstream discovery;
      lollipop::discover_shader_pipelines(cache / "cold.txt", std::array{prepared}, discovery);
      check(
          discovery.str().starts_with("# Already covered: 0, reusable: 0, need full collection: 0"),
          "Discovery ignores pipelines that were only preloaded");
      auto live = read_bytes(prepared);
      le64(live, rex::HashXXH3(other));
      live.insert(live.end(), other.begin(), other.end());
      write(prepared, live);
      std::vector<uint8_t> selected;
      le64(selected, rex::HashXXH3(other));
      write(log, selected);
      const auto replacement = header + observed + '\n';
      prepare(replacement);
      const auto upgraded = collect("upgraded.txt");
      check(upgraded.contains(pipeline_record(other)) &&
                !upgraded.contains(pipeline_record(guessed)),
            "Retire old guesses while preserving a different observed mode");
      check(!collect("legacy.txt").contains(pipeline_record(guessed)),
            "An existing collection cannot reintroduce a retired guess");
      prepare(seed);
      std::vector<uint8_t> draws;
      le64(draws, rex::HashXXH3(guessed));
      le64(draws, rex::HashXXH3(expected));
      write(log, draws);
      const auto played = collect("cold.txt");
      check(!played.contains("# [inferred]") && played.contains(pipeline_record(guessed)) &&
                played.contains(pipeline_record(expected)) && played.contains(generic),
            "Promote real cache hits on bundled and automatic predictions");
      prepare(replacement);
      check(collect("played-upgrade.txt").contains(pipeline_record(guessed)),
            "An independently observed mode survives retirement of its seed");
      write(cache / "shaders/automatic.xpso", std::array<uint8_t, 1>{0});
      prepare(replacement);
      check(collect("recovered.txt").contains(pipeline_record(guessed)),
            "Recover observed draws even when automatic prediction history is damaged");
    }
    auto alias_pixel = pixel;
    be32(alias_pixel, 68, 0x0051);
    auto aliases = global;
    be32(aliases, 13, 2);
    add_shader(aliases, "FOtherPixelShader", alias_pixel, 1);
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
    broken[code_offset] ^= 1; // Corrupt the compressed frame header.
    rejects([&] { lollipop::read_shader_metadata(broken); });
    std::vector<uint8_t> cache(21);
    cache[16] = 2;
    be32(cache, 17, 1);
    append_be32(cache, {3, 0}); // Shader name index.
    cache.insert(cache.end(), global.begin() + 21 + type.size() + 1, global.end());
    constexpr size_t cache_offset = 1024;
    append_be32(cache, {1});
    const auto metadata_record = cache.size();
    cache.resize(cache.size() + 48);
    be32(cache, metadata_record + 44, uint32_t(cache_offset + cache.size()));
    append_be32(cache, {1});
    cache.resize(cache.size() + 16);
    append_be32(cache, {0, 0, 1});
    cache.resize(cache.size() + 29); // Normal compression setting occupies one byte.
    append_be32(cache, {0, 813, 8});
    const auto map_end = cache.size();
    append_be32(cache, {0, 0, 1, 1, 3, 0}); // One mesh with one shader reference.
    cache.resize(cache.size() + 16);
    append_be32(cache, {3, 0, 2, 0}); // Shader and vertex factory name indices.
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
    auto wrap = [](std::span<const uint8_t> input) {
      const auto payload = compress(input);
      std::vector<uint8_t> outer(24);
      be32(outer, 0, 0x9e2a83c1);
      be32(outer, 4, 0x20000);
      be32(outer, 8, uint32_t(payload.size()));
      be32(outer, 12, uint32_t(input.size()));
      be32(outer, 16, uint32_t(payload.size()));
      be32(outer, 20, uint32_t(input.size()));
      outer.insert(outer.end(), payload.begin(), payload.end());
      return outer;
    };
    const auto full = wrap(package);
    check(lollipop::read_shader_metadata(full).groups.size() == 1 &&
              lollipop::read_shader_metadata(full, lollipop::shader_package_chunks(full))
                      .groups.size() == 1,
          "Read fully compressed material shader metadata");
    // Keep the summary uncompressed and store the rest as one UE3 chunk.
    const auto body = wrap(std::span(package).subspan(128));
    std::vector<uint8_t> chunked(package.begin(), package.begin() + 97);
    append_be32(chunked, {4, 1, 128, uint32_t(package.size() - 128), 128, uint32_t(body.size())});
    chunked.resize(128);
    chunked.insert(chunked.end(), body.begin(), body.end());
    const lollipop::shader_package_chunks chunks(chunked);
    check(chunks.find(0, std::span(chunked).subspan(128)).size() == package.size() - 128 &&
              lollipop::read_shader_metadata(chunked, chunks).groups.size() == 1,
          "Reuse the shader scan's matching cooked chunk");
    be32(chunked, 117, uint32_t(body.size() - 1));
    rejects([&] { lollipop::read_shader_metadata(chunked, chunks); });
    be32(chunked, 117, uint32_t(body.size()));
    be32(chunked, 109, uint32_t(package.size() - 129));
    rejects([&] { lollipop::read_shader_metadata(chunked, chunks); });
    be32(package, 4, 0x0008032e);
    rejects([&] { lollipop::read_shader_metadata(wrap(package)); });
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
  std::vector<uint8_t> invalid_exec(24);
  be32(invalid_exec, 0, 0x2001);
  be32(invalid_exec, 4, 0x2000);
  rejects([&] { lollipop::read_shader_library(library(invalid_exec)); });
  {
    auto invalid = raw;
    be32(invalid, 8, uint32_t(invalid_exec.size()));
    be32(invalid, 40, uint32_t(invalid_exec.size()));
    invalid.resize(76);
    invalid.insert(invalid.end(), invalid_exec.begin(), invalid_exec.end());
    const auto cache = root / "bad-code-cache";
    write(root / "bad-code/AshGame/valid.xxx", serialized);
    write(root / "bad-code/AshGame/invalid.xxx", invalid);
    for (bool d3d12 : {false, true}) {
      rejects([&] {
        lollipop::prepare_shader_inventory(
            root / "bad-code", cache, header, [](auto, auto, auto) {}, {}, d3d12);
      });
      check(!std::filesystem::exists(cache / "shaders/disc-library.xsh") &&
                !std::filesystem::exists(cache / "shaders/disc-library.id") &&
                !std::filesystem::exists(cache / "shaders/shareable/565707D0.xsh"),
            "Reject invalid EXEC before publishing any shader library or cache identity");
    }
    const auto packed = compress(invalid);
    std::vector<uint8_t> compressed;
    append_be32(compressed, {uint32_t(invalid.size()), uint32_t(packed.size())});
    compressed.insert(compressed.end(), packed.begin(), packed.end());
    rejects([&] { lollipop::scan_shader_containers(compressed); });
  }
  rejects([&] { lollipop::read_shader_library(library(std::array<uint8_t, 8>{})); });
  rejects([&] { lollipop::read_shader_library(library(std::vector<uint8_t>(65536 * 4))); });
  for (size_t size = 9; size < valid_library.size(); ++size)
    rejects([&] { lollipop::read_shader_library(std::span(valid_library).first(size)); });
  auto corrupt = valid_library;
  corrupt.back() ^= 1;
  rejects([&] { lollipop::read_shader_library(corrupt); });
  write(root / "game/AshGame/GlobalShaderCache-Xbox360.bin", serialized);
  const auto prepare = [&](std::string_view inventory) {
    lollipop::prepare_shader_inventory(
        root / "game", root / "cache", inventory, [](auto, auto completed, auto total) {
          check(completed <= total, "Progress uses real work counts");
        });
  };
  {
    auto invalid = programs[0].code;
    be32(invalid, 4, 0x2000); // EXEC points outside this one-instruction program.
    std::ostringstream variant;
    variant << header << "variant " << std::hex << rex::HashXXH3(invalid) << ' ' << programs[0].hash
            << " 1 ffffffff 2000\n";
    rejects([&] { prepare(variant.str()); });
  }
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
                                         [&](auto, auto completed, auto) {
                                           if (completed != 0) {
                                             cancelled = true;
                                             throw std::runtime_error("Preparation cancelled");
                                           }
                                         });
    });
    std::ifstream saved_identity(identity);
    std::string stamp;
    saved_identity >> stamp;
    check(cancelled && read_bytes(library) == valid_library && stamp == "previous-cache-identity",
          "Cancelling a disc scan preserves the previous shader cache and identity");
  }
  {
    const auto cache = root / "vulkan-cache";
    const auto count = lollipop::prepare_shader_inventory(
        root / "game", cache, header, [](auto, auto, auto) {}, {}, false);
    const auto bytes = read_bytes(cache / "shaders/shareable/565707D0.xsh");
    auto expected = valid_library;
    be32(expected, 4, 0x20261017);
    check(bytes == expected && count == 1 && lollipop::read_shader_library(bytes).size() == count,
          "Vulkan shader storage preserves the SDK version and microcode");
    const auto disc = cache / "shaders/disc-library.xsh";
    for (const auto& changed : {library(invalid_exec), library(std::vector<uint8_t>(12))}) {
      write(disc, changed);
      lollipop::prepare_shader_inventory(
          root / "game", cache, header, [](auto, auto, auto) {}, {}, false);
      check(read_bytes(disc) == valid_library, "Rebuild a changed but correctly hashed library");
    }
  }
  auto variant = programs[0].code;
  variant[5] ^= 3;
  const auto cached_library = root / "cache/shaders/shareable/565707D0.xsh";
  const auto cached_pipelines = root / "cache/shaders/shareable/565707D0.rov.d3d12.xpso";
  prepare(header);
  {
    const auto automatic = root / "cache/shaders/automatic.xpso";
    write(automatic, std::array<uint8_t, 1>{0});
    prepare(header);
    check(std::filesystem::file_size(automatic) == 12,
          "Rebuild a corrupt automatic pipeline cache before rendering");
    std::filesystem::remove(automatic);
    prepare(header);
    check(std::filesystem::file_size(automatic) == 12,
          "Rebuild missing predictions even when the cache identity matches");
    write(root / "cache/shaders/automatic.xsh", library(variant));
    prepare(header + "# Updated inventory\n");
    check(read_bytes(cached_library) == valid_library,
          "A changed inventory discards stale predicted shaders");
  }
#ifdef _WIN32
  const auto lock_cache = [&] {
    const auto handle = CreateFileW(cached_library.c_str(), GENERIC_READ, FILE_SHARE_READ, nullptr,
                                    OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, nullptr);
    check(handle != INVALID_HANDLE_VALUE, "Hold cache file without delete sharing");
    return std::unique_ptr<void, decltype(&CloseHandle)>(handle, &CloseHandle);
  };
  {
    std::jthread release([held = lock_cache()]() mutable {
      Sleep(75);
      held.reset();
    });
    prepare(header);
  }
  {
    auto held = lock_cache();
    rejects([&] { prepare(header); });
    check(read_bytes(cached_library) == valid_library,
          "Failed publication preserves the original cache");
  }
#endif
  prepare("lollipop-pipelines-v1 d3d12-rov 20261208\r\n");
  rejects([&] { prepare("lollipop-pipelines-v1 d3d12-rov 20261207\n"); });
  rejects([&] { prepare(header + "not-a-pipeline\n"); });
  write(cached_library, library(variant));
  std::vector<uint8_t> description(68);
  const auto hash = rex::HashXXH3(variant);
  for (unsigned i = 0; i < 8; ++i)
    description[i] = uint8_t(hash >> (i * 8));
  std::vector<uint8_t> pipelines{'X', 'E', 'P', 'S', 'D', 'X', 'R', 'O', 0xd0, 0x4c, 0x24, 0x44};
  le64(pipelines, rex::HashXXH3(description));
  pipelines.insert(pipelines.end(), description.begin(), description.end());
  const auto mark_observed = [](std::filesystem::path path, std::span<const uint8_t> records) {
    std::vector<uint8_t> log;
    for (size_t i = 12; i + 76 <= records.size(); i += 76)
      log.insert(log.end(), records.begin() + i, records.begin() + i + 8);
    write(path.replace_extension(".observed"), log);
  };
  {
    const auto cache = root / "executable-cache";
    const auto collected = cache / "collected.txt";
    const auto runtime = cache / "shaders/shareable";
    const auto replay = [&](const auto& destination, std::string_view text, const auto& image) {
      lollipop::prepare_shader_inventory(
          root / "game", destination, text, [](auto, auto, auto) {}, image);
    };
    std::vector<uint8_t> image(12, 7);
    std::ostringstream bundled;
    bundled << header << "executable " << std::hex << rex::HashXXH3(image) << " 0 c 1\n";
    image.insert(image.end(), variant.begin(), variant.end());
    write(runtime / "565707D0.xsh", library(variant));
    write(runtime / "565707D0.rov.d3d12.xpso", pipelines);
    mark_observed(runtime / "565707D0.rov.d3d12.xpso", pipelines);
    auto collect = [&] {
      replay(cache, bundled.str(), image);
      lollipop::collect_shader_inventory(cache, collected, "Executable discovery");
      std::ifstream file(collected);
      return std::string(std::istreambuf_iterator<char>(file), {});
    };
    const auto first = collect();
    const auto second = collect();
    check(first == second && second.find(" c c 1\n") != std::string::npos,
          "Keep discovered executable records across warm preparations");
    replay(root / "warm-replay", second, image);
    const auto locations = cache / "shaders/executable-inventory.txt";
    std::ofstream(locations) << "executable " << std::hex << hash << " 0 c 1\n";
    check(collect() == first, "Rediscover cached locations with an incorrect checksum");
    std::ostringstream truncated;
    truncated << "executable " << std::hex << rex::HashXXH3(std::span(image).first(4))
              << " 0 4 1\n";
    std::ofstream(locations) << truncated.str();
    check(collect() == first, "Discard a cached one-word shader even when its checksum matches");
    rejects([&] { replay(root / "short-shader", header + truncated.str(), image); });
    std::ostringstream bad_code;
    bad_code << header << "executable " << std::hex << rex::HashXXH3(invalid_exec) << " 0 18 1\n";
    rejects([&] { replay(root / "invalid-shader", bad_code.str(), invalid_exec); });
    rejects([&] { replay(root / "bad-location", bundled.str() + "executable 1 0 c 1\n", image); });
    // The same program moves and changes byte order in a different executable.
    image.insert(image.begin() + 12, 4, 0);
    for (size_t i = 16; i < image.size(); i += 4)
      std::reverse(image.begin() + i, image.begin() + i + 4);
    const auto moved = collect();
    check(moved.find(" 10 c 3\n") != std::string::npos &&
              moved.find(" c c 1\n") == std::string::npos,
          "Invalidate stale offsets and byte order when the executable changes");
    replay(root / "moved-replay", moved, image);
    replay(cache, header, std::span<const uint8_t>{});
    check(std::filesystem::file_size(locations) == 0,
          "Clear stale locations when an image has no executable records");
  }
  write(cached_pipelines, pipelines);
  mark_observed(cached_pipelines, {});
  const auto output = root / "collected.txt";
  {
    const auto automatic = root / "cache/shaders/automatic.xpso";
    write(automatic, pipelines);
    const auto candidates = root / "candidates-not-observed.txt";
    lollipop::collect_shader_inventory(root / "cache", candidates, "No observed additions");
    std::ifstream candidate_file(candidates);
    std::string line;
    check(std::getline(candidate_file, line) && line == lollipop::pipeline_inventory_header,
          "Read the collected candidate inventory");
    while (std::getline(candidate_file, line))
      check(line.empty() || line.starts_with('#'),
            "Do not turn unused automatic candidates into gameplay collection evidence");
    prepare(header + "# Changed prediction policy\n");
    check(std::filesystem::file_size(cached_pipelines) == 12,
          "Retire old speculative pipelines when predictions are rebuilt");
    write(cached_pipelines, pipelines);
    mark_observed(cached_pipelines, pipelines);
  }
  lollipop::collect_shader_inventory(root / "cache", output, "Synthetic variant");
  lollipop::collect_shader_inventory(root / "cache", output, "Merged synthetic variant");
  std::ifstream file(output);
  const std::string inventory((std::istreambuf_iterator<char>(file)), {});
  file.close();
  check(inventory.find("variant ") != std::string::npos,
        "Collect reconstructable runtime variants");
  {
    const auto cache = root / "known-variant";
    write(cache / "shaders/shareable/565707D0.xsh", library(variant));
    lollipop::prepare_shader_inventory(
        root / "game", cache, inventory, [](auto, auto, auto) {}, variant);
    check(std::filesystem::file_size(cache / "shaders/executable-inventory.txt") == 0,
          "A known variant already has a portable recipe and needs no image offset");
  }
  write(cached_library, valid_library);
  prepare(inventory);
  const auto rebuilt = lollipop::read_shader_library(read_bytes(cached_library));
  check(std::ranges::any_of(rebuilt,
                            [&](const auto& p) { return p.hash == hash && p.code == variant; }),
        "Rebuild recorded variants from disc and metadata alone");
  rejects([&] { prepare(header + "variant 1 2 0 1 1\n"); });
  {
    auto old_cache = pipelines;
    be32(old_cache, 8, 0x20261208);
    write(cached_pipelines, old_cache);
    prepare(header);
    check(std::ranges::equal(read_bytes(cached_pipelines), std::span(pipelines).first(12)),
          "Rebuild old ROV pipeline caches using the SDK's current D3D12 format");
  }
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
  const auto missing_shader = pipeline_record(description);
  rejects([&] { prepare(header + missing_shader + '\n'); });
  {
    const auto baseline = root / "discovery-inventory.txt";
    const auto recording = root / "discovery.xpso";
    auto other_state = missing_shader;
    other_state[2 * 8 + 1] = '1';
    other_state[2 * 32 + 1] = '1';
    std::ofstream(baseline) << header << missing_shader << '\n' << other_state << '\n';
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
    rejects([&] { lollipop::discover_shader_pipelines(baseline, std::array{recording}, report); });
    mark_observed(recording, cache);
    lollipop::discover_shader_pipelines(baseline, std::array{recording, recording}, report);
    auto reusable = missing_shader;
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
    check(additions == std::vector{reusable} && unresolved == 3,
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
    std::vector<uint8_t> copy_description(68);
    constexpr uint64_t copy_hash = 0x896985ccfaf3c47aull;
    for (unsigned i = 0; i < 8; ++i)
      copy_description[i] = uint8_t(copy_hash >> (i * 8));
    const auto copy_record = pipeline_record(copy_description);
    const auto copy_inventory = header + copy_record + '\n';
    lollipop::prepare_shader_inventory(root / "game", generated_cache, copy_inventory,
                                       [](auto, auto, auto) {});
    const auto generated_library = generated_cache / "shaders/shareable/565707D0.xsh";
    const auto generated_bytes = read_bytes(generated_library);
    const auto generated = lollipop::read_shader_library(generated_bytes);
    check(std::ranges::any_of(generated,
                              [](const auto& program) {
                                return program.hash == copy_hash && program.vertex &&
                                       program.code.size() == 336;
                              }),
          "Prepare the exact engine copy shader without any warm-up play");
    const auto collected_copy = root / "generated-copy-inventory.txt";
    mark_observed(generated_cache / "shaders/shareable/565707D0.rov.d3d12.xpso", {});
    lollipop::collect_shader_inventory(generated_cache, collected_copy, "Generated copy");
    std::ifstream collected_file(collected_copy);
    const std::string collected_text((std::istreambuf_iterator<char>(collected_file)), {});
    check(collected_text.contains(copy_record),
          "Keep generated copy pipelines in portable inventories");
    write(generated_library, std::array<uint8_t, 1>{0});
    lollipop::prepare_shader_inventory(root / "game", generated_cache, collected_text,
                                       [](auto, auto, auto) {});
    check(read_bytes(generated_library) == generated_bytes,
          "Rebuild the engine copy shader from its recipe after cache loss");
  }
  std::filesystem::remove_all(root);
  return 0;
} catch (const std::exception& error) {
  fprintf(stderr, "%s\n", error.what());
  return 1;
}
