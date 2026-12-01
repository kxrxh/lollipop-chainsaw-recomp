#include "main_menu.h"
#include "game/package_lzx.h"

#include <algorithm>
#include <array>
#include <cmath>
#include <fstream>
#include <initializer_list>
#include <rex/hash.h>
#include <stdexcept>
#include <string>
#include <string_view>
#include <utility>
#include <windows.h>

#include <bcrypt.h>

namespace lollipop {
namespace {
using bytes = std::vector<uint8_t>;

uint32_t read(std::span<const uint8_t> data, size_t at, size_t count = 4, bool big = true) {
  if (at > data.size() || count > data.size() - at)
    throw std::runtime_error("Truncated native menu package");
  uint32_t value = 0;
  for (size_t i = 0; i < count; ++i)
    value = (value << 8) | data[at + (big ? i : count - i - 1)];
  return value;
}
void put(bytes& data, size_t at, uint32_t value, size_t count = 4, bool big = true) {
  for (size_t i = 0; i < count; ++i) {
    data.at(at + (big ? count - i - 1 : i)) = uint8_t(value);
    value >>= 8;
  }
}
void number(bytes& data, uint32_t value, size_t count = 2) {
  const auto at = data.size();
  data.resize(at + count);
  put(data, at, value, count, false);
}
void append(bytes& to, std::span<const uint8_t> from) {
  to.insert(to.end(), from.begin(), from.end());
}
void string(bytes& data, std::string_view text) {
  data.insert(data.end(), text.begin(), text.end());
  data.push_back(0);
}
void tag(bytes& data, unsigned type, std::span<const uint8_t> body) {
  number(data, (type << 6) | 63);
  number(data, uint32_t(body.size()), 4);
  append(data, body);
}
struct bits {
  bytes data;
  unsigned used = 0;
  void add(uint32_t value, unsigned count) {
    while (count) {
      if (!used)
        data.push_back(0);
      data.back() |= ((value >> --count) & 1) << (7 - used);
      used = (used + 1) % 8;
    }
  }
};
bytes matrix(int x, int y) {
  bits b;
  b.add(0, 1);
  b.add(0, 1);
  b.add(16, 5);
  b.add(x, 16);
  b.add(y, 16);
  return b.data;
}
struct atlas_row {
  int bitmap, x, top, bottom;
};
struct strip {
  atlas_row row;
  int left, right;
};
struct quit_label {
  strip initial;
  int cap, end;
  std::initializer_list<strip> letters;
  bool q_tail = false;
};

// Bitmap 6 is the shared title atlas. Bitmap 7 is the title atlas selected by the disc.
// Cut at the lettering's slant so tight pairs keep their original ink and kerning.
const quit_label& title_label(std::string_view language) {
  constexpr atlas_row boss{6, 0, 160, 211}, juliet{6, 0, 34, 86}, normal{6, 360, 35, 84},
      special{6, 360, 161, 211}, kira{6, 360, 415, 463}, version{6, 0, 289, 337};
  constexpr atlas_row options{7, 0, 165, 216}, game{7, 0, 37, 96}, difficulty{7, 0, 535, 584};
  constexpr atlas_row ru_game{7, 0, 36, 90}, ru_options{7, 0, 167, 213},
      ru_downloads{7, 0, 286, 336}, ru_easy{7, 425, 40, 90}, fr_options{7, 0, 164, 215},
      de_options{7, 0, 164, 215}, de_downloads{7, 0, 287, 338}, it_hard{7, 431, 292, 334};
  static const quit_label russian{{boss, 19, 85},
                                  186,
                                  212,
                                  {{ru_game, 245, 270},
                                   {ru_easy, 152, 177},
                                   {ru_options, 130, 150},
                                   {ru_game, 190, 211},
                                   {ru_game, 182, 211},
                                   {ru_downloads, 161, 184},
                                   {ru_game, 184, 271}}};
  static const quit_label german{{boss, 19, 85},
                                 186,
                                 212,
                                 {{de_options, 182, 201},
                                  {de_options, 182, 201},
                                  {de_options, 201, 221},
                                  {de_downloads, 199, 214},
                                  {de_options, 182, 201},
                                  {de_options, 201, 222}}};
  static const quit_label french{{fr_options, 12, 83},
                                 207,
                                 244,
                                 {{juliet, 81, 102},
                                  {kira, 75, 87},
                                  {juliet, 143, 166},
                                  {juliet, 143, 166},
                                  {special, 108, 132},
                                  {normal, 102, 121}},
                                 true};
  static const quit_label italian{{it_hard, 20, 74},
                                  155,
                                  176,
                                  {{special, 108, 132},
                                   {normal, 102, 121},
                                   {normal, 121, 146},
                                   {kira, 75, 87},
                                   {version, 231, 256},
                                   {kira, 113, 138}}};
  static const quit_label spanish{
      {special, 12, 83},
      218,
      234,
      {{kira, 113, 138}, {juliet, 101, 119}, {kira, 75, 87}, {normal, 102, 121}}};
  static const quit_label portuguese{
      {special, 12, 83}, 218, 234, {{kira, 113, 138}, {kira, 75, 87}, {normal, 102, 121}}};
  static const quit_label international{{options, 12, 83},
                                        204,
                                        228,
                                        {{difficulty, 161, 183},
                                         {options, 128, 137},
                                         {options, 105, 128},
                                         {options, 202, 214},
                                         {difficulty, 141, 161},
                                         {game, 83, 143}},
                                        true};
  if (language == "RUS")
    return russian;
  if (language == "DEU")
    return german;
  if (language == "FRA")
    return french;
  if (language == "ITA")
    return italian;
  if (language == "ESM" || language == "ESN")
    return spanish;
  if (language == "PTB")
    return portuguese;
  return international;
}

void add_quit_art(bytes& movie, std::string_view language, bool japanese_disc) {
  const auto& label = title_label(language);
  using point = std::pair<int, int>;
  constexpr double slant = .28;
  bytes sprite;
  number(sprite, 401);
  number(sprite, 1);
  unsigned depth = 0;
  auto draw = [&](strip part, int x, int width, std::span<const point> outline, int offset_y = 0) {
    const auto& row = part.row;
    const double sx = double(width) / (part.right - part.left), sy = 50.0 / (row.bottom - row.top);
    // Map the original atlas to the selected button, keeping the paper's baseline and slant.
    const double skew = slant * (sx - sy);
    const double baseline = row.top + 25 / sy;
    const double tx = x - 160 - sx * (row.x + part.left) - skew * baseline - slant * offset_y;
    const double ty = offset_y - sy * baseline;
    auto twips = [](double pixels) { return int(std::lround(20 * pixels)); };
    auto fixed = [](double scale) { return int(std::lround(20 * 65536 * scale)); };
    std::vector<point> contour;
    for (auto [dx, y] : outline)
      contour.emplace_back(twips(x - 160 + dx + slant * (40 - y - offset_y)),
                           twips(y + offset_y - 40));
    bytes shape;
    const unsigned id = 403 + depth;
    number(shape, id);
    bits bounds;
    bounds.add(16, 5);
    const auto [left, right] = std::ranges::minmax_element(contour, {}, &point::first);
    const auto [top, bottom] = std::ranges::minmax_element(contour, {}, &point::second);
    for (int value : {left->first, right->first, top->second, bottom->second})
      bounds.add(value, 16);
    append(shape, bounds.data);
    shape.insert(shape.end(), {1, 0x41});
    number(shape, row.bitmap);
    bits transform;
    transform.add(1, 1);
    transform.add(28, 5);
    transform.add(fixed(sx), 28);
    transform.add(fixed(sy), 28);
    transform.add(1, 1);
    transform.add(28, 5);
    transform.add(0, 28);
    transform.add(fixed(skew), 28);
    transform.add(24, 5);
    transform.add(twips(tx), 24);
    transform.add(twips(ty), 24);
    append(shape, transform.data);
    shape.insert(shape.end(), {0, 0x10});
    bits edges;
    edges.add(5, 6);
    edges.add(16, 5);
    edges.add(contour.front().first, 16);
    edges.add(contour.front().second, 16);
    edges.add(1, 1);
    for (size_t i = 0; i < contour.size(); ++i) {
      auto [ax, ay] = contour[i];
      auto [bx, by] = contour[(i + 1) % contour.size()];
      edges.add(3, 2);
      edges.add(14, 4);
      edges.add(1, 1);
      edges.add(bx - ax, 16);
      edges.add(by - ay, 16);
    }
    edges.add(0, 6);
    append(shape, edges.data);
    tag(movie, 32, shape);
    bytes placement{2};
    number(placement, ++depth);
    number(placement, id);
    tag(sprite, 26, placement);
  };
  auto band = [&](strip part, int x, int width, int top, int bottom) {
    const std::array<point, 4> outline{{{0, top}, {width, top}, {width, bottom}, {0, bottom}}};
    draw(part, x, width, outline);
  };
  const auto first = label.initial;
  int x = first.right - first.left, word_width = 0;
  for (const auto& part : label.letters)
    word_width += part.right - part.left;
  // Extend only the middle of one original plaque so both borders remain continuous.
  band(first, 0, x, -8, 84);
  band({first.row, first.right, label.cap}, x, word_width, -8, 84);
  band({first.row, label.cap, label.end}, x + word_width, label.end - label.cap, -8, 84);
  for (auto part : label.letters) {
    const int width = part.right - part.left;
    band(part, x, width, 21, 60);
    x += width;
  }
  if (label.q_tail) {
    // The title atlas has an O. Its K supplies the matching diagonal stroke for Q.
    constexpr std::array<point, 6> tail{{{6, 37}, {16, 38}, {43, 62}, {42, 66}, {30, 67}, {4, 50}}};
    const atlas_row kira =
        japanese_disc ? atlas_row{6, 357, 416, 464} : atlas_row{6, 360, 415, 463};
    draw({kira, 31, 75}, 44, 44, tail, 6);
  }
  if (label.q_tail && language != "FRA") {
    // Finish Difficulty's C with the Options crossbar. Global English omits the English voice
    // label.
    constexpr std::array<point, 6> crossbar{
        {{0, 37}, {12, 35}, {12, 47}, {9, 47}, {8, 40}, {0, 42}}};
    draw({{7, 0, 165, 216}, 106, 118}, 145, 12, crossbar, 7);
  }
  tag(sprite, 1, {});
  tag(sprite, 0, {});
  tag(movie, 39, sprite);
}

// AVM1 actions use the existing Scaleform button class, callbacks and animations.
struct actions {
  bytes data;
  void op(uint8_t code) { data.push_back(code); }
  void action(uint8_t code, const bytes& body) {
    op(code);
    number(data, uint32_t(body.size()));
    append(data, body);
  }
  void push(std::string_view value) {
    bytes body{0};
    string(body, value);
    action(0x96, body);
  }
  void push(int value) {
    bytes body{7};
    number(body, value, 4);
    action(0x96, body);
  }
  void boolean(bool value) { action(0x96, {5, uint8_t(value)}); }
  void get(std::string_view name) {
    push(name);
    op(0x1c);
  }
  void member(std::string_view name) {
    push(name);
    op(0x4e);
  }
  void call(std::string_view name) {
    push(0);
    push(name);
    op(0x3d);
    op(0x17);
  }
  void set(std::string_view object, std::string_view property, bool value) {
    get(object);
    push(property);
    boolean(value);
    op(0x4f);
  }
  void save(std::string_view name, std::string_view original) {
    push(name);
    get(original);
    op(0x1d);
  }
  void function(std::string_view name, const actions& body) {
    bytes header;
    string(header, name);
    number(header, 0);
    number(header, uint32_t(body.data.size()));
    action(0x9b, header);
    append(data, body.data);
  }
  void branch(const actions& yes, const actions& no = {}) {
    bytes offset;
    number(offset, uint32_t(no.data.size() + 5));
    action(0x9d, offset);
    append(data, no.data);
    offset.clear();
    number(offset, uint32_t(yes.data.size()));
    action(0x99, offset);
    append(data, yes.data);
  }
  void listen(std::string_view button, std::string_view handler) {
    push(handler);
    get("this");
    push("focusIn");
    push(3);
    get(button);
    push("addEventListener");
    op(0x52);
    op(0x17);
  }
};
actions enable_quit() {
  actions a;
  for (auto button : {"But_2", "But_2_L", "But_2_R"})
    a.set(button, "disabled", false);
  return a;
}
bytes quit_actions() {
  actions script, focus, side, select, yes, no, restore;
  script.save("_lollipopSelect", "SelectAction");
  script.save("_lollipopReturn", "ReturnPauseSelect");
  focus.push("mFocusID");
  focus.push(2);
  focus.op(0x1d);
  focus.call("MovFocusButtonEvent");
  script.function("MovButtonFocus_2", focus);
  side.push("bSeInit");
  side.boolean(false);
  side.op(0x1d);
  side.set("But_2", "focused", true);
  script.function("MovSideButtonFocus_2", side);
  select.get("mFocusID");
  select.push(2);
  select.op(0x49);
  select.get("bPushOn");
  select.op(0x12);
  select.op(0x10);
  bytes command;
  string(command, "FSCommand:FsOptionOpen");
  string(command, "FsQuitGame");
  yes.action(0x83, command);
  no.call("_lollipopSelect");
  select.branch(yes, no);
  script.function("SelectAction", select);
  restore.call("_lollipopReturn");
  append(restore.data, enable_quit().data);
  script.function("ReturnPauseSelect", restore);
  append(script.data, enable_quit().data);
  script.listen("But_2", "MovButtonFocus_2");
  script.listen("But_2_L", "MovSideButtonFocus_2");
  script.listen("But_2_R", "MovSideButtonFocus_2");
  actions below_voice, below_difficulty;
  auto position = [](actions& a, std::string_view object, std::string_view below) {
    a.get(object);
    a.push("_y");
    a.get(below);
    a.member("_y");
    a.push(75);
    a.op(0x47);
    a.op(0x4f);
  };
  for (auto suffix : {"", "_L", "_R"}) {
    position(below_voice, "But_2" + std::string(suffix), "But_5" + std::string(suffix));
    position(below_difficulty, "But_2" + std::string(suffix), "But_4" + std::string(suffix));
  }
  position(below_voice, "SelectMode.Sel_2", "SelectMode.Sel_5");
  position(below_difficulty, "SelectMode.Sel_2", "SelectMode.Sel_4");
  script.get("bVoice");
  script.branch(below_voice, below_difficulty);
  script.op(0);
  return script.data;
}

struct swf_tag {
  unsigned type;
  size_t start, body, end;
};
swf_tag next_tag(std::span<const uint8_t> swf, size_t start) {
  const auto header = read(swf, start, 2, false);
  const auto body = start + ((header & 63) == 63 ? 6 : 2);
  const auto size = (header & 63) == 63 ? read(swf, start + 2, 4, false) : header & 63;
  if (body > swf.size() || size > swf.size() - body)
    throw std::runtime_error("Invalid native menu SWF tag");
  return {header >> 6, start, body, body + size};
}
bytes patch_movie(std::span<const uint8_t> swf, std::string_view language, bool japanese) {
  const size_t start = 8 + (5 + 4 * (swf[8] >> 3) + 7) / 8 + 4;
  bytes result(swf.begin(), swf.begin() + start), slot;
  unsigned frame = 1, changed = 0;
  for (size_t at = start; at < swf.size();) {
    const auto t = next_tag(swf, at);
    auto body = swf.subspan(t.body, t.end - t.body);
    if (t.type == 39 && read(body, 0, 2, false) == (japanese ? 214 : 220)) {
      slot.assign(body.begin(), body.end());
      put(slot, 0, 400, 2, false);
      unsigned replacements = 0;
      for (size_t child = 4; child < slot.size();) {
        const auto placement = next_tag(slot, child);
        if (placement.type == 26 && (slot[placement.body] & 2) &&
            read(slot, placement.body + 3, 2, false) == (japanese ? 213 : 219)) {
          put(slot, placement.body + 3, 401, 2, false);
          ++replacements;
        }
        child = placement.end;
      }
      if (replacements != 1)
        throw std::runtime_error("Unsupported native Options animation");
    }
    if (t.type == 39 && read(body, 0, 2, false) == (japanese ? 225 : 232)) {
      if (slot.empty())
        throw std::runtime_error("Missing native Options animation");
      add_quit_art(result, language, japanese);
      tag(result, 39, slot);
      bytes parent(body.begin(), body.begin() + 4);
      for (size_t child = 4; child < body.size();) {
        const auto item = next_tag(body, child);
        if (item.type == 1 && changed == 0) {
          bytes placement{0x26};
          number(placement, 39);
          number(placement, 400);
          append(placement, matrix(-10, 3600));
          string(placement, "Sel_2");
          tag(parent, 26, placement);
          ++changed;
        }
        append(parent, body.subspan(child, item.end - child));
        child = item.end;
      }
      tag(result, t.type, parent);
    } else if (t.type == 12 && frame == 3) {
      if (body.empty() || body.back() != 0)
        throw std::runtime_error("Invalid title actions");
      bytes code(body.begin(), body.end() - 1);
      append(code, quit_actions());
      tag(result, t.type, code);
      ++changed;
    } else
      append(result, swf.subspan(t.start, t.end - t.start));
    if (t.type == 1)
      ++frame;
    at = t.end;
  }
  if (changed != 2)
    throw std::runtime_error("Unsupported native title menu");
  put(result, 4, uint32_t(result.size()), 4, false);
  return result;
}
bytes load(const std::filesystem::path& path) {
  std::ifstream input(path, std::ios::binary | std::ios::ate);
  if (!input || input.tellg() <= 0 || input.tellg() > 16 * 1024 * 1024)
    throw std::runtime_error("Could not read native menu package");
  bytes data(size_t(input.tellg()));
  input.seekg(0);
  if (!input.read(reinterpret_cast<char*>(data.data()), data.size()))
    throw std::runtime_error("Could not read native menu package");
  return data;
}

bytes options_movie(std::span<const uint8_t> swf) {
  const size_t start = 8 + (5 + 4 * (read(swf, 8, 1) >> 3) + 7) / 8 + 4;
  bytes result(swf.begin(), swf.begin() + start), field;
  unsigned changed = 0, frame = 1;
  for (size_t at = start; at < swf.size();) {
    const auto item = next_tag(swf, at);
    auto body = swf.subspan(item.body, item.end - item.body);
    if (item.type == 37 && read(body, 0, 2, false) == 83)
      field.assign(body.begin(), body.end());
    if (item.type == 39 && read(body, 0, 2, false) == 88) {
      if (field.empty())
        throw std::runtime_error("Missing original Options font");
      bytes panel;
      number(panel, 88);
      number(panel, 3);
      unsigned depth = 1, id = 400;
      auto place = [&](unsigned character, const std::string& name, int x, int y, float sx = 1,
                       float sy = 1) {
        const bool shaded = name == "listPaper";
        const bool native_text = character >= 400;
        bytes p{uint8_t(shaded ? 0x2e : 0x26)};
        number(p, depth++);
        number(p, character);
        bits transform;
        transform.add(1, 1);
        transform.add(18, 5);
        transform.add(int(sx * (native_text ? 1.0707f : 1.0f) * 65536), 18);
        transform.add(int(sy * (native_text ? .9971f : 1.0f) * 65536), 18);
        // Retain the authored Options lettering transform and match its divider slope.
        transform.add(character == 21 || native_text, 1);
        if (character == 21 || native_text) {
          transform.add(18, 5);
          transform.add(native_text ? 4922 : int((sx * .07f - .074f) * 65536), 18);
          transform.add(native_text ? -4582 : 0, 18);
        }
        transform.add(16, 5);
        transform.add(x * 20, 16);
        transform.add(y * 20, 16);
        append(p, transform.data);
        if (shaded) {
          bits color;
          color.add(1, 1);
          color.add(1, 1);
          color.add(10, 4);
          for (int v : {64, 64, 64, 256, 24, 24, 24, 0})
            color.add(v, 10);
          append(p, color.data);
        }
        string(p, name);
        tag(panel, 26, p);
      };
      // The native paper is authored to run off-screen; keep its texture cutoff below the viewport.
      place(6, "paper", -280, 31, .70f, .90f);
      place(87, "heading", -340, -280, .9f, .9f);
      auto text = [&](const std::string& name, int x, int y, int width, int height = 40) {
        bytes definition;
        number(definition, id);
        bits bounds;
        bounds.add(16, 5);
        for (int v : {0, width * 20, 0, height * 20})
          bounds.add(v, 16);
        append(definition, bounds.data);
        const auto rect = (5 + 4 * (field[2] >> 3) + 7) / 8;
        append(definition, std::span(field).subspan(2 + rect));
        tag(result, 37, definition);
        place(id++, name, x, y);
      };
      for (int i = 0; i < 6; ++i) {
        text("category" + std::to_string(i), -470, -195 + i * 65, 330, 48);
        place(12, "categoryArrow" + std::to_string(i), -500, -168 + i * 65, .8f, .8f);
        place(21, "categoryLine" + std::to_string(i), -290, -130 + i * 65, .65f, 1);
      }
      // The overlapping right sheet masks sidebar rules before its own content is drawn.
      place(6, "listPaper", 190, 56, .76f, .85f);
      for (int i = 0; i < 6; ++i) {
        text("row" + std::to_string(i), -50, -210 + i * 70, 275, 48);
        text("value" + std::to_string(i), 185, -193 + i * 70, 250, 48);
        place(12, "rowArrow" + std::to_string(i), -63, -187 + i * 70, .8f, .8f);
        place(21, "rowLine" + std::to_string(i), 200, -143 + i * 70, .79f, 1);
      }
      text("help", -470, 210, 335, 55);
      constexpr int action_x[] = {-470, -230, 260};
      for (int i = 0; i < 3; ++i) {
        text("action" + std::to_string(i), action_x[i], 270, 220);
        place(12, "actionCursor" + std::to_string(i), action_x[i] - 25, 294, .8f, .8f);
      }
      text("modal", -35, -195, 440, 110);
      text("modalYes", -35, -75, 440);
      text("modalNo", -35, 10, 440);
      place(12, "modalYesCursor", -60, -51, .8f, .8f);
      place(12, "modalNoCursor", -60, 33, .8f, .8f);
      tag(panel, 1, {});
      actions open;
      open.push(0);
      open.push(1);
      open.get("_global");
      open.push("gOptionMenuControl");
      open.op(0x52);
      open.op(0x17);
      open.op(7);
      open.op(0);
      tag(panel, 12, open.data);
      tag(panel, 1, {});
      bytes label;
      string(label, "opn");
      tag(panel, 43, label);
      tag(panel, 12, bytes{7, 0}); // Native player owns the opening/closing animation.
      tag(panel, 1, {});
      tag(panel, 0, {});
      tag(result, 39, panel);
      ++changed;
    } else if (item.type == 12 && frame == 10) {
      bytes script(body.begin(), body.end() - 1);
      actions position;
      for (const auto& [property, value] : {std::pair{"_x", 640},
                                            {"_y", 360},
                                            {"_xscale", 100},
                                            {"_yscale", 100},
                                            {"_rotation", 0}}) {
        position.get("opn");
        position.push(property);
        position.push(value);
        position.op(0x4f);
      }
      position.op(0);
      append(script, position.data);
      tag(result, 12, script);
      ++changed;
    } else
      append(result, swf.subspan(item.start, item.end - item.start));
    if (item.type == 1)
      ++frame;
    at = item.end;
  }
  if (changed != 2)
    throw std::runtime_error("Unsupported original Options movie");
  put(result, 4, uint32_t(result.size()), 4, false);
  return result;
}
} // namespace

std::vector<uint8_t> make_options_menu(std::span<const uint8_t> source) {
  constexpr std::array<uint8_t, 32> international{0x90, 0x4f, 0xb0, 0xa4, 0x20, 0xfb, 0xbd, 0x0a,
                                                  0xfc, 0x78, 0xe3, 0xfc, 0xcf, 0x93, 0x44, 0x34,
                                                  0x41, 0x5f, 0xd5, 0xbd, 0x49, 0x05, 0x6c, 0x1d,
                                                  0x79, 0x75, 0xd9, 0xea, 0x14, 0xce, 0xc9, 0x0e};
  constexpr std::array<uint8_t, 32> japanese{0xfe, 0xd5, 0x3d, 0x78, 0xb0, 0xa4, 0xc0, 0x8c,
                                             0x6d, 0xf1, 0x15, 0x4b, 0xc6, 0xb2, 0x51, 0x4d,
                                             0x56, 0x59, 0xab, 0x15, 0x4a, 0xfe, 0x32, 0xfd,
                                             0xd7, 0x60, 0x35, 0xf4, 0x2d, 0x5b, 0x7a, 0xac};
  std::array<uint8_t, 32> digest{};
  if (source.size() != 229376 ||
      BCryptHash(BCRYPT_SHA256_ALG_HANDLE, nullptr, 0, const_cast<uint8_t*>(source.data()),
                 ULONG(source.size()), digest.data(), ULONG(digest.size())) < 0 ||
      (digest != international && digest != japanese))
    throw std::runtime_error("Options requires a verified disc package");
  const auto chunks = read(source, 113);
  const auto last = 117 + (chunks - 1) * 16;
  bytes package(read(source, last) + read(source, last + 4));
  const auto header = read(source, 117);
  std::copy_n(source.begin(), header, package.begin());
  for (size_t i = 0; i < chunks; ++i) {
    const auto summary = 117 + i * 16;
    size_t output = read(source, summary), remaining = read(source, summary + 4);
    const auto packed = read(source, summary + 8);
    if (read(source, packed) != 0x9e2a83c1 || read(source, packed + 4) != 0x20000 ||
        read(source, packed + 12) != remaining)
      throw std::runtime_error("Unsupported Options compression");
    const auto blocks = (remaining + 0x1ffff) / 0x20000;
    size_t cursor = packed + 16 + blocks * 8;
    for (size_t block = 0; block < blocks; ++block) {
      const auto count = read(source, packed + 16 + block * 8);
      const auto size = read(source, packed + 20 + block * 8);
      if (cursor > source.size() || count > source.size() - cursor || output > package.size() ||
          size > package.size() - output || size > remaining ||
          !decode_package_lzx(source.subspan(cursor, count),
                              std::span(package).subspan(output, size)))
        throw std::runtime_error("Could not decode Options");
      cursor += count;
      output += size;
      remaining -= size;
    }
    if (remaining)
      throw std::runtime_error("Incomplete Options package");
  }
  size_t record = read(package, 37);
  unsigned changed = 0;
  for (unsigned i = 0; i < read(package, 33); ++i) {
    const auto size = read(package, record + 32), offset = read(package, record + 36);
    if (size >= 125 && read(package, offset + 117, 3) == 0x474658) {
      const auto swf_size = read(package, offset + 121, 4, false);
      const auto movie = options_movie(std::span(package).subspan(offset + 117, swf_size));
      bytes object(package.begin() + offset, package.begin() + offset + 117);
      put(object, 105, uint32_t(movie.size() + 4));
      put(object, 113, uint32_t(movie.size()));
      append(object, movie);
      append(object, std::span(package).subspan(offset + 117 + swf_size, size - 117 - swf_size));
      put(package, record + 32, uint32_t(object.size()));
      put(package, record + 36, uint32_t(package.size()));
      append(package, object);
      ++changed;
    }
    record += 68 + read(package, record + 44) * 4;
  }
  if (changed != 1)
    throw std::runtime_error("Missing original Options export");
  put(package, 21, read(package, 21) & ~0x02000000u);
  put(package, 109, 0);
  put(package, 113, 0);
  std::copy(package.begin() + 117 + chunks * 16, package.begin() + header, package.begin() + 117);
  std::fill(package.begin() + header - chunks * 16, package.begin() + header, 0);
  return package;
}

void cache_options_menu(const std::filesystem::path& game, const std::filesystem::path& cache) {
  const auto source = load(game / "AshGame/CookedXbox360/OptionMenu_kis_common.xxx");
  const auto patched = make_options_menu(source);
  std::filesystem::create_directories(cache);
  const auto target = cache / "OptionMenu_kis_common.xxx";
  if (std::filesystem::is_regular_file(target)) {
    try {
      if (load(target) == patched)
        return;
    } catch (const std::runtime_error&) {
      // An interrupted cache write can be rebuilt from the verified disc.
    }
  }
  auto temporary = target;
  temporary += "." + std::to_string(GetCurrentProcessId()) + ".tmp";
  std::ofstream file(temporary, std::ios::binary | std::ios::trunc);
  file.write(reinterpret_cast<const char*>(patched.data()), patched.size());
  file.close();
  if (!file || !MoveFileExW(temporary.c_str(), target.c_str(), MOVEFILE_REPLACE_EXISTING))
    throw std::runtime_error("Could not cache native Options");
}

std::vector<uint8_t> make_main_menu(std::span<const uint8_t> source, std::string_view language) {
  constexpr std::array<uint8_t, 32> expected{0x1e, 0x72, 0xa4, 0x2b, 0x3c, 0xe4, 0xbb, 0x49,
                                             0x5e, 0x0d, 0x71, 0xd4, 0x4b, 0x79, 0x1b, 0xf2,
                                             0xc8, 0xf9, 0x80, 0x37, 0xd1, 0x36, 0x50, 0x71,
                                             0xce, 0x65, 0xed, 0xdc, 0x9a, 0x0f, 0x5a, 0x11};
  constexpr std::array<uint8_t, 32> japan{0x8e, 0xab, 0xba, 0xb5, 0x46, 0x96, 0x97, 0x80,
                                          0x55, 0xe7, 0x43, 0x83, 0x97, 0x4f, 0x30, 0x88,
                                          0xa5, 0x0a, 0x55, 0xe9, 0x9e, 0xf5, 0xf5, 0x0a,
                                          0xed, 0xff, 0xdd, 0xd5, 0x0f, 0xa9, 0x79, 0xd5};
  std::array<uint8_t, 32> digest{};
  if (source.size() != 3276800 ||
      BCryptHash(BCRYPT_SHA256_ALG_HANDLE, nullptr, 0, const_cast<uint8_t*>(source.data()),
                 ULONG(source.size()), digest.data(), ULONG(digest.size())) < 0 ||
      (digest != expected && digest != japan))
    throw std::runtime_error("Quit Game requires the verified disc's MENU_PL.xxx");
  const bool japanese = digest == japan;
  const size_t header = japanese ? 0x815 : 0x809;
  bytes package(japanese ? 8339562 : 8331940);
  std::copy_n(source.begin(), header, package.begin());
  for (size_t chunk = 0; chunk < 11; ++chunk) {
    const auto summary = 117 + chunk * 16;
    size_t output = read(source, summary), remaining = read(source, summary + 4);
    const auto packed = read(source, summary + 8);
    if (read(source, packed) != 0x9e2a83c1 || read(source, packed + 4) != 0x20000 ||
        read(source, packed + 12) != remaining)
      throw std::runtime_error("Unsupported menu compression");
    const auto blocks = (remaining + 0x1ffff) / 0x20000;
    size_t cursor = packed + 16 + blocks * 8;
    for (size_t block = 0; block < blocks; ++block) {
      const auto count = read(source, packed + 16 + block * 8);
      const auto size = read(source, packed + 20 + block * 8);
      if (cursor > source.size() || count > source.size() - cursor || output > package.size() ||
          size > package.size() - output || size > remaining ||
          !decode_package_lzx(source.subspan(cursor, count),
                              std::span(package).subspan(output, size)))
        throw std::runtime_error("Could not decode native menu");
      cursor += count;
      output += size;
      remaining -= size;
    }
    if (remaining)
      throw std::runtime_error("Incomplete native menu");
  }
  // Keep all existing export/bulk-data offsets; append only the changed movie.
  const size_t export_record = japanese ? 33546 : 33378;
  const size_t movie_export = japanese ? 2298565 : 2296941;
  const size_t movie_size = japanese ? 122617 : 116623;
  constexpr size_t movie_header = 157;
  const size_t swf_size = japanese ? 122392 : 116398;
  const auto movie = patch_movie(std::span(package).subspan(movie_export + movie_header, swf_size),
                                 language, japanese);
  put(package, export_record + 32, uint32_t(movie_size + movie.size() - swf_size));
  put(package, export_record + 36, uint32_t(package.size()));
  bytes object(package.begin() + movie_export, package.begin() + movie_export + movie_header);
  put(object, 145, uint32_t(movie.size() + 4));
  put(object, 153, uint32_t(movie.size()));
  append(object, movie);
  append(object, std::span(package).subspan(movie_export + movie_header + swf_size,
                                            movie_size - movie_header - swf_size));
  append(package, object);
  put(package, 21, read(package, 21) & ~0x02000000u);
  put(package, 109, 0);
  put(package, 113, 0);
  std::copy(package.begin() + 293, package.begin() + header, package.begin() + 117);
  std::fill(package.begin() + header - 176, package.begin() + header, 0);
  return package;
}

void cache_main_menu(const std::filesystem::path& game, const std::filesystem::path& cache,
                     std::string_view language) {
  const auto source = load(game / "AshGame/CookedXbox360/MENU_PL.xxx");
  const auto source_hash = rex::HashXXH3(source);
  const auto path = cache / "MENU_PL.xxx", stamp = cache / "MENU.native-v6";
  uint64_t old_source{}, old_output{};
  std::string cached_language;
  if (std::ifstream(stamp) >> old_source >> cached_language >> old_output &&
      old_source == source_hash && cached_language == language &&
      std::filesystem::is_regular_file(path)) {
    try {
      const auto cached = load(path);
      if (rex::HashXXH3(cached) == old_output)
        return;
    } catch (const std::runtime_error&) {
      // An unreadable or incomplete cache can be rebuilt from the disc.
    }
  }
  std::filesystem::create_directories(cache);
  const auto patched = make_main_menu(source, language);
  auto publish = [](const std::filesystem::path& target, const char* data, size_t size) {
    auto temporary = target;
    temporary += "." + std::to_string(GetCurrentProcessId()) + ".tmp";
    std::ofstream file(temporary, std::ios::binary | std::ios::trunc);
    file.write(data, size);
    file.close();
    if (!file || !MoveFileExW(temporary.c_str(), target.c_str(), MOVEFILE_REPLACE_EXISTING))
      throw std::runtime_error("Could not cache native Quit Game menu");
  };
  publish(path, reinterpret_cast<const char*>(patched.data()), patched.size());
  const auto hashes = std::to_string(source_hash) + " " + std::string(language) + " " +
                      std::to_string(rex::HashXXH3(patched));
  publish(stamp, hashes.data(), hashes.size());
}
} // namespace lollipop
