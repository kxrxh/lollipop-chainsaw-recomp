#include "input_fixture.h"

#include <array>
#include <iostream>
#include <stdexcept>
#include <string_view>

#include <SDL3/SDL.h>

namespace {

void check_sdl_events(input_fixture& app) {
  auto& input = app.GetInput();
  SDL_VirtualJoystickDesc desc;
  SDL_INIT_INTERFACE(&desc);
  desc.type = SDL_JOYSTICK_TYPE_GAMEPAD;
  desc.naxes = SDL_GAMEPAD_AXIS_COUNT;
  desc.nbuttons = SDL_GAMEPAD_BUTTON_COUNT;
  desc.vendor_id = 0xa123;
  desc.product_id = 0xb456;
  desc.name = "Input test pad";
  auto attach = [&] {
    auto id = SDL_AttachVirtualJoystick(&desc);
    if (!id)
      throw std::runtime_error(SDL_GetError());
    return id;
  };
  auto detach = [](SDL_JoystickID id) {
    if (!SDL_DetachVirtualJoystick(id))
      throw std::runtime_error(SDL_GetError());
  };
  auto push = [](SDL_Event event) {
    if (!SDL_PushEvent(&event))
      throw std::runtime_error(SDL_GetError());
  };

  // One pad vanishes before the next drain. Only its replacement may receive input.
  const auto transient = attach();
  detach(transient);
  const auto pad = attach();
  unsigned user = 0;
  for (; user < rex::hid::IInputSystem::kMaxUsers; ++user) {
    auto info = input.GetPadInfo(user);
    if (info && info->vendor == desc.vendor_id && info->product == desc.product_id)
      break;
  }
  if (user == rex::hid::IInputSystem::kMaxUsers)
    throw std::runtime_error("Virtual pad was not assigned");
  app.RunFrame();
  (void)input.TakePadPresses(user);

  // Device revision polls must handle bursts even when no one reads this pad.
  SDL_Event axis{};
  axis.gaxis.type = SDL_EVENT_GAMEPAD_AXIS_MOTION;
  axis.gaxis.which = pad;
  axis.gaxis.axis = SDL_GAMEPAD_AXIS_LEFTX;
  SDL_Event button{};
  button.gbutton.which = pad;
  button.gbutton.button = SDL_GAMEPAD_BUTTON_SOUTH;
  auto set_a = [&](bool down) {
    button.gbutton.type = down ? SDL_EVENT_GAMEPAD_BUTTON_DOWN : SDL_EVENT_GAMEPAD_BUTTON_UP;
    button.gbutton.down = down;
    push(button);
  };
  for (int batch = 0; batch < 128; ++batch) {
    for (int i = 0; i < 128; ++i) {
      axis.gaxis.value = static_cast<Sint16>(batch * 128 + i);
      push(axis);
    }
    if (batch == 1) {
      set_a(true);
      set_a(false);
    }
    (void)input.GetPadInfo(user);
    app.RunFrame();
  }
  const auto state = input.GetState(user).value().state;
  if (state.thumb_lx != 16383 || state.buttons ||
      input.TakePadPresses(user).value() != rex::hid::kPadA ||
      input.TakePadPresses(user).value() != 0)
    throw std::runtime_error("Lost SDL axis sample or short button press");
  input.AcquireUIBlock();
  set_a(true);
  input.ReleaseUIBlock();
  if (input.GetState(user).value().state.buttons || input.TakePadPresses(user).value())
    throw std::runtime_error("The button used to close a menu reached gameplay");
  // Both events arrive before the next game poll. The second hold is a new action.
  set_a(false);
  set_a(true);
  if (input.GetState(user).value().state.buttons != rex::hid::kPadA ||
      input.GetState(user).value().state.buttons != rex::hid::kPadA ||
      input.TakePadPresses(user).value() != rex::hid::kPadA || input.TakePadPresses(user).value())
    throw std::runtime_error("A fresh SDL press was lost after closing a menu");
  input.AcquireUIBlock();
  input.ReleaseUIBlock();
  set_a(true);
  if (input.GetState(user).value().state.buttons || input.TakePadPresses(user).value())
    throw std::runtime_error("Duplicate down event replayed the button used to close a menu");
  detach(pad);
  if (input.GetPadInfo(user))
    throw std::runtime_error("Removed virtual pad remained connected");
}

} // namespace

int main(int argc, char** argv) try {
  if (argc == 2 && std::string_view(argv[1]) == "--sdl") {
    // Keep a free user slot even on a host with four physical controllers.
    if (!SDL_SetHintWithPriority(SDL_HINT_GAMECONTROLLER_IGNORE_DEVICES_EXCEPT, "0xa123/0xb456",
                                 SDL_HINT_OVERRIDE))
      throw std::runtime_error(SDL_GetError());
    input_fixture app("lollipop-sdl-input-test", true, "sdl3");
    // A guest burst while the UI is busy needs one event pump. After the UI catches up,
    // the next burst must be able to schedule another one.
    for (int burst = 0; burst < 2; ++burst) {
      input_fixture::window_wakes = 0;
      std::jthread guest([&] {
        for (int i = 0; i < 128; ++i)
          (void)app.GetInput().GetState(0);
      });
      guest.join();
      if (input_fixture::window_wakes != 1)
        throw std::runtime_error("Expected one pending UI wake for a burst of guest polls");
      app.RunFrame();
    }
    (void)app.GetInput().GetStateForUI(0);
    check_sdl_events(app);
    return 0;
  }
  input_fixture app("lollipop-input-test");
  auto& input = app.GetInput();
  auto* observed = &app.pad();
  observed->set_connected(true);
  (void)input.TakePadPresses(0);
  observed->press_between_reads = true;
  if (input.TakePadPresses(0).value() != rex::hid::kPadA || input.TakePadPresses(0).value())
    throw std::runtime_error("A latched press must not repeat as a held transition");
  observed->state = {};
  (void)input.GetState(0);
  input.AcquireUIBlock();
  observed->press_between_reads = true;
  input.ReleaseUIBlock();
  if (input.GetState(0).value().state.buttons || input.TakePadPresses(0).value())
    throw std::runtime_error("A transition at menu close must remain blocked");
  observed->state = {};
  (void)input.GetState(0);
  observed->state.buttons = rex::hid::kPadA;
  if (input.TakePadPresses(0).value() != rex::hid::kPadA)
    throw std::runtime_error("Repress after release must reach the guest");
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
  const auto focus = [&](bool focused) {
    rex::InputEvent event{.type = focused ? rex::InputEvent::Type::kFocusGained
                                          : rex::InputEvent::Type::kFocusLost};
    input.OnInputEvent(event);
  };
  const auto check_suppressed = [&] {
    const auto state = input.GetState(0).value().state;
    if (state.buttons || state.left_trigger || state.right_trigger ||
        input.TakePadPresses(0).value())
      throw std::runtime_error("A focus change replayed a held menu action");
  };
  focus(false);
  check_suppressed();
  focus(true);
  check_suppressed();
  // Start with no mask. Closing the menu in the background must still latch every held control.
  observed->state = {};
  check_suppressed();
  input.AcquireUIBlock();
  observed->state.buttons = 0x3010;
  observed->state.left_trigger = observed->state.right_trigger = 255;
  focus(false);
  input.ReleaseUIBlock();
  check_suppressed();
  focus(true);
  check_suppressed();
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
  focus(false);
  observed->state.left_trigger = 0;
  (void)input.GetState(0);
  observed->state.left_trigger = 255;
  focus(true);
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
  // At 25% the radius is 8191.75. Test both signs and mixed quadrants.
  observed->state.left_trigger = 1;
  observed->state.right_trigger = 29;
  for (const auto& [x, y, expected_x, expected_y] :
       {std::array{-8191, 0, 0, 0}, std::array{0, 8191, 0, 0}, std::array{0, -8191, 0, 0},
        std::array{-8192, 0, -8192, 0}, std::array{0, 8192, 0, 8192},
        std::array{-4000, -4000, 0, 0}, std::array{4000, -4000, 0, 0},
        std::array{6000, -6000, 6000, -6000}, std::array{-20000, 20000, -20000, 20000}}) {
    observed->state.thumb_lx = observed->state.thumb_rx = x;
    observed->state.thumb_ly = observed->state.thumb_ry = y;
    for (const auto& state : {input.GetState(0).value().state, input.GetStateForUI(0).value()}) {
      if (state.thumb_lx != expected_x || state.thumb_rx != expected_x ||
          state.thumb_ly != expected_y || state.thumb_ry != expected_y || state.left_trigger != 1 ||
          state.right_trigger != 29)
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
