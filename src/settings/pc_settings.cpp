#include "pc_settings.h"

#include "game/asset_file.h"
#include "profile_rules.h"
#include <algorithm>
#include <charconv>
#include <fstream>
#include <iomanip>
#include <optional>
#include <ranges>
#include <sstream>

#include "settings/runtime_settings.h"
#include <rex/logging/log_category.h>

namespace lollipop {

std::span<const pc_setting> pc_settings() {
  static const pc_setting settings[] = {
      {"lollipop_language",
       "Text language",
       "Menus and dialogue subtitles.",
       "INT",
       -1,
       {{"INT", "English"},
        {"DEU", "German"},
        {"ESM", "Spanish (Latin America)"},
        {"ESN", "Spanish"},
        {"FRA", "French"},
        {"ITA", "Italian"},
        {"PTB", "Portuguese (Brazil)"},
        {"RUS", "Russian"},
        {"JPN", "Japanese"}}},
      {"lollipop_voice_language",
       "Audio language",
       "Spoken dialogue. Uses voices included on your disc.",
       "auto",
       -1,
       {{"auto", "Game default"}, {"INT", "English"}, {"JPN", "Japanese"}}},
      {"window_width",
       "Window resolution",
       "Fullscreen uses desktop resolution.",
       "2560",
       0,
       {{"1280", "1280 x 720"},
        {"1600", "1600 x 900"},
        {"1920", "1920 x 1080"},
        {"2560", "2560 x 1440"},
        {"3840", "3840 x 2160"}}},
      {"fullscreen",
       "Display mode",
       "Windowed or borderless fullscreen.",
       "true",
       0,
       {{"false", "Windowed"}, {"true", "Borderless"}}},
      {"vsync",
       "Vertical sync",
       "Reduces screen tearing.",
       "true",
       0,
       {{"false", "Off"}, {"true", "On"}}},
      {"present_letterbox",
       "Keep aspect ratio",
       "Keeps the picture from stretching.",
       "true",
       0,
       {{"true", "Original proportions"}, {"false", "Stretch to window"}}},
      {"resolution_scale",
       "Render resolution",
       "Higher resolutions increase GPU usage.",
       "2",
       1,
       {{"1", "1280 x 720"}, {"2", "2560 x 1440"}, {"3", "3840 x 2160"}}},
      {"swap_post_effect",
       "Anti-aliasing",
       "Smooths jagged edges.",
       "fxaa",
       1,
       {{"none", "Off"}, {"fxaa", "FXAA"}, {"fxaa_extreme", "FXAA  /  Strong"}}},
      {"anisotropic_override",
       "Texture filtering",
       "Sharper textures at an angle.",
       "5",
       1,
       {{"-1", "Original"}, {"0", "Off"}, {"2", "2x"}, {"3", "4x"}, {"4", "8x"}, {"5", "16x"}}},
      {"lollipop_shadow_resolution",
       "Shadow resolution",
       "Sharper shadows use more GPU power.",
       "0",
       1,
       {{"0", "Original"}, {"256", "256 x 256"}, {"512", "512 x 512"}, {"1024", "1024 x 1024"}}},
      {"lollipop_fps",
       "Frame rate",
       "Maximum frame rate.",
       "60",
       1,
       {{"30", "30 FPS"}, {"60", "60 FPS"}}},
      {"present_dither",
       "Color dithering",
       "Reduces color banding.",
       "false",
       1,
       {{"false", "Off"}, {"true", "On"}}},
      {"lollipop_film_grain",
       "Film grain",
       "Shows the original film grain.",
       "true",
       5,
       {{"false", "Off"}, {"true", "Original"}}},
      {"lollipop_depth_of_field",
       "Depth of field",
       "Blurs objects outside the camera focus.",
       "true",
       5,
       {{"false", "Off"}, {"true", "Original"}}},
      {"lollipop_vignette",
       "Vignette",
       "Darkens the edges of the picture.",
       "true",
       5,
       {{"false", "Off"}, {"true", "Original"}}},
      {"mnk_mouse",
       "Mouse camera",
       "Control the camera with the mouse.",
       "true",
       3,
       {{"false", "Off"}, {"true", "On"}}},
      {"mnk_sensitivity",
       "Mouse sensitivity",
       "Mouse camera speed.",
       "18",
       3,
       {},
       0.01f,
       50.0f,
       0.5f},
      {"vibration",
       "Controller vibration",
       "Controller rumble.",
       "true",
       4,
       {{"false", "Off"}, {"true", "On"}}},
      {"left_stick_deadzone_percentage",
       "Movement deadzone",
       "Increase if movement drifts.",
       "0",
       4,
       {},
       0.0f,
       0.99f,
       0.01f},
      {"right_stick_deadzone_percentage",
       "Camera deadzone",
       "Increase if the camera drifts.",
       "0",
       4,
       {},
       0.0f,
       0.99f,
       0.01f},
      {"lollipop_music_volume", "Music volume", "Music loudness.", "10", 2, {}, 0, 10, 1},
      {"lollipop_sfx_volume",
       "Effects volume",
       "Sound effects and voice loudness.",
       "10",
       2,
       {},
       0,
       10,
       1},
      {"lollipop_subtitles",
       "Subtitles",
       "Show dialogue subtitles.",
       "false",
       2,
       {{"false", "Off"}, {"true", "On"}}},
      {"audio_mute",
       "Mute all audio",
       "Silence all game audio.",
       "false",
       2,
       {{"false", "Off"}, {"true", "On"}}},
      {"lollipop_camera_invert_y",
       "Camera up / down",
       "Vertical camera direction.",
       "false",
       3,
       {{"false", "Normal"}, {"true", "Inverted"}}},
      {"lollipop_camera_invert_x",
       "Camera left / right",
       "Horizontal camera direction.",
       "false",
       3,
       {{"false", "Normal"}, {"true", "Inverted"}}},
      {"lollipop_manual_aim",
       "Blaster aim",
       "Automatic targeting or manual aiming.",
       "false",
       3,
       {{"false", "Auto"}, {"true", "Manual"}}},
  };
  return settings;
}

pc_values read_pc_settings() {
  pc_values values;
  for (const auto& setting : pc_settings())
    values[setting.name] = lollipop::settings::GetFlagByName(setting.name);
  values["window_height"] = lollipop::settings::GetFlagByName("window_height");
  return values;
}

namespace {
bool validate_fields(const pc_values& values) {
  size_t checked = 0;
  std::istringstream rules(profile_rules);
  std::string line;
  while (std::getline(rules, line)) {
    std::istringstream rule(line);
    std::string name, kind;
    if (!(rule >> name >> kind))
      return false;
    const auto it = values.find(name);
    if (it == values.end())
      continue;
    ++checked;
    const auto& text = it->second;
    if (kind == "bool") {
      if (text != "true" && text != "false")
        return false;
    } else if (kind == "choice") {
      if (std::ranges::none_of(std::views::istream<std::string>(rule),
                               [&](const auto& choice) { return choice == text; }))
        return false;
    } else {
      auto within_range = [&](auto number) {
        decltype(number) low, high;
        const auto [end, error] = std::from_chars(text.data(), text.data() + text.size(), number);
        return error == std::errc{} && end == text.data() + text.size() && (rule >> low >> high) &&
               number >= low && number <= high;
      };
      if (kind == "int" ? !within_range(0) : kind != "float" || !within_range(0.0))
        return false;
    }
  }
  return checked == values.size();
}

// Parse only file entries. Runtime overrides can have wider ranges than the menu.
std::optional<pc_values> parse_profile(std::istream& file) {
  pc_values values;
  std::string line;
  while (std::getline(file, line)) {
    std::istringstream words(line);
    words >> std::ws;
    if (words.eof() || words.peek() == '#')
      continue;
    std::string name, value;
    if (!std::getline(words, name, '=') || !(words >> std::quoted(value)) ||
        !(words >> std::ws).eof())
      return std::nullopt;
    const auto key_end = name.find_last_not_of(" \t\r\n\v\f");
    if (key_end == std::string::npos)
      return std::nullopt;
    name.resize(key_end + 1);
    if (name == "lollipop_60fps") {
      if (value != "true" && value != "false")
        return std::nullopt;
      name = "lollipop_fps";
      value = value == "true" ? "60" : "30";
    }
    if (name == "lollipop_fps" && (value == "90" || value == "120"))
      value = "60";
    if (name == "resolution_scale" && value == "8")
      value = "7";
    if (name == "left_stick_deadzone_percentage" || name == "right_stick_deadzone_percentage") {
      double deadzone{};
      const auto [end, error] =
          std::from_chars(value.data(), value.data() + value.size(), deadzone);
      if (error == std::errc{} && end == value.data() + value.size() && deadzone > 0.99 &&
          deadzone <= 1.0)
        value = "0.99";
    }
    if (!values.emplace(name, value).second)
      return std::nullopt;
  }
  if (auto old = values.extract("lollipop_gpu_backend");
      old && old.mapped() != "any" && old.mapped() != "d3d12" && old.mapped() != "vulkan")
    return std::nullopt;
  if (!file.eof() || file.bad() || !validate_fields(values))
    return std::nullopt;
  return values;
}

pc_values profile_edits(pc_values values) {
  // Leave the underlying file value alone until the user actually edits the override.
  std::erase_if(values, [](const auto& entry) {
    const auto& [name, value] = entry;
    const auto* flag = settings::GetFlagInfo(name);
    if (!flag)
      return false;
    const auto current = flag->GetEntry();
    return settings::is_launch_override(current.layer) && current.text == value;
  });
  return values;
}

bool write_profile(const std::filesystem::path& path, const pc_values& values, std::string& error) {
  try {
    std::ostringstream file;
    file.exceptions(std::ios::failbit | std::ios::badbit);
    file << "# Lollipop Chainsaw PC settings\n";
    for (const auto& [name, value] : values)
      file << name << " = " << std::quoted(value) << '\n';
    const auto text = file.view();
    publish_file(path, {reinterpret_cast<const uint8_t*>(text.data()), text.size()});
    error.clear();
    return true;
  } catch (const std::exception& e) {
    REXLOG_ERROR("Could not save PC settings: {}", e.what());
    error = "Could not save settings. Previous settings were kept. Check that your user "
            "folder is writable and the settings file is not locked.";
    return false;
  }
}

} // namespace

bool validate_pc_edits(const pc_values& values) {
  if (values.size() != pc_settings().size() + 1 || !validate_fields(profile_edits(values)))
    return false;
  auto writable = [](std::string_view name, std::string_view value) {
    const auto* flag = settings::GetFlagInfo(name);
    return flag && !flag->IsFrozen() && flag->Check(value).has_value();
  };
  for (const auto& [name, value] : values) {
    if (settings::GetFlagByName(name) == value)
      continue;
    if (!writable(name, value) ||
        (name == "resolution_scale" && !writable("resolution_scale_y", value)))
      return false;
  }
  return true;
}

bool requires_restart(std::string_view name, std::string_view driver) {
  if (name == "resolution_scale")
    return driver != "d3d12";
  const auto* flag = settings::GetFlagInfo(name);
  return flag && flag->GetConstraints().mode == rex::SettingMode::kRequiresRestart;
}

bool save_pc_settings(const std::filesystem::path& path, const pc_values& values,
                      std::string& error) {
  auto edits = profile_edits(values);
  if (values.size() != pc_settings().size() + 1 || !validate_fields(edits)) {
    error = "Invalid settings. Nothing was saved.";
    return false;
  }
  if (edits.size() != values.size()) {
    std::ifstream file(path);
    if (file) {
      auto previous = parse_profile(file);
      if (!previous) {
        error = "Could not read the previous settings.";
        return false;
      }
      edits.merge(*previous);
    } else if (std::error_code ec; std::filesystem::exists(path, ec) || ec) {
      error = "Could not read the previous settings.";
      return false;
    }
  }
  return write_profile(path, edits, error);
}

bool restore_resolution_scale(const std::filesystem::path& path, std::string_view rejected,
                              std::string_view restored) {
  std::ifstream file(path);
  if (!file)
    return false;
  auto profile = parse_profile(file);
  file.close();
  if (!profile)
    return false;
  // A later edit must win over the delayed driver notification.
  auto scale = profile->find("resolution_scale");
  if (scale == profile->end() || scale->second != rejected)
    return true;
  scale->second = restored;
  std::string error;
  return validate_fields(*profile) && write_profile(path, *profile, error);
}

void configure_pc_settings(const std::filesystem::path& path) {
  using settings::Source;
  rex::SettingsBatch batch;
  auto set_from_layer = [](std::string_view name, std::string_view value, Source layer) {
    (void)REX_SETTINGS().SetText(layer, settings::setting_name(name), value);
  };
  // Explicit per-axis settings take precedence over the old uniform scale at the same layer.
  const auto* uniform = settings::GetFlagInfo("lollipop.resolution_scale");
  for (auto axis : {"resolution_scale_x", "resolution_scale_y"}) {
    if (settings::GetFlagSource(axis) < uniform->GetLayer())
      set_from_layer(axis, uniform->GetText(), uniform->GetLayer());
  }
  std::ifstream file(path);
  if (file) {
    if (auto profile = parse_profile(file)) {
      for (const auto& [name, value] : *profile) {
        set_from_layer(name, value, Source::kFile);
        if (name == "resolution_scale")
          set_from_layer("resolution_scale_y", value, Source::kFile);
      }
    } else {
      REXLOG_WARN("Ignoring invalid PC settings profile: {}", path.string());
    }
  }
  for (const auto& [name, value] : pc_values{{"window_width", "2560"},
                                             {"window_height", "1440"},
                                             {"resolution", "720p"},
                                             {"resolution_scale_x", "2"},
                                             {"resolution_scale_y", "2"},
                                             {"anisotropic_override", "5"},
                                             {"swap_post_effect", "none"},
                                             {"render_target_path_d3d12", "rov"},
                                             {"async_shader_compilation", "false"}}) {
    if (settings::GetFlagSource(name) == Source::kDefault)
      set_from_layer(name, value, Source::kTitle);
  }
}

} // namespace lollipop
