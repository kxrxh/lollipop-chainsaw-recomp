#pragma once

#include <cstdint>
#include <functional>
#include <memory>
#include <mutex>
#include <string>

namespace rex::gpu {
class IGraphicsSystem;
}

namespace rex::ui {
class IDialog;
} // namespace rex::ui

namespace lollipop {
struct shader_loading_state {
  std::mutex mutex;
  std::string stage = "Checking shader inventory";
  uint32_t completed = 0, total = 0, failed = 0;
};
std::unique_ptr<rex::ui::IDialog> make_shader_loading(std::shared_ptr<shader_loading_state> state,
                                                      std::function<void()> close);
std::unique_ptr<rex::ui::IDialog> make_game_loading(rex::gpu::IGraphicsSystem& gpu);
} // namespace lollipop
