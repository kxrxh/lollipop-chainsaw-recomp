#include "game/costume_dlc.h"

#include <filesystem>
#include <iostream>

#include <rex/filesystem/file_system_factory.h>

#include "input_fixture.h"

int main() {
  input_fixture app("lollipop-costume-dlc-test");
  auto* factory = REX_INTERFACE(rex::filesystem::IFileSystemFactory);
  if (!factory)
    return 1;
  auto files = factory->Create();
  constexpr auto config = "D:\\LollipopDlc\\ASHGAMEINFO.INI";
  const auto disc = std::filesystem::current_path() / "costume-test-disc";
  std::filesystem::create_directories(disc);
  if (!files->ConfigureStandardMounts({.game_root = disc}) ||
      !files->Mount({.path = "\\Device\\Costumes",
                     .type = rex::filesystem::ProviderType::kNull,
                     .null_paths = {"ASHGAMEINFO.INI"}}) ||
      !files->Link("lollipopcostume:", "\\Device\\Costumes")) {
    std::cerr << "Failed to mount the test package\n";
    return 1;
  }
  for (int i = 0; i < 2; ++i) {
    bool opened = false;
    if (!lollipop::with_costume_dlc(*files,
                                    [&] {
                                      opened = bool(files->Open(config, {.require_file = true}));
                                      return opened;
                                    }) ||
        !opened || files->Stat(config)) {
      std::cerr << "Expected the UE3 config path to resolve only during installation\n";
      return 1;
    }
  }
  if (!files->Unmount("\\Device\\Costumes") ||
      !files->Mount(
          {.path = "\\Device\\Costumes", .type = rex::filesystem::ProviderType::kMemory}) ||
      lollipop::with_costume_dlc(*files, [] { return true; })) {
    std::cerr << "A missing configuration must prevent installation\n";
    return 1;
  }
}
