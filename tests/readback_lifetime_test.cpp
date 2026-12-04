#include <array>
#include <cstdint>
#include <iostream>

#include <rex/gpu/readback_lifetime.h>

int main() {
  struct eviction_case {
    uint64_t last_used, completed, age_floor;
    bool over_capacity, expected;
  };
  constexpr std::array cases{
      eviction_case{0, 0, 0, true, false},       eviction_case{100, 99, 200, true, false},
      eviction_case{100, 100, 200, true, false}, eviction_case{100, 100, 200, false, false},
      eviction_case{100, 101, 0, true, true},    eviction_case{100, 101, 0, false, false},
      eviction_case{39, 101, 40, false, true},   eviction_case{40, 101, 40, false, false},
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
