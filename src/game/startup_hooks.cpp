#include "startup_hooks.h"

#include <atomic>
#include <cstddef>
#include <rex/kernel/heap.h>
#include <rex/kernel/thread_state.h>
#include <rex/logging/log_category.h>
#include <rex/memory/endian.h>
#include <vector>
#ifdef _WIN32
#include <windows.h>
#else
#include <fcntl.h>
#include <unistd.h>
#endif

namespace lollipop {
namespace {
std::atomic<uint32_t> startup_live_check{};
} // namespace

bool prefetch_recompiled_code() {
#ifdef _WIN32
  auto* module = reinterpret_cast<std::byte*>(GetModuleHandleW(nullptr));
  std::vector<WIN32_MEMORY_RANGE_ENTRY> ranges;
  size_t bytes = 0;
  MEMORY_BASIC_INFORMATION region{};
  constexpr DWORD executable =
      PAGE_EXECUTE | PAGE_EXECUTE_READ | PAGE_EXECUTE_READWRITE | PAGE_EXECUTE_WRITECOPY;
  for (auto* address = module;
       module && VirtualQuery(address, &region, sizeof(region)) == sizeof(region) &&
       region.AllocationBase == module;
       address = static_cast<std::byte*>(region.BaseAddress) + region.RegionSize) {
    if (region.State == MEM_COMMIT && (region.Protect & executable) &&
        !(region.Protect & (PAGE_GUARD | PAGE_NOACCESS))) {
      ranges.push_back({region.BaseAddress, region.RegionSize});
      bytes += region.RegionSize;
    }
  }
  // Demand paging the large translated executable can stall first-use moves and effects.
  if (ranges.empty() ||
      !PrefetchVirtualMemory(GetCurrentProcess(), ranges.size(), ranges.data(), 0)) {
    REXLOG_WARN("Could not prefetch recompiled code (Windows error {})", GetLastError());
    return false;
  }
  REXLOG_INFO("Prefetched {} MiB of recompiled code", bytes / (1024 * 1024));
  return true;
#else
  const int fd = open("/proc/self/exe", O_RDONLY | O_CLOEXEC);
  if (fd < 0)
    return false;
  const int result = posix_fadvise(fd, 0, 0, POSIX_FADV_WILLNEED);
  close(fd);
  return result == 0;
#endif
}

void set_startup_live_check(uint32_t function) { startup_live_check.store(function); }

bool skip_startup_live_check(uint32_t caller, PPCRegister& result) {
  const auto function = startup_live_check.load();
  if (!function || caller != function)
    return false;
  // Only XBLCheck_Start takes its completed path; the actual login remains offline.
  result.u64 = 1;
  REXLOG_INFO("Skipped startup Xbox LIVE connection check");
  return true;
}
} // namespace lollipop

bool lollipop_skip_startup_live_check(PPCRegister& frame, PPCRegister& result) {
  const auto* memory = rex::kernel::ThreadState::Get()->GetAddressSpace();
  const auto caller = rex::memory::load_and_swap<uint32_t>(
      memory->TranslateVirtual(frame.u32 + 16)); // FFrame::Node.
  return lollipop::skip_startup_live_check(caller, result);
}

bool lollipop_transition_object_missing(PPCRegister& object) { return object.u32 == 0; }
