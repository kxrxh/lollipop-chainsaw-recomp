#include "game/costume_dlc.h"

#include <atomic>
#include <set>
#include <string>

#include <rex/filesystem/file_system.h>
#include <rex/kernel/title_runtime.h>
#include <rex/logging/log_category.h>
#include <rex/xam/content_manager.h>

#include "game/game_bridge.h"

namespace lollipop {
namespace {
std::atomic<bool> pending{};
std::set<std::string> loaded; // Engine tick thread only.
} // namespace

void request_costume_dlc_load() { pending.store(true); }

bool with_costume_dlc(rex::filesystem::IFileSystem& files, const std::function<bool()>& install) {
  // UE3 prefixes config filenames with D:\. The device behind that drive varies by SDK.
  constexpr auto link = "D:\\LollipopDlc";
  if (!files.Link(link, "lollipopcostume:"))
    return false;
  const rex::ScopeGuard unlink([&] { (void)files.Unlink(link); });
  // InstallDLC can return success even when UE3 couldn't open the configuration.
  if (!files.Open("D:\\LollipopDlc\\ASHGAMEINFO.INI", {.require_file = true}))
    return false;
  return install();
}

void load_installed_costumes(rex::kernel::TitleRuntime& runtime, game_bridge& game) {
  if (!pending.exchange(false))
    return;
  auto& content = runtime.GetContentManager();
  const auto packages = content.ListContent(1, 0, rex::kernel::XContentType::kMarketplaceContent);
  if (packages.empty())
    return;
  const auto manager = game.find("Transient.DownloadableContentManager_0");
  const auto install = game.find("Engine.DownloadableContentManager.InstallDLC");
  if (!manager || !install) {
    REXLOG_WARN("The native costume DLC manager is unavailable");
    return;
  }
  for (const auto& package : packages) {
    const auto name = package.GetFileName();
    if (loaded.contains(name))
      continue;
    constexpr auto root = "lollipopcostume";
    // Use the runtime's normal content open before handing the mounted bundle to UE3.
    const auto opened = content.OpenContent(root, 0, package);
    if (!opened) {
      REXLOG_WARN("Could not open costume DLC {}: {}", name, opened.error().GetDescription());
      continue;
    }
    const rex::ScopeGuard close([&] { (void)content.CloseContent(root); });
    // The stock enumerator requires an Xbox LIVE login even for locally installed content.
    if (with_costume_dlc(runtime.GetFileSystem(), [&] {
          return game.install_costume_dlc(manager, install, name, "LollipopDlc\\");
        })) {
      loaded.insert(name);
      REXLOG_INFO("Loaded installed costume DLC {} through the native manager", name);
    } else {
      REXLOG_WARN("Could not open ASHGAMEINFO.INI or install costume DLC {}", name);
    }
  }
}
} // namespace lollipop
