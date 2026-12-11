#include "game/launcher_achievements.h"

#include <algorithm>
#include <array>
#include <iostream>
#include <rex/title.h>
#include <rl_achievements.h>
#include <stdexcept>
#include <string>
#include <thread>

namespace {
std::vector<std::string> messages;
bool connected = true;
bool quiet = false;
std::thread::id host = std::this_thread::get_id();

void check(bool condition, const char* message) {
  if (!condition)
    throw std::runtime_error(message);
}
void message(std::string text) {
  check(std::this_thread::get_id() == host, "SDK calls must stay on the host thread");
  messages.push_back(std::move(text));
}
} // namespace

extern "C" {
int rl_ach_init(const char* console, rl_ach_read_fn read, void* data) {
  check(std::string(console) == "x360" && !read && !data, "Native Xbox 360 session");
  message("hello");
  return connected;
}
void rl_ach_native_define(uint32_t id, const char* title, const char* description, uint32_t score) {
  message(std::to_string(id) + ":" + title + ":" + description + ":" + std::to_string(score));
}
void rl_ach_native_earlier(uint32_t id) { message("earlier " + std::to_string(id)); }
void rl_ach_native(uint32_t id) { message("native " + std::to_string(id)); }
void rl_ach_casual(const char* reason) { message(reason); }
void rl_ach_save_loaded() { message("save_loaded"); }
void rl_ach_frame() { message("frame"); }
void rl_ach_shutdown() { message("shutdown"); }
int rl_ach_connected() { return connected; }
int rl_ach_quiet_toasts() { return quiet; }
}

int main() try {
  std::array<rex::Achievement, 2> catalog{};
  catalog[0] = {.id = 34,
                .label = "Already earned",
                .description = "Before bridge",
                .gamerscore = 10,
                .unlocked = true};
  catalog[1] = {
      .id = 1, .label = "New achievement", .description = "Earned in game", .gamerscore = 15};
  lollipop::launcher_achievements bridge;
  bridge.update(false);
  bridge.stop();
  check(!bridge.quiet_toasts(), "Native toast remains available before connection");
  check(messages.empty(), "No SDK calls before initialization (shader preparation)");
  bridge.start(catalog, false);
  check(messages == std::vector<std::string>{"34:Already earned:Before bridge:10",
                                             "1:New achievement:Earned in game:15", "hello",
                                             "earlier 34", "save_loaded"},
        "Export disc metadata and distinguish preexisting unlocks");
  messages.clear();
  check(!bridge.quiet_toasts(), "A connected launcher must request ownership of toasts");
  quiet = true;
  check(bridge.quiet_toasts(), "Quiet handshake suppresses the native popup");
  connected = false;
  check(!bridge.quiet_toasts(), "Disconnection restores native achievement popups");
  connected = true;
  {
    std::array<std::jthread, 8> callers;
    for (auto& caller : callers)
      caller = std::jthread([&] { bridge.unlock(1); });
  }
  bridge.unlock(34);
  bridge.update(true);
  bridge.update(false);
  bridge.update(true);
  check(messages == std::vector<std::string>{"cheats", "native 1", "frame", "frame", "frame"},
        "Cheats mark the session before unlocks, duplicate notifications unlock once");
  messages.clear();
  bridge.unlock(2);
  bridge.stop();
  bridge.stop();
  check(!bridge.quiet_toasts(), "Shutdown restores native popup ownership");
  check(messages == std::vector<std::string>{"native 2", "frame", "shutdown"},
        "Drain the final unlock and shut down once");
  messages.clear();
  connected = false;
  bridge.start(catalog, false);
  check(messages.size() == 3 && messages.back() == "hello", "No prior unlock replay offline");
  bridge.stop();
  messages.clear();
  connected = true;
  bridge.start(catalog, true);
  const auto earlier = std::ranges::find(messages, "earlier 34");
  check(earlier != messages.end() && std::ranges::find(messages, "debug") < earlier,
        "Test sessions leave Ranked mode before reporting unlocks");
  messages.clear();
  bridge.unlock(1);
  bridge.update(true);
  check(messages == std::vector<std::string>{"cheats", "native 1", "frame"},
        "A restarted session clears the reported IDs and cheat state");
  return 0;
} catch (const std::exception& error) {
  std::cerr << error.what() << '\n';
  return 1;
}
