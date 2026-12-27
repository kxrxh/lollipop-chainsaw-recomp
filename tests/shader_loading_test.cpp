#include "ui/shader_loading.h"

#include "input_fixture.h"
#include <imgui.h>
#include <iostream>
#include <rex/gpu/graphics_system.h>
#include <rex/ui/ui_system.h>

int main() try {
  input_fixture app("lollipop-shader-loading-test");
  auto& gpu = app.GetGraphics();
  gpu.SetShaderPrecompile(true, {});
  rex::gpu::CancelShaderPrecompile();
  gpu.SetShaderPrecompile(false, {});
  if (!rex::gpu::IsShaderPrecompileCancelled())
    throw std::runtime_error("Finishing preparation must retain its cancellation");
  gpu.SetShaderPrecompile(true, {});
  if (rex::gpu::IsShaderPrecompileCancelled())
    throw std::runtime_error("A retry must start with a fresh cancellation state");
  gpu.SetShaderPrecompile(false, {});

  const std::unique_ptr<ImGuiContext, decltype(&ImGui::DestroyContext)> context(
      ImGui::CreateContext(), ImGui::DestroyContext);
  auto& io = ImGui::GetIO();
  io.IniFilename = nullptr;
  io.DisplaySize = ImVec2(1280, 720);
  io.DeltaTime = 1.0f / 60;
  io.Fonts->Build();
  int cancelled = 0;
  auto dialog = lollipop::make_shader_loading(std::make_shared<lollipop::shader_loading_state>(),
                                              [&] { ++cancelled; });
  io.AddKeyEvent(ImGuiKey_Escape, true);
  ImGui::NewFrame();
  dialog->Draw(io);
  ImGui::EndFrame();
  if (cancelled != 1)
    throw std::runtime_error("Escape must invoke the shader Cancel action");

  // The SDK keeps counting guest frames across title restarts.
  for (int i = 0; i < 40; ++i)
    gpu.ReportFrame();
  auto loading = lollipop::make_game_loading(gpu);
  if (loading->WantsExclusiveInput() || !loading->NeedsContinuousPaint())
    throw std::runtime_error("Startup feedback must animate without blocking game input");
  const auto visible = [&] {
    ImGui::NewFrame();
    const bool open = loading->Draw(io);
    ImGui::EndFrame();
    return open;
  };
  for (int i = 0; i < 32; ++i) {
    if (!visible() || !visible())
      throw std::runtime_error("Overlay repaints must not advance the startup movie");
    gpu.ReportFrame();
  }
  if (visible())
    throw std::runtime_error("Dismiss startup feedback when the loading movie takes over");
  return 0;
} catch (const std::exception& error) {
  std::cerr << error.what() << '\n';
  return 1;
}
