#include "settings_menu.h"
#include "game/game_settings.h"
#include "settings/pc_settings.h"
#include "ui/cheats_menu.h"
#include "ui/exit_flow.h"
#include "ui/menu_text.h"

#include <algorithm>
#include <array>
#include <charconv>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <string>
#include <string_view>
#include <utility>
#include <vector>

#include "settings/runtime_settings.h"
#include <imgui_internal.h>
#include <rex/hid/input_system.h>
#include <rex/ui/ui_system.h>

namespace lollipop {
namespace {
constexpr const char* pages[] = {"Display", "Graphics", "Audio", "Camera", "Controls", "Effects"};
constexpr int page_count = std::size(pages);
constexpr const char* actions[] = {"Apply", "Default", "Back"};
constexpr int action_count = std::size(actions);

float menu_number(std::string_view text) {
  // Profiles and the SDK accept doubles, including deadzones smaller than a float.
  double number{};
  std::from_chars(text.data(), text.data() + text.size(), number);
  return static_cast<float>(number);
}

class settings_menu final : public rex::ui::DialogBase {
public:
  settings_menu(rex::hid::IInputSystem& input, std::filesystem::path config, std::string driver,
                std::function<void()> quit)
      : input_(input), config_(std::move(config)), driver_(std::move(driver)),
        launched_(read_pc_settings()), exit_(input_, std::move(quit)) {}

  ~settings_menu() override {
    if ((visible_ || release_pending_))
      input_.ReleaseUIBlock();
  }

  bool NeedsContinuousPaint() const override { return visible_ || release_pending_; }

  bool Draw(ImGuiIO& io) override {
    draw(io);
    return true;
  }

private:
  const char* tr(const char* english) const { return menu_text(english, language_); }

  void show(bool visible) {
    if (visible == visible_)
      return;
    if (visible) {
      draft_ = read_pc_settings();
      saved_ = draft_;
      game_ready_seen_ = game_settings_ready();
      status_.clear();
      discard_ = false;
      selected_ = 0;
      action_ = -1;
      categories_ = true;
      previous_buttons_ = 0xFFFF;
      if (!release_pending_)
        input_.AcquireUIBlock();
      release_pending_ = false;
      // The native Options/pause-menu flow owns gameplay pause without silencing menu audio.
    } else {
      if (preview_)
        revert();
      // The keyboard driver is neutral while the UI captures it; wait for the
      // closing key's release so it cannot become a fresh guest button press.
      release_pending_ = ImGui::IsKeyDown(ImGuiKey_Enter) || ImGui::IsKeyDown(ImGuiKey_Escape) ||
                         ImGui::IsKeyDown(ImGuiKey_Backspace);
      if (!release_pending_)
        input_.ReleaseUIBlock();
      close_game_options();
    }
    visible_ = visible;
    settings::SetFlagByName("lollipop_pc_settings", visible ? "true" : "false");
  }

  void revert() {
    rex::SettingsBatch batch;
    bool restored = true;
    for (const auto& [flag, previous] : previous_display_) {
      // The runtime layer used for preview would otherwise hide the old launch override.
      if ((previous.layer != settings::Source::kRuntime && !flag->Reset()) ||
          !flag->SetText(previous.layer, previous.text))
        restored = false;
    }
    previous_display_.clear();
    preview_ = false;
    status_ = restored ? "Display restored. Edits kept." : "Some changes could not be applied.";
  }

  void commit() {
    if (!save_pc_settings(config_, draft_, status_)) {
      if (preview_)
        revert();
      status_ = "Save failed. Previous settings kept.";
      return;
    }
    if (driver_ == "d3d12" && draft_.at("resolution_scale") != saved_.at("resolution_scale")) {
      auto* counter = settings::GetFlagInfo("gpu.d3d12.resolution_scale_failures");
      if (counter && counter->GetType() == rex::SettingType::kU32) {
        scale_failures_ = static_cast<rex::Setting<uint32_t>*>(counter);
        observed_failures_ = scale_failures_->Get();
      }
    }
    bool rejected = false;
    for (auto& [name, value] : draft_) {
      // An unrelated edit must not resubmit a scale the driver just rejected.
      if (name == "resolution_scale" && value == saved_.at(name))
        continue;
      if (settings::GetFlagByName(name) != value && !settings::SetFlagByName(name, value)) {
        value = settings::GetFlagByName(name);
        rejected = true;
      }
    }
    save_game_settings(saved_, draft_);
    saved_ = draft_;
    previous_display_.clear();
    preview_ = false;
    if (rejected) {
      status_ = save_pc_settings(config_, saved_, status_) ? "Some changes could not be applied."
                                                           : "Could not save restored settings.";
    } else {
      status_ = restart_needed() ? "Saved. Restart required." : "Saved.";
    }
  }

  void check_scale_rollback() {
    if (!scale_failures_ || scale_failures_->Get() == observed_failures_)
      return;
    // The GPU publishes the counter after restoring both axes. File and menu
    // updates stay on the UI thread, including when the menu has just closed.
    observed_failures_ = scale_failures_->Get();
    const auto restored = settings::GetFlagByName("resolution_scale");
    auto& saved = saved_.at("resolution_scale");
    if (restored == saved)
      return;
    scale_failures_ = nullptr;
    status_ = restore_resolution_scale(config_, saved, restored)
                  ? "Render resolution restored."
                  : "Could not save restored settings.";
    auto& draft = draft_.at("resolution_scale");
    if (draft == saved)
      draft = restored;
    saved = restored;
  }

  bool restart_needed() const {
    for (const auto& [name, value] : saved_) {
      if (value != launched_.at(name) && requires_restart(name, driver_))
        return true;
    }
    return false;
  }

  void apply() {
    if (!game_settings_ready()) {
      status_ = "Game settings are still loading.";
      return;
    }
    if (!validate_pc_edits(draft_)) {
      status_ = "Please choose valid settings before applying.";
      return;
    }
    bool display_changed = false;
    for (const auto* name : {"window_width", "window_height", "fullscreen"})
      display_changed |= draft_.at(name) != saved_.at(name);
    if (display_changed) {
      rex::SettingsBatch batch;
      preview_ = true;
      deadline_ = std::chrono::steady_clock::now() + std::chrono::seconds(15);
      for (const auto* name : {"window_width", "window_height", "fullscreen"}) {
        if (saved_.at(name) == draft_.at(name))
          continue;
        auto* flag = settings::GetFlagInfo(name);
        auto previous = flag->GetEntry();
        if (!flag->SetText(settings::Source::kRuntime, draft_.at(name))) {
          revert();
          return;
        }
        previous_display_.emplace_back(flag, std::move(previous));
      }
    } else {
      commit();
    }
  }

  void adjust(const pc_setting& setting, int direction) {
    status_.clear();
    auto& value = draft_.at(setting.name);
    if (setting.choices.empty()) {
      const auto number = std::clamp(menu_number(value) + direction * setting.step, setting.minimum,
                                     setting.maximum);
      value = setting.step >= 1 ? std::to_string(int(number)) : std::to_string(number);
    } else {
      auto it =
          std::ranges::find_if(setting.choices, [&](const auto& c) { return value == c.value; });
      int index = it == setting.choices.end() ? 0 : int(it - setting.choices.begin());
      const auto count = int(setting.choices.size());
      value = setting.choices[(index + direction + count) % count].value;
      if (std::string_view(setting.name) == "window_width")
        draft_["window_height"] = std::to_string(std::stoi(value) * 9 / 16);
    }
  }

  void draw(ImGuiIO& io) {
    check_scale_rollback();
    // Display recovery must run even when another dialog owns input.
    if (preview_ && std::chrono::steady_clock::now() >= deadline_)
      revert();
    if (cheats_menu_captures_input())
      return;
    if (exit_.update(io))
      return;
    if (release_pending_ && !ImGui::IsKeyDown(ImGuiKey_Enter) &&
        !ImGui::IsKeyDown(ImGuiKey_Escape) && !ImGui::IsKeyDown(ImGuiKey_Backspace)) {
      input_.ReleaseUIBlock();
      release_pending_ = false;
    }
    const bool requested = settings::Query<bool>("lollipop_pc_settings");
    if (visible_ && !requested && draft_ != saved_ && !preview_) {
      discard_ = true;
      settings::SetFlagByName("lollipop_pc_settings", "true");
    } else {
      show(requested);
    }
    if (!visible_)
      return;
    if (!game_ready_seen_ && game_settings_ready()) {
      const auto current = read_pc_settings();
      for (auto& [name, value] : saved_) {
        if (draft_.at(name) == value)
          draft_[name] = current.at(name);
        value = current.at(name);
      }
      game_ready_seen_ = true;
    }
    ImGui::SetNextFrameWantCaptureKeyboard(true);
    ImGui::SetNextFrameWantCaptureMouse(true);

    const auto state = input_.GetStateForUI(0).value_or(rex::hid::PadState{});
    uint16_t buttons = state.buttons;
    if (state.thumb_ly > 16000)
      buttons |= 1;
    if (state.thumb_ly < -16000)
      buttons |= 2;
    if (state.thumb_lx < -16000)
      buttons |= 4;
    if (state.thumb_lx > 16000)
      buttons |= 8;
    uint16_t pressed = buttons & ~previous_buttons_;
    const auto now = std::chrono::steady_clock::now();
    if ((buttons & 15) != (previous_buttons_ & 15)) {
      repeat_at_ = now + std::chrono::milliseconds(350);
    } else if (action_ < 0 && (buttons & 15) && now >= repeat_at_) {
      pressed |= buttons & 15;
      repeat_at_ = now + std::chrono::milliseconds(100);
    }
    previous_buttons_ = buttons;
    auto key = [this](ImGuiKey k) {
      return ImGui::IsKeyPressed(k, action_ < 0 && k != ImGuiKey_Enter && k != ImGuiKey_Escape &&
                                        k != ImGuiKey_Backspace);
    };
    const bool back = (pressed & 0x2010) || key(ImGuiKey_Escape) || key(ImGuiKey_Backspace);
    const bool accept = (pressed & 0x1000) || key(ImGuiKey_Enter);
    const bool modal_was_open = preview_ || discard_;
    const int horizontal = int(bool(pressed & 8) || key(ImGuiKey_RightArrow) || key(ImGuiKey_D)) -
                           int(bool(pressed & 4) || key(ImGuiKey_LeftArrow) || key(ImGuiKey_A));
    const int vertical = int(bool(pressed & 2) || key(ImGuiKey_DownArrow) || key(ImGuiKey_S)) -
                         int(bool(pressed & 1) || key(ImGuiKey_UpArrow) || key(ImGuiKey_W));
    if (!modal_was_open) {
      int turn = int(bool(pressed & 0x200)) - int(bool(pressed & 0x100));
      if (key(ImGuiKey_Tab))
        turn = io.KeyShift ? -1 : 1;
      if (turn) {
        page_ = (page_ + turn + page_count) % page_count;
        selected_ = 0;
        action_ = -1;
        status_.clear();
      }
    }

    const float scale = std::min(io.DisplaySize.x / 1280.0f, io.DisplaySize.y / 720.0f);
    const ImVec2 origin((io.DisplaySize.x - 1280 * scale) / 2,
                        (io.DisplaySize.y - 720 * scale) / 2);
    auto point = [&](float x, float y) {
      return ImVec2(origin.x + x * scale, origin.y + y * scale);
    };
    ImGui::SetNextWindowPos(origin);
    ImGui::SetNextWindowSize(ImVec2(1280 * scale, 720 * scale));
    ImGui::PushStyleVar(ImGuiStyleVar_WindowPadding, ImVec2(0, 0));
    ImGui::PushStyleVar(ImGuiStyleVar_WindowBorderSize, 0);
    ImGui::PushStyleColor(ImGuiCol_WindowBg, ImVec4(0, 0, 0, 0));
    ImGui::Begin("PC SETTINGS", nullptr,
                 ImGuiWindowFlags_NoDecoration | ImGuiWindowFlags_NoMove |
                     ImGuiWindowFlags_NoSavedSettings | ImGuiWindowFlags_NoNav |
                     ImGuiWindowFlags_NoScrollWithMouse);
    auto hit = [&](const char* id, float x, float y, float w, float h) {
      ImGui::SetCursorScreenPos(point(x, y));
      return ImGui::InvisibleButton(id, ImVec2(w * scale, h * scale));
    };
    std::map<std::string, std::string> fields;
    auto text = [&](std::string name, std::string value, bool active = false, int size = 28,
                    bool right = false, const char* spacing = "1.0") {
      fields[name + ".htmlText"] = std::string("<p align=\"") + (right ? "right" : "left") +
                                   "\"><font size=\"" + std::to_string(size) + "\" color=\"" +
                                   (active ? "#ff3939" : "#ffffff") + "\" letterSpacing=\"" +
                                   spacing + "\" kerning=\"1\">" + value + "</font></p>";
    };
    const bool entering_list =
        !modal_was_open && action_ < 0 && categories_ && (accept || horizontal > 0);
    bool close = false, save = false, reset = false;
    if (!modal_was_open) {
      if (action_ >= 0) {
        // The footer is a single horizontal row. Keep the source column and row for Up.
        if (back || vertical < 0) {
          action_ = -1;
          if (back)
            categories_ = true;
        } else if (horizontal) {
          action_ = (action_ + horizontal + action_count) % action_count;
        }
        if (back || vertical < 0 || horizontal)
          status_.clear();
      } else if (categories_) {
        if (vertical) {
          if (vertical > 0 && page_ == page_count - 1)
            action_ = 0;
          else
            page_ = (page_ + vertical + page_count) % page_count;
          selected_ = 0;
          status_.clear();
        }
        if (entering_list && action_ < 0)
          categories_ = false;
        close = back;
      } else if (back) {
        categories_ = true;
      } else if (vertical) {
        const auto count = std::ranges::count_if(
            pc_settings(), [this](const auto& setting) { return setting.page == page_; });
        if (vertical > 0 && selected_ == count - 1)
          action_ = 0;
        else if (vertical < 0 && selected_ == 0)
          action_ = action_count - 1;
        else
          selected_ += vertical;
        status_.clear();
      }
    }
    ImGui::BeginDisabled(modal_was_open);
    for (int p = 0; p < page_count; ++p) {
      text("category" + std::to_string(p), tr(pages[p]), page_ == p);
      fields["categoryArrow" + std::to_string(p) + "._visible"] =
          action_ < 0 && page_ == p ? "true" : "false";
      if (hit(pages[p], 145, 165.0f + p * 65, 370, 50)) {
        page_ = p;
        selected_ = 0;
        action_ = -1;
        categories_ = false;
        status_.clear();
      }
    }
    std::vector<const pc_setting*> rows;
    for (const auto& setting : pc_settings())
      if (setting.page == page_)
        rows.push_back(&setting);
    for (int i = 0; i < 6; ++i) {
      const auto suffix = std::to_string(i);
      const bool active = action_ < 0 && !categories_ && selected_ == i;
      const bool visible = i < int(rows.size()) && !modal_was_open;
      fields["rowLine" + suffix + "._visible"] = visible ? "true" : "false";
      fields["rowArrow" + suffix + "._visible"] = active && visible ? "true" : "false";
      if (!visible) {
        text("row" + suffix, "");
        text("value" + suffix, "");
        continue;
      }
      const auto& setting = *rows[i];
      std::string label = tr(setting.label);
      if (requires_restart(setting.name, driver_))
        label += " <font size=\"14\" color=\"#d9c48a\">" + std::string(tr("Restart")) + "</font>";
      text("row" + suffix, label, active, language_ == "INT" ? 28 : 23);
      std::string value = draft_.at(setting.name);
      const auto found =
          std::ranges::find_if(setting.choices, [&](const auto& c) { return value == c.value; });
      if (found != setting.choices.end())
        value = tr(found->label);
      if (setting.choices.empty()) {
        const float number = menu_number(value);
        char formatted[48];
        if (setting.step >= 1)
          std::snprintf(formatted, sizeof(formatted), "%.0f %%", number * 10);
        else if (setting.maximum <= 1)
          std::snprintf(formatted, sizeof(formatted), "%.0f %%", number * 100);
        else
          std::snprintf(formatted, sizeof(formatted), "%.1f", number);
        value = formatted;
      }
      text("value" + suffix, value, active, language_ == "INT" ? 28 : 24, true);
      if (hit(setting.name, 550, 145.0f + i * 70, 575, 65)) {
        selected_ = i;
        action_ = -1;
        categories_ = false;
        adjust(setting, io.MousePos.x < point(810, 0).x ? -1 : 1);
      } else if (!entering_list && !vertical && active && (horizontal || accept))
        adjust(setting, horizontal ? horizontal : 1);
    }
    std::string caption = tr(status_.c_str());
    if (caption.empty()) {
      if (restart_needed())
        caption = tr("Restart required to apply changes.");
      else if (action_ >= 0) {
        constexpr const char* descriptions[] = {"Save changes.", "Restore this section's defaults.",
                                                "Return to the game."};
        caption = tr(descriptions[action_]);
      } else if (selected_ < int(rows.size())) {
        const auto* help = rows[selected_];
        caption = tr(help->help);
        if (requires_restart(help->name, driver_))
          caption += " " + std::string(tr("Restart required."));
      }
    }
    text("help", caption, false, language_ == "INT" ? 18 : 16);
    constexpr float action_x[] = {160, 405, 895};
    bool clicked[action_count]{};
    for (int i = 0; i < action_count; ++i) {
      const bool active = !modal_was_open && action_ == i;
      fields["actionCursor" + std::to_string(i) + "._visible"] = active ? "true" : "false";
      std::string label = tr(actions[i]);
      if (i == 0 && draft_ != saved_)
        label += " *";
      text("action" + std::to_string(i), modal_was_open ? "" : label, active);
      clicked[i] =
          hit(actions[i], action_x[i], 625, 230, 55) || (!entering_list && accept && active);
    }
    save = clicked[0];
    reset = clicked[1];
    close |= clicked[2];
    ImGui::EndDisabled();
    if (!modal_was_open) {
      if (reset) {
        status_.clear();
        for (const auto& setting : pc_settings())
          if (setting.page == page_)
            draft_[setting.name] = setting.recommended;
        if (page_ == 0 && !REX_PLATFORM_ANDROID)
          draft_["window_height"] = "1440";
      }
      if (save)
        apply();
      if (close) {
        if (draft_ != saved_)
          discard_ = true;
        else
          show(false);
      }
    }
    text("modal", "");
    text("modalYes", "");
    text("modalNo", "");
    fields["modalYesCursor._visible"] = "false";
    fields["modalNoCursor._visible"] = "false";
    if (preview_ || discard_) {
      if (!modal_was_open)
        modal_no_ = false;
      else if (horizontal || vertical)
        modal_no_ = (horizontal ? horizontal : vertical) > 0;
      const int remaining = int(std::ceil(
          std::chrono::duration<float>(deadline_ - std::chrono::steady_clock::now()).count()));
      std::string question = tr(preview_ ? "Keep display settings?" : "Discard changes?");
      if (preview_) {
        std::string countdown = tr("Revert in {}s.");
        countdown.replace(countdown.find("{}"), 2, std::to_string(std::max(0, remaining)));
        question += "<br><br>" + countdown;
      }
      text("modal", question);
      text("modalYes", tr(preview_ ? "Keep" : "Discard"), !modal_no_);
      text("modalNo", tr(preview_ ? "Revert" : "Cancel"), modal_no_);
      fields["modalYesCursor._visible"] = modal_no_ ? "false" : "true";
      fields["modalNoCursor._visible"] = modal_no_ ? "true" : "false";
      const bool yes = hit("yes", 600, 285, 430, 55) || (accept && modal_was_open && !modal_no_);
      const bool no =
          hit("no", 600, 370, 430, 55) || (modal_was_open && (back || (accept && modal_no_)));
      if (preview_) {
        if (no || remaining <= 0)
          revert();
        else if (yes)
          commit();
      } else {
        if (yes) {
          discard_ = false;
          show(false);
        } else if (no)
          discard_ = false;
      }
    }
    publish_game_options(std::move(fields));
    ImGui::End();
    ImGui::PopStyleColor();
    ImGui::PopStyleVar(2);
  }

  rex::hid::IInputSystem& input_;
  std::filesystem::path config_;
  const std::string driver_;
  const rex::Setting<uint32_t>* scale_failures_ = nullptr;
  uint32_t observed_failures_ = 0;
  const std::string language_ = settings::GetFlagByName("lollipop_language");
  pc_values launched_, draft_, saved_;
  std::vector<std::pair<rex::SettingBase*, rex::SettingEntry>> previous_display_;
  exit_flow exit_;
  bool visible_ = false, preview_ = false, discard_ = false, release_pending_ = false;
  bool modal_no_ = false;
  bool game_ready_seen_ = false;
  int page_ = 0, selected_ = 0, action_ = -1;
  uint16_t previous_buttons_ = 0;
  std::chrono::steady_clock::time_point deadline_{}, repeat_at_{};
  std::string status_;
  bool categories_ = true;
};
} // namespace

std::unique_ptr<rex::ui::IDialog> make_settings_menu(rex::hid::IInputSystem& input,
                                                     const std::filesystem::path& config,
                                                     std::string driver,
                                                     std::function<void()> quit) {
  return std::make_unique<settings_menu>(input, config, std::move(driver), std::move(quit));
}
} // namespace lollipop
