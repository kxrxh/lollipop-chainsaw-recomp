#include "game/asset_file.h"

#include <atomic>
#include <fstream>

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

static std::filesystem::path temporary_asset_path(const std::filesystem::path& target) {
#ifdef _WIN32
  const auto pid = GetCurrentProcessId();
#else
  const auto pid = getpid();
#endif
  static std::atomic<uint64_t> next{};
  auto path = target;
  path += "." + std::to_string(pid) + "." + std::to_string(next++) + ".tmp";
  return path;
}

void publish_file(const std::filesystem::path& path, std::span<const uint8_t> data) {
  namespace fs = std::filesystem;
  if (!path.parent_path().empty())
    fs::create_directories(path.parent_path());
  const auto temporary = temporary_asset_path(path);
  std::ofstream file(temporary, std::ios::binary | std::ios::noreplace);
  if (!file)
    throw std::runtime_error("Could not create temporary file: " + temporary.string());
  try {
    file.write(reinterpret_cast<const char*>(data.data()), data.size());
    file.close();
    if (!file)
      throw std::runtime_error("Could not write file: " + temporary.string());
#ifdef _WIN32
    for (unsigned attempt = 0;; ++attempt) {
      if (MoveFileExW(temporary.c_str(), path.c_str(),
                      MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH))
        return;
      const auto code = GetLastError();
      // Windows also reports access denied while a reader blocks replacement.
      if (attempt == 9 || (code != ERROR_SHARING_VIOLATION && code != ERROR_LOCK_VIOLATION &&
                           code != ERROR_ACCESS_DENIED))
        throw fs::filesystem_error("Could not replace file", path,
                                   std::error_code(code, std::system_category()));
      Sleep(25);
    }
#else
    fs::rename(temporary, path);
#endif
  } catch (...) {
    std::error_code ignored;
    fs::remove(temporary, ignored);
    throw;
  }
}
} // namespace lollipop
