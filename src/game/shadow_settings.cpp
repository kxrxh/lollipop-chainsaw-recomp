#include "shadow_settings.h"
#include "game/addresses.h"

#include "settings/runtime_settings.h"
#include <algorithm>
#include <atomic>
#include <bit>
#include <cmath>
#include <rex/kernel/function_dispatcher.h>
#include <rex/kernel/heap.h>
#include <rex/kernel/thread_state.h>
#include <rex/kernel/title_runtime.h>
#include <rex/logging/log_category.h>

namespace lollipop {
namespace {
// GSystemSettings fields and the render-thread settings copy in the supported executable.
constexpr uint32_t system_settings = guest_address(0x833692D0, 0x83369390);
constexpr uint32_t screen_percentage = system_settings + 936;
constexpr uint32_t upscale_screen_percentage = system_settings + 940;
constexpr uint32_t editor_mode = system_settings + 1152;
constexpr uint32_t max_shadow_resolution = lollipop::guest_address(0x833696A8, 0x83369768);
constexpr uint32_t shadow_texels_per_pixel = lollipop::guest_address(0x833696B0, 0x83369770);
constexpr uint32_t render_max_shadow_resolution = lollipop::guest_address(0x83369740, 0x83369800);
constexpr uint32_t shadow_target_size = 1024;
int32_t original_resolution = 0;
float original_density = 0;
std::atomic<uint32_t> light_resolution_limit{0};
} // namespace

void initialize_screen_percentage(uint8_t* memory) {
  const auto wanted = settings::Query<int32_t>("lollipop.screen_percentage");
  if (wanted < 25 || wanted >= 100)
    return;

  // The scene and final composite read these fields directly from GSystemSettings.
  // Keep the display mode intact so Scaleform still draws at the original resolution.
  const auto original = rex::memory::load_and_swap<float>(memory + screen_percentage);
  const auto upscale = rex::memory::load_and_swap<uint32_t>(memory + upscale_screen_percentage);
  if (!std::isfinite(original) || original <= 0 || original > 100 || upscale > 1 ||
      rex::memory::load_and_swap<uint32_t>(memory + editor_mode) != 0) {
    REXLOG_WARN("Skipping scene scaling because the native display settings are invalid");
    return;
  }
  rex::memory::store_and_swap<uint32_t>(memory + upscale_screen_percentage, 1);
  rex::memory::store_and_swap<float>(memory + screen_percentage, static_cast<float>(wanted));
  REXLOG_INFO("Scene rendering set to {}% with native upscaling", wanted);
}

bool update_shadow_settings(uint8_t* memory) {
  if (!original_resolution)
    return false;
  static const auto* shadow_resolution = static_cast<rex::Setting<int32_t>*>(
      lollipop::settings::GetFlagInfo("lollipop_shadow_resolution"));
  const auto wanted = shadow_resolution->Get();
  const auto resolution = wanted > original_resolution ? wanted : original_resolution;
  light_resolution_limit.store(uint32_t(resolution), std::memory_order_relaxed);
  // Always derive density from the native baseline, including when restoring Original.
  const auto texels_per_pixel =
      std::bit_cast<uint32_t>(original_density * (float(resolution) / float(original_resolution)));
  bool changed = false;
  for (const auto address : {max_shadow_resolution, shadow_texels_per_pixel}) {
    // Projection shaders and allocation both read the native maximum as the texture size.
    const auto value = address == shadow_texels_per_pixel ? texels_per_pixel : shadow_target_size;
    if (rex::memory::load_and_swap<uint32_t>(memory + address) != value) {
      rex::memory::store_and_swap<uint32_t>(memory + address, value);
      changed = true;
    }
  }
  if (changed)
    REXLOG_INFO("Character shadow resolution applied: {}, {} texels per pixel", resolution,
                std::bit_cast<float>(texels_per_pixel));
  return changed || rex::memory::load_and_swap<uint32_t>(memory + render_max_shadow_resolution) !=
                        shadow_target_size;
}

void initialize_shadow_settings(uint8_t* memory) {
  original_resolution = 0;
  light_resolution_limit.store(0, std::memory_order_relaxed);
  const auto original = rex::memory::load_and_swap<int32_t>(memory + max_shadow_resolution);
  const auto density = rex::memory::load_and_swap<float>(memory + shadow_texels_per_pixel);
  if (original <= 0 || original > 1024 || !std::isfinite(density) || density <= 0)
    return;
  original_resolution = original;
  original_density = density;
  update_shadow_settings(memory);
  rex::memory::store_and_swap<int32_t>(
      memory + render_max_shadow_resolution,
      rex::memory::load_and_swap<int32_t>(memory + max_shadow_resolution));
}

} // namespace lollipop

void lollipop_initialize_shadows() {
  auto* memory = rex::kernel::ThreadState::Get()->GetAddressSpace()->GetVirtualMembase();
  lollipop::initialize_screen_percentage(memory);
  lollipop::initialize_shadow_settings(memory);
}

void lollipop_update_shadows() {
  auto* thread = rex::kernel::ThreadState::Get();
  if (!lollipop::update_shadow_settings(thread->GetAddressSpace()->GetVirtualMembase()))
    return;
  // FSystemSettings queues its snapshot to the render thread; never write that copy mid-frame.
  uint64_t args[] = {0};
  rex::kernel::GetCurrent().GetFunctionDispatcher().ExecuteTrap(
      thread, lollipop::guest_address(0x823CD8C8, 0x823CEF48), args, 1);
}

void lollipop_shadow_light_limit(PPCRegister& light) {
  if (const auto limit = lollipop::light_resolution_limit.load(std::memory_order_relaxed))
    light.u64 = std::min(light.u32, limit);
}
