#pragma once

#include <memory>

namespace rex::hid {
class IInputSystem;
}
namespace rex::ui {
class IDialog;
}

namespace lollipop {
// Uses the same synthetic pad slot as the test bridge. Install only one at a time.
std::unique_ptr<rex::ui::IDialog> make_touch_controls(rex::hid::IInputSystem& input);
} // namespace lollipop
