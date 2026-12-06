#pragma once

#include <cstdint>
#include <mutex>
#include <span>
#include <unordered_set>
#include <vector>

namespace rex {
struct Achievement;
}

namespace lollipop {
class launcher_achievements {
public:
  ~launcher_achievements();
  void start(std::span<const rex::Achievement> catalog, bool testing);
  void unlock(uint32_t id);
  void update(bool cheats);
  bool quiet_toasts() const;
  void stop();

private:
  bool started_ = false;
  bool casual_ = false;
  std::mutex mutex_;
  std::vector<uint32_t> pending_;
  std::unordered_set<uint32_t> reported_;
};
} // namespace lollipop
