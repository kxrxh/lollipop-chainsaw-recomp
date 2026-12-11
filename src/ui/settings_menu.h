#pragma once

#include <cstdint>
#include <filesystem>
#include <functional>
#include <memory>
#include <string>

namespace rex::hid {
class IInputSystem;
}
namespace rex::ui {
class IDialog;
}

namespace lollipop {

std::unique_ptr<rex::ui::IDialog> make_settings_menu(rex::hid::IInputSystem& input,
                                                     const std::filesystem::path& config,
                                                     std::string driver,
                                                     std::function<void()> quit);

} // namespace lollipop
