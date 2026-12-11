#include "game/languages.h"

#include <chrono>
#include <filesystem>
#include <fstream>
#include <iostream>
#include <stdexcept>

namespace {
void check(bool condition, const char* message) {
  if (!condition)
    throw std::runtime_error(message);
}
} // namespace

int main(int argc, char** argv) try {
  if (argc != 2)
    throw std::runtime_error("Expected an isolated fixture directory");
  const auto root = std::filesystem::path(argv[1]) /
                    std::to_string(std::chrono::steady_clock::now().time_since_epoch().count());
  const auto cooked = root / "AshGame/CookedXbox360";
  std::filesystem::create_directories(cooked);
  for (const auto* file : {"Coalesced_INT.bin", "Coalesced_RUS.bin", "Coalesced_bad.bin",
                           "voiceresource_LOC_INT.xxx", "voiceresource_LOC_RUS.xxx"})
    std::ofstream(cooked / file) << "fixture";
  check(lollipop::language_available(root, "lollipop_language", "RUS"), "Offer installed text");
  check(!lollipop::language_available(root, "lollipop_language", "JPN"), "Hide absent text");
  check(lollipop::language_available(root, "lollipop_voice_language", "auto"),
        "Keep native defaults");
  check(lollipop::language_available(root, "lollipop_voice_language", "INT"),
        "Offer English voices");
  check(!lollipop::language_available(root, "lollipop_voice_language", "JPN"),
        "Hide absent voices");
  std::ofstream(cooked / "voiceresource_LOC_JPN.xxx") << "fixture";
  check(lollipop::language_available(root, "lollipop_voice_language", "JPN"),
        "Japanese audio is independent of Japanese text availability");
  check(!lollipop::language_available(root, "lollipop_voice_language", "RUS"),
        "An unsupported voice bank stays unavailable even if a matching file exists");
  check(!lollipop::language_available(root, "lollipop_language", "bad"), "Reject invalid codes");
  for (const auto* native : {"INT", "RUS"}) {
    check(lollipop::voice_language(native, "auto") == native, "Preserve native voice variants");
    check(lollipop::voice_language(native, "INT") == "INT", "Force English independently of text");
    check(lollipop::voice_language(native, "JPN") == "JPN", "Force Japanese independently of text");
  }
  for (const auto* native : {"JPN", "HUN", "KOR", "CHN"}) {
    check(lollipop::voice_language(native, "auto") == native, "Keep native cast with Game default");
    check(lollipop::voice_language(native, "INT") == "INT", "Use the English spoken bank");
    check(lollipop::voice_language(native, "JPN") == native, "Keep the native Japanese cast");
  }
  const auto movies = root / "AshGame/Movies";
  std::filesystem::create_directories(movies);
  for (const auto* file : {"Intro.bik", "Intro.INT", "Intro.JPN", "Intro.HUN", "Intro.CZE",
                           "Ending.INT", "Ending.JPN", "Untranslated.JPN"})
    std::ofstream(movies / file) << file;
  const auto english = lollipop::movie_subtitles(root, "INT", "JPN");
  check(english.size() == 3 && english.at("AshGame\\Movies\\Intro.HUN") == movies / "Intro.INT",
        "Both Japanese casts use English captions, available files only");
  const auto japanese = lollipop::movie_subtitles(root, "JPN", "INT");
  check(japanese.at("AshGame\\Movies\\Intro.INT") == movies / "Intro.CZE" &&
            japanese.at("AshGame\\Movies\\Ending.INT") == movies / "Ending.JPN",
        "Prefer Japanese captions timed for English speech with a native fallback");
  check(lollipop::movie_subtitles(root, "INT", "auto").empty() &&
            lollipop::movie_subtitles(root, "JPN", "JPN").empty(),
        "Keep native captions and timing with the matching cast");
  for (const auto* voice : {"auto", "INT", "JPN"})
    check(lollipop::voice_language("", voice).empty(), "Preserve resource-unload transitions");
  check(lollipop::voice_language("unexpected", "JPN") == "unexpected",
        "Preserve unknown arguments");
  return 0;
} catch (const std::exception& error) {
  std::cerr << error.what() << '\n';
  return 1;
}
