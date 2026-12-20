#include <array>
#include <chrono>
#include <cstdint>
#include <filesystem>
#include <fstream>
#include <future>
#include <iostream>
#include <memory>
#include <stdexcept>
#include <vector>

#include <rex/gpu/pipeline_creation.h>
#include <rex/gpu/pipeline_observations.h>
#include <rex/platform/file.h>

namespace {
void check(bool value, const char* message) {
  if (!value)
    throw std::runtime_error(message);
}

void check_publication(bool succeed) {
  using Creation = rex::gpu::PipelineCreation<int>;
  using Status = Creation::Status;
  Creation creation;
  check(creation.GetStatus(false) == Status::kPending && !creation.Get(), "Initial state");
  std::promise<void> started;
  auto waiter = std::async(std::launch::async, [&] {
    started.set_value();
    return creation.GetStatus(true);
  });
  started.get_future().wait();
  const auto pending = waiter.wait_for(std::chrono::milliseconds(2));
  int pipeline = 42;
  creation.Publish(succeed ? &pipeline : nullptr);
  check(pending == std::future_status::timeout, "A synchronous draw must wait for creation");
  const auto expected = succeed ? Status::kReady : Status::kFailed;
  check(waiter.get() == expected && creation.GetStatus(false) == expected, "Published status");
  check(creation.Get() == (succeed ? &pipeline : nullptr), "Published pipeline");
}

void check_workers() {
  struct Worker {
    bool named = false;
    void SetName(const char*) { named = true; }
  };
  std::vector<std::unique_ptr<Worker>> workers;
  for (size_t stop : {0, 2, 4}) {
    const bool success = rex::gpu::StartPipelineWorkers(workers, 4, "test", [stop](size_t i) {
      return i < stop ? std::make_unique<Worker>() : nullptr;
    });
    check(success == (stop == 4) && workers.size() == stop, "Partial worker pool");
    for (const auto& worker : workers)
      check(worker && worker->named, "Only live threads should be named and retained");
  }
}

void check_storage_errors(const std::filesystem::path& path) {
  using namespace rex::platform;
  std::fstream file;
  check(OpenStorageFile(file, path), "Create pipeline storage");
  AppendStorageFile(file, "abcd", 4);
  check(file.flush().good(), "Flush the initial record");
  file.setstate(std::ios::badbit);
  AppendStorageFile(file, "lost", 4);
  ResetStorageFile(file, path, 0);
  check(!file && std::filesystem::file_size(path) == 4, "Reopen must not hide a write failure");
  file.close();
  check(OpenStorageFile(file, path), "Start a new generation");
  char bytes[8]{};
  check(ReadStorageFile(file, bytes, 8) == 4 && file.eof(), "Short read at end of storage");
  ResetStorageFile(file, path, 2);
  check(file && std::filesystem::file_size(path) == 2, "Repair a partial tail after EOF");
  ResetStorageFile(file, path.parent_path(), 0);
  check(!file && !file.is_open(), "Failed resize must leave storage unusable");
  std::filesystem::remove(path);
}

void check_observations() {
  namespace fs = std::filesystem;
  const auto directory =
      fs::current_path() / "pipeline-observations-test" /
      std::to_string(std::chrono::steady_clock::now().time_since_epoch().count());
  check(fs::create_directories(directory), "Isolated fixture directory");
  const auto storage = directory / "game.rov.d3d12.xpso";
  check_storage_errors(storage);
  const auto observed = directory / "game.rov.d3d12.observed";
  constexpr uint64_t hash = 0x0807060504030201ull;
  rex::gpu::PipelineObservations log;
  check(log.Open(storage, true) && log.Flush(), "Open empty observations");
  check(fs::file_size(observed) == 0, "Preloading alone records no draws");
  check(log.Record(hash) && log.Record(hash) && log.Flush(), "Record a ready pipeline");
  log.Close();
  {
    std::ifstream input(observed, std::ios::binary);
    std::array<char, 8> bytes{};
    input.read(bytes.data(), bytes.size());
    check(bytes == std::array<char, 8>{1, 2, 3, 4, 5, 6, 7, 8}, "Little endian hash");
    check(fs::file_size(observed) == 8, "Repeated draws must not duplicate keys");
  }
  std::ofstream(observed, std::ios::app | std::ios::binary).put('x');
  check(log.Open(storage, false) && log.Record(hash) && log.Record(42),
        "Reopen after a torn write");
  log.Close();
  check(fs::file_size(observed) == 16, "Preserve complete records across runs");
  check(log.Open(storage, true), "Reset observations with pipeline cache");
  log.Close();
  check(fs::file_size(observed) == 0, "No stale records after a reset");
  fs::remove(observed);
  fs::remove(directory);
}
} // namespace

int main() try {
  check_publication(false);
  check_publication(true);
  check_workers();
  check_observations();
} catch (const std::exception& error) {
  std::cerr << error.what() << '\n';
  return 1;
}
