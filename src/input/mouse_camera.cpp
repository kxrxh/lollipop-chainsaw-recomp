#include "mouse_camera.h"

#include <atomic>
#include <cmath>
#include <mutex>
#include <stdexcept>
#include <string_view>

#include "game/guest_memory.h"
#include "settings/runtime_settings.h"
#include <rex/hid/input_system.h>
#include <rex/kernel/title_runtime.h>
#include <rex/logging/log_category.h>
#include <rex/memory.h>
#include <rex/ppc/context.h>

namespace lollipop {
namespace {
std::atomic<PPCFunc*> original_let{};
std::atomic<uint32_t> pause_menu{};
std::mutex motion_mutex;
mouse_camera_motion sampled_motion;
std::atomic<bool> has_motion{false};

using guest_memory::named;
using guest_memory::read;
using guest_memory::valid;

uint32_t local_address(const uint8_t* memory, uint32_t frame, uint32_t script, uint32_t start) {
  // EX_Let, EX_LocalVariable, then the loaded eight-byte UProperty reference.
  if (memory[script + start] != 0x0F || memory[script + start + 1] != 0)
    return 0;
  const auto property = rex::memory::load_and_swap<uint64_t>(memory + script + start + 2);
  if (property > UINT32_MAX || !valid(uint32_t(property), 88))
    return 0;
  const auto offset = read(memory, uint32_t(property) + 84);
  const auto locals = read(memory, frame + 28);
  if (offset > 65536 || !valid(locals, offset + 4))
    return 0;
  return locals + offset;
}

void add_local(uint8_t* memory, uint32_t frame, uint32_t script, uint32_t start, double delta) {
  const auto address = local_address(memory, frame, script, start);
  if (!address || !delta)
    return;
  const auto value = rex::memory::load_and_swap<float>(memory + address);
  if (std::isfinite(value))
    rex::memory::store_and_swap<float>(memory + address, float(value + delta));
}

void add_property(uint8_t* memory, uint32_t object, uint32_t script, uint32_t reference,
                  double delta) {
  const auto property = rex::memory::load_and_swap<uint64_t>(memory + script + reference);
  if (property > UINT32_MAX || !valid(uint32_t(property), 88))
    return;
  const auto offset = read(memory, uint32_t(property) + 84);
  if (offset > 65536 || !valid(object, offset + 4))
    return;
  const auto value = rex::memory::load_and_swap<float>(memory + object + offset);
  if (std::isfinite(value))
    rex::memory::store_and_swap<float>(memory + object + offset,
                                       float(std::remainder(value + delta, 65536.0)));
}

void camera_let(PPCContext& context, uint8_t* memory) {
  const auto frame = context.r4.u32;
  original_let.load(std::memory_order_acquire)(context, memory);
  if (!has_motion.load(std::memory_order_acquire))
    return;
  auto* input = REX_INTERFACE(rex::hid::IInputSystem);
  if (input && input->GetPointerModeToApply() == rex::PointerMode::kLocked) {
    mouse_camera_motion motion;
    {
      std::lock_guard lock(motion_mutex);
      motion = sampled_motion;
    }
    apply_mouse_camera(memory, frame, motion);
  }
}
} // namespace

mouse_camera_motion take_mouse_camera_motion(rex::hid::IInputSystem& input) {
  const auto motion = input.TakeMotion();
  if (pause_menu.load())
    return {};
  const auto& settings = input.GetSettings();
  if (!settings.mnk_mode.Get() || !settings.mnk_mouse.Get() || !settings.mnk_mouse_direct.Get() ||
      input.GetPointerModeToApply() != rex::PointerMode::kLocked || !std::isfinite(motion.dx) ||
      !std::isfinite(motion.dy))
    return {};
  // At the default sensitivity, one count turns about 0.05 degrees (65536 units per turn).
  const double scale = settings.mnk_sensitivity.Get() * 0.5;
  return {motion.dx * scale, -motion.dy * scale};
}

void pause_mouse_camera(uint32_t menu_player) {
  pause_menu.store(menu_player);
  has_motion.store(false);
}

void resume_mouse_camera(uint32_t menu_player) {
  if (!menu_player || !pause_menu.compare_exchange_strong(menu_player, 0))
    return;
  // Drop movement received between the last paused tick and the menu closing.
  if (auto* input = REX_INTERFACE(rex::hid::IInputSystem))
    (void)input->TakeMotion();
}

void sample_mouse_camera() {
  auto* input = REX_INTERFACE(rex::hid::IInputSystem);
  const auto motion = input ? take_mouse_camera_motion(*input) : mouse_camera_motion{};
  {
    std::lock_guard lock(motion_mutex);
    sampled_motion = motion;
  }
  has_motion.store(motion.yaw || motion.pitch, std::memory_order_release);
}

void install_mouse_camera(rex::kernel::TitleRuntime& runtime) {
  if (original_let.load(std::memory_order_acquire))
    return;
  auto* memory = runtime.GetMembase().GetBase();
  // GNatives[EX_Let], initialized by the guest before its first movie advances.
  const auto address = read(memory, guest_address(0x832E7168, 0x832E71A8) + 0x0F * 4);
  const auto original = runtime.FindFunction(address);
  if (!original)
    return;
  const auto thunk = runtime.AllocateThunk(camera_let);
  if (!thunk)
    throw std::runtime_error("Could not install direct mouse camera input: " +
                             thunk.error().GetDescription());
  original_let.store(*original, std::memory_order_release);
  rex::memory::store_and_swap<uint32_t>(memory + guest_address(0x832E7168, 0x832E71A8) + 0x0F * 4,
                                        *thunk);
  REXLOG_INFO("Direct mouse camera input installed");
}

void apply_mouse_camera(uint8_t* memory, uint32_t frame, mouse_camera_motion motion) {
  if (pause_menu.load() || !valid(frame, 32) || !std::isfinite(motion.yaw) ||
      !std::isfinite(motion.pitch))
    return;
  const auto node = read(memory, frame + 16);
  if (!valid(node, 84))
    return;
  const auto size = read(memory, node + 80);
  if (size != 0x40D5 && size != 0x1298)
    return;
  const auto script = read(memory, node + 76);
  if (!valid(script, size))
    return;
  const auto offset = read(memory, frame + 24) - script;
  // These expression ends are shared by both supported discs' loaded AshGame bytecode.
  if (size == 0x40D5 && named(memory, node, "CalcCamera") &&
      named(memory, read(memory, node + 40), "ASH_CameraModeOverShoulder")) {
    if (offset == 0x1919)
      add_local(memory, frame, script, 0x1906, motion.yaw);
    if (offset == 0x2BB4)
      add_local(memory, frame, script, 0x2BA1, motion.pitch);
    if (offset == 0x2AA7 && motion.pitch) {
      // Cancel automatic pitch adjustment before its branch can skip manual input.
      const auto property = rex::memory::load_and_swap<uint64_t>(memory + script + 0x2AAD);
      if (property > UINT32_MAX || !valid(uint32_t(property), 120))
        return;
      const auto at = read(memory, uint32_t(property) + 84);
      const auto mask = read(memory, uint32_t(property) + 116);
      const auto camera = read(memory, frame + 20);
      if (at <= 65536 && mask && !(mask & (mask - 1)) && valid(camera, at + 4))
        rex::memory::store_and_swap<uint32_t>(memory + camera + at,
                                              read(memory, camera + at) & ~mask);
    }
  } else if (size == 0x1298 && named(memory, node, "SetAimDirection") &&
             named(memory, read(memory, node + 40), "ASH_JulietPawn")) {
    if (offset == 0x3F1 && (motion.yaw || motion.pitch)) {
      // Moving the mouse takes priority over the blaster's soft target magnetism.
      if (const auto target = local_address(memory, frame, script, 0x3D4))
        rex::memory::store_and_swap<uint32_t>(memory + target, 0);
    }
    if (offset == 0x215)
      add_local(memory, frame, script, 0x16C, motion.pitch);
    if (offset == 0xAC9)
      add_local(memory, frame, script, 0x9FE, motion.pitch * 1.2);
    if (offset == 0x1256 && motion.yaw) {
      // Rotate the persistent aim and camera together instead of the recentering head offset.
      const auto pawn = read(memory, frame + 20);
      const auto yaw = settings::Query<bool>("lollipop_camera_invert_x") ? -motion.yaw : motion.yaw;
      add_property(memory, pawn, script, 0x1277, yaw);
      add_property(memory, pawn, script, 0xD90, yaw);
    }
  }
}

void correct_mouse_aim_recenter(uint8_t* memory, uint32_t frame, PPCRegister& left,
                                PPCRegister& right) {
  if (!valid(frame, 32))
    return;
  const auto node = read(memory, frame + 16);
  if (!valid(node, 84) || read(memory, node + 80) != 0x1298)
    return;
  const auto offset = read(memory, frame + 24) - read(memory, node + 76);
  if (offset != 0x890 && offset != 0x91A && offset != 0xB2A && offset != 0xB6E &&
      offset != 0x11CB && offset != 0x121F)
    return;
  if (pause_menu.load())
    return;
  auto* input = REX_INTERFACE(rex::hid::IInputSystem);
  if (!input || !input->IsKeyboardActive() || !input->GetSettings().mnk_mode.Get() ||
      !input->GetSettings().mnk_mouse.Get() || !input->GetSettings().mnk_mouse_direct.Get() ||
      input->GetPointerModeToApply() != rex::PointerMode::kLocked ||
      !named(memory, node, "SetAimDirection") ||
      !named(memory, read(memory, node + 40), "ASH_JulietPawn"))
    return;
  left.f64 = 0;
  right.f64 = 1;
}
} // namespace lollipop
