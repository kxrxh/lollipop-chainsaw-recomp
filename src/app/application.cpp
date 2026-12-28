#include "app/application.h"

#include <algorithm>
#include <array>
#include <chrono>
#include <filesystem>
#include <format>
#include <fstream>
#include <future>
#include <optional>
#include <stdexcept>
#include <vector>
#ifdef _WIN32
#include <windows.h>
#else
#include <SDL3/SDL.h>
#endif

#include <rex/app/title_app.h>
#include <rex/apu/audio_system.h>
#include <rex/exit_code.h>
#include <rex/gpu/graphics_system.h>
#include <rex/hid/input_system.h>
#include <rex/kernel/title_paths.h>
#include <rex/logging/log_category.h>
#include <rex/path_settings.h>
#include <rex/platform/file.h>
#include <rex/string/text.h>
#include <rex/ui/ui_system.h>
#ifdef __ANDROID__
#include "input/touch_controls.h"
#else
#include <rex/xam/achievement_manager.h>

#include "game/launcher_achievements.h"
#include "game/shader_inventory.h"
#include "game/startup_hooks.h"
#include "input/keyboard_controls.h"
#endif

#include "game/asset_file.h"
#include "game/cheats.h"
#include "game/game_menus.h"
#include "game/languages.h"
#include "game/timing_hooks.h"
#include "input/live_prompts.h"
#include "input/prompt_artwork.h"
#include "lollipop_init.h"
#include "settings/pc_settings.h"
#include "settings/runtime_settings.h"
#include "testing/test_bridge.h"
#include "ui/cheats_menu.h"
#include "ui/settings_menu.h"
#include "ui/shader_loading.h"

namespace lollipop {
namespace {
bool matches_disc(const std::filesystem::path& path) {
  std::ifstream file(path, std::ios::binary | std::ios::ate);
  const auto size = file.tellg();
  if (size <= 0 || size > 64 * 1024 * 1024)
    return false;
  std::vector<uint8_t> bytes(static_cast<size_t>(size));
  file.seekg(0);
  std::array<uint8_t, 32> digest;
  if (!file.read(reinterpret_cast<char*>(bytes.data()), size) || !sha256(bytes, digest))
    return false;
  std::string hash;
  for (auto byte : digest)
    hash += std::format("{:02x}", byte);
  return hash == LOLLIPOP_XEX_SHA256;
}

class lollipop_app final : public rex::app::TitleApp {
public:
  lollipop_app() : TitleApp("lollipop", GetRecompiledModule()) {}

protected:
  rex::AppSysRequirements GetRequirements() const override {
    auto needs = TitleApp::GetRequirements();
    if (settings::Query<bool>("lollipop_precompile_only")) {
      needs.audio = false;
      needs.input = false;
      needs.ui = false;
    }
    return needs;
  }

  rex::Result<void> OnConfigure(rex::SettingsRegistry& registry) override {
    settings::register_settings();
    constexpr auto layer = rex::SettingLayer::kTitle;
    // The graphics driver freezes its selection before OnInit.
#ifdef _WIN32
    REX_TRY_VOID(registry.SetText(layer, "gpu.d3d12.render_target_path", "rov"));
    // NVIDIA's bindless path can hang during junkyard texture-cache churn.
    REX_TRY_VOID(registry.SetText(layer, "gpu.d3d12.bindless", "false"));
#endif
#ifdef __ANDROID__
    // ReXActivity points XDG_DATA_HOME at this package's external files directory.
    // The launcher icon supplies no arguments, and /proc/self/exe is app_process.
    const auto files = rex::platform::GetUserFolder();
    if (files.empty())
      return rex::Err(rex::ErrorCategory::kRuntime, "Android app storage is unavailable.");
    REX_TRY_VOID(root.SetText(layer, rex::string::PathToUTF8(files)));
    REX_TRY_VOID(registry.SetText(layer, "title.game_root", "{app.root}/game"));
    REX_TRY_VOID(REX_PATHS().cache_root.SetText(layer, "{app.root}/cache"));
    REX_TRY_VOID(registry.SetText(rex::SettingLayer::kLock, "hid.mnk_mode", "false"));
    REX_TRY_VOID(registry.SetText(layer, "ui.window_width", "1280"));
    REX_TRY_VOID(registry.SetText(layer, "ui.window_height", "720"));
    REX_TRY_VOID(registry.SetText(layer, "gpu.resolution_scale_x", "1"));
    REX_TRY_VOID(registry.SetText(layer, "gpu.resolution_scale_y", "1"));
    REX_TRY_VOID(registry.SetText(layer, "gpu.anisotropic_override", "-1"));
    // The translated radial blur darkens the prologue bike sequence on Adreno.
    REX_TRY_VOID(registry.SetText(layer, "gpu.vulkan.native_draws", "true"));
    REX_TRY_VOID(registry.SetText(layer, "gpu.vulkan.native_render_targets", "true"));
    // Keep watched uploads resident. Recopying unchanged geometry breaks the
    // Vulkan render pass on every transfer, forcing tile stores on mobile GPUs.
    REX_TRY_VOID(registry.SetText(layer, "gpu.xenos.clear_memory_page_state", "false"));
    REX_TRY_VOID(registry.SetText(layer, "gpu.xenos.exact_write_invalidation", "true"));
    // The host query path drains the queue for each visibility test. Use
    // Xenos's conservative visibility fallback and compile new pipelines in parallel.
    REX_TRY_VOID(registry.SetText(layer, "gpu.xenos.occlusion_query_enable", "false"));
    REX_TRY_VOID(registry.SetText(layer, "gpu.xenos.async_shader_compilation", "true"));
#else
    // Complete missing pipelines before presenting new scenery.
    REX_TRY_VOID(registry.SetText(layer, "gpu.xenos.async_shader_compilation", "false"));
    const auto binary = rex::platform::GetExecutableFolder();
    auto& paths = REX_PATHS();
    REX_TRY_VOID(paths.user_root.SetText(
        layer, rex::string::PathToUTF8(rex::platform::GetUserFolder() / "lollipop")));
    REX_TRY_VOID(paths.cache_root.SetText(layer, "{app.user_root}/cache"));
    REX_TRY_VOID(
        paths.config_file.SetText(layer, rex::string::PathToUTF8(binary / "lollipop.toml")));
#endif
    return registry.SetText(rex::SettingLayer::kTitle, "ui.bind.settings", "");
  }

  rex::Result<void> OnInit() override {
    const auto& paths = GetTitleRuntime().GetTitlePaths();
    const auto game = paths.game_root.Get();
#ifdef __ANDROID__
    if (settings::Query<bool>("lollipop_precompile_only"))
      return rex::Err(rex::ErrorCategory::kRuntime, "Android builds cache shaders during play.");
    std::error_code ec;
    if (game.empty() || !std::filesystem::is_regular_file(game / "default.xex", ec) ||
        !std::filesystem::is_directory(game / "AshGame", ec) ||
        !std::filesystem::is_directory(game / "Engine", ec))
      return rex::Err(rex::ErrorCategory::kRuntime,
                      std::format("Copy default.xex, AshGame and Engine from your extracted "
                                  "disc to {} and restart the game.",
                                  game.string()));
#else
    if (game.empty())
      return rex::Err(rex::ErrorCategory::kRuntime,
                      "Please use the LAUNCHER to start Lollipop Chainsaw Recomp.\n\n"
                      "Open Lollipop Chainsaw Launcher, select your game installation, "
                      "and click Play.");
#endif
    if (std::filesystem::exists(game) &&
        (!std::filesystem::is_directory(game) || paths.entry.Get() != "default.xex" ||
         !matches_disc(game / "default.xex")))
      return rex::Err(
          rex::ErrorCategory::kRuntime,
          "This game build does not match default.xex. Repair or rebuild for this disc.");
    auto& ui = GetUI();
#ifdef _WIN32
    if (settings::Query<bool>("window_hidden")) {
      if (auto window = ui.GetNativeWindow(); window)
        ShowWindow(static_cast<HWND>(window->window), SW_HIDE);
    }
#else
    if (settings::Query<bool>("window_hidden")) {
      int count = 0;
      auto** windows = SDL_GetWindows(&count);
      if (windows) {
        for (int i = 0; i < count; ++i)
          SDL_HideWindow(windows[i]);
        SDL_free(windows);
      }
    }
#endif
    const auto config = REX_PATHS().user_root.Get() / "pc-settings.toml";
    configure_pc_settings(config);
    // UE3 also supports disc languages without an Xbox system-language ID.
    REX_TRY_VOID(
        REX_SETTINGS().SetText(rex::SettingLayer::kFile, "kernel.command_line",
                               settings::GetFlagByName("kernel.command_line") +
                                   " -LANGUAGE=" + settings::GetFlagByName("lollipop_language")));
    configure_frame_rate();
    if (settings::Query<bool>("lollipop_precompile_only"))
      return rex::Ok();
#ifndef __ANDROID__
    configure_keyboard_controls();
#endif
    register_cheats_hotkey(ui);
    ui.AddDialog(make_settings_menu(GetInput(), config, GetGraphics().GetDriverName(),
                                    [this] { RequestShutdown(); }));
    ui.AddDialog(make_cheats_menu(GetInput()));
#ifdef __ANDROID__
    // On Android the poll sentinel wakes SDL's own timed wait, spinning a core.
    SDL_SetHint(SDL_HINT_POLL_SENTINEL, "0");
    if (settings::GetFlagByName("lollipop_test_directory").empty())
      ui.AddDialog(make_touch_controls(GetInput()));
#endif
    return rex::Ok();
  }

  rex::Result<void> OnTitleLaunch(rex::kernel::TitleRuntime& title) override {
    try {
      const auto game = title.GetTitlePaths().game_root.Get();
      const auto cache = REX_PATHS().cache_root.Get();
      const bool prepare_only = settings::Query<bool>("lollipop_precompile_only");
      if (!prepare_only) {
        const auto subtitles = configure_languages(game);
#ifndef __ANDROID__
        auto& achievements = title.GetAchievementManager();
        auto catalog = achievements.ListAchievements();
        for (auto& achievement : catalog)
          achievement.unlocked = achievements.IsUnlocked(achievement.id);
        achievements_.start(catalog, !settings::GetFlagByName("lollipop_test_directory").empty());
        achievement_listener_ = achievements.RegisterNotificationCallback(
            [this](const rex::xam::AchievementEvent& event) {
              achievements_.unlock(event.achievement.id);
            });
#endif
        install_game_ui_assets(title, game, cache, subtitles);
        install_live_prompt_updates(title);
        set_game_ui_memory(title.GetMembase().GetBase());
      }
      const auto driver = GetGraphics().GetDriverName();
      if (!prepare_only) {
        const auto limit = settings::Query<bool>("lollipop_uncapped")
                               ? "uncapped"
                               : settings::GetFlagByName("lollipop_fps") + " FPS limit";
        REXLOG_INFO("Video settings at launch: {}, {}, VSync {}, render scale {}x{}, "
                    "anti-aliasing {}, depth of field {}",
                    driver, limit, settings::GetFlagByName("vsync"),
                    settings::GetFlagByName("resolution_scale_x"),
                    settings::GetFlagByName("resolution_scale_y"),
                    settings::GetFlagByName("swap_post_effect"),
                    settings::GetFlagByName("lollipop_depth_of_field"));
      }
      // Android lets the Vulkan driver populate its shader cache as the title runs.
#ifndef __ANDROID__
      const bool can_prepare = !cache.empty() && settings::Query<bool>("store_shaders") &&
                               (driver == "vulkan" || driver == "d3d12");
      if (prepare_only && !can_prepare)
        throw std::runtime_error(
            "Shader preparation requires a cache directory and a Vulkan or D3D12 "
            "renderer with shader storage enabled.");
      if (can_prepare) {
        REX_TRY_VOID(prepare_shaders(title, game, cache, prepare_only));
        if (prepare_only)
          RequestShutdown();
      } else {
        prefetch_recompiled_code();
      }
#endif
      if (!prepare_only && !rex::app::IsShutdownRequested() && GetUI().HasWindow() &&
          GetGraphics().HasDriver()) {
        game_loading_ = make_game_loading(GetGraphics());
        game_loading_guard_ = GetUI().AddDialog(*game_loading_);
      }
      const auto directory = settings::GetFlagByName("lollipop_test_directory");
      if (!directory.empty() && !rex::app::IsShutdownRequested())
        test_worker_ = start_test_bridge(GetInput(), GetUI(), rex::string::to_path(directory),
                                         [this] { RequestShutdown(); });
#ifndef __ANDROID__
      update_achievements();
#endif
      return rex::Ok();
    } catch (const std::exception& ex) {
      return rex::Err(rex::ErrorCategory::kRuntime, ex.what());
    }
  }

  void ReportError(std::string_view message) override {
    if (!settings::Query<bool>("lollipop_precompile_only")) {
      TitleApp::ReportError(message);
      return;
    }
    App::ReportError(message);
    const auto path = settings::GetFlagByName("lollipop_shader_progress");
    if (!path.empty())
      std::ofstream(rex::string::to_path(path), std::ios::trunc) << "0 0 1 Failed\n";
  }

  void OnTitleExit(rex::kernel::TitleExitReason reason) override {
    using enum rex::kernel::TitleExitReason;
    constexpr auto status = [](rex::kernel::TitleExitReason why) {
      return why == kNormalExit || why == kHardExit ? rex::ExitCode::kSuccess
                                                    : rex::ExitCode::kFailure;
    };
    static_assert(int(status(kNormalExit)) == 0 && int(status(kHardExit)) == 0);
    static_assert(int(status(kBugCheck)) != 0 && int(status(kTitleDataError)) != 0);
    if (status(reason) != rex::ExitCode::kSuccess)
      REXLOG_ERROR("Title exited with {}", rex::kernel::GetTitleExitReasonName(reason));
    rex::app::RequestShutdown(int(status(reason)));
  }

#ifndef __ANDROID__
  void OnRun() override {
    while (!rex::app::IsShutdownRequested() && RunFrame())
      update_achievements();
  }
#endif

  void OnTitleUnload(rex::kernel::TitleRuntime&) override {
    if (const auto* audio = REX_AUDIO())
      REXLOG_INFO("Audio underruns at title unload: {}", audio->GetStats().underruns);
    game_loading_guard_.Reset();
    game_loading_.reset();
#ifndef __ANDROID__
    achievement_listener_.Reset();
    update_achievements();
    achievements_.stop();
#endif
    test_worker_ = {};
    stop_live_prompt_updates();
    set_game_ui_memory(nullptr);
    rex::gpu::SetTextureDataCallback({});
  }

private:
#ifndef __ANDROID__
  void update_achievements() {
    achievements_.update(settings::Query<bool>("lollipop_cheats_menu") ||
                         std::ranges::any_of(cheat_options(), [](const auto& option) {
                           return settings::Query<bool>(option.flag);
                         }));
    auto& external = GetUI().GetSettings().external_achievement_toasts;
    const bool quiet = achievements_.quiet_toasts();
    if (external.Get() != quiet) {
      if (auto changed = external.Set(quiet); !changed)
        REXLOG_WARN("Could not change achievement notifications: {}", changed.error().message);
    }
  }

  rex::Result<void> prepare_shaders(rex::kernel::TitleRuntime& title,
                                    const std::filesystem::path& game,
                                    const std::filesystem::path& cache, bool prepare_only) {
    auto state = std::make_shared<shader_loading_state>();
    auto dialog = make_shader_loading(state, [this] { RequestShutdown(); });
    auto visible = GetUI().AddDialog(*dialog);
    const auto progress = settings::GetFlagByName("lollipop_shader_progress");
    auto last = std::chrono::steady_clock::time_point{};
    auto report = [&](std::string_view stage, uint32_t completed, uint32_t total,
                      uint32_t failed = 0) {
      std::lock_guard lock(state->mutex);
      if (stage == state->stage && completed < state->completed)
        return;
      state->stage = stage;
      state->completed = completed;
      state->total = total;
      state->failed = std::max(state->failed, failed);
      const auto now = std::chrono::steady_clock::now();
      if (!progress.empty() &&
          (completed == total || now - last > std::chrono::milliseconds(100))) {
        std::ofstream(rex::string::to_path(progress), std::ios::trunc)
            << completed << ' ' << total << ' ' << state->failed << ' ' << stage << '\n';
        last = now;
      }
    };
    auto& gpu = GetGraphics();
    using stage_type = rex::gpu::ShaderPrecompileStage;
    struct storage_result {
      stage_type stage;
      uint32_t completed, total, failed;
    };
    std::optional<storage_result> result;
    gpu.SetShaderPrecompile(true, [&](auto stage, auto completed, auto total, auto failed) {
      using enum stage_type;
      if (stage == kComplete || stage == kUnsupported) {
        std::lock_guard lock(state->mutex);
        result = {stage, completed, total, failed};
        return;
      }
      report(stage == kShaders ? "Compiling shader variants" : "Creating graphics pipelines",
             completed, total, failed);
    });
    rex::ScopeGuard reset([&] { gpu.SetShaderPrecompile(false, {}); });
    REX_TRY_VOID(title.AttachForLaunch());
    auto worker = std::async(std::launch::async, [&] {
      // Reading the disc and writing native pipelines can evict prefetched pages.
      // Warm the translated executable only when the game is about to start.
      const auto finish = [&](std::string_view stage, uint32_t count) {
        if (!prepare_only && !rex::app::IsShutdownRequested()) {
          report("Loading game code", 0, 0);
          prefetch_recompiled_code();
        }
        if (!rex::app::IsShutdownRequested())
          report(stage, count, count);
      };
      const bool vulkan = gpu.GetDriverName() == "vulkan";
      if (!vulkan && !gpu.UsesROV()) {
        // Leave the RTV recording available for play without seeding an unused ROV cache.
        auto prepared = gpu.PrepareShaderStorage();
        if (!prepared)
          throw std::runtime_error(prepared.error().GetDescription());
        if (!result || result->stage != stage_type::kUnsupported || result->failed ||
            result->completed != result->total)
          throw std::runtime_error("Could not confirm the D3D12 render target path.");
        REXLOG_WARN("Skipping ROV shader preparation because the renderer selected RTV");
        finish("Unsupported", 0);
        return;
      }
#ifdef _WIN32
      auto resource = FindResourceA(nullptr, MAKEINTRESOURCEA(104), RT_RCDATA);
      auto data = resource ? LoadResource(nullptr, resource) : nullptr;
      if (!data)
        throw std::runtime_error("The pipeline inventory is missing from this build.");
      std::string_view inventory(static_cast<const char*>(LockResource(data)),
                                 SizeofResource(nullptr, resource));
#else
      std::ifstream file(rex::platform::GetExecutableFolder() / "pipelines.txt", std::ios::binary);
      if (!file)
        throw std::runtime_error("The pipeline inventory is missing from this build.");
      const std::string inventory{std::istreambuf_iterator<char>(file), {}};
#endif
      const auto& image = GetRecompiledModule().GetImage();
      const auto program_count = prepare_shader_inventory(
          game, cache, inventory,
          [&](auto stage, auto completed, auto total) {
            if (rex::app::IsShutdownRequested())
              throw std::runtime_error("Shader preparation cancelled");
            report(stage, completed, total);
          },
          {title.GetMembase().TranslateVirtual(image.image_base), image.image_size}, !vulkan,
          settings::GetFlagByName("gpu.xenos.vertex_math") == "exact",
          settings::GetFlagByName("gpu.xenos.texture_fetch") == "exact");
      if (rex::app::IsShutdownRequested())
        return;
      auto prepared = gpu.PrepareShaderStorage();
      if (!prepared)
        throw std::runtime_error(prepared.error().GetDescription());
      if (rex::app::IsShutdownRequested())
        return;
      if (!result || result->stage != stage_type::kComplete || result->failed || state->failed ||
          result->completed != result->total || (!vulkan && !result->total) || !program_count)
        throw std::runtime_error("Some shader pipelines could not be prepared.");
      // Vulkan may have no recorded pipelines on first launch. Count imports only after
      // the driver confirms successful storage initialization and replay.
      const auto count = vulkan ? program_count : result->total;
      finish("Complete", count);
    });
    while (worker.wait_for(std::chrono::milliseconds(2)) != std::future_status::ready) {
      if (!RunFrame())
        rex::gpu::CancelShaderPrecompile();
    }
    try {
      worker.get();
    } catch (const std::exception& e) {
      if (!rex::app::IsShutdownRequested()) {
        report("Failed", 0, 0, 1);
        return rex::Err(rex::ErrorCategory::kRuntime, e.what());
      }
    }
    if (rex::app::IsShutdownRequested())
      report("Cancelled", 0, 0);
    return rex::Ok();
  }
#endif
  std::jthread test_worker_;
  std::unique_ptr<rex::ui::IDialog> game_loading_;
  rex::ScopeGuard game_loading_guard_;
#ifndef __ANDROID__
  launcher_achievements achievements_;
  rex::ScopeGuard achievement_listener_;
#endif
};
} // namespace

int run_application(const rex::CLIArgList& arguments) {
  lollipop_app app;
  if (app.Init(arguments) && app.LaunchTitle())
    app.Run();
  return app.Shutdown();
}
} // namespace lollipop
