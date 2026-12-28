#include "input/touch_controls.h"
#include "settings/runtime_settings.h"

#include <SDL3/SDL.h>
#include <algorithm>
#include <array>
#include <atomic>
#include <cmath>
#include <cstdint>
#include <imgui.h>
#include <mutex>
#include <rex/hid/input_system.h>
#include <rex/ui/ui_system.h>
#include <span>
#include <stdexcept>

namespace lollipop {
namespace {
using namespace rex::hid;

// Button codes use the guest bits. The other controls drive axes or the D-pad.
enum : unsigned { left_stick = 0x10000, right_stick, dpad, left_trigger, right_trigger };
struct control {
  unsigned code;
  float x, bottom;
  float radius;
  const char* label = nullptr;
  float half_width = 0;

  ImVec2 center(ImVec2 size) const {
    float origin = x < 0 ? size.x : 0;
    if (code == kPadBack || code == kPadStart)
      origin = size.x / 2;
    return {origin + x, size.y - bottom};
  }
};

// Units on a 720-high landscape display. Anchor each side independently on wider screens.
constexpr control layout[] = {
    {left_stick, 158, 173, 102},
    {right_stick, -358, 122, 88},
    {dpad, 361, 133, 87},
    {kPadLeftThumb, 285, 299, 34, "LS"},
    {kPadRightThumb, -367, 279, 34, "RS"},
    {kPadA, -162, 151, 46, "A"},
    {kPadB, -72, 241, 46, "B"},
    {kPadX, -252, 241, 46, "X"},
    {kPadY, -162, 331, 46, "Y"},
    {left_trigger, 88, 445, 34, "LT", 52},
    {kPadLeftShoulder, 204, 445, 34, "LB", 52},
    {right_trigger, -88, 445, 34, "RT", 52},
    {kPadRightShoulder, -204, 445, 34, "RB", 52},
    {kPadBack, -64, 62, 31, "BACK", 56},
    {kPadStart, 64, 62, 31, "START", 56},
};

// Leave the help line and Apply / Default / Back unobstructed.
constexpr control options_layout[] = {
    {dpad, 128, 173, 87},
    {kPadA, -162, 151, 46, "A"},
    {kPadB, -72, 241, 46, "B"},
};
static_assert(std::size(options_layout) <= std::size(layout));

struct contact {
  SDL_TouchID device = 0;
  SDL_FingerID finger = 0;
  bool pending = false;
  float x = 0, y = 0;
};
using contacts = std::array<contact, std::size(layout)>;

void draw_control(const control& button, const contact& point, ImVec2 size, float scale) {
  auto& draw = *ImGui::GetForegroundDrawList();
  const auto center = button.center(size);
  const ImVec2 pos{center.x * scale, center.y * scale};
  const float r = button.radius * scale;
  constexpr auto paper = IM_COL32(255, 246, 232, 210);
  constexpr auto pink = IM_COL32(255, 65, 142, 223);
  const auto edge = point.finger ? pink : IM_COL32(255, 246, 232, 145);
  const auto fill = point.finger ? IM_COL32(112, 14, 64, 172) : IM_COL32(20, 10, 25, 92);
  if (button.half_width) {
    const float w = button.half_width * scale;
    const ImVec2 a{pos.x - w, pos.y - r}, b{pos.x + w, pos.y + r};
    draw.AddRectFilled(a, b, fill, r);
    draw.AddRect(a, b, edge, r, 0, 2 * scale);
  } else {
    draw.AddCircleFilled(pos, r, fill);
    draw.AddCircle(pos, r, edge, 0, 2 * scale);
  }
  if (button.label) {
    auto* font = ImGui::GetFont();
    const float height = (button.radius > 40 ? 36 : 22) * scale;
    const auto text = font->CalcTextSizeA(height, 200 * scale, 0, button.label);
    draw.AddText(font, height, {pos.x - text.x / 2, pos.y - text.y / 2}, paper, button.label);
  } else if (button.code == dpad) {
    for (auto [x, y] : {ImVec2{0, 1}, ImVec2{0, -1}, ImVec2{1, 0}, ImVec2{-1, 0}}) {
      auto vertex = [&](float u, float v) {
        return ImVec2{pos.x + r * (x * u - y * v), pos.y + r * (y * u + x * v)};
      };
      draw.AddTriangleFilled(vertex(.84f, 0), vertex(.47f, .22f), vertex(.47f, -.22f),
                             point.finger && point.x * x + point.y * y > .5f ? pink : paper);
    }
  } else {
    const auto x = point.finger ? point.x : 0;
    const auto y = point.finger ? point.y : 0;
    draw.AddCircleFilled({pos.x + .6f * r * x, pos.y + .6f * r * y}, .39f * r, edge);
  }
}

class touch_controls final : public rex::ui::DialogBase {
public:
  explicit touch_controls(IInputSystem& input) : input_(input) {
    if (!SDL_AddEventWatch(watch, this))
      throw std::runtime_error(SDL_GetError());
    input_.SetTestInput([this](bool& keyboard) {
      keyboard = false;
      return read();
    });
  }

  ~touch_controls() override {
    SDL_RemoveEventWatch(watch, this);
    input_.SetTestInput({});
    if (suppress_mouse_)
      SDL_ResetHint(SDL_HINT_TOUCH_MOUSE_EVENTS);
  }

  bool NeedsContinuousPaint() const override { return false; }

  bool Draw(ImGuiIO& io) override {
    const float scale = std::min(io.DisplaySize.x / 1152, io.DisplaySize.y / 720);
    // Never call SDL or ReXGlue under the lock shared by their callbacks.
    if (gamepads_changed_.exchange(false))
      has_gamepad_ = SDL_HasGamepad();
    const auto* ui = REX_UI();
    const bool visible = scale > 0 && !has_gamepad_ && !(ui && ui->IsExclusiveInputActive());
    // Do not also click a menu row behind a button. Leave SDL's normal touch behavior in
    // place for SDK prompts and when a real controller hides this overlay.
    if (visible && !suppress_mouse_ && !SDL_GetHint(SDL_HINT_TOUCH_MOUSE_EVENTS))
      suppress_mouse_ = SDL_SetHint(SDL_HINT_TOUCH_MOUSE_EVENTS, "0");
    if (!visible && suppress_mouse_) {
      SDL_ResetHint(SDL_HINT_TOUCH_MOUSE_EVENTS);
      suppress_mouse_ = false;
    }
    const ImVec2 size =
        visible ? ImVec2{io.DisplaySize.x / scale, io.DisplaySize.y / scale} : ImVec2{};
    const std::span<const control> buttons = settings::Query<bool>("lollipop_pc_settings")
                                                 ? std::span<const control>(options_layout)
                                                 : std::span<const control>(layout);
    contacts snapshot;
    {
      std::lock_guard lock(mutex_);
      if (size_.x != size.x || size_.y != size.y || buttons_.data() != buttons.data()) {
        size_ = size;
        buttons_ = buttons;
        points_ = {};
      }
      if (!visible)
        return true;
      snapshot = points_;
    }
    for (size_t i = 0; i < buttons.size(); ++i)
      draw_control(buttons[i], snapshot[i], size, scale);
    return true;
  }

private:
  static bool SDLCALL watch(void* self, SDL_Event* event) {
    auto& pad = *static_cast<touch_controls*>(self);
    switch (event->type) {
    case SDL_EVENT_GAMEPAD_ADDED:
    case SDL_EVENT_GAMEPAD_REMOVED:
      pad.gamepads_changed_ = true;
      break;
    case SDL_EVENT_FINGER_DOWN:
    case SDL_EVENT_FINGER_MOTION:
    case SDL_EVENT_FINGER_UP:
    case SDL_EVENT_FINGER_CANCELED:
      if (event->tfinger.touchID != SDL_MOUSE_TOUCHID)
        pad.touch(event->tfinger);
      break;
    case SDL_EVENT_WINDOW_FOCUS_LOST:
    case SDL_EVENT_WILL_ENTER_BACKGROUND:
    case SDL_EVENT_WINDOW_FOCUS_GAINED:
    case SDL_EVENT_DID_ENTER_FOREGROUND: {
      std::lock_guard lock(pad.mutex_);
      pad.focused_ = event->type == SDL_EVENT_WINDOW_FOCUS_GAINED ||
                     event->type == SDL_EVENT_DID_ENTER_FOREGROUND;
      pad.points_ = {};
      break;
    }
    }
    return true;
  }

  void touch(const SDL_TouchFingerEvent& event) {
    std::lock_guard lock(mutex_);
    if (!focused_ || !size_.x)
      return;
    for (size_t i = 0; i < buttons_.size(); ++i) {
      const auto& button = buttons_[i];
      auto& point = points_[i];
      if (event.type != SDL_EVENT_FINGER_DOWN &&
          (point.finger != event.fingerID || point.device != event.touchID))
        continue;
      const auto center = button.center(size_);
      const float dx = event.x * size_.x - center.x, dy = event.y * size_.y - center.y;
      const auto distance = std::hypot(dx, dy);
      if (event.type == SDL_EVENT_FINGER_DOWN) {
        const bool inside = button.half_width
                                ? std::abs(dx) <= button.half_width && std::abs(dy) <= button.radius
                                : distance <= button.radius;
        if (!inside || point.finger)
          continue;
        point = {event.touchID, event.fingerID, true};
      } else if (event.type == SDL_EVENT_FINGER_CANCELED) {
        point = {};
        return;
      } else if (event.type == SDL_EVENT_FINGER_UP) {
        point.finger = 0;
        return;
      }
      // Capture until release, even if a thumb drags past the rim or over another button.
      const float magnitude = distance / button.radius;
      const float amount = button.code == dpad ? float(magnitude > .2f)
                                               : std::clamp((magnitude - .1f) / .6f, 0.f, 1.f);
      point.x = amount ? dx / distance * amount : 0;
      point.y = amount ? dy / distance * amount : 0;
      return;
    }
  }

  PadState read() {
    std::lock_guard lock(mutex_);
    PadState pad;
    for (size_t i = 0; i < buttons_.size(); ++i) {
      auto& point = points_[i];
      if (!point.finger && !point.pending)
        continue;
      // A quick tap can begin and end between two guest polls.
      point.pending = false;
      switch (buttons_[i].code) {
      case left_stick:
        pad.thumb_lx = int16_t(point.x * 32767);
        pad.thumb_ly = int16_t(-point.y * 32767);
        break;
      case right_stick:
        pad.thumb_rx = int16_t(point.x * 32767);
        pad.thumb_ry = int16_t(-point.y * 32767);
        break;
      case dpad:
        if (point.x > .5f)
          pad.buttons |= kPadDPadRight;
        if (point.x < -.5f)
          pad.buttons |= kPadDPadLeft;
        if (point.y > .5f)
          pad.buttons |= kPadDPadDown;
        if (point.y < -.5f)
          pad.buttons |= kPadDPadUp;
        break;
      case left_trigger:
        pad.left_trigger = 255;
        break;
      case right_trigger:
        pad.right_trigger = 255;
        break;
      default:
        pad.buttons |= uint16_t(buttons_[i].code);
      }
    }
    return pad;
  }

  IInputSystem& input_;
  std::atomic<bool> gamepads_changed_{true};
  bool has_gamepad_ = false;
  bool suppress_mouse_ = false;
  std::mutex mutex_;
  std::span<const control> buttons_ = layout;
  contacts points_;
  ImVec2 size_;
  bool focused_ = true;
};
} // namespace

std::unique_ptr<rex::ui::IDialog> make_touch_controls(rex::hid::IInputSystem& input) {
  return std::make_unique<touch_controls>(input);
}
} // namespace lollipop
