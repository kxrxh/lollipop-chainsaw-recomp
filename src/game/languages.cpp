#include "game/languages.h"
#include "game/game_bridge.h"
#include "settings/runtime_settings.h"

#include <atomic>
#include <rex/kernel/function_dispatcher.h>
#include <rex/kernel/heap.h>
#include <rex/kernel/thread_state.h>
#include <rex/kernel/title_runtime.h>
#include <rex/logging/log_category.h>
#include <rex/memory.h>
#include <stdexcept>

namespace lollipop {
namespace {
std::string selected_voice;
std::string selected_text;
std::atomic<PPCFunc*> original_voice{};

std::string_view preferred_subtitle(std::string_view text, std::string_view voice) {
  // Japan Premium includes Japanese captions timed to the English recording under CZE.
  return text == "JPN" && voice == "INT" ? "CZE" : text;
}

void set_voice_language(PPCContext& context, uint8_t* memory) {
  auto* original = original_voice.load();
  const auto native = game_bridge::read_string(memory, context.r4.u32);
  const auto wanted = voice_language(native, selected_voice);
  if (wanted == native) {
    original(context, memory);
    return;
  }
  // The native setter copies this borrowed FString; its caller still owns the original argument.
  const auto stack = context.r1;
  const auto argument = context.r4;
  context.r1.u64 -= 128;
  const auto header = context.r1.u32 + 80;
  const auto text = header + 12;
  auto write = [&](uint32_t at, uint32_t value) {
    rex::memory::store_and_swap<uint32_t>(memory + at, value);
  };
  write(context.r1.u32, stack.u32);
  write(header, text);
  write(header + 4, 4);
  write(header + 8, 4);
  for (size_t i = 0; i < 4; ++i)
    rex::memory::store_and_swap<uint16_t>(memory + text + i * 2, i == 3 ? 0 : wanted[i]);
  context.r4.u32 = header;
  try {
    original(context, memory);
  } catch (...) {
    context.r1 = stack;
    context.r4 = argument;
    throw;
  }
  context.r1 = stack;
  context.r4 = argument;
  REXLOG_INFO("Voice language override: {} -> {}", native, wanted);
}
} // namespace

bool language_available(const std::filesystem::path& game, std::string_view setting,
                        std::string_view value) {
  if (setting != "lollipop_language" && setting != "lollipop_voice_language")
    return true;
  if (setting == "lollipop_voice_language" && value == "auto")
    return true;
  if (value.size() != 3 || value.find_first_not_of("ABCDEFGHIJKLMNOPQRSTUVWXYZ") != value.npos)
    return false;
  if (setting == "lollipop_voice_language" && value != "INT" && value != "JPN")
    return false;
  const auto file = setting == "lollipop_language"
                        ? "Coalesced_" + std::string(value) + ".bin"
                        : "voiceresource_LOC_" + std::string(value) + ".xxx";
  return std::filesystem::is_regular_file(game / "AshGame/CookedXbox360" / file);
}

std::string voice_language(std::string_view native, std::string_view selected) {
  // An empty language unloads voice resources during transitions and must stay empty.
  if (native.size() != 3 || (selected != "INT" && selected != "JPN"))
    return std::string(native);
  // Japan Premium's HUN/CHN and JPN/KOR banks contain its two Japanese casts.
  if (selected == "JPN" && (native == "HUN" || native == "KOR" || native == "CHN"))
    return std::string(native);
  return std::string(selected);
}

subtitle_files movie_subtitles(const std::filesystem::path& game, std::string_view text,
                               std::string_view voice) {
  subtitle_files files;
  const auto movies = game / "AshGame/Movies";
  if ((voice != "INT" && voice != "JPN") || (text == "JPN" && voice == "JPN") ||
      !std::filesystem::is_directory(movies))
    return files;
  for (const auto& entry : std::filesystem::directory_iterator(movies)) {
    const auto path = entry.path();
    const auto ext = path.extension().string();
    if (ext.size() != 4 || !entry.is_regular_file())
      continue;
    const auto bank = ext.substr(1);
    if (bank != voice_language(bank, voice))
      continue;
    auto target = std::filesystem::path(path).replace_extension(text);
    const auto timed =
        std::filesystem::path(path).replace_extension(preferred_subtitle(text, voice));
    if (timed != target && std::filesystem::is_regular_file(timed))
      target = timed;
    if (target != path && std::filesystem::is_regular_file(target))
      files.emplace("AshGame\\Movies\\" + path.filename().string(), target);
  }
  return files;
}

subtitle_files configure_languages(const std::filesystem::path& game) {
  selected_voice = settings::GetFlagByName("lollipop_voice_language");
  selected_text = settings::GetFlagByName("lollipop_language");
  for (const auto* name : {"lollipop_language", "lollipop_voice_language"})
    if (!language_available(game, name, settings::GetFlagByName(name)))
      throw std::runtime_error(
          std::string("Selected ") +
          (std::string_view(name) == "lollipop_language" ? "text" : "audio") +
          " language is not included on this disc. Change it in the launcher.");
  original_voice.store(nullptr);
  return movie_subtitles(game, selected_text, selected_voice);
}

void install_voice_language(game_bridge& guest, rex::kernel::TitleRuntime& runtime) {
  if (selected_voice == "auto" || original_voice.load())
    return;
  const auto object = guest.find("GHMEngine.Default__GHM_SoundManager");
  const auto instance = guest.find("GHMEngine.GHM_SoundManager.Instance");
  if (!object || !instance)
    return;
  const auto manager = guest.invoke(object, instance);
  if (!game_bridge::valid_address(manager))
    return;
  const auto table = guest.read(manager);
  if (!game_bridge::valid_address(table, 316))
    return;
  const auto address = guest.read(table + 312); // Native SetAudioLanguage virtual method.
  auto& dispatcher = runtime.GetFunctionDispatcher();
  auto* original = dispatcher.GetFunction(address);
  if (!original)
    return;
  original_voice.store(original);
  if (!dispatcher.SetFunction(address, set_voice_language)) {
    original_voice.store(nullptr);
    throw std::runtime_error("Could not install the separate voice-language setting");
  }
  REXLOG_INFO("Separate voice language enabled: {} (native setter {:08X})", selected_voice,
              address);
}

void select_wave_subtitles(PPCRegister& wave, PPCRegister& index) {
  if (selected_voice == "auto" || (selected_text == "JPN" && selected_voice == "JPN") ||
      !game_bridge::valid_address(wave.u32, 0x19c))
    return;
  const auto* memory = rex::kernel::ThreadState::Get()->GetAddressSpace()->GetVirtualMembase();
  // USoundNodeWave::PostLoad copies one FLocalizedSubtitle before freeing its source array.
  const auto data = rex::memory::load_and_swap<uint32_t>(memory + wave.u32 + 0x190);
  const auto count = rex::memory::load_and_swap<uint32_t>(memory + wave.u32 + 0x194);
  constexpr uint32_t stride = 28;
  if (count > 64 || !game_bridge::valid_address(data, count * stride))
    return;
  const auto preferred = preferred_subtitle(selected_text, selected_voice);
  for (uint32_t i = 0; i < count; ++i) {
    const auto locale = game_bridge::read_string(memory, data + i * stride);
    if (locale == preferred) {
      index.u64 = i;
      return;
    }
    if (locale == selected_text)
      index.u64 = i;
  }
}
} // namespace lollipop

void lollipop_select_wave_subtitles(PPCRegister& wave, PPCRegister& index) {
  lollipop::select_wave_subtitles(wave, index);
}
