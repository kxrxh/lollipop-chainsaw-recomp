#include "game/game_settings.h"
#include "input_fixture.h"
#include "settings/runtime_settings.h"
#include "settings_fixture.h"
#include "ui/cheats_menu.h"
#include "ui/exit_flow.h"
#include "ui/settings_menu.h"

#include <iostream>
#include <map>
#include <rex/ui/ui_system.h>
#include <stdexcept>
#include <string>
#include <utility>

namespace {
std::map<std::string, std::string> fields;
unsigned saves = 0;
bool closed = false;

void check(bool condition, const char* message) {
  if (!condition)
    throw std::runtime_error(message);
}

void check_action(int action) {
  for (int i = 0; i < 3; ++i)
    check(fields.at("actionCursor" + std::to_string(i) + "._visible") ==
              (action == i ? "true" : "false"),
          "Only the selected footer cursor should be visible");
  for (int i = 0; i < 6; ++i)
    check(fields.at("rowArrow" + std::to_string(i) + "._visible") == "false",
          "The footer and an option must not both be selected");
}
} // namespace

// Capture the same fields the guest movie draws, without loading a disc or a native save.
namespace lollipop {
void publish_game_options(std::map<std::string, std::string> values) { fields = std::move(values); }
bool game_settings_ready() { return true; }
void save_game_settings(const pc_values&, const pc_values&) { ++saves; }
void close_game_options() { closed = true; }
bool cheats_menu_captures_input() { return false; }
exit_flow::exit_flow(rex::hid::IInputSystem& input, std::function<void()>) : input_(input) {}
exit_flow::~exit_flow() = default;
bool exit_flow::update(ImGuiIO&) { return false; }
} // namespace lollipop

int main(int argc, char** argv) try {
  using namespace rex::hid;
  check(argc == 2, "Expected an isolated settings path");
  input_fixture app("lollipop-settings-menu-test", true);
  lollipop::settings::register_settings();
  lollipop::testing::settings_fixture fixture;
  for (const auto& setting : lollipop::pc_settings())
    fixture.add(setting.name, setting.recommended);
  lollipop::configure_pc_settings(argv[1]);
  check(lollipop::settings::SetFlagByName("lollipop_film_grain", "true"), "Set initial effect");
  auto& pad = app.pad();
  pad.set_connected(true);
  auto& ui = app.GetUI();
  test_renderer renderer;
  auto menu = lollipop::make_settings_menu(app.GetInput(), argv[1], "null", [] {});
  auto binding = ui.AddDialog(*menu);
  auto press = [&](uint16_t buttons, int16_t x = 0, int16_t y = 0) {
    pad.state.buttons = buttons;
    pad.state.thumb_lx = x;
    pad.state.thumb_ly = y;
    ui.DrawOverlays(renderer);
    pad.state = {};
    ui.DrawOverlays(renderer);
  };
  check(lollipop::settings::SetFlagByName("lollipop_pc_settings", "true"), "Open Options");
  press(0);
  // The left column used to scroll directly from Effects back to Display.
  for (int i = 0; i < 6; ++i)
    press(kPadDPadDown);
  check_action(0);
  press(kPadDPadDown);
  check_action(0);
  press(kPadDPadRight);
  check_action(1);
  press(kPadDPadUp);
  check_action(-1);
  check(fields.at("categoryArrow5._visible") == "true", "Up returns to Effects");
  press(kPadA);
  check(fields.at("rowArrow0._visible") == "true", "Enter the Effects list");
  press(kPadA);
  for (int i = 0; i < 5; ++i)
    press(0, 0, -24000);
  check_action(0);
  press(kPadA);
  check(saves == 1 && !lollipop::settings::Query<bool>("lollipop_film_grain"),
        "Apply commits the edited effect");
  press(0, 24000);
  check_action(1);
  press(kPadA);
  check(saves == 1 && !lollipop::settings::Query<bool>("lollipop_film_grain"),
        "Default edits the draft without committing");
  press(kPadDPadLeft);
  press(kPadA);
  check(saves == 2 && lollipop::settings::Query<bool>("lollipop_film_grain"),
        "Apply commits the restored default");
  press(kPadDPadUp);
  check(fields.at("rowArrow2._visible") == "true", "Up returns to the last option");
  press(kPadDPadDown);
  press(kPadDPadRight);
  press(kPadDPadRight);
  check_action(2);
  press(kPadA);
  check(closed && !menu->NeedsContinuousPaint(), "Back closes the native Options menu");
  return 0;
} catch (const std::exception& error) {
  std::cerr << error.what() << '\n';
  return 1;
}
