#pragma once

#include <cstdint>

namespace rex::ppc {
union Register;
}

namespace rex::hid {
class IInputSystem;
}
namespace rex::kernel {
class TitleRuntime;
}

namespace lollipop {
struct mouse_camera_motion {
  double yaw = 0;
  double pitch = 0;
};

mouse_camera_motion take_mouse_camera_motion(rex::hid::IInputSystem& input);
void pause_mouse_camera(uint32_t menu_player);
void resume_mouse_camera(uint32_t menu_player);
void sample_mouse_camera();
void install_mouse_camera(rex::kernel::TitleRuntime& runtime);
void apply_mouse_camera(uint8_t* memory, uint32_t frame, mouse_camera_motion motion);
void correct_mouse_aim_recenter(uint8_t* memory, uint32_t frame, rex::ppc::Register& left,
                                rex::ppc::Register& right);
} // namespace lollipop
