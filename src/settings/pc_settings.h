#pragma once

#include <filesystem>
#include <map>
#include <span>
#include <string>
#include <string_view>
#include <vector>

namespace lollipop {

struct pc_choice {
  const char* value;
  const char* label;
};
struct pc_setting {
  const char* name;
  const char* label;
  const char* help;
  const char* recommended;
  int page;
  std::vector<pc_choice> choices;
  float minimum = 0, maximum = 0, step = 0;
};
using pc_values = std::map<std::string, std::string>;

std::span<const pc_setting> pc_settings();
pc_values read_pc_settings();
bool validate_pc_edits(const pc_values& values);
bool requires_restart(std::string_view name, std::string_view driver);
bool restore_resolution_scale(const std::filesystem::path& path, std::string_view rejected,
                              std::string_view restored);
bool save_pc_settings(const std::filesystem::path& path, const pc_values& values,
                      std::string& error);
void configure_pc_settings(const std::filesystem::path& path);

} // namespace lollipop
