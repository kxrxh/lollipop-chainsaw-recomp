#include "settings/pc_settings.h"
#include "ui/menu_text.h"

#include <fstream>
#include <iostream>
#include <iterator>
#include <memory>
#include <stdexcept>
#include <tuple>
#ifdef _WIN32
#include <windows.h>
#endif

#include <rex/gpu/graphics_system.h>
#include <rex/init.h>
#include <rex/path_settings.h>
#include <rex/platform/perf.h>
#include <rex/string/text.h>

#include "settings/runtime_settings.h"

#include "settings_fixture.h"

#ifdef _WIN32
namespace {
using move_file = decltype(&MoveFileExW);
std::unique_ptr<void, decltype(&CloseHandle)> held_settings(nullptr, CloseHandle);
unsigned replace_calls = 0, release_after = 0;
DWORD forced_error = 0;

BOOL WINAPI replace_settings(LPCWSTR from, LPCWSTR to, DWORD flags) {
  ++replace_calls;
  if (release_after && replace_calls == release_after)
    held_settings.reset();
  if (forced_error) {
    SetLastError(forced_error);
    return FALSE;
  }
  static const auto replace =
      reinterpret_cast<move_file>(GetProcAddress(GetModuleHandleW(L"kernel32.dll"), "MoveFileExW"));
  return replace(from, to, flags);
}
} // namespace

// Observe this executable's Win32 call so the lock can be released on a known attempt.
extern "C" {
move_file __imp_MoveFileExW = replace_settings;
}
#endif

static void check(bool value, const char* message) {
  if (!value)
    throw std::runtime_error(message);
}

using lollipop::configure_pc_settings;
using lollipop::pc_settings;
using lollipop::pc_values;
using lollipop::save_pc_settings;
using lollipop::validate_pc_edits;

int main(int argc, char** argv) try {
  check(argc == 2 || argc == 3, "Expected test config path");
  const std::filesystem::path path = argv[1];
  const std::string_view mode = argc == 3 ? argv[2] : "";
  using rex::SettingLayer;
  auto read = [&] {
    std::ifstream file(path);
    check(bool(file), "Open the saved profile");
    return std::string(std::istreambuf_iterator<char>(file), {});
  };
  if (mode == "--frame-log" || mode == "--frame-log-env") {
    lollipop::settings::register_settings();
    const auto csv = rex::string::PathToUTF8(path);
    std::filesystem::create_directories(path.parent_path());
    check(bool(std::ofstream(path)), "Clear the previous frame log");
    if (mode == "--frame-log")
      check(bool(REX_SETTINGS().SetText(SettingLayer::kCommandLine, "lollipop.perf_log_csv", csv)),
            "Set the legacy frame log flag");
    check(bool(rex::Init({})), "Initialize the SDK with frame logging enabled");
    const auto* counters = lollipop::settings::GetFlagInfo("perf.counters_csv");
    const bool aliases = counters && counters == lollipop::settings::GetFlagInfo("perf_log_csv") &&
                         counters == lollipop::settings::GetFlagInfo("lollipop_perf_log_csv");
    rex::platform::SetCounter(rex::platform::CounterID::kFrameTimeUs, 16667);
    rex::platform::Profiler::EndFrame();
    rex::Shutdown();
    check(aliases, "Legacy frame log flags select the SDK counter file used by prompt profiling");
    std::ifstream log(path);
    std::string header, row;
    check(std::getline(log, header) && header.starts_with("frame_index,frame_time_us,") &&
              std::getline(log, row) && row.starts_with("0,16667,"),
          "Record a frame through the SDK in release builds at a Unicode path");
    return 0;
  }
  lollipop::testing::settings_fixture fixture;
  fixture.add("async_shader_compilation", "true");
  fixture.add("render_target_path_d3d12", "");
  fixture.add("window_height", "720");
  fixture.add("resolution_scale_y", "1");
  pc_values values;
  for (const auto& setting : pc_settings()) {
    fixture.add(setting.name, setting.recommended);
    values[setting.name] = setting.recommended;
  }
  values["window_height"] = "1440";
  if (mode == "--overrides") {
    std::filesystem::create_directories(path.parent_path());
    std::ofstream(path) << "  resolution_scale=1\nlollipop_fps=\"30\"\nvsync= false\n"
                           "window_width\t=1600\n";
    check(lollipop::settings::SetFlagFromCommandLine("mnk_sensitivity", "75") &&
              lollipop::settings::SetFlagFromCommandLine("window_width", "1920"),
          "Install launch overrides");
    configure_pc_settings(path);
    auto edits = lollipop::read_pc_settings();
    check(edits.at("lollipop_fps") == "30" && edits.at("resolution_scale") == "1" &&
              lollipop::settings::GetFlagByName("resolution_scale_y") == "1",
          "Compact assignments apply the FPS cap and both render scale axes");
    check(edits.at("vsync") == "false" && edits.at("mnk_sensitivity") == "75",
          "A launch override outside the menu range cannot invalidate unrelated file entries");
    edits["resolution_scale"] = "3";
    std::string error;
    check(validate_pc_edits(edits), "Validate menu edits separately from launch overrides");
    check(save_pc_settings(path, edits, error), "Allow edits alongside launch overrides");
    const auto saved = read();
    check(!saved.contains("mnk_sensitivity") && saved.contains("window_width = \"1600\""),
          "Saving unrelated edits preserves both omitted and explicit profile preferences");
    check(lollipop::restore_resolution_scale(path, "3", "2"), "Roll back the rejected scale");
    const auto restored = read();
    check(restored.contains("resolution_scale = \"2\"") &&
              restored.contains("window_width = \"1600\""),
          "A rejected scale restores just that field");
    check(lollipop::restore_resolution_scale(path, "3", "1") && read() == restored,
          "Ignore stale rollback notifications");
    check(!lollipop::restore_resolution_scale(path, "2", "0") && read() == restored,
          "An invalid rollback cannot corrupt a profile");
    for (const auto* invalid :
         {"mnk_sensitivity=75", "lollipop_fps==60", "resolution_scale=1 extra", "=1"}) {
      std::ofstream(path) << "vsync=true\n" << invalid << '\n';
      configure_pc_settings(path);
      check(lollipop::settings::GetFlagByName("vsync") == "false",
            "An invalid supplied value still rejects the entire file even when overridden");
    }
    std::ofstream(path) << "window_width = 1600\nvsync=true\nvsync = false\n";
    const auto malformed = read();
    check(!save_pc_settings(path, edits, error) && !error.empty() && read() == malformed,
          "Keep hidden preferences intact when the previous profile cannot be merged");
    return 0;
  }
  if (mode == "--save-locks") {
    std::string error;
    check(save_pc_settings(path, values, error), "Create the initial settings file");
#ifdef _WIN32
    auto lock = [&] {
      const auto handle = CreateFileW(path.c_str(), GENERIC_READ, FILE_SHARE_READ, nullptr,
                                      OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, nullptr);
      check(handle != INVALID_HANDLE_VALUE, "Hold a settings reader without delete sharing");
      held_settings.reset(handle);
      replace_calls = 0;
    };
    values["lollipop_fps"] = "30";
    lock();
    release_after = 4;
    check(save_pc_settings(path, values, error), "Saving must survive a temporary reader lock");
    const auto saved = read();
    check(error.empty() && saved.contains("lollipop_fps = \"30\""),
          "One save publishes the new settings after the lock clears");
    values["lollipop_fps"] = "60";
    lock();
    release_after = 0;
    check(!save_pc_settings(path, values, error) && !error.empty() && read() == saved,
          "A persistent lock reports failure and preserves the previous file");
    held_settings.reset();
    forced_error = ERROR_DISK_FULL;
    replace_calls = 0;
    check(!save_pc_settings(path, values, error) && replace_calls == 1 && read() == saved,
          "Permanent errors preserve the previous file without retrying");
    forced_error = 0;
#else
    std::ifstream held(path);
    values["lollipop_fps"] = "30";
    check(save_pc_settings(path, values, error) &&
              read().find("lollipop_fps = \"30\"") != std::string::npos,
          "Replacing settings succeeds while the old file is held open");
#endif
    check(save_pc_settings(path, values, error) && error.empty(),
          "A later successful save clears the previous error");
    return 0;
  }
  if (mode == "--launcher-profile" || mode == "--launcher-profile-minimum" ||
      mode == "--launcher-profile-maximum") {
    const bool minimum = mode == "--launcher-profile-minimum";
    const bool maximum = mode == "--launcher-profile-maximum";
    configure_pc_settings(path);
    pc_values expected{{"window_width", "1920"},
                       {"window_height", "1080"},
                       {"fullscreen", "false"},
                       {"vsync", "false"},
                       {"present_letterbox", "false"},
                       {"resolution_scale", "3"},
                       {"swap_post_effect", "fxaa"},
                       {"anisotropic_override", "4"},
                       {"lollipop_fps", "60"},
                       {"present_dither", "true"},
                       {"lollipop_music_volume", "6"},
                       {"lollipop_shadow_resolution", "512"},
                       {"lollipop_film_grain", "false"},
                       {"lollipop_depth_of_field", "true"},
                       {"lollipop_vignette", "false"},
                       {"lollipop_language", "JPN"},
                       {"lollipop_voice_language", "INT"},
                       {"lollipop_sfx_volume", "7"},
                       {"audio_mute", "true"},
                       {"mnk_mouse", "false"},
                       {"vibration", "false"},
                       {"lollipop_camera_invert_y", "true"},
                       {"lollipop_camera_invert_x", "true"},
                       {"lollipop_manual_aim", "true"}};
    if (minimum || maximum) {
      for (const auto& [name, low, high] :
           {std::tuple{"window_width", "640", "8192"}, std::tuple{"window_height", "480", "8192"},
            std::tuple{"resolution_scale", "1", "7"}, std::tuple{"anisotropic_override", "-1", "5"},
            std::tuple{"lollipop_fps", "30", "60"},
            std::tuple{"lollipop_shadow_resolution", "0", "1024"},
            std::tuple{"lollipop_music_volume", "0", "10"},
            std::tuple{"lollipop_sfx_volume", "0", "10"},
            std::tuple{"swap_post_effect", "none", "fxaa_extreme"},
            std::tuple{"lollipop_language", "INT", "JPN"},
            std::tuple{"lollipop_voice_language", "auto", "JPN"}})
        expected[name] = minimum ? low : high;
      for (const auto* name :
           {"fullscreen", "vsync", "present_letterbox", "present_dither", "lollipop_film_grain",
            "lollipop_depth_of_field", "lollipop_vignette", "audio_mute", "mnk_mouse", "vibration",
            "lollipop_subtitles", "lollipop_camera_invert_y", "lollipop_camera_invert_x",
            "lollipop_manual_aim"})
        expected[name] = maximum ? "true" : "false";
    }
    for (const auto& [name, value] : expected)
      check(lollipop::settings::GetFlagByName(name) == value,
            ("Launcher setting not applied: " + name + " = " +
             lollipop::settings::GetFlagByName(name))
                .c_str());
    for (const auto& [name, normal, low, high] :
         {std::tuple{"mnk_sensitivity", 22.5f, 0.01f, 50.0f},
          std::tuple{"left_stick_deadzone_percentage", 0.25f, 0.0f, 0.99f},
          std::tuple{"right_stick_deadzone_percentage", 0.5f, 0.0f, 0.99f}})
      check(std::stof(lollipop::settings::GetFlagByName(name)) == (minimum   ? low
                                                                   : maximum ? high
                                                                             : normal),
            "Launcher preserves floating-point controls and their boundaries");
    check(lollipop::settings::GetFlagSource("lollipop_subtitles") ==
              (minimum || maximum ? lollipop::settings::Source::kFile
                                  : lollipop::settings::Source::kDefault),
          "Explicit native settings apply while missing values remain eligible for import");
    return 0;
  }
  if (mode == "--shader-settings") {
    configure_pc_settings(path);
    check(!lollipop::settings::Query<bool>("async_shader_compilation") &&
              lollipop::settings::GetFlagByName("render_target_path_d3d12") == "rov",
          "Direct launches wait for uncached shaders on the precompilable renderer");
    lollipop::settings::SetFlagFromCommandLine("async_shader_compilation", "true");
    lollipop::settings::SetFlagFromCommandLine("render_target_path_d3d12", "rtv");
    configure_pc_settings(path);
    check(lollipop::settings::Query<bool>("async_shader_compilation") &&
              lollipop::settings::GetFlagByName("render_target_path_d3d12") == "rtv",
          "Explicit shader and renderer launch settings win");
    return 0;
  }
  if (mode == "--retired-fps") {
    std::filesystem::create_directories(path.parent_path());
    for (const int retired : {90, 120}) {
      check(bool(REX_SETTINGS().Reset("lollipop.fps")), "Reset the previous cap");
      std::ofstream(path) << "lollipop_fps = \"" << retired << "\"\n";
      configure_pc_settings(path);
      check(lollipop::settings::GetFlagSource("lollipop_fps") == SettingLayer::kFile &&
                lollipop::settings::Query<int32_t>("lollipop_fps") == 60,
            "Retired FPS caps migrate to a saved 60 FPS preference");
    }
    return 0;
  }
  if (!mode.empty()) {
    std::filesystem::create_directories(path.parent_path());
    const bool duplicate = mode == "--duplicate";
    const bool legacy60 = mode == "--legacy-60";
    const bool precedence = mode == "--fps-precedence";
    check(duplicate || legacy60 || precedence || mode == "--legacy", "Unknown settings test");
    if (precedence)
      lollipop::settings::SetFlagFromCommandLine("lollipop_fps", "60");
    {
      std::ofstream file(path);
      file << "vsync = \"false\"\n";
      if (legacy60)
        file << "resolution_scale = \"8\"\n"
             << "left_stick_deadzone_percentage = 1\nright_stick_deadzone_percentage = \"0.995\"\n";
      if (duplicate)
        file << "lollipop_music_volume = \"6\"\nlollipop_music_volume = \"4\"\n";
      else
        file << "lollipop_60fps = \"" << (legacy60 ? "true" : "false") << "\"\n";
    }
    configure_pc_settings(path);
    if (legacy60)
      check(lollipop::settings::GetFlagByName("resolution_scale_x") == "7" &&
                lollipop::settings::GetFlagByName("resolution_scale_y") == "7" &&
                lollipop::settings::Query<double>("left_stick_deadzone_percentage") == 0.99 &&
                lollipop::settings::Query<double>("right_stick_deadzone_percentage") == 0.99,
            "Legacy deadzones above the SDK cap migrate without losing the profile");
    check(lollipop::settings::GetFlagByName("vsync") == (duplicate ? "true" : "false") &&
              lollipop::settings::GetFlagByName("lollipop_music_volume") == "10" &&
              lollipop::settings::GetFlagSource("lollipop_music_volume") ==
                  lollipop::settings::Source::kDefault,
          "Missing game settings stay eligible for native import; duplicate profiles cannot "
          "partially apply");
    if (!duplicate)
      check(lollipop::settings::GetFlagByName("lollipop_fps") ==
                    (precedence || legacy60 ? "60" : "30") &&
                lollipop::settings::GetFlagSource("lollipop_fps") ==
                    (precedence ? SettingLayer::kCommandLine : SettingLayer::kFile),
            "Legacy FPS profiles migrate and explicit FPS launch flags win");
    return 0;
  }

  check(std::string_view(lollipop::menu_text("Apply", "RUS")) == "Применить" &&
            std::string_view(lollipop::menu_text("Apply", "JPN")) == "決定",
        "Localize the settings actions in Cyrillic and Japanese");
  check(std::string_view(lollipop::menu_text("Mouse sensitivity", "ESM")).contains("mouse") &&
            std::string_view(lollipop::menu_text("Mouse sensitivity", "ESN")).contains("ratón"),
        "Use regional Spanish input terminology");
  for (auto locale : {"INT", "DEU", "ESM", "ESN", "FRA", "ITA", "PTB", "RUS", "JPN"}) {
    check(std::string_view(lollipop::menu_text("Revert in {}s.", locale)).contains("{}"),
          "Keep the countdown placeholder in every translation");
    check(std::string_view(lollipop::menu_text("FXAA", locale)) == "FXAA",
          "Keep technical values intact");
  }
  for (const auto& option : pc_settings())
    if (std::string_view(option.name) == "lollipop_language" ||
        std::string_view(option.name) == "lollipop_voice_language")
      check(option.page == -1 && option.choices.empty(),
            "Restart-only language selectors belong in the launcher");
  check(validate_pc_edits(values), "Recommended profile validates");
  check(lollipop::requires_restart("resolution_scale", "vulkan") &&
            !lollipop::requires_restart("resolution_scale", "d3d12") &&
            lollipop::requires_restart("lollipop_language", "d3d12"),
        "Only D3D12 supports changing render resolution without a restart");
  check(values.at("lollipop_shadow_resolution") == "0" &&
            lollipop::settings::Query<int32_t>("lollipop_shadow_resolution") == 0,
        "Existing profiles retain original shadow resolution by default");
  for (const auto* name : {"lollipop_film_grain", "lollipop_depth_of_field", "lollipop_vignette"})
    check(values.at(name) == "true" && lollipop::settings::Query<bool>(name),
          "Missing effect settings preserve the original rendering");
  auto& paths = REX_PATHS();
  check(paths.user_root.SetText(SettingLayer::kTitle, "legacy user").has_value(),
        "Accept the legacy user directory default");
  check(paths.cache_root.SetText(SettingLayer::kTitle, "{app.user_root}/cache").has_value(),
        "Accept the legacy cache directory default");
  check(paths.user_root.SetText(SettingLayer::kCommandLine, "profile \xD0\x96").has_value(),
        "Accept a UTF-8 user directory from the command line");
  const std::filesystem::path unicode_user(u"profile \u0416");
  check(paths.user_root.Get() == unicode_user && paths.cache_root.Get() == unicode_user / "cache",
        "The explicit user directory and derived cache path round trip");

  std::string error;
  for (const char* resolution : {"256", "512", "1024"}) {
    values["lollipop_shadow_resolution"] = resolution;
    check(validate_pc_edits(values), "Accept every supported shadow resolution");
  }
  values["lollipop_language"] = "JPN";
  values["lollipop_voice_language"] = "INT";
  values["lollipop_sfx_volume"] = "7";
  if (!path.parent_path().empty())
    std::filesystem::create_directories(path.parent_path());
  std::ofstream(path) << "lollipop_language=DEU\nmnk_sensitivity=29\nvsync=true\nvsync=false\n";
  const auto malformed = read();
  check(!save_pc_settings(path, values, error) && !error.empty() && read() == malformed,
        "A full save without launch overrides must preserve a malformed profile");
  std::ofstream(path) << "lollipop_language=DEU\nmnk_sensitivity=29\nvsync=false\n";
  check(save_pc_settings(path, values, error), "Save selected profile");
  const std::pair<const char*, const char*> invalid_values[] = {
      {"mnk_sensitivity", "nan"},
      {"mnk_sensitivity", "51"},
      {"mnk_sensitivity", "0"},
      {"left_stick_deadzone_percentage", "-0.01"},
      {"left_stick_deadzone_percentage", "1"},
      {"right_stick_deadzone_percentage", "0.995"},
      {"right_stick_deadzone_percentage", "1.01"},
      {"window_width", "639"},
      {"window_width", "8193"},
      {"window_height", "479"},
      {"window_height", "8193"},
      {"resolution_scale", "0"},
      {"resolution_scale", "8"},
      {"anisotropic_override", "-2"},
      {"anisotropic_override", "6"},
      {"lollipop_music_volume", "11"},
      {"lollipop_music_volume", "+6"},
      {"mnk_sensitivity", "+1.0"},
      {"window_width", "+1920"},
      {"lollipop_sfx_volume", "-1"},
      {"lollipop_music_volume", "5.5"},
      {"lollipop_subtitles", "maybe"},
      {"lollipop_language", "ENG"},
      {"lollipop_language", "JPN -exec=bad"},
      {"lollipop_voice_language", "RUS"},
      {"lollipop_voice_language", "JPN -exec=bad"},
      {"lollipop_fps", "45"},
      {"lollipop_fps", "90"},
      {"lollipop_fps", "120"},
      {"lollipop_fps", "121"},
      {"lollipop_fps", "90.5"},
      {"lollipop_shadow_resolution", "-1"},
      {"lollipop_shadow_resolution", "2048"},
      {"lollipop_shadow_resolution", "512.0"},
      {"lollipop_shadow_resolution", "300"},
      {"lollipop_film_grain", "2"},
      {"lollipop_depth_of_field", "2"},
      {"lollipop_vignette", "2"},
      {"swap_post_effect", "dlss"},
      {"window_height", "-1"},
      {"vsync", "true\nsecret = 1"}};
  for (const auto& [name, bad] : invalid_values) {
    auto invalid = values;
    invalid[name] = bad;
    check(!save_pc_settings(path, invalid, error), "Reject invalid input before saving");
  }
  auto unknown = values;
  unknown.erase("vsync");
  unknown["game_data_root"] = "unexpected";
  check(!validate_pc_edits(unknown), "Only curated settings can be saved");
  {
    std::ofstream file(path, std::ios::app);
    file << "lollipop_gpu_backend = \"vulkan\"\n";
  }
  lollipop::settings::SetFlagFromCommandLine("window_width", "1920");
  (void)REX_SETTINGS().SetText(SettingLayer::kCommandLine, "resolution_scale", "3");
  lollipop::settings::SetFlagFromCommandLine("resolution_scale_y", "4");
  configure_pc_settings(path);
  check(lollipop::settings::GetFlagByName("resolution_scale_x") == "3" &&
            lollipop::settings::GetFlagByName("resolution_scale_y") == "4",
        "Legacy uniform scale overrides the profile and preserves an explicit per-axis value");
  check(lollipop::settings::GetFlagByName("window_width") == "1920", "Explicit launch flag wins");
  check(lollipop::settings::GetFlagByName("swap_post_effect") == "fxaa",
        "Graphics profile round trips");
  check(lollipop::settings::GetFlagByName("lollipop_shadow_resolution") == "1024",
        "Shadow resolution round trips");
  check(lollipop::settings::GetFlagByName("lollipop_language") == "JPN",
        "Text language round trips");
  check(lollipop::settings::GetFlagByName("lollipop_voice_language") == "INT",
        "Audio language round trips independently of text");
  check(lollipop::settings::Query<int32_t>("window_height") == 1440,
        "Invalid writes preserved the last good file");
  check(lollipop::settings::GetFlagByName("lollipop_sfx_volume") == "7",
        "Retired renderer selection must not discard the remaining profile");
  check(save_pc_settings(path, lollipop::read_pc_settings(), error), "Save migrated profile");
  check(!read().contains("lollipop_gpu_backend"),
        "Saving settings removes the retired renderer selection");
  {
    std::ofstream file(path);
    file << "audio_mute = \"true\"\nwindow_height = \"-1\"\n";
  }
  const auto mute = lollipop::settings::GetFlagByName("audio_mute");
  configure_pc_settings(path);
  check(lollipop::settings::GetFlagByName("audio_mute") == mute,
        "Malformed profile cannot partially apply");
  check(lollipop::settings::Query<int32_t>("window_height") == 1440,
        "Malformed profile leaves valid settings intact");
  auto set_scale = [](std::string_view value) {
    check(lollipop::settings::SetFlagByName("resolution_scale", value), "Request render scale");
  };
  set_scale("2");
  set_scale("3");
  const auto pending = rex::gpu::GetResolutionScaleRevision();
  set_scale("1");
  check(!rex::gpu::SetResolutionScale("2", "2", pending) &&
            lollipop::settings::GetFlagByName("resolution_scale_x") == "1" &&
            lollipop::settings::GetFlagByName("resolution_scale_y") == "1",
        "An older failed graphics rebuild cannot replace a newer resolution");
  set_scale("3");
  check(!rex::gpu::SetResolutionScale("2", "2", pending),
        "Selecting the same scale again starts a separate request");
  const auto latest = rex::gpu::GetResolutionScaleRevision();
  check(rex::gpu::SetResolutionScale("1", "2", latest) &&
            lollipop::settings::GetFlagByName("resolution_scale_x") == "1" &&
            lollipop::settings::GetFlagByName("resolution_scale_y") == "2",
        "A matching failure restores the previous pair of axes");
} catch (const std::exception& error) {
  std::cerr << error.what() << '\n';
  return 1;
}
