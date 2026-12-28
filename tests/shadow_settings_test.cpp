#include "game/addresses.h"
#include "game/shadow_settings.h"

#include "settings/runtime_settings.h"
#include <cmath>
#include <iostream>
#include <limits>
#include <rex/memory.h>
#include <rex/memory/virtual_memory.h>
#include <stdexcept>
#include <string>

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
  guest_memory memory;
  check(memory.base && rex::memory::AllocFixed(memory.base + 0x83369000, 4096,
                                               rex::memory::AllocationType::kCommit,
                                               rex::memory::PageAccess::kReadWrite),
        "Can allocate shadow settings guest page");
  auto put = [&](uint32_t address, auto value) {
    rex::memory::store_and_swap(memory.base + address, value);
  };
  auto read = [&](uint32_t address) {
    return rex::memory::load_and_swap<uint32_t>(memory.base + address);
  };

  constexpr auto scene_flag = "lollipop.screen_percentage";
  constexpr auto percentage = lollipop::guest_address(0x83369678, 0x83369738);
  constexpr auto upscale = lollipop::guest_address(0x8336967C, 0x8336973C);
  constexpr auto editor = lollipop::guest_address(0x83369750, 0x83369810);
  auto scene_scale = [&] { return rex::memory::load_and_swap<float>(memory.base + percentage); };
  put(percentage, 75.0f);
  put(upscale, 0u);
  put(editor, 0u);
  put(upscale + 4, 1280u);
  put(upscale + 8, 720u);
  lollipop::initialize_screen_percentage(memory.base);
  check(scene_scale() == 75.0f && read(upscale) == 0, "Default preserves native scene settings");
  for (const auto* bad : {"24", "101", "50.5", "invalid"})
    check(!lollipop::settings::SetFlagFromCommandLine(scene_flag, bad),
          "Reject invalid scene percentages");
  for (const auto* wanted : {"25", "50", "99"}) {
    check(lollipop::settings::SetFlagFromCommandLine(scene_flag, wanted),
          "Accept scene percentage at launch");
    lollipop::initialize_screen_percentage(memory.base);
    check(scene_scale() == std::stof(wanted) && read(upscale) == 1 && read(upscale + 4) == 1280 &&
              read(upscale + 8) == 720,
          "Scale only the scene and enable native upscaling before the HUD");
  }
  put(upscale, 0u);
  for (const auto invalid : {0.0f, -1.0f, 101.0f, std::numeric_limits<float>::quiet_NaN()}) {
    put(percentage, invalid);
    const auto original = read(percentage);
    lollipop::initialize_screen_percentage(memory.base);
    check(read(percentage) == original && read(upscale) == 0,
          "Invalid native scene scale leaves both fields untouched");
  }
  put(percentage, 100.0f);
  put(upscale, 2u);
  lollipop::initialize_screen_percentage(memory.base);
  check(scene_scale() == 100.0f && read(upscale) == 2, "Reject unknown native upscaling values");
  put(upscale, 0u);
  put(editor, 1u);
  lollipop::initialize_screen_percentage(memory.base);
  check(scene_scale() == 100.0f && read(upscale) == 0, "Respect the native editor guard");

  constexpr auto game_size = lollipop::guest_address(0x833696A8, 0x83369768);
  constexpr auto render_size = lollipop::guest_address(0x83369740, 0x83369800);
  constexpr auto density = lollipop::guest_address(0x833696B0, 0x83369770);
  auto reset = [&] {
    put(game_size, 128u);
    put(render_size, 128u);
    put(density, 1.27324f);
  };
  auto light_limit = [](uint32_t maximum) {
    PPCRegister light{};
    light.u64 = maximum;
    lollipop_shadow_light_limit(light);
    return light.u32;
  };
  auto check_quality = [&](uint32_t expected) {
    check(read(game_size) == 1024 && light_limit(1024) == expected && light_limit(64) == 64 &&
              std::abs(rex::memory::load_and_swap<float>(memory.base + density) -
                       1.27324f * float(expected) / 128.0f) < 0.0001f,
          "The target stays allocated and density scales from the original resolution");
  };
  constexpr auto flag = "lollipop_shadow_resolution";
  const auto* setting = lollipop::settings::GetFlagInfo(flag);
  check(setting && setting->GetConstraints().mode == rex::SettingMode::kNormal,
        "Shadow resolution changes must not require a restart");
  for (const auto* bad : {"-1", "128", "300", "2048", "512.0", "invalid"})
    check(!lollipop::settings::SetFlagByName(flag, bad), "Reject unsupported launch values");

  reset();
  lollipop::initialize_shadow_settings(memory.base);
  check(read(render_size) == 1024, "Initialize the render target before allocation");
  check_quality(128);

  // Switch directly between live settings, then restore the native baseline.
  for (const auto wanted : {1024u, 256u, 512u, 0u}) {
    check(lollipop::settings::SetFlagByName(flag, std::to_string(wanted)),
          "Accept shadow resolution");
    check(lollipop::update_shadow_settings(memory.base), "Changed quality queues a render update");
    check_quality(wanted ? wanted : 128);
    check(!lollipop::update_shadow_settings(memory.base),
          "Unchanged quality needs no render command");
  }
  put(render_size, 1u);
  check(lollipop::update_shadow_settings(memory.base) && read(render_size) == 1,
        "A stale render copy requests a native update without a game-thread write");

  check(lollipop::settings::SetFlagByName(flag, "1024"), "Set startup override");
  reset();
  lollipop::initialize_shadow_settings(memory.base);
  check(read(render_size) == 1024, "Startup overrides initialize the render copy");
  check_quality(1024);
  reset();
  check(lollipop::update_shadow_settings(memory.base) && read(render_size) == 128,
        "After a native reload the game thread leaves the render copy untouched");
  check_quality(1024);
  for (const auto invalid_density : {0.0f, -1.0f, std::numeric_limits<float>::infinity(),
                                     std::numeric_limits<float>::quiet_NaN()}) {
    reset();
    put(density, invalid_density);
    lollipop::initialize_shadow_settings(memory.base);
    lollipop::update_shadow_settings(memory.base);
    check(read(game_size) == 128 && light_limit(2048) == 2048,
          "Invalid native density cannot produce a shadow override");
  }
  reset();
  put(game_size, 0u);
  lollipop::initialize_shadow_settings(memory.base);
  lollipop::update_shadow_settings(memory.base);
  check(read(game_size) == 0, "Uninitialized native settings are left alone");
} catch (const std::exception& error) {
  std::cerr << error.what() << '\n';
  return 1;
}
