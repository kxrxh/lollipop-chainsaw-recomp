#include "shader_loading.h"

#include <algorithm>
#include <cmath>

#include <imgui.h>
#include <rex/gpu/graphics_system.h>
#include <rex/ui/ui_system.h>

namespace lollipop {
namespace {
void draw_spinner(ImDrawList& draw, ImVec2 center, float scale) {
  const float rotation = float(std::fmod(ImGui::GetTime(), 1.0)) * 6.2831853f;
  draw.PathArcTo(center, 9 * scale, rotation, rotation + 4.712389f, 24);
  draw.PathStroke(ImGui::GetColorU32(ImVec4(1, 0.47f, 0.69f, 1)), 0, 3 * scale);
}

class game_loading final : public rex::ui::DialogBase {
public:
  explicit game_loading(rex::gpu::IGraphicsSystem& gpu)
      : gpu_(gpu), start_(gpu.GetFrameStats().frame_count) {}

  bool Draw(ImGuiIO& io) override {
    // Both discs start with a clear, a 30-frame black movie and a transition clear.
    // Count guest swaps only. Overlay repaints continue while the engine is loading.
    if (gpu_.GetFrameStats().frame_count - start_ >= 32)
      return false;

    constexpr auto label = "Starting game";
    const float scale = std::clamp(io.DisplaySize.y / 720, 0.75f, 2.0f);
    auto* draw = ImGui::GetForegroundDrawList();
    const float size = 18 * scale;
    auto* font = ImGui::GetFont();
    const auto text = font->CalcTextSizeA(size, io.DisplaySize.x, 0, label);
    const ImVec2 end(io.DisplaySize.x - 24 * scale, io.DisplaySize.y - 24 * scale);
    const ImVec2 pos(end.x - text.x - 58 * scale, end.y - 44 * scale);
    draw->AddRectFilled(pos, end, IM_COL32(33, 23, 33, 235), 8 * scale);
    draw_spinner(*draw, {pos.x + 22 * scale, pos.y + 22 * scale}, scale);
    draw->AddText(font, size, {pos.x + 42 * scale, pos.y + (44 * scale - text.y) / 2},
                  IM_COL32_WHITE, label);
    return true;
  }

private:
  rex::gpu::IGraphicsSystem& gpu_;
  uint64_t start_;
};

class shader_loading final : public rex::ui::DialogBase {
public:
  shader_loading(std::shared_ptr<shader_loading_state> state, std::function<void()> close)
      : state_(std::move(state)), close_(std::move(close)) {}

  bool Draw(ImGuiIO& io) override {
    std::string stage;
    uint32_t completed, total;
    {
      std::lock_guard lock(state_->mutex);
      stage = state_->stage;
      completed = state_->completed;
      total = state_->total;
    }
    ImGui::SetNextWindowPos(ImVec2(0, 0));
    ImGui::SetNextWindowSize(io.DisplaySize);
    ImGui::PushStyleColor(ImGuiCol_WindowBg, ImVec4(0.13f, 0.09f, 0.13f, 1));
    ImGui::Begin("Preparing game shaders", nullptr,
                 ImGuiWindowFlags_NoDecoration | ImGuiWindowFlags_NoMove |
                     ImGuiWindowFlags_NoSavedSettings);
    const float scale =
        std::clamp(std::min(io.DisplaySize.x / 1280, io.DisplaySize.y / 720), 0.65f, 2.0f);
    const float width = std::min(io.DisplaySize.x * 0.82f, 720 * scale);
    auto* font = ImGui::GetFont();
    for (auto* candidate : io.Fonts->Fonts) {
      if (candidate->LegacySize >= 32) {
        font = candidate;
        break;
      }
    }
    ImGui::PushFont(font, 18 * scale);
    ImGui::SetCursorPos(ImVec2((io.DisplaySize.x - width) * 0.5f, io.DisplaySize.y * 0.36f));
    ImGui::BeginGroup();
    ImGui::TextColored(ImVec4(1, 0.47f, 0.69f, 1), "LOLLIPOP CHAINSAW RECOMP");
    ImGui::Spacing();
    ImGui::PushFont(font, 32 * scale);
    ImGui::TextUnformatted("Preparing shaders");
    ImGui::PopFont();
    ImGui::Spacing();
    ImGui::TextUnformatted(stage.c_str());
    const auto cursor = ImGui::GetCursorScreenPos();
    const ImVec2 center(cursor.x + 12 * scale, cursor.y + 14 * scale);
    draw_spinner(*ImGui::GetWindowDrawList(), center, scale);
    ImGui::Dummy(ImVec2(30 * scale, 28 * scale));
    ImGui::SameLine();
    ImGui::TextUnformatted("Preparing for smoother gameplay...");
    ImGui::PushStyleColor(ImGuiCol_PlotHistogram, ImVec4(0.82f, 0.13f, 0.4f, 1));
    const std::string count =
        total ? std::to_string(completed) + " / " + std::to_string(total) : "Checking";
    ImGui::ProgressBar(total ? float(completed) / total : 0, ImVec2(width, 26 * scale),
                       count.c_str());
    ImGui::PopStyleColor();
    ImGui::PushTextWrapPos(ImGui::GetCursorPosX() + width);
    ImGui::TextWrapped("Shaders are cached for future launches. First-time preparation can take "
                       "several minutes. Please wait until preparation finishes.");
    ImGui::PopTextWrapPos();
    ImGui::Spacing();
    ImGui::PushStyleColor(ImGuiCol_Button, ImVec4(0.65f, 0.1f, 0.3f, 1));
    ImGui::PushStyleColor(ImGuiCol_ButtonHovered, ImVec4(0.8f, 0.17f, 0.4f, 1));
    ImGui::PushStyleColor(ImGuiCol_ButtonActive, ImVec4(0.6f, 0.07f, 0.27f, 1));
    if (ImGui::Button("Cancel", ImVec2(120 * scale, 36 * scale)) ||
        ImGui::IsKeyPressed(ImGuiKey_Escape))
      close_();
    ImGui::PopStyleColor(3);
    ImGui::PopFont();
    ImGui::EndGroup();
    ImGui::End();
    ImGui::PopStyleColor();
    return true;
  }

private:
  std::shared_ptr<shader_loading_state> state_;
  std::function<void()> close_;
};
} // namespace

std::unique_ptr<rex::ui::IDialog> make_shader_loading(std::shared_ptr<shader_loading_state> state,
                                                      std::function<void()> close) {
  return std::make_unique<shader_loading>(std::move(state), std::move(close));
}

std::unique_ptr<rex::ui::IDialog> make_game_loading(rex::gpu::IGraphicsSystem& gpu) {
  return std::make_unique<game_loading>(gpu);
}
} // namespace lollipop
