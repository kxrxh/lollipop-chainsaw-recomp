#include "input/touch_controls.h"
#include "settings/runtime_settings.h"

#include "input_fixture.h"
#include <SDL3/SDL.h>
#include <imgui.h>
#include <iostream>
#include <memory>
#include <rex/ui/ui_system.h>
#include <stdexcept>

namespace {
void check(bool condition, const char* message) {
  if (!condition)
    throw std::runtime_error(message);
}

void send(SDL_EventType type, SDL_FingerID finger = 0, float x = 0, float y = 0) {
  SDL_Event event{};
  event.tfinger.type = type;
  event.tfinger.touchID = 1;
  event.tfinger.fingerID = finger;
  event.tfinger.x = x / 1560;
  event.tfinger.y = y / 720;
  if (!SDL_PushEvent(&event))
    throw std::runtime_error(SDL_GetError());
}
} // namespace

int main() try {
  using namespace rex::hid;
  // Keep the result independent of physical gamepads attached to the test machine.
  SDL_SetHintWithPriority(SDL_HINT_GAMECONTROLLER_IGNORE_DEVICES_EXCEPT, "0xa123/0xb456",
                          SDL_HINT_OVERRIDE);
  input_fixture app("lollipop-touch-test", true, "sdl3");
  lollipop::settings::register_settings();
  auto& input = app.GetInput();
  const std::unique_ptr<ImGuiContext, decltype(&ImGui::DestroyContext)> context(
      ImGui::CreateContext(), ImGui::DestroyContext);
  auto& io = ImGui::GetIO();
  io.IniFilename = nullptr;
  io.DisplaySize = {1560, 720};
  io.Fonts->Build();
  auto controls = lollipop::make_touch_controls(input);
  auto read = [&] { return input.GetState(0).value().state; };
  auto frame = [&] {
    ImGui::NewFrame();
    check(controls->Draw(io), "Touch controls closed unexpectedly");
    ImGui::Render();
    return ImGui::GetDrawData()->TotalVtxCount > 0;
  };
  check(frame(), "Expected an overlay without a gamepad");
  send(SDL_EVENT_FINGER_DOWN, 1, 158, 547);
  send(SDL_EVENT_FINGER_MOTION, 1, 158, 330);
  send(SDL_EVENT_FINGER_DOWN, 2, 1398, 569);
  send(SDL_EVENT_FINGER_DOWN, 3, 1472, 275);
  auto pad = read();
  check(pad.thumb_ly == 32767 && pad.buttons == kPadA && pad.right_trigger == 255,
        "Stick, face button and trigger must work together");
  send(SDL_EVENT_FINGER_CANCELED, 2);
  send(SDL_EVENT_FINGER_UP, 3);
  pad = read();
  check(!pad.buttons && !pad.right_trigger && pad.thumb_ly == 32767,
        "Releasing one finger must leave other controls alone");
  send(SDL_EVENT_WINDOW_FOCUS_LOST);
  send(SDL_EVENT_FINGER_DOWN, 1, 1398, 569);
  send(SDL_EVENT_WINDOW_FOCUS_GAINED);
  check(!read().thumb_ly && !read().buttons, "Focus loss must release all contacts");
  send(SDL_EVENT_FINGER_DOWN, 1, 844, 658);
  send(SDL_EVENT_FINGER_UP, 1);
  check(read().buttons == kPadStart && !read().buttons, "A quick tap should survive one poll");
  send(SDL_EVENT_FINGER_DOWN, 2, 407, 541);
  send(SDL_EVENT_FINGER_DOWN, 3, 1130, 598);
  pad = read();
  check(pad.buttons == (kPadDPadUp | kPadDPadRight) && pad.thumb_rx == -32767,
        "D-pad diagonals and right stick should be independent");
  send(SDL_EVENT_WILL_ENTER_BACKGROUND);
  send(SDL_EVENT_DID_ENTER_FOREGROUND);
  check(!read().buttons && !read().thumb_rx, "Backgrounding should clear all controls");

  send(SDL_EVENT_FINGER_DOWN, 1, 1398, 569);
  check(lollipop::settings::SetFlagByName("lollipop_pc_settings", "true") && frame(),
        "Show the compact Options controls");
  check(!read().buttons, "Opening Options should release gameplay buttons");
  send(SDL_EVENT_FINGER_UP, 1);
  send(SDL_EVENT_FINGER_DOWN, 2, 128, 607);
  check(read().buttons == kPadDPadDown, "The Options D-pad should replace the left stick");
  check(lollipop::settings::SetFlagByName("lollipop_pc_settings", "false") && frame(),
        "Restore gameplay controls");
  check(!read().buttons && !read().thumb_ly, "Closing Options should release navigation");
  send(SDL_EVENT_FINGER_UP, 2);

  input.AcquireUIBlock();
  send(SDL_EVENT_FINGER_DOWN, 1, 1398, 569);
  check(!read().buttons && input.GetStateForUI(0).value().buttons == kPadA,
        "Menu input should be masked from gameplay");
  input.ReleaseUIBlock();
  check(!read().buttons, "Held A must stay consumed after the menu closes");
  send(SDL_EVENT_FINGER_UP, 1);
  check(!read().buttons, "A release must not create another press");
  send(SDL_EVENT_FINGER_DOWN, 1, 1398, 569);
  check(read().buttons == kPadA, "A fresh press must reach the game");

  SDL_VirtualJoystickDesc desc;
  SDL_INIT_INTERFACE(&desc);
  desc.type = SDL_JOYSTICK_TYPE_GAMEPAD;
  desc.naxes = SDL_GAMEPAD_AXIS_COUNT;
  desc.nbuttons = SDL_GAMEPAD_BUTTON_COUNT;
  desc.vendor_id = 0xa123;
  desc.product_id = 0xb456;
  const auto id = SDL_AttachVirtualJoystick(&desc);
  check(id && !frame() && !read().buttons, "Connecting a pad must hide and release touch controls");
  check(SDL_DetachVirtualJoystick(id) && frame(), "Unplugging a pad should restore touch controls");
  send(SDL_EVENT_FINGER_DOWN, 2, 1398, 569);
  controls.reset();
  check(!read().buttons, "Closing the overlay must release the input source");
} catch (const std::exception& error) {
  std::cerr << error.what() << '\n';
  return 1;
}
