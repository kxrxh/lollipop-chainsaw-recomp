#include <array>
#include <cstdint>
#include <deque>
#include <iostream>
#include <utility>
#include <vector>

#include <rex/gpu/readback_lifetime.h>

namespace {

bool check_failed_wait() {
  using queue = std::deque<std::pair<uint64_t, unsigned>>;
  queue buffers, allocations;
  uint64_t current = 17;
  bool fence_available = false;
  auto submit = [&] {
    if (!fence_available)
      return false;
    ++current;
    return true;
  };
  if (rex::gpu::AwaitReadbackOrDefer(current, 4u, 5u, buffers, allocations, submit) ||
      buffers != queue{{17, 4}} || allocations != queue{{17, 5}})
    return false;

  // Retry the same open submission. Its resources remain live until the fence signals.
  fence_available = true;
  if (!submit() || current != 18 || buffers.front().first != 17 || allocations.front().first != 17)
    return false;
  // A submitted copy can also fail while waiting. The fence belongs to the old submission.
  if (rex::gpu::AwaitReadbackOrDefer(current, 6u, 7u, buffers, allocations,
                                     [&] {
                                       submit();
                                       return false;
                                     }) ||
      buffers != queue{{17, 4}, {18, 6}} || allocations != queue{{17, 5}, {18, 7}})
    return false;
  std::vector<unsigned> released;
  auto release = [&](unsigned handle) { released.push_back(handle); };
  auto complete = [&](uint64_t submission) {
    rex::gpu::ReleaseCompletedResources(buffers, submission, release);
    rex::gpu::ReleaseCompletedResources(allocations, submission, release);
  };
  complete(16);
  if (!released.empty())
    return false;
  complete(17);
  if (released != std::vector<unsigned>{4, 5})
    return false;
  complete(18);
  if (released != std::vector<unsigned>{4, 5, 6, 7})
    return false;

  return rex::gpu::AwaitReadbackOrDefer(current, 8u, 9u, buffers, allocations, submit) &&
         buffers.empty() && allocations.empty();
}

} // namespace

int main() {
  using rex::gpu::CanBeginSubmission;
  static_assert(!CanBeginSubmission(0, 1, false));
  static_assert(!CanBeginSubmission(1, 1, true));
  static_assert(!CanBeginSubmission(UINT64_MAX, 1, false));
  static_assert(CanBeginSubmission(1, 1, false));
  std::vector<uint32_t> drained;
  auto idle = [&](uint32_t family) { drained.push_back(family); };
  rex::gpu::DrainVulkanQueues(false, true, 1, 2, idle);
  rex::gpu::DrainVulkanQueues(true, true, 3, 3, idle);
  rex::gpu::DrainVulkanQueues(true, true, 4, 5, idle);
  if (drained != std::vector<uint32_t>{2, 3, 4, 5})
    return 2;
  using rex::gpu::IsD3D12QueueIdle;
  static_assert(IsD3D12QueueIdle(false, false, 0, 1));
  static_assert(!IsD3D12QueueIdle(true, false, 0, 1), "The first submission failed to close");
  static_assert(!IsD3D12QueueIdle(false, true, 0, 1), "A separate queue wait failed");
  static_assert(!IsD3D12QueueIdle(false, false, 0, 2), "The first submission is still running");
  static_assert(IsD3D12QueueIdle(false, false, 1, 2));

  using rex::gpu::GetResolveReadbackAction;
  using enum rex::gpu::ReadbackResolveMode;
  using enum rex::gpu::ResolveReadbackAction;
  // Three equal-length fast resolves. Only the first writer has finished.
  static_assert(GetResolveReadbackAction(kFast, false, 64, 0, 0, 0) == kWaitForCurrent);
  static_assert(GetResolveReadbackAction(kFast, true, 64, 64, 1, 1) == kUsePrevious);
  static_assert(GetResolveReadbackAction(kFast, true, 64, 64, 2, 1) == kWaitForCurrent);
  static_assert(GetResolveReadbackAction(kFast, true, 64, 64, 2, 2) == kUsePrevious);
  static_assert(GetResolveReadbackAction(kFast, true, 64, 48, 2, 2) == kWaitForCurrent);
  static_assert(GetResolveReadbackAction(kFast, true, 64, 64, 0, 2) == kWaitForCurrent);
  static_assert(GetResolveReadbackAction(kFast, true, 64, 64, 2, UINT64_MAX) == kWaitForCurrent);
  static_assert(GetResolveReadbackAction(kFull, true, 64, 64, 2, 2) == kWaitForCurrent);
  static_assert(GetResolveReadbackAction(kSome, true, 64, 64, 2, 1, false) == kWaitForCurrent);
  static_assert(GetResolveReadbackAction(kSome, true, 64, 64, 2, 1, true) == kSkip);
  static_assert(GetResolveReadbackAction(kSome, false, 64, 0, 0, 0) == kWaitForCurrent);
  static_assert(GetResolveReadbackAction(kDisabled, false, 64, 0, 0, 0) == kSkip);
  if (!check_failed_wait()) {
    std::cerr << "A failed readback lost or misidentified its submission resources\n";
    return 1;
  }

  struct range {
    uint32_t size_bytes;
  };
  constexpr uint32_t alignment = 16 * 1024 * 1024;
  constexpr auto single = rex::gpu::GetMemexportReadback(std::array{range{64}}, alignment);
  constexpr auto split =
      rex::gpu::GetMemexportReadback(std::array{range{16}, range{48}}, alignment);
  static_assert(single.size == 64 && single.allow_fast);
  static_assert(split.size == single.size && !split.allow_fast);
  static_assert(rex::gpu::GetMemexportReadback(std::array{range{UINT32_MAX}, range{2}}, 1).size ==
                0);
  static_assert(rex::gpu::GetMemexportReadback(std::array{range{UINT32_MAX}}, alignment).size == 0);
  static_assert(
      rex::gpu::GetMemexportReadback(std::array{range{UINT32_MAX - alignment + 1}}, alignment)
          .size == UINT32_MAX - alignment + 1);

  struct eviction_case {
    uint64_t last_used, completed, age_floor;
    bool over_capacity, expected;
  };
  constexpr std::array cases{
      eviction_case{0, 0, 0, true, false},     eviction_case{100, 99, 200, true, false},
      eviction_case{100, 100, 0, true, false}, eviction_case{100, 100, 200, false, false},
      eviction_case{100, 101, 0, true, true},  eviction_case{100, 101, 0, false, false},
      eviction_case{39, 101, 40, false, true}, eviction_case{40, 101, 40, false, false},
  };
  for (const auto& test : cases) {
    if (rex::gpu::CanEvictReadbackBuffer(test.last_used, test.completed, test.age_floor,
                                         test.over_capacity) != test.expected) {
      std::cerr << "Unsafe readback eviction: last used " << test.last_used << ", completed "
                << test.completed << ", capacity pressure " << test.over_capacity << '\n';
      return 1;
    }
  }
}
