#include <array>
#include <cstdint>
#include <deque>
#include <iostream>
#include <utility>
#include <vector>

#include <rex/gpu/frame_queue.h>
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
  static_assert(rex::gpu::kD3D12QueueFrames == 2);
  rex::gpu::FrameQueueWaits waits;
  for (uint64_t frame = 500; frame < 740; ++frame) {
    const auto offset = (frame - 500) % 120;
    if (waits.Record(frame, offset == 42 ? 90000 : 30000) != (offset == 0) ||
        waits.Due(frame) != (offset == 119)) {
      std::cerr << "A continuous GPU wait should log one example per 120 frames\n";
      return 1;
    }
    if (waits.Due(frame)) {
      if (waits.count != 120 || waits.peak_us != 90000 || waits.total_us != 3660000)
        return 1;
      waits = {};
    }
  }
  if (waits.Due(900) || !waits.Record(900, 26000) || !waits.Due(1019))
    return 1;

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
}
