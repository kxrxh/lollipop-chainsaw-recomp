#include "game_menus.h"
#include "game/addresses.h"
#include "game/cheats.h"
#include "game/costume_dlc.h"
#include "game/game_bridge.h"
#include "game/game_settings.h"
#include "game/languages.h"
#include "game/native_quit_dialog.h"
#include "game/timing_hooks.h"
#include "input/mouse_camera.h"
#include "settings/runtime_settings.h"
#include "ui/exit_flow.h"
#include <atomic>
#include <rex/logging/log_category.h>
#include <rex/ppc/context.h>

namespace lollipop {
namespace {
std::atomic<unsigned char*> guest_memory{};
}
void set_game_ui_memory(unsigned char* memory) { guest_memory.store(memory); }

void update_game_ui(rex::kernel::TitleRuntime& runtime, PPCContext& context) {
  // Loading movies also advance on a worker while the engine serializes objects.
  if (!is_engine_tick_thread())
    return;
  game_bridge game(runtime, context);
  // StaticFindObject checks these flags before touching the object table.
  if (game.read(lollipop::guest_address(0x83351964, 0x833519A4)) ||
      game.read(lollipop::guest_address(0x83340FB0, 0x83340FF0)))
    return;
  install_mouse_camera(runtime);
  load_installed_costumes(runtime, game);
  install_voice_language(game, runtime);
  update_game_settings(game);
  update_game_cheats(game);
  native_quit().update(game);
}

void game_movie_loaded(uint32_t player, uint32_t path) {
  const auto name = game_bridge::read_string(guest_memory.load(), path);
  REXLOG_DEBUG("Native menu movie loaded: {}", name);
  // The world keeps ticking behind the native pause menu.
  if (name == "UIScene_PauseMenu.ASH_UI_PauseMenu")
    pause_mouse_camera(player);
  if (name == "UIScene_StartTitle.ASH_UI_TitleMenu") {
    request_costume_dlc_load();
    game_settings_loaded();
    native_quit().track_main_menu(player);
  }
  if (name != "UIScane_Option.ASH_UI_OptionMenu")
    return;
  track_game_options(player);
  lollipop::settings::SetFlagByName("lollipop_pc_settings", "true");
}

void game_movie_unloaded(uint32_t player) {
  resume_mouse_camera(player);
  cancel_game_options(player);
  native_quit().untrack_main_menu(player);
}

} // namespace lollipop

// UGFxFSCmdHandler_Kismet::execFSCommand: r6 is the decoded command FString.
void lollipop_options_command(PPCRegister& command) {
  const auto name = lollipop::game_bridge::read_string(lollipop::guest_memory.load(), command.u32);
  REXLOG_DEBUG("Menu command: {}", name);
}

bool lollipop_quit_command(PPCRegister& command, PPCRegister& argument, PPCRegister& result) {
  if (lollipop::game_bridge::read_string(lollipop::guest_memory.load(), command.u32) !=
          "FsOptionOpen" ||
      lollipop::game_bridge::read_string(lollipop::guest_memory.load(), argument.u32) !=
          "FsQuitGame")
    return false;
  lollipop::request_main_menu_exit();
  result.u64 = 1;
  return true;
}
