#pragma once

#include <cstdint>
#include <filesystem>
#include <functional>
#include <iosfwd>
#include <span>
#include <string_view>
#include <vector>

namespace lollipop {
inline constexpr std::string_view pipeline_inventory_header =
    "lollipop-pipelines-v1 d3d12-rov 20261222";

struct shader_program {
  uint64_t hash = 0;
  bool vertex = false;
  std::vector<uint8_t> code;
};
using shader_progress = std::function<void(std::string_view, uint32_t, uint32_t)>;

std::vector<shader_program> scan_shader_containers(std::span<const uint8_t> data);
std::vector<shader_program> read_shader_library(std::span<const uint8_t> data);
uint32_t prepare_shader_inventory(const std::filesystem::path& game,
                                  const std::filesystem::path& cache, std::string_view inventory,
                                  const shader_progress& progress,
                                  std::span<const uint8_t> executable = {},
                                  bool d3d12_pipelines = true, bool exact_vertex_math = false,
                                  bool exact_texture_fetch = false);
void collect_shader_inventory(const std::filesystem::path& cache,
                              const std::filesystem::path& output, std::string_view coverage);
void discover_shader_pipelines(const std::filesystem::path& inventory,
                               std::span<const std::filesystem::path> recordings,
                               std::ostream& report);
void predict_shader_inventory(const std::filesystem::path& game,
                              const std::filesystem::path& inventory,
                              const std::filesystem::path& output, std::ostream& report,
                              bool all_candidates = false);
} // namespace lollipop
