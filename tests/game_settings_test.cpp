#include "game/game_bridge.h"
#include "game/game_settings.h"
#include "game/startup_hooks.h"
#include "settings/runtime_settings.h"
#include <bit>
#include <chrono>
#include <iostream>
#include <rex/kernel/title_runtime.h>
#include <rex/ppc/image.h>
#include <stdexcept>
#include <thread>

namespace {
float music = 5, saved_music = 0;
float effects = 7, saved_effects = 0;
bool commit_during_set = true, missing_setter = false, missing_close = false;
int saves = 0;
} // namespace

namespace lollipop {
void set_startup_live_check(uint32_t) {}
game_bridge::game_bridge(rex::kernel::TitleRuntime& runtime, PPCContext& context)
    : runtime_(runtime), context_(context), saved_(context), memory_(nullptr), scratch_(0) {}
game_bridge::~game_bridge() = default;
uint32_t game_bridge::world_info() const { return 0x40001000; }
uint32_t game_bridge::read(uint32_t) const { return 0x40002000; }
void game_bridge::set_real_time(uint32_t) {}
std::u16string game_bridge::movie_string(uint32_t, const char*) { return {}; }
void game_bridge::movie_bool(uint32_t, const char*, bool) {}
void game_bridge::movie_text(uint32_t, const char*, const char*) {}
void game_bridge::close_legacy(uint32_t) {}
void game_bridge::console(uint32_t, const std::string&) {}
bool game_bridge::invoke_bools(uint32_t, uint32_t, const std::string&, const char*, bool,
                               const char*, bool) {
  return true;
}
uint32_t game_bridge::find(const std::string& name) {
  if (name.ends_with("GetGameBGMVolume"))
    return 1;
  if (name.ends_with("SetGameBGMVolume"))
    return missing_setter ? 0 : 2;
  if (name.ends_with("OnClose"))
    return missing_close ? 0 : 3;
  if (name.ends_with("GetGameSEVolume"))
    return 5;
  if (name.ends_with("SetGameSeVolume"))
    return 6;
  return 4;
}
uint32_t game_bridge::invoke(uint32_t, uint32_t function, uint32_t value, uint32_t) {
  if (function == 1)
    return std::bit_cast<uint32_t>(music);
  if (function == 5)
    return std::bit_cast<uint32_t>(effects);
  if (function == 6)
    effects = std::bit_cast<float>(value);
  if (function == 2) {
    music = std::bit_cast<float>(value);
    if (commit_during_set) {
      commit_during_set = false;
      settings::SetFlagByName("lollipop_music_volume", "8");
      save_game_settings({{"lollipop_music_volume", "6"}}, {{"lollipop_music_volume", "8"}});
    }
  } else if (function == 3) {
    saved_music = music;
    saved_effects = effects;
    ++saves;
  }
  return 0;
}
} // namespace lollipop

int main() try {
  const rex::ppc::PPCImage image{};
  rex::kernel::TitleRuntime runtime(image);
  PPCContext context{};
  lollipop::game_bridge game(runtime, context);
  lollipop::game_settings_loaded();
  lollipop::settings::SetFlagFromCommandLine("lollipop_sfx_volume", "0");
  lollipop::settings::SetFlagByName("lollipop_music_volume", "6");
  lollipop::save_game_settings({{"lollipop_film_grain", "true"}},
                               {{"lollipop_film_grain", "false"}});
  lollipop::update_game_settings(game);
  if (music != 6 || effects != 0 || saves)
    throw std::runtime_error("A commit during a setter must not save the old snapshot");
  auto tick = [&] {
    std::this_thread::sleep_for(std::chrono::milliseconds(260));
    lollipop::update_game_settings(game);
  };
  missing_setter = true;
  tick();
  if (saves)
    throw std::runtime_error("A missing setter must defer native save");
  missing_setter = false;
  missing_close = true;
  tick();
  if (music != 8 || saves)
    throw std::runtime_error("Apply the new value even when OnClose is unavailable");
  missing_close = false;
  tick();
  tick();
  if (saves != 1 || saved_music != 8)
    throw std::runtime_error("Retry the native save exactly once with the latest settings");
  if (effects != 0 || saved_effects != 7)
    throw std::runtime_error("An unrelated native edit must not persist a launch override");
  lollipop::settings::SetFlagByName("lollipop_sfx_volume", "9");
  lollipop::save_game_settings({{"lollipop_sfx_volume", "0"}}, {{"lollipop_sfx_volume", "9"}});
  tick();
  if (saves != 2 || effects != 9 || saved_effects != 9)
    throw std::runtime_error("Explicit edits replace launch overrides in the native save");
  return 0;
} catch (const std::exception& error) {
  std::cerr << error.what() << '\n';
  return 1;
}
