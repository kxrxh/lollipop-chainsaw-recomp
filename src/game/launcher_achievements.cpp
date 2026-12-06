#include "game/launcher_achievements.h"

#include <rex/title.h>
#include <rl_achievements.h>

namespace lollipop {
launcher_achievements::~launcher_achievements() { stop(); }

void launcher_achievements::start(std::span<const rex::Achievement> catalog, bool testing) {
  stop();
  for (const auto& achievement : catalog)
    rl_ach_native_define(achievement.id, achievement.label.c_str(), achievement.description.c_str(),
                         achievement.gamerscore);
  started_ = true;
  if (!rl_ach_init("x360", nullptr, nullptr))
    return;
  if (testing)
    rl_ach_casual("debug");
  for (const auto& achievement : catalog) {
    if (achievement.unlocked) {
      reported_.insert(achievement.id);
      rl_ach_native_earlier(achievement.id);
    }
  }
  // shortcut: report the initial load; add per-load events when ReXGlue exposes them.
  rl_ach_save_loaded();
}

void launcher_achievements::unlock(uint32_t id) {
  // Runtime notifications run on guest threads; keep pipe IO on the host thread.
  std::lock_guard lock(mutex_);
  pending_.push_back(id);
}

void launcher_achievements::update(bool cheats) {
  if (!started_)
    return;
  if (cheats && !casual_) {
    casual_ = true;
    rl_ach_casual("cheats");
  }
  std::vector<uint32_t> pending;
  {
    std::lock_guard lock(mutex_);
    pending.swap(pending_);
  }
  for (const auto id : pending) {
    if (reported_.insert(id).second)
      rl_ach_native(id);
  }
  rl_ach_frame();
}

void launcher_achievements::stop() {
  if (!started_)
    return;
  update(false);
  rl_ach_shutdown();
  started_ = false;
  casual_ = false;
  reported_.clear();
}

bool launcher_achievements::quiet_toasts() const {
  return started_ && rl_ach_connected() && rl_ach_quiet_toasts();
}
} // namespace lollipop
