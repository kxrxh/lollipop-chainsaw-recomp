#pragma once
#include "settings/pc_settings.h"
#include <cstdint>
#include <map>
#include <string>

namespace lollipop {
class game_bridge;

void update_game_settings(game_bridge& game);
void game_settings_loaded();
bool game_settings_ready();
void save_game_settings(const pc_values& previous, const pc_values& edited);
void track_game_options(uint32_t player);
void cancel_game_options(uint32_t player);
void publish_game_options(std::map<std::string, std::string> fields);
void close_game_options();
std::string game_settings_state();
std::string queue_game_console(const std::string& command);
std::string game_console_state();

} // namespace lollipop
