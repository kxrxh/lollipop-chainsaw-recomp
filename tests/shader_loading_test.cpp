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
  if (rex::gpu::IsShaderPrecompileCancelled())
    throw std::runtime_error("New preparation must clear earlier cancellation");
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
  std::cout << "Shader cancellation and dialog checks passed\n";
  return 0;
} catch (const std::exception& error) {
  std::cerr << error.what() << '\n';
  return 1;
}
