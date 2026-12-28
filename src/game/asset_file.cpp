#include "game/asset_file.h"

#include <atomic>
#include <fstream>

#ifdef _WIN32
#include <windows.h>

#include <bcrypt.h>
#else
#ifdef __ANDROID__
#include <SDL3/SDL_system.h>
#include <algorithm>
#include <jni.h>
#include <rex/utility.h>
#else
#include <openssl/sha.h>
#endif
#include <unistd.h>
#endif

namespace lollipop {
bool sha256(std::span<const uint8_t> bytes, std::array<uint8_t, 32>& digest) {
#ifdef _WIN32
  return bytes.size() <= ULONG_MAX &&
         BCryptHash(BCRYPT_SHA256_ALG_HANDLE, nullptr, 0, const_cast<uint8_t*>(bytes.data()),
                    static_cast<ULONG>(bytes.size()), digest.data(), digest.size()) >= 0;
#elif defined(__ANDROID__)
  // Use Android's public digest provider. A bounded transfer buffer avoids a second
  // copy of the entire executable and keeps the total length independent of jsize.
  auto* env = static_cast<JNIEnv*>(SDL_GetAndroidJNIEnv());
  if (!env)
    return false;
  if (env->PushLocalFrame(8) != JNI_OK) {
    env->ExceptionClear();
    return false;
  }
  rex::ScopeGuard release([env] {
    if (env->ExceptionCheck())
      env->ExceptionClear();
    env->PopLocalFrame(nullptr);
  });
  const auto type = env->FindClass("java/security/MessageDigest");
  if (!type)
    return false;
  const auto create = env->GetStaticMethodID(type, "getInstance",
                                             "(Ljava/lang/String;)Ljava/security/MessageDigest;");
  if (!create)
    return false;
  const auto algorithm = env->NewStringUTF("SHA-256");
  if (!algorithm)
    return false;
  const auto hash = env->CallStaticObjectMethod(type, create, algorithm);
  if (env->ExceptionCheck() || !hash)
    return false;
  const auto update = env->GetMethodID(type, "update", "([BII)V");
  if (!update)
    return false;
  constexpr size_t chunk_size = 64 * 1024;
  const auto buffer = env->NewByteArray(chunk_size);
  if (!buffer)
    return false;
  while (!bytes.empty()) {
    const auto count = static_cast<jsize>(std::min(bytes.size(), chunk_size));
    env->SetByteArrayRegion(buffer, 0, count, reinterpret_cast<const jbyte*>(bytes.data()));
    if (env->ExceptionCheck())
      return false;
    env->CallVoidMethod(hash, update, buffer, 0, count);
    if (env->ExceptionCheck())
      return false;
    bytes = bytes.subspan(count);
  }
  const auto finish = env->GetMethodID(type, "digest", "()[B");
  if (!finish)
    return false;
  const auto result = static_cast<jbyteArray>(env->CallObjectMethod(hash, finish));
  if (env->ExceptionCheck() || !result || env->GetArrayLength(result) != digest.size())
    return false;
  env->GetByteArrayRegion(result, 0, digest.size(), reinterpret_cast<jbyte*>(digest.data()));
  return !env->ExceptionCheck();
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
