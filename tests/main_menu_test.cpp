#include "game/main_menu.h"

#include <algorithm>
#include <array>
#include <fstream>
#include <iostream>
#include <iterator>
#include <stdexcept>
#include <string_view>

namespace {
std::vector<uint8_t> load(const char* path) {
  std::ifstream input(path, std::ios::binary);
  if (!input)
    throw std::runtime_error("Missing menu fixture");
  return {std::istreambuf_iterator<char>(input), {}};
}
uint32_t read(const std::vector<uint8_t>& data, size_t at) {
  return (uint32_t(data.at(at)) << 24) | (uint32_t(data.at(at + 1)) << 16) |
         (uint32_t(data.at(at + 2)) << 8) | data.at(at + 3);
}
void check(bool condition, const char* message) {
  if (!condition)
    throw std::runtime_error(message);
}

uint32_t little(std::span<const uint8_t> data, size_t at, unsigned count = 2) {
  check(at <= data.size() && count <= data.size() - at, "Read a complete SWF field");
  uint32_t value = 0;
  for (unsigned i = 0; i < count; ++i)
    value |= uint32_t(data[at + i]) << (i * 8);
  return value;
}
auto tag(std::span<const uint8_t> data, size_t& at) {
  const auto header = little(data, at);
  at += 2;
  const auto size = (header & 63) == 63 ? little(data, at, 4) : header & 63;
  if ((header & 63) == 63)
    at += 4;
  check(at <= data.size() && size <= data.size() - at, "Read a complete SWF tag");
  const auto body = data.subspan(at, size);
  at += size;
  return std::pair{header >> 6, body};
}

void check_quit_art(std::span<const uint8_t> swf) {
  unsigned atlases = 0;
  for (size_t at = 8 + (5 + 4 * (swf[8] >> 3) + 7) / 8 + 4; at < swf.size();) {
    const auto [type, body] = tag(swf, at);
    if (type != 32 || little(body, 0) < 403)
      continue;
    const auto fills = 2 + (5 + 4 * (body[2] >> 3) + 7) / 8;
    check(little(body, fills) == 0x4101, "The added title lettering samples a native bitmap");
    const auto atlas = little(body, fills + 2);
    check(atlas == 6 || atlas == 7, "Only the disc's title-menu atlases may draw the label");
    atlases |= 1u << (atlas - 6);
  }
  check(atlases == 3, "English lettering uses the shared and localized native title artwork");
}

void check_options_layers(std::span<const uint8_t> package) {
  constexpr std::string_view magic = "GFX";
  const auto movie = std::ranges::find_end(package, magic);
  check(!movie.empty(), "Find the appended Options movie");
  auto swf = package.subspan(size_t(movie.begin() - package.begin()));
  swf = swf.first(little(swf, 4, 4));
  uint32_t native_font = 0;
  int paper_bottom = 0;
  auto signed_bits = [](std::span<const uint8_t> data, size_t& bit, unsigned count) {
    uint32_t value = 0;
    for (unsigned i = 0; i < count; ++i, ++bit) {
      check(bit / 8 < data.size(), "Read a complete Options geometry field");
      value = (value << 1) | ((data[bit / 8] >> (7 - bit % 8)) & 1);
    }
    return count && (value & (1u << (count - 1))) ? int(value) - int(1u << count) : int(value);
  };
  for (size_t at = 8 + (5 + 4 * (swf[8] >> 3) + 7) / 8 + 4; at < swf.size();) {
    const auto [type, body] = tag(swf, at);
    if (type == 2 && little(body, 0) == 6) {
      const auto count = body[2] >> 3;
      size_t bit = 16 + 5 + 3 * count;
      paper_bottom = signed_bits(body, bit, count);
    }
    if (type == 37) {
      const auto id = little(body, 0);
      if (id == 83 || id >= 400) {
        const size_t format = 2 + (5 + 4 * (body[2] >> 3) + 7) / 8;
        check(format < body.size() && (body[format] & 1),
              "Options text must retain its embedded font binding");
        const auto font = little(body, format + 2);
        if (id == 83)
          native_font = font;
        else
          check(native_font && font == native_font,
                "Added settings must use the original Options font resource");
      }
    }
    if (type != 39 || little(body, 0) != 88)
      continue;
    uint32_t panel_depth = 0, paper_count = 0;
    std::vector<uint32_t> sidebar, rows;
    std::array<uint8_t, 11> label_transform{}, description_transform{};
    for (size_t child = 4; child < body.size();) {
      const auto [child_type, placement] = tag(body, child);
      if (child_type != 26)
        continue;
      const auto depth = little(placement, 1);
      if (little(placement, 3) == 6) {
        size_t bit = 40;
        check(signed_bits(placement, bit, 1) != 0, "Paper must have a scale transform");
        const auto count = unsigned(signed_bits(placement, bit, 5)) & 31;
        signed_bits(placement, bit, count);
        const double scale_y = signed_bits(placement, bit, count) / 65536.0;
        check(signed_bits(placement, bit, 1) == 0, "Paper keeps its native authored angle");
        const auto translate_count = unsigned(signed_bits(placement, bit, 5)) & 31;
        signed_bits(placement, bit, translate_count);
        const auto y = signed_bits(placement, bit, translate_count);
        check(paper_bottom && y + scale_y * paper_bottom > (360 + 16) * 20,
              "Both paper texture cutoffs must stay below the 720p viewport");
        ++paper_count;
      }
      auto contains = [&](std::string_view name) {
        return !std::ranges::search(placement, name).empty();
      };
      if ((contains("row0") && !contains("Arrow")) || contains("help")) {
        // Scale and rotation occupy the first 84 bits of the authored text matrix.
        auto& transform = contains("help") ? description_transform : label_transform;
        check(placement.size() >= 16, "Read the complete text transform");
        std::copy_n(placement.begin() + 5, transform.size(), transform.begin());
        transform.back() &= 0xf0;
      }
      if (contains("listPaper"))
        panel_depth = depth;
      if (contains("category"))
        sidebar.push_back(depth);
      if (!contains("category") && (contains("row") || contains("value")))
        rows.push_back(depth);
    }
    check(panel_depth && paper_count == 2 && sidebar.size() == 18 && rows.size() == 24,
          "Find both Options columns and their dividers");
    check(std::ranges::all_of(sidebar, [&](auto depth) { return depth < panel_depth; }),
          "The right panel must mask every sidebar divider before drawing setting labels");
    check(std::ranges::all_of(rows, [&](auto depth) { return depth > panel_depth; }),
          "Settings text and dividers must remain above their paper panel");
    check(label_transform.front() && label_transform == description_transform,
          "Descriptions must share the native setting text scale and angle");
    return;
  }
  throw std::runtime_error("Missing Options display list");
}
} // namespace

int main(int argc, char** argv) {
  try {
    if (argc != 4)
      throw std::runtime_error("Expected game package, options package and cache directory");
    auto options_source = load(argv[2]);
    const auto game = std::filesystem::path(argv[2]).parent_path().parent_path().parent_path();
    const auto options = lollipop::make_options_menu(options_source);
    check_options_layers(options);
    const auto cache = std::filesystem::path(argv[3]);
    lollipop::cache_options_menu(game, cache);
    check(load((cache / "OptionMenu_kis_common.xxx").string().c_str()) == options,
          "Cache the patched movie separately from the disc package");
    std::ofstream(cache / "OptionMenu_kis_common.xxx", std::ios::binary | std::ios::trunc).close();
    lollipop::cache_options_menu(game, cache);
    check(load((cache / "OptionMenu_kis_common.xxx").string().c_str()) == options,
          "Rebuild an interrupted Options cache");
    check(read(options, 109) == 0 && read(options, 113) == 0,
          "Native options package must use uncompressed export offsets");
    for (std::string_view symbol : {"category0", "category5", "row0", "row5", "value5", "action0",
                                    "action2", "modal", "$AshUIFont01", "FSCommand:fsOptionClose"})
      check(!std::ranges::search(std::span(options), symbol).empty(),
            "Native options keeps its font and close action and adds all settings fields");
    check(std::ranges::search(std::span(options), std::string_view("action3")).empty(),
          "Options has Apply, Default and Back without a duplicate Quit Game action");
    check(std::ranges::search(std::span(options), std::string_view("hintMove")).empty(),
          "Options uses standard controls without an instructional footer");
    options_source[1000] ^= 1;
    bool options_rejected = false;
    try {
      lollipop::make_options_menu(options_source);
    } catch (const std::runtime_error&) {
      options_rejected = true;
    }
    check(options_rejected, "Reject an unsupported options package before patching it");
    auto source = load(argv[1]);
    const bool japanese = read(source, 8) == 0x8a56;
    const size_t original_size = japanese ? 8339562 : 8331940;
    const size_t export_record = japanese ? 33546 : 33378;
    const auto menu = lollipop::make_main_menu(source, "INT");
    check(menu.size() > original_size,
          "The new movie must be appended without moving existing exports");
    check(read(menu, 109) == 0 && read(menu, 113) == 0, "Clear internal compression metadata");
    const auto offset = read(menu, export_record + 36), size = read(menu, export_record + 32);
    check(offset == original_size && offset + size == menu.size(), "Update only the menu export");
    const auto swf_size = read(menu, offset + 153);
    check_quit_art(std::span(menu).subspan(offset + 157, swf_size));
    check(read(menu, offset + 145) == swf_size + 4 && size == swf_size + 225,
          "Update RawData property and movie sizes together");
    for (std::string_view symbol :
         {"FSCommand:FsOptionOpen", "FsQuitGame", "MovButtonFocus_2", "Sel_2"})
      check(!std::ranges::search(std::span(menu).subspan(offset), symbol).empty(),
            "Install native selection, focus animation and quit command");
    check(lollipop::make_main_menu(source, "JPN") == menu,
          "Japan Premium uses the English title artwork");
    const auto spanish = lollipop::make_main_menu(source, "ESN");
    check(spanish != menu && lollipop::make_main_menu(source, "ESM") == spanish,
          "Both Spanish locales use the same translated title artwork");
    check(lollipop::make_main_menu(source, "RUS") != spanish,
          "Select a different artwork row for Russian");
    source[1000] ^= 1;
    bool rejected = false;
    try {
      lollipop::make_main_menu(source, "INT");
    } catch (const std::runtime_error&) {
      rejected = true;
    }
    check(rejected, "Reject a modified or unsupported game package");
    lollipop::cache_main_menu(game, cache, "RUS");
    const auto russian = load((cache / "MENU_PL.xxx").string().c_str());
    lollipop::cache_main_menu(game, cache, "FRA");
    check(load((cache / "MENU_PL.xxx").string().c_str()) != russian,
          "Changing language in a shared cache must rebuild the title artwork");
  } catch (const std::exception& error) {
    std::cerr << error.what() << '\n';
    return 1;
  }
}
