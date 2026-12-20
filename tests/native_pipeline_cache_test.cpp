#include <algorithm>
#include <array>
#include <chrono>
#include <filesystem>
#include <format>
#include <fstream>
#include <iostream>
#include <stdexcept>
#include <thread>
#include <vector>

#include <rex/gpu/native_pipeline_cache.h>

namespace {
void check(bool value, const char* message) {
  if (!value)
    throw std::runtime_error(message);
}
} // namespace

int main(int argc, char** argv) try {
  check(argc == 2, "Expected an isolated cache test directory");
  const auto root = std::filesystem::path(argv[1]) /
                    std::to_string(std::chrono::steady_clock::now().time_since_epoch().count());
  rex::gpu::NativePipelineCache cache;
  const std::vector<uint8_t> blob{1, 3, 5, 7, 9};
  check(cache.Load(42).empty() && !cache.Store(42, blob), "Disabled cache must be harmless");
  cache.SetDirectory(root / "device-driver-build-a");
  check(cache.Store(42, blob), "Persist a native PSO");
  {
    rex::gpu::NativePipelineCache next_process;
    next_process.SetDirectory(root / "device-driver-build-a");
    check(next_process.Load(42) == blob, "Reuse persisted data through a new cache instance");
  }
  check(cache.Load(43).empty(), "A different pipeline must miss");
  cache.SetDirectory(root / "device-driver-build-b");
  check(cache.Load(42).empty(), "A different device, driver or SDK must miss");
  cache.SetDirectory(root / "device-driver-build-a");
  const auto file = root / "device-driver-build-a" / std::format("{:016X}.pso", 42);
  std::ifstream input(file, std::ios::binary);
  const std::vector<uint8_t> valid((std::istreambuf_iterator<char>(input)), {});
  input.close();
  auto corrupt = [&](auto mutate, const char* message) {
    auto bytes = valid;
    mutate(bytes);
    check(bool(rex::platform::WriteHostFile(file, std::span<const uint8_t>(bytes))),
          "Write malformed cache fixture");
    check(cache.Load(42).empty(), message);
  };
  corrupt([](auto& b) { b.back() ^= 1; }, "Reject a damaged payload");
  corrupt([](auto& b) { b[0] ^= 1; }, "Reject another cache format");
  corrupt([](auto& b) { b[8] ^= 1; }, "Reject a blob belonging to another pipeline");
  corrupt([](auto& b) { std::fill(b.begin() + 16, b.begin() + 24, 255); },
          "Reject an oversized declared length before allocating");
  corrupt([](auto& b) { b.pop_back(); }, "Reject a truncated payload");
  corrupt([](auto& b) { b.resize(16); }, "Reject an interrupted header write");
  check(cache.Store(42, blob) && cache.Load(42) == blob, "Replace a damaged cache atomically");
  check(!cache.Store(42, {}) && cache.Load(42) == blob, "An empty write preserves the valid cache");
  std::vector<std::jthread> writers;
  std::array<bool, 8> saved{};
  for (size_t i = 0; i < saved.size(); ++i)
    writers.emplace_back([&, i] { saved[i] = cache.Store(100 + i, blob); });
  writers.clear();
  for (size_t i = 0; i < saved.size(); ++i)
    check(saved[i] && cache.Load(100 + i) == blob, "Creation threads persist independent PSOs");
  const auto blocked = root / "not-a-directory";
  check(bool(rex::platform::WriteHostFile(blocked, "file")), "Create unwritable cache fixture");
  cache.SetDirectory(blocked / "cache");
  check(!cache.Store(42, blob) && cache.Load(42).empty(), "An unavailable cache is a normal miss");
  const auto local = root / "shaders/local";
  const auto prior = local / "565707D0-1111111111111111-2222222222222222";
  const auto current = local / "565707D0-1111111111111111-3333333333333333";
  const auto old_blob = prior / "000000000000002A.pso";
  const auto unrelated = prior / "000000000000002B.pso";
  cache.SetDirectory(prior);
  check(cache.Store(42, blob), "Write an older native generation");
  std::ofstream(unrelated) << "unrelated";
  std::ofstream(prior / "recording.xpso") << "recorded";
  cache.SetDirectory(current);
  check(std::filesystem::exists(old_blob), "Keep recently used native generations");
  const auto stale = std::filesystem::file_time_type::clock::now() - std::chrono::days(15);
  for (const auto& path : {old_blob, unrelated, prior / "recording.xpso", prior})
    std::filesystem::last_write_time(path, stale);
  rex::gpu::NativePipelineCache next;
  next.SetDirectory(current);
  check(!std::filesystem::exists(old_blob) && std::filesystem::exists(unrelated) &&
            std::filesystem::exists(prior / "recording.xpso"),
        "Retire only recognized stale native blobs from other identities");
  std::filesystem::remove_all(root);
} catch (const std::exception& error) {
  std::cerr << error.what() << '\n';
  return 1;
}
