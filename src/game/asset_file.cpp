#include "game/asset_file.h"

#ifdef _WIN32
#include <windows.h>

#include <bcrypt.h>
#else
#include <openssl/sha.h>
#include <unistd.h>
#endif

namespace lollipop {
bool sha256(std::span<const uint8_t> bytes, std::array<uint8_t, 32>& digest) {
#ifdef _WIN32
  return bytes.size() <= ULONG_MAX &&
         BCryptHash(BCRYPT_SHA256_ALG_HANDLE, nullptr, 0, const_cast<uint8_t*>(bytes.data()),
                    static_cast<ULONG>(bytes.size()), digest.data(), digest.size()) >= 0;
#else
  return SHA256(bytes.data(), bytes.size(), digest.data()) != nullptr;
#endif
}

std::filesystem::path temporary_asset_path(const std::filesystem::path& target) {
#ifdef _WIN32
  const auto pid = GetCurrentProcessId();
#else
  const auto pid = getpid();
#endif
  auto path = target;
  path += "." + std::to_string(pid) + ".tmp";
  return path;
}
} // namespace lollipop
