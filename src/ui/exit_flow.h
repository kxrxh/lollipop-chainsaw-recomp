#pragma once
#include <cstdint>
#include <functional>

struct ImGuiIO;
namespace rex::hid {
class IInputSystem;
}

namespace lollipop {
void request_main_menu_exit();

class exit_flow {
public:
  exit_flow(rex::hid::IInputSystem& input, std::function<void()> quit);
  ~exit_flow();
  exit_flow(const exit_flow&) = delete;
  exit_flow& operator=(const exit_flow&) = delete;
  bool update(ImGuiIO& io);

private:
  rex::hid::IInputSystem& input_;
  std::function<void()> quit_;
  uint16_t previous_buttons_ = 0;
  bool pending_ = false;
  bool finishing_ = false;
};
} // namespace lollipop
