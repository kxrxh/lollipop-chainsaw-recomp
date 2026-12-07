#include "live_prompts.h"
#include "game/game_bridge.h"
#include "game/game_menus.h"
#include "settings/runtime_settings.h"
#include <rex/kernel/function_dispatcher.h>

#include <algorithm>
#include <atomic>
#include <mutex>
#include <string_view>
#include <unordered_map>

#include <rex/hid/input_system.h>
#include <rex/kernel/heap.h>
#include <rex/kernel/title_runtime.h>
#include <rex/logging/log_category.h>

namespace {
std::atomic<rex::kernel::TitleRuntime*> prompt_runtime{nullptr};
PPCFunc* advance_original = nullptr;
uint32_t advance_address = 0;
struct movie_state {
  uint32_t player;
  unsigned frames = 0;
  bool title = false;
};
std::unordered_map<uint32_t, movie_state> movies;
std::recursive_mutex movie_mutex;

void advance_movie(PPCContext& ctx, uint8_t* base) {
  const uint32_t view = ctx.r3.u32;
  PPCFunc* original;
  {
    std::lock_guard lock(movie_mutex);
    original = advance_original;
  }
  original(ctx, base);
  auto* runtime = prompt_runtime.load();
  if (!runtime) return;
  // Native settings can wait on guest threads that also need the runtime lock.
  lollipop::update_game_ui(*runtime, ctx);
  if (!lollipop::settings::Query<bool>("mnk_mode"))
    return;
  // Advance can unload its own movie; check ownership again before touching it.
  movie_state movie;
  {
    std::lock_guard lock(movie_mutex);
    auto found = movies.find(view);
    if (found == movies.end()) return;
    movie = found->second;
    ++found->second.frames;
  }
  if (!movie.title && movie.frames >= 4 && movie.frames % 60 != 0) return;
  const auto memory = runtime->GetMembase();
  auto read = [&](uint32_t address) {
    return rex::memory::load_and_swap<uint32_t>(memory.TranslateVirtual(address));
  };
  const auto native_movie = read(movie.player + 60);
  if (native_movie < 65536 || (native_movie & 3) ||
      read(native_movie + 92) != movie.player ||
      read(native_movie + 52) != view)
    return;
  auto* dispatcher = &runtime->GetFunctionDispatcher();
  const auto vtable = read(movie.player);
  const auto getter = read(vtable + 328), setter = read(vtable + 348);
  if (!dispatcher->GetFunction(getter) || !dispatcher->GetFunction(setter))
    return;

  lollipop::game_bridge guest(*runtime, ctx);
  constexpr auto path = "_root.GameStart.txstart.txt.str.text";
  const auto value = guest.movie_string(movie.player, path);
  if (!value.empty()) {
    auto* input = REX_INTERFACE(rex::hid::IInputSystem);
    const auto wanted = input->IsKeyboardActive() ? "$AshGame.StartTitle.TITLE_START"
                                                  : "$AshGame.StartTitle.TITLE_START_GAMEPAD";
    if (!std::ranges::equal(value, std::string_view(wanted)))
      guest.movie_text(movie.player, path, wanted);
    std::lock_guard lock(movie_mutex);
    auto current = movies.find(view);
    if (current != movies.end() && current->second.player == movie.player) {
      if (!current->second.title)
        REXLOG_INFO("Found live title prompt on movie {:08X}", view);
      current->second.title = true;
    }
  }
}
}  // namespace

namespace lollipop {

void install_live_prompt_updates(rex::kernel::TitleRuntime& runtime) {
  std::lock_guard lock(movie_mutex);
  movies.clear();
  advance_original = nullptr;
  advance_address = 0;
  prompt_runtime.store(&runtime);
}

void stop_live_prompt_updates() { prompt_runtime.store(nullptr); }

}  // namespace lollipop

void lollipop_watch_movie(PPCRegister& player, PPCRegister& path) {
  lollipop::game_movie_loaded(player.u32, path.u32);
  auto* runtime = prompt_runtime.load();
  if (!runtime) return;
  const auto memory = runtime->GetMembase();
  auto read = [&](uint32_t address) {
    return rex::memory::load_and_swap<uint32_t>(memory.TranslateVirtual(address));
  };
  const auto native_movie = read(player.u32 + 60);
  if (!native_movie) return;
  const auto view = read(native_movie + 52);
  if (!view) return;
  const auto function = read(read(view) + 148);
  auto* dispatcher = &runtime->GetFunctionDispatcher();
  std::lock_guard lock(movie_mutex);
  if (!advance_original) {
    auto* original = dispatcher->GetFunction(function);
    if (!original || !dispatcher->SetFunction(function, advance_movie))
      return;
    advance_original = original;
    advance_address = function;
    REXLOG_INFO("Watching live GFx advance {:08X}", function);
  }
  if (function == advance_address) movies[view] = {player.u32};
}

void lollipop_unwatch_movie(PPCRegister& player, PPCRegister& unload) {
  if (unload.u32) lollipop::game_movie_unloaded(player.u32);
  if (!unload.u32 || !prompt_runtime.load()) return;
  std::lock_guard lock(movie_mutex);
  std::erase_if(movies, [&](const auto& movie) {
    return movie.second.player == player.u32;
  });
}
