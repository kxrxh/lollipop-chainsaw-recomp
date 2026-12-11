#include "game_settings.h"
#include "game/game_bridge.h"
#include "game/startup_hooks.h"
#include "settings/runtime_settings.h"
#include <algorithm>
#include <array>
#include <atomic>
#include <bit>
#include <chrono>
#include <cmath>
#include <mutex>
#include <rex/logging/log_category.h>
#include <stdexcept>
#include <string>
#include <utility>

namespace lollipop {
namespace {
std::atomic<bool> ready{};
std::atomic<bool> loaded{};
std::atomic<bool> save_pending{};
std::atomic<uint32_t> legacy_movie{};
std::atomic<bool> close_options{};
std::mutex options_mutex;
std::map<std::string, std::string> options_fields;
std::mutex state_mutex;
std::array<int, 7> engine_values{};
std::mutex console_mutex;
std::string console_pending;
std::string console_result = "idle";
constexpr const char* flags[] = {"lollipop_music_volume",
                                 "lollipop_sfx_volume",
                                 "lollipop_subtitles",
                                 "lollipop_camera_invert_y",
                                 "lollipop_camera_invert_x",
                                 "lollipop_manual_aim",
                                 "vibration"};
constexpr const char* getters[] = {"ASHUS_GetGameBGMVolume",    "ASHUS_GetGameSEVolume",
                                   "ASHUS_GetSubTitleDisp",     "ASHUS_GetPlayerCameraMode",
                                   "ASHUS_GetPlayerAimingMode", "ASHUS_GetPlayerVibMode"};

} // namespace

bool game_settings_ready() { return ready.load(); }
void game_settings_loaded() { loaded.store(true); }
void save_game_settings(const pc_values& previous, const pc_values& edited) {
  for (const auto* name : flags) {
    if (const auto it = edited.find(name); it != edited.end() && it->second != previous.at(name)) {
      save_pending.store(true);
      return;
    }
  }
}
void track_game_options(uint32_t player) {
  close_options.store(false);
  legacy_movie.store(player);
}
void cancel_game_options(uint32_t player) { legacy_movie.compare_exchange_strong(player, 0); }
void publish_game_options(std::map<std::string, std::string> fields) {
  std::lock_guard lock(options_mutex);
  options_fields = std::move(fields);
}
void close_game_options() { close_options.store(true); }
std::string game_settings_state() {
  std::lock_guard lock(state_mutex);
  std::string result = ready.load() ? "ready" : "loading";
  for (size_t i = 0; i < engine_values.size(); ++i)
    result += " " + std::string(flags[i]) + "=" + std::to_string(engine_values[i]);
  return result;
}

std::string queue_game_console(const std::string& command) {
  if (command.empty() || command.size() > 240 ||
      std::ranges::any_of(command, [](unsigned char c) { return c < 32 || c > 126; }))
    return "error console expects 1..240 printable ASCII characters";
  std::lock_guard lock(console_mutex);
  if (console_result == "pending" || console_result == "running")
    return "error console busy";
  console_pending = command;
  console_result = "pending";
  return "ok queued";
}

std::string game_console_state() {
  std::lock_guard lock(console_mutex);
  return console_result;
}

void update_game_settings(game_bridge& guest) {
  static auto next = std::chrono::steady_clock::time_point{};
  const auto now = std::chrono::steady_clock::now();
  const auto movie = legacy_movie.load();
  static uint32_t rendered_movie = 0;
  static std::map<std::string, std::string> rendered_fields;
  if (movie && rendered_movie != movie) {
    rendered_movie = movie;
    rendered_fields.clear();
    guest.set_real_time(movie);
  }
  if (movie && !guest.movie_string(movie, "_root.opn.category0.text").empty()) {
    std::map<std::string, std::string> fields;
    {
      std::lock_guard lock(options_mutex);
      fields = options_fields;
    }
    for (const auto& [name, text] : fields)
      if (!rendered_fields.contains(name) || rendered_fields.at(name) != text) {
        const auto path = "_root.opn." + name;
        if (name.ends_with("._visible"))
          guest.movie_bool(movie, path.c_str(), text == "true");
        else
          guest.movie_text(movie, path.c_str(), text.c_str());
      }
    rendered_fields = std::move(fields);
  }
  if (!movie) {
    rendered_movie = 0;
    rendered_fields.clear();
  }
  if (movie && close_options.exchange(false))
    guest.close_legacy(movie);
  if (now < next)
    return;
  next = now + std::chrono::milliseconds(250);
  static bool startup_check_found = false;
  if (!startup_check_found) {
    const auto function = guest.find("AshGame.ASH_SystemInit.XBLCheck_Start");
    if (function) {
      set_startup_live_check(function);
      startup_check_found = true;
    }
  }
  if (!loaded.load()) {
    std::lock_guard lock(console_mutex);
    if (console_pending.empty())
      return;
  }
  auto valid = [](uint32_t pointer) { return pointer >= 0x40000000 && pointer < 0xBFFFF000; };
  const auto info = guest.world_info();
  if (!info)
    return;
  std::string command;
  {
    std::lock_guard lock(console_mutex);
    command = std::exchange(console_pending, {});
    if (!command.empty())
      console_result = "running";
  }
  if (!command.empty()) {
    std::string result = "complete";
    try {
      guest.console(info, command);
    } catch (const std::exception& error) {
      result = "error " + std::string(error.what());
    }
    std::lock_guard lock(console_mutex);
    console_result = std::move(result);
  }
  // The startup UI exists before the game has read its native save.
  if (!loaded.load())
    return;
  const auto game_property = guest.find("Engine.WorldInfo.Game");
  const auto ui_property = guest.find("AshGame.ASH_GameInfo.mInterface");
  if (!game_property || !ui_property)
    return;
  const auto game = guest.read(info + guest.read(game_property + 84));
  if (!valid(game) || !valid(guest.read(game + guest.read(ui_property + 84))))
    return;
  const auto object = guest.find("AshGame.Default__ASH_GFxOptionMenu");
  if (!object)
    return;
  std::array<uint32_t, 6> functions{};
  for (size_t i = 0; i < functions.size(); ++i) {
    functions[i] = guest.find(std::string("AshGame.ASH_GFxOptionMenu.") + getters[i]);
    if (!functions[i])
      return;
  }
  std::array<int, 7> values{};
  for (size_t i = 0; i < 2; ++i) {
    const auto volume = std::bit_cast<float>(guest.invoke(object, functions[i]));
    if (!std::isfinite(volume) || volume < 0 || volume > 10)
      return;
    values[i] = int(std::round(volume));
  }
  values[2] = guest.invoke(object, functions[2]) != 0;
  values[3] = guest.invoke(object, functions[3], 0) != 0;
  values[4] = guest.invoke(object, functions[3], 1) != 0;
  values[5] = guest.invoke(object, functions[4]) != 0;
  values[6] = guest.invoke(object, functions[5]) != 0;
  // Only the engine tick thread reads the native preferences hidden by launch overrides.
  static auto native = values;
  if (!ready.load()) {
    for (size_t i = 0; i < values.size(); ++i)
      if (lollipop::settings::GetFlagSource(flags[i]) == lollipop::settings::Source::kDefault)
        lollipop::settings::SetFlagByName(flags[i], i < 2       ? std::to_string(values[i])
                                                    : values[i] ? "true"
                                                                : "false");
    ready.store(true);
    REXLOG_INFO("Original game settings imported into PC settings");
  }
  {
    std::lock_guard lock(state_mutex);
    engine_values = values;
  }
  // Leave any commit made during this snapshot pending for the next tick.
  const bool save = save_pending.exchange(false);
  std::array<int, 7> live{}, wanted{};
  for (size_t i = 0; i < live.size(); ++i) {
    const auto* flag = settings::GetFlagInfo(flags[i]);
    const auto current = flag ? flag->GetEntry() : rex::SettingEntry{};
    live[i] = i < 2 ? std::stoi(current.text) : current.text == "true";
    wanted[i] = save && settings::is_launch_override(current.layer) ? native[i] : live[i];
  }
  constexpr const char* setters[] = {"ASHUS_SetGameBGMVolume",    "ASHUS_SetGameSeVolume",
                                     "ASHUS_SetSubTitleDisp",     "ASHUS_SetOptionMenuCameraMode",
                                     "ASHUS_SetPlayerAimingMode", "ASHUS_SetOptionMenuVibMode"};
  bool applied = true;
  auto set = [&](size_t index, uint32_t a, uint32_t b = 0) {
    const auto path = std::string("AshGame.ASH_GFxOptionMenu.") + setters[index];
    const auto function = guest.find(path);
    if (!function) {
      applied = false;
      return;
    }
    if (index < 2)
      guest.invoke(object, function, a);
    else if (index == 2)
      applied &= guest.invoke_bools(object, function, path, "bSub", a != 0);
    else if (index == 3)
      applied &=
          guest.invoke_bools(object, function, path, "bUpDownRev", a != 0, "bLeftRightRev", b != 0);
    else if (index == 4)
      applied &= guest.invoke_bools(object, function, path, "bAimDir", a != 0);
    else
      applied &= guest.invoke_bools(object, function, path, "bVibfunction", a != 0);
  };
  auto apply = [&](const auto& from, const auto& to) {
    for (size_t i = 0; i < 2; ++i)
      if (from[i] != to[i])
        set(i, std::bit_cast<uint32_t>(float(to[i])));
    if (from[2] != to[2])
      set(2, to[2]);
    if (from[3] != to[3] || from[4] != to[4])
      set(3, to[3], to[4]);
    if (from[5] != to[5])
      set(4, to[5]);
    if (from[6] != to[6])
      set(5, to[6]);
  };
  apply(values, wanted);
  if (save) {
    const auto close = applied ? guest.find("AshGame.ASH_GFxOptionMenu.OnClose") : 0;
    if (close) {
      guest.invoke(object, close);
      native = wanted;
    } else {
      save_pending.store(true);
    }
    // OnClose saves all options together. Reapply temporary overrides immediately.
    apply(wanted, live);
  }
}

} // namespace lollipop
