#include "input_fixture.h"

#include <array>
#include <iostream>
#include <string_view>

int main(int argc, char** argv) try {
  if (argc == 2 && std::string_view(argv[1]) == "--sdl") {
    input_fixture app("lollipop-sdl-input-test", true, "sdl3");
    // The guest must finish a pad read even while the UI thread is busy drawing a menu.
    // No physical controller is needed to exercise device discovery.
    std::jthread guest([&] { (void)app.GetInput().GetState(0); });
    guest.join();
    app.RunFrame();
    (void)app.GetInput().GetStateForUI(0);
    return 0;
  }
  input_fixture app("lollipop-input-test");
  auto& input = app.GetInput();
  auto* observed = &app.pad();
  observed->set_connected(true);
  observed->state.buttons = 0x3010; // A, B and Start can close settings.
  observed->state.left_trigger = observed->state.right_trigger = 255;
  input.AcquireUIBlock();
  rex::hid::PadState guest{}, ui{};
  if (input.GetState(0).value().state.buttons != 0 ||
      input.GetStateForUI(0).value().buttons != 0x3010)
    return 2;
  input.ReleaseUIBlock();
  if (input.GetState(0).value().state.buttons != 0)
    return 3;
  guest = input.GetState(0).value().state;
  if (guest.buttons != 0 || guest.left_trigger != 0 || guest.right_trigger != 0)
    return 4;
  // New actions still work while the closing buttons remain held.
  observed->state.buttons = 0xB010;
  guest = input.GetState(0).value().state;
  if (guest.buttons != 0x8000)
    return 8;
  observed->state.buttons = 0x2010;
  guest = input.GetState(0).value().state;
  if (guest.buttons != 0)
    return 9;
  observed->state.buttons = 0x3010;
  guest = input.GetState(0).value().state;
  if (guest.buttons != 0x1000)
    return 10;
  // A physical release clears only that trigger's mask.
  observed->state.left_trigger = 0;
  (void)input.GetState(0);
  observed->state.left_trigger = 255;
  guest = input.GetState(0).value().state;
  if (guest.buttons != 0x1000 || guest.left_trigger != 255 || guest.right_trigger != 0)
    return 11;
  observed->state = {};
  (void)input.GetState(0);
  observed->state.buttons = 0x3010;
  observed->state.left_trigger = observed->state.right_trigger = 255;
  guest = input.GetState(0).value().state;
  if (guest.buttons != 0x3010 || guest.left_trigger != 255 || guest.right_trigger != 255)
    return 12;
  observed->state = {};
  auto& left = input.GetSettings().left_stick_deadzone;
  auto& right = input.GetSettings().right_stick_deadzone;
  if (!left.Set(0.25) || !right.Set(0.25))
    return 13;
  // At 25% the radius is about 8192. Two 6000 components clear it together.
  for (const auto& [x, y, expected_x, expected_y] :
       {std::array{-6000, 0, 0, 0}, std::array{0, 6000, 0, 0}, std::array{-4000, -4000, 0, 0},
        std::array{6000, -6000, 6000, -6000}, std::array{-20000, 20000, -20000, 20000}}) {
    observed->state.thumb_lx = observed->state.thumb_rx = x;
    observed->state.thumb_ly = observed->state.thumb_ry = y;
    for (const auto& state : {input.GetState(0).value().state, input.GetStateForUI(0).value()}) {
      if (state.thumb_lx != expected_x || state.thumb_rx != expected_x ||
          state.thumb_ly != expected_y || state.thumb_ry != expected_y)
        return 7;
    }
  }
  // The maximum deadzone still passes a fully deflected stick in either direction.
  if (left.Set(1.0) || right.Set(1.0) || !left.Set(0.99) || !right.Set(0.0))
    return 14;
  observed->state = {};
  observed->state.thumb_lx = -32000;
  observed->state.thumb_ry = 32000;
  guest = input.GetState(0).value().state;
  if (guest.thumb_lx != 0 || guest.thumb_ry != 32000)
    return 5;
  if (!left.Set(0.0) || !right.Set(0.99))
    return 15;
  ui = input.GetStateForUI(0).value();
  if (ui.thumb_lx != -32000 || ui.thumb_ry != 0)
    return 6;
  if (!left.Set(0.99))
    return 16;
  observed->state.thumb_lx = -32768;
  observed->state.thumb_ry = 32767;
  guest = input.GetState(0).value().state;
  ui = input.GetStateForUI(0).value();
  for (const auto& state : {guest, ui})
    if (state.thumb_lx != -32768 || state.thumb_ry != 32767)
      return 17;
  std::vector<std::jthread> threads;
  for (int thread = 0; thread < 4; ++thread) {
    threads.emplace_back([&input] {
      for (int iteration = 0; iteration < 2000; ++iteration) {
        (void)input.GetState(0);
        (void)input.GetStateForUI(0);
        (void)input.GetCapabilities(0);
      }
    });
  }
  threads.clear();
  return observed->concurrent.load() ? 1 : 0;
} catch (const std::exception& error) {
  std::cerr << error.what() << '\n';
  return 100;
}
