#include "game/addresses.h"
#include "input/keyboard_controls.h"
#include "input/mouse_camera.h"
#include "input_fixture.h"
#include "settings/runtime_settings.h"
#include "settings_fixture.h"

#include <cmath>
#include <iostream>
#include <limits>
#include <rex/memory.h>
#include <rex/memory/virtual_memory.h>
#include <rex/ppc/context.h>
#include <stdexcept>
#include <string_view>

namespace {
void check(bool value, const char* message) {
  if (!value)
    throw std::runtime_error(message);
}
struct guest_memory {
  uint8_t* base = static_cast<uint8_t*>(
      rex::memory::AllocFixed(nullptr, 0xC0000000ull, rex::memory::AllocationType::kReserve,
                              rex::memory::PageAccess::kNoAccess));
  ~guest_memory() {
    if (base)
      rex::memory::DeallocFixed(base, 0xC0000000ull, rex::memory::DeallocationType::kRelease);
  }
};
} // namespace

int main() try {
  input_fixture app("lollipop-mouse-camera-test");
  lollipop::testing::settings_fixture fixture;
  fixture.add("readback_memexport", "true");
  fixture.add("readback_memexport_fast", "true");
  lollipop::configure_keyboard_controls();
  auto& input = app.GetInput();
  input.SetInputCaptured(true);
  rex::InputEvent focus{.type = rex::InputEvent::Type::kFocusGained};
  input.OnInputEvent(focus);
  check(bool(input.GetState(0)), "Poll the focused input device");
  auto move = [&](float dx, float dy) {
    rex::InputEvent event{.type = rex::InputEvent::Type::kMotion, .dx = dx, .dy = dy};
    input.OnInputEvent(event);
  };
  auto take = [&] { return lollipop::take_mouse_camera_motion(input); };
  move(1, -1);
  check(input.GetState(0)->state.thumb_rx == 0 && input.GetStateForUI(0)->thumb_ry == 0,
        "Direct mouse motion never enters the controller stick path");
  auto motion = take();
  check(motion.yaw == 9 && motion.pitch == 9, "One-count movement has no deadzone");
  motion = take();
  check(motion.yaw == 0 && motion.pitch == 0, "Consumed movement cannot be applied twice");
  check(bool(input.GetSettings().right_stick_deadzone.Set(0.99)), "Set maximum camera deadzone");
  move(1, 0);
  check(take().yaw == 9, "Controller deadzones never affect direct mouse motion");
  check(bool(input.GetSettings().right_stick_deadzone.Set(0.0)), "Restore the camera deadzone");
  for (int frames : {30, 60, 120}) {
    double total = 0;
    for (int frame = 0; frame < frames; ++frame) {
      move(1200.0f / frames, 0);
      total += take().yaw;
    }
    check(total == 10800, "Equal mouse distance produces equal rotation at every frame rate");
  }
  move(1200, 0);
  check(take().yaw == 10800, "A fast flick has no stick-speed cap");
  move(10, 0);
  input.AcquireUIBlock();
  move(20, 0);
  check(take().yaw == 0, "UI capture discards queued and incoming movement");
  input.ReleaseUIBlock();
  check(take().yaw == 0, "Closing a UI never replays old movement");
  constexpr uint32_t pause_menu = 0x40010000, options_menu = 0x40020000;
  lollipop::pause_mouse_camera(pause_menu);
  move(40, -30);
  motion = take();
  check(motion.yaw == 0 && motion.pitch == 0, "Native pause discards mouse motion with capture");
  lollipop::resume_mouse_camera(options_menu);
  move(20, 0);
  check(take().yaw == 0, "Closing Options leaves the parent pause menu in control");
  move(10, -5);
  lollipop::resume_mouse_camera(pause_menu);
  motion = take();
  check(motion.yaw == 0 && motion.pitch == 0, "Resume discards motion since the last paused tick");
  move(1, -1);
  motion = take();
  check(motion.yaw == 9 && motion.pitch == 9, "New movement works immediately after resume");
  move(10, 0);
  input.SetInputCaptured(false);
  input.SetInputCaptured(true);
  check(take().yaw == 0, "Releasing capture clears queued movement");
  move(10, 0);
  focus.type = rex::InputEvent::Type::kFocusLost;
  input.OnInputEvent(focus);
  focus.type = rex::InputEvent::Type::kFocusGained;
  input.OnInputEvent(focus);
  check(bool(input.GetState(0)), "Poll the focused input device");
  check(take().yaw == 0, "Focus changes clear queued movement");
  move(std::numeric_limits<float>::infinity(), 0);
  check(take().yaw == 0, "Nonfinite input never reaches camera arithmetic");
  lollipop::settings::SetFlagByName("mnk_mouse", "false");
  move(10, 0);
  check(take().yaw == 0, "Disabling mouse camera discards motion");
  lollipop::settings::SetFlagByName("mnk_mouse", "true");
  check(take().yaw == 0, "Re-enabling mouse camera does not replay motion");
  app.pad().set_connected(true);
  app.pad().state.thumb_rx = 24000;
  check(input.GetState(0)->state.thumb_rx == 24000, "Physical controller axes are unchanged");

  guest_memory memory;
  check(memory.base &&
            rex::memory::AllocFixed(memory.base + 0x10000, 0x20000,
                                    rex::memory::AllocationType::kCommit,
                                    rex::memory::PageAccess::kReadWrite) &&
            rex::memory::AllocFixed(memory.base + 0x83367000, 4096,
                                    rex::memory::AllocationType::kCommit,
                                    rex::memory::PageAccess::kReadWrite),
        "Allocate synthetic guest camera frames");
  const auto put = [&](uint32_t at, auto value) {
    rex::memory::store_and_swap(memory.base + at, value);
  };
  constexpr uint32_t frame = 0x10000, node = 0x11000, owner = 0x12000, locals = 0x13000;
  constexpr uint32_t camera = 0x14000, property = 0x15000, names = 0x16000, script = 0x20000;
  put(lollipop::guest_address(0x83367208, 0x833672C8), names);
  put(lollipop::guest_address(0x8336720C, 0x833672CC), 2u);
  put(frame + 16, node);
  put(frame + 20, camera);
  put(frame + 28, locals);
  put(node + 40, owner);
  put(node + 44, 0u);
  put(owner + 44, 1u);
  put(node + 76, script);
  put(property + 84, 32u);
  auto function = [&](std::string_view name, std::string_view parent, uint32_t size) {
    put(node + 80, size);
    for (unsigned i = 0; i < 2; ++i) {
      const auto entry = names + 256 + i * 256;
      put(names + i * 4, entry);
      put(entry, i);
      const auto text = i ? parent : name;
      for (size_t j = 0; j <= text.size(); ++j) {
        const auto ch = j == text.size() ? 0 : uint8_t(text[j]);
        if (i)
          put(entry + 8 + uint32_t(j * 2), uint16_t(ch));
        else
          memory.base[entry + 8 + j] = uint8_t(ch);
      }
    }
  };
  auto site = [&](uint32_t start, uint32_t end, float expected) {
    memory.base[script + start] = 0x0F;
    memory.base[script + start + 1] = 0;
    put(script + start + 2, uint64_t(property));
    put(frame + 24, script + end);
    put(locals + 32, 7.0f);
    lollipop::apply_mouse_camera(memory.base, frame, {10, 20});
    check(rex::memory::load_and_swap<float>(memory.base + locals + 32) == expected,
          "Mouse displacement is added after stick acceleration and before native camera limits");
  };
  function("CalcCamera", "ASH_CameraModeOverShoulder", 0x40D5);
  // The menu can open after the engine sampled motion but before CalcCamera runs.
  lollipop::pause_mouse_camera(pause_menu);
  site(0x1906, 0x1919, 7);
  site(0x2BA1, 0x2BB4, 7);
  lollipop::resume_mouse_camera(pause_menu);
  site(0x1906, 0x1919, 17);
  site(0x2BA1, 0x2BB4, 27);
  site(0x1906, 0x191A, 7);
  put(script + 0x2AAD, uint64_t(property));
  put(property + 84, 64u);
  put(property + 116, 8u);
  put(camera + 64, 15u);
  put(frame + 24, script + 0x2AA7);
  lollipop::apply_mouse_camera(memory.base, frame, {0, 20});
  check(rex::memory::load_and_swap<uint32_t>(memory.base + camera + 64) == 7,
        "Manual pitch cancels automatic adjustment without clearing other flags");
  put(property + 84, 32u);
  function("SetAimDirection", "ASH_JulietPawn", 0x1298);
  memory.base[script + 0x3D4] = 0x0F;
  memory.base[script + 0x3D5] = 0;
  put(script + 0x3D6, uint64_t(property));
  put(locals + 32, camera);
  put(frame + 24, script + 0x3F1);
  lollipop::apply_mouse_camera(memory.base, frame, {10, 0});
  check(rex::memory::load_and_swap<uint32_t>(memory.base + locals + 32) == 0,
        "Mouse movement takes priority over soft aim assistance");
  site(0x16C, 0x215, 27);
  site(0x9FE, 0xAC9, 31);
  site(0xC58, 0xD1C, 7);
  put(script + 0x1277, uint64_t(property));
  put(script + 0xD90, uint64_t(property + 128));
  put(property + 128 + 84, 64u);
  put(camera + 32, 3.0f);
  put(camera + 64, 5.0f);
  put(frame + 24, script + 0x1256);
  lollipop::apply_mouse_camera(memory.base, frame, {10, 0});
  check(rex::memory::load_and_swap<float>(memory.base + camera + 32) == 13 &&
            rex::memory::load_and_swap<float>(memory.base + camera + 64) == 15,
        "Mouse aiming turns the persistent aim and camera together");
  put(camera + 32, 65530.0f);
  put(camera + 64, 65530.0f);
  lollipop::apply_mouse_camera(memory.base, frame, {10, 0});
  check(rex::memory::load_and_swap<float>(memory.base + camera + 32) == 4 &&
            rex::memory::load_and_swap<float>(memory.base + camera + 64) == 4,
        "Aim yaw wraps without accumulating floating-point precision loss");
  check(lollipop::settings::SetFlagByName("lollipop_camera_invert_x", "true"), "Invert the camera");
  lollipop::apply_mouse_camera(memory.base, frame, {10, 0});
  check(rex::memory::load_and_swap<float>(memory.base + camera + 32) == -6 &&
            rex::memory::load_and_swap<float>(memory.base + camera + 64) == -6,
        "Direct blaster aim honors camera inversion");
  check(lollipop::settings::SetFlagByName("lollipop_camera_invert_x", "false"),
        "Restore inversion");
  input.NotifyKeyboardActivity();
  lollipop::pause_mouse_camera(pause_menu);
  site(0x16C, 0x215, 7);
  put(frame + 24, script + 0x890);
  PPCRegister paused_left{}, paused_right{};
  paused_left.f64 = 20;
  paused_right.f64 = 0.1;
  lollipop::correct_mouse_aim_recenter(memory.base, frame, paused_left, paused_right);
  check(paused_left.f64 == 20 && paused_right.f64 == 0.1, "Pause leaves native aim logic alone");
  lollipop::resume_mouse_camera(pause_menu);
  for (uint32_t offset : {0x890, 0x91A, 0xB2A, 0xB6E, 0x11CB, 0x121F}) {
    put(frame + 24, script + offset);
    PPCRegister left{}, right{};
    left.f64 = 20;
    right.f64 = 0.1;
    lollipop::correct_mouse_aim_recenter(memory.base, frame, left, right);
    check(left.f64 * right.f64 == 0, "Mouse aim does not recenter when movement stops");
    app.pad().state.thumb_rx = app.pad().state.thumb_rx == 24000 ? 20000 : 24000;
    check(bool(input.GetState(0)), "Poll the physical controller");
    left.f64 = 20;
    right.f64 = 0.1;
    lollipop::correct_mouse_aim_recenter(memory.base, frame, left, right);
    check(left.f64 == 20 && right.f64 == 0.1, "Controller aiming keeps native recentering");
    input.NotifyKeyboardActivity();
  }
  function("SetAimDirection", "OtherPawn", 0x1298);
  site(0x16C, 0x215, 7);
  function("OtherFunction", "ASH_JulietPawn", 0x1298);
  site(0x16C, 0x215, 7);
  std::cout << "Direct mouse camera regression checks passed\n";
} catch (const std::exception& error) {
  std::cerr << error.what() << '\n';
  return 1;
}
