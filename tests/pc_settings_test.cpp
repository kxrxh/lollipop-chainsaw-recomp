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

#include <rex/path_settings.h>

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
using lollipop::validate_pc_settings;

int main(int argc, char** argv) try {
  check(std::string_view(lollipop::menu_text("Apply", "RUS")) == "Применить" &&
            std::string_view(lollipop::menu_text("Apply", "JPN")) == "決定",
        "Localize the settings actions in Cyrillic and Japanese");
  check(std::string_view(lollipop::menu_text("Mouse sensitivity", "ESM")) !=
            lollipop::menu_text("Mouse sensitivity", "ESN"),
        "Use regional Spanish input terminology");
  for (auto locale : {"INT", "DEU", "ESM", "ESN", "FRA", "ITA", "PTB", "RUS", "JPN"}) {
    check(std::string_view(lollipop::menu_text("Revert in {}s.", locale)).find("{}") !=
              std::string_view::npos,
          "Keep the countdown placeholder in every translation");
    check(std::string_view(lollipop::menu_text("FXAA", locale)) == "FXAA",
          "Keep technical values intact");
  }

  check(argc == 2 || argc == 3, "Expected test config path");
  lollipop::testing::settings_fixture fixture;
  fixture.add("async_shader_compilation", "true");
  fixture.add("render_target_path_d3d12", "");
  fixture.add("window_height", "720");
  fixture.add("resolution_scale_y", "1");
  for (const auto& option : pc_settings())
    fixture.add(option.name, option.recommended);
  for (const auto& option : pc_settings())
    if (std::string_view(option.name) == "lollipop_language" ||
        std::string_view(option.name) == "lollipop_voice_language")
      check(option.page == -1, "Restart-only language selectors belong in the launcher");
  pc_values values;
  for (const auto& setting : pc_settings())
    values[setting.name] = setting.recommended;
  values["window_height"] = "1440";
  check(validate_pc_settings(values), "Recommended profile validates");
  check(values.contains("lollipop_shadow_resolution") &&
            values.at("lollipop_shadow_resolution") == "0",
        "Existing profiles retain original shadow resolution by default");
  for (const auto* name : {"lollipop_film_grain", "lollipop_depth_of_field", "lollipop_vignette"})
    check(values.at(name) == "true" && lollipop::settings::Query<bool>(name),
          "Missing effect settings preserve the original rendering");
  const std::filesystem::path path = argv[1];
  if (argc == 3 && std::string_view(argv[2]) == "--save-locks") {
    std::string error;
    check(save_pc_settings(path, values, error), "Create the initial settings file");
    auto read = [&] {
      std::ifstream file(path);
      return std::string(std::istreambuf_iterator<char>(file), {});
    };
#ifdef _WIN32
    auto lock = [&] {
      const auto handle = CreateFileW(path.c_str(), GENERIC_READ, FILE_SHARE_READ, nullptr,
                                      OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, nullptr);
      check(handle != INVALID_HANDLE_VALUE, "Hold a settings reader without delete sharing");
      held_settings.reset(handle);
      replace_calls = 0;
    };
    const auto original = read();
    values["lollipop_fps"] = "30";
    lock();
    release_after = 4;
    check(save_pc_settings(path, values, error), "Saving must survive a temporary reader lock");
    check(replace_calls >= 4 && error.empty() &&
              read().find("lollipop_fps = \"30\"") != std::string::npos,
          "One save publishes the new settings after the lock clears");
    check(read() != original, "The requested changes were saved");
    const auto saved = read();
    values["lollipop_fps"] = "60";
    lock();
    release_after = 0;
    check(!save_pc_settings(path, values, error) && replace_calls == 10,
          "A persistent lock stops after the bounded retry budget");
    check(read() == saved, "A persistent lock preserves the previous file");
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
  if (argc == 3 && (std::string_view(argv[2]) == "--launcher-profile" ||
                    std::string_view(argv[2]) == "--launcher-profile-minimum" ||
                    std::string_view(argv[2]) == "--launcher-profile-maximum")) {
    const bool minimum = std::string_view(argv[2]) == "--launcher-profile-minimum";
    const bool maximum = std::string_view(argv[2]) == "--launcher-profile-maximum";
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
            std::tuple{"resolution_scale", "1", "8"}, std::tuple{"anisotropic_override", "-1", "5"},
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
          std::tuple{"left_stick_deadzone_percentage", 0.25f, 0.0f, 1.0f},
          std::tuple{"right_stick_deadzone_percentage", 0.5f, 0.0f, 1.0f}})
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
  if (argc == 3 && (std::string_view(argv[2]) == "--shader-default" ||
                    std::string_view(argv[2]) == "--shader-cli")) {
    const bool explicit_async = std::string_view(argv[2]) == "--shader-cli";
    if (explicit_async)
      lollipop::settings::SetFlagFromCommandLine("async_shader_compilation", "true");
    if (explicit_async)
      lollipop::settings::SetFlagFromCommandLine("render_target_path_d3d12", "rtv");
    configure_pc_settings(path);
    check(lollipop::settings::Query<bool>("async_shader_compilation") == explicit_async,
          "Wait for uncached shaders by default; explicit diagnostic launch flag wins");
    check(lollipop::settings::GetFlagByName("render_target_path_d3d12") ==
              (explicit_async ? "rtv" : "rov"),
          "Direct launches use the precompilable renderer; explicit diagnostic selection wins");
    return 0;
  }
  if (argc == 3) {
    std::filesystem::create_directories(path.parent_path());
    const bool duplicate = std::string_view(argv[2]) == "--duplicate";
    const bool legacy60 = std::string_view(argv[2]) == "--legacy-60";
    const bool precedence = std::string_view(argv[2]) == "--fps-precedence";
    const bool retired =
        std::string_view(argv[2]) == "--retired-90" || std::string_view(argv[2]) == "--retired-120";
    if (precedence)
      lollipop::settings::SetFlagFromCommandLine("lollipop_fps", "60");
    {
      std::ofstream file(path);
      file << "vsync = \"false\"\n";
      if (duplicate)
        file << "lollipop_music_volume = \"6\"\nlollipop_music_volume = \"4\"\n";
      else if (retired)
        file << "lollipop_fps = \"" << (std::string_view(argv[2]) == "--retired-90" ? "90" : "120")
             << "\"\n";
      else
        file << "lollipop_60fps = \"" << (legacy60 ? "true" : "false") << "\"\n";
    }
    configure_pc_settings(path);
    check(lollipop::settings::GetFlagByName("vsync") == (duplicate ? "true" : "false") &&
              lollipop::settings::GetFlagByName("lollipop_music_volume") == "10" &&
              lollipop::settings::GetFlagSource("lollipop_music_volume") ==
                  lollipop::settings::Source::kDefault,
          "Missing game settings stay eligible for native import; duplicate profiles cannot "
          "partially apply");
    check(lollipop::settings::GetFlagByName("lollipop_fps") == (precedence ? "60"
                                                                : legacy60 || duplicate || retired
                                                                    ? "60"
                                                                    : "30"),
          "Legacy FPS profiles migrate; explicit FPS launch flag wins");
    return 0;
  }
  auto& paths = REX_PATHS();
  using rex::SettingLayer;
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
  check(save_pc_settings(path, values, error), "Can write settings");
  for (const char* fps : {"30", "60"}) {
    auto selected = values;
    selected["lollipop_fps"] = fps;
    check(save_pc_settings(path, selected, error), "All frame limits can be saved");
  }
  for (const char* resolution : {"0", "256", "512", "1024"}) {
    auto selected = values;
    selected["lollipop_shadow_resolution"] = resolution;
    check(save_pc_settings(path, selected, error), "All shadow resolutions can be saved");
  }
  values["lollipop_shadow_resolution"] = "1024";
  values["lollipop_language"] = "JPN";
  values["lollipop_voice_language"] = "INT";
  values["lollipop_sfx_volume"] = "7";
  check(save_pc_settings(path, values, error), "Restore selected profile");
  const std::pair<const char*, const char*> invalid_values[] = {
      {"mnk_sensitivity", "nan"},
      {"mnk_sensitivity", "51"},
      {"mnk_sensitivity", "0"},
      {"left_stick_deadzone_percentage", "-0.01"},
      {"right_stick_deadzone_percentage", "1.01"},
      {"window_width", "639"},
      {"window_width", "8193"},
      {"window_height", "479"},
      {"window_height", "8193"},
      {"resolution_scale", "0"},
      {"resolution_scale", "9"},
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
  unknown["game_data_root"] = "unexpected";
  check(!validate_pc_settings(unknown), "Only curated settings can be saved");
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
  {
    std::ifstream file(path);
    const std::string saved((std::istreambuf_iterator<char>(file)), {});
    check(saved.find("lollipop_gpu_backend") == std::string::npos,
          "Saving settings removes the retired renderer selection");
  }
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
} catch (const std::exception& error) {
  std::cerr << error.what() << '\n';
  return 1;
}
