#include "game/cheats.h"
#include "game/native_quit_dialog.h"
#include "game/timing_hooks.h"
#include "input_fixture.h"
#include "settings/runtime_settings.h"
#include "ui/cheats_menu.h"
#include "ui/settings_menu.h"

#include <imgui.h>
#include <iostream>
#include <rex/ui/ui_system.h>
#include <stdexcept>

namespace {
void check(bool condition, const char* message) {
  if (!condition)
    throw std::runtime_error(message);
}
bool paused() {
  PPCRegister value{};
  lollipop_settings_pause(value);
  return value.u64 != 0;
}
} // namespace

int main() try {
  input_fixture app("lollipop-cheats-menu-test", true);
  lollipop::settings::register_settings();
  auto& pad = app.pad();
  pad.set_connected(true);
  auto& ui = app.GetUI();
  auto& io = ui.GetImGuiIO();
  test_renderer renderer;
  lollipop::register_cheats_hotkey(ui);
  auto menu = lollipop::make_cheats_menu(app.GetInput());
  auto binding = ui.AddDialog(*menu);
  auto frame = [&] { ui.DrawOverlays(renderer); };
  auto f6 = [&] {
    app.send_key(rex::VirtualKey::kF6, true);
    frame();
    app.send_key(rex::VirtualKey::kF6, false);
    frame();
  };
  auto key = [&](ImGuiKey code, bool down) {
    io.AddKeyEvent(code, down);
    frame();
  };
  auto buttons = [&](uint16_t value) {
    pad.state.buttons = value;
    frame();
  };
  frame();
  check(!menu->NeedsContinuousPaint() && !paused(), "Hidden cheats must not pause or repaint");
  f6();
  check(lollipop::cheats_menu_captures_input() && paused() &&
            !lollipop::settings::Query<bool>("lollipop_pc_settings"),
        "F6 opens its own window");
  key(ImGuiKey_Enter, true);
  check(lollipop::settings::Query<bool>("lollipop_cheat_health"),
        "Enter toggles the selected cheat");
  frame();
  check(lollipop::settings::Query<bool>("lollipop_cheat_health"), "Holding Enter must not repeat");
  key(ImGuiKey_Enter, false);
  for (int i = 0; i < 4; ++i) {
    buttons(2);
    buttons(0);
  }
  buttons(0x1000);
  check(!lollipop::settings::Query<bool>("lollipop_cheat_health"),
        "Controller A activates All Off");
  buttons(0);
  frame();
  check(io.WantCaptureKeyboard, "Exercise F6 while ImGui owns the keyboard");
  f6();
  check(!lollipop::settings::Query<bool>("lollipop_cheats_menu"),
        "F6 closes cheats under ImGui keyboard capture");
  frame();
  f6();
  frame();
  key(ImGuiKey_Escape, true);
  check(paused() && menu->NeedsContinuousPaint(), "Wait for the closing key's release");
  key(ImGuiKey_Escape, false);
  check(!paused() && !lollipop::cheats_menu_captures_input(), "Release resumes gameplay");
  lollipop::settings::SetFlagByName("lollipop_pc_settings", "true");
  lollipop::set_settings_pause(true);
  f6();
  f6();
  check(paused() && lollipop::settings::Query<bool>("lollipop_pc_settings"),
        "Closing cheats must preserve an existing settings window and its pause");
  lollipop::set_settings_pause(false);
  f6();
  buttons(0x2000);
  check(paused(), "Controller B must wait for release too");
  buttons(0);
  check(!paused(), "Controller release resumes gameplay");
  f6();
  binding.Reset();
  menu.reset();
  check(!paused() && !lollipop::cheats_menu_captures_input(),
        "Destruction releases pause and capture");
  auto overlapping_cheats = lollipop::make_cheats_menu(app.GetInput());
  auto overlapping_binding = ui.AddDialog(*overlapping_cheats);
  auto options =
      lollipop::make_settings_menu(app.GetInput(), "unused-settings.toml", "null", [] {});
  auto options_binding = ui.AddDialog(*options);
  lollipop::settings::SetFlagByName("lollipop_pc_settings", "true");
  frame();
  check(options->NeedsContinuousPaint() && !paused(),
        "Native Options must not force world pause and silence menu audio");
  // Enter Display, wrap to Back, return to categories and re-enter Display.
  for (const auto button : {0x1000, 1, 0x2000, 0x1000}) {
    buttons(button);
    buttons(0);
  }
  check(options->NeedsContinuousPaint() && lollipop::settings::Query<bool>("lollipop_pc_settings"),
        "Re-entering the category must not also activate the selected Back action");
  buttons(0x2000);
  buttons(0);
  f6();
  check(paused(), "Cheats still pauses over native Options");
  f6();
  check(!paused() && options->NeedsContinuousPaint(),
        "Closing cheats restores native Options audio behavior");
  key(ImGuiKey_Escape, true);
  check(options->NeedsContinuousPaint() && !paused(),
        "Options keeps release handling without forcing audio pause");
  key(ImGuiKey_Escape, false);
  check(!options->NeedsContinuousPaint() && !paused(), "Options closes after key release");
  check(lollipop::settings::SetFlagByName("left_stick_deadzone_percentage", "1e-100"),
        "Install a valid deadzone below the float range");
  lollipop::settings::SetFlagByName("lollipop_pc_settings", "true");
  buttons(0);
  // Display -> Effects -> Controls, then edit the movement deadzone.
  for (const auto button : {1, 1, 0x1000, 2, 8}) {
    buttons(button);
    buttons(0);
  }
  check(options->NeedsContinuousPaint() &&
            lollipop::settings::Query<double>("left_stick_deadzone_percentage") == 1e-100,
        "Drawing and adjusting a tiny deadzone keeps the running value until Apply");
  options_binding.Reset();
  options.reset();
  return 0;
} catch (const std::exception& error) {
  std::cerr << error.what() << '\n';
  return 1;
}
