#pragma once

#include <functional>

namespace rex::filesystem {
class IFileSystem;
}

namespace rex::kernel {
class TitleRuntime;
}

namespace lollipop {
class game_bridge;
bool with_costume_dlc(rex::filesystem::IFileSystem& files, const std::function<bool()>& install);
void request_costume_dlc_load();
void load_installed_costumes(rex::kernel::TitleRuntime& runtime, game_bridge& game);
} // namespace lollipop
