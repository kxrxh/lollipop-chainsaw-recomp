#include "game/dlc_package.h"

#include <exception>
#include <iostream>
#include <span>
#include <string>

#include <rex/app/app.h>
#include <rex/exit_code.h>
#include <rex/string/text.h>

namespace {
class dlc_reader final : public rex::app::App {
public:
  explicit dlc_reader(const std::filesystem::path& staging)
      : App("lollipop-dlc"), staging_(staging) {}

private:
  std::span<const rex::CLIAction> GetActions() const override {
    static constexpr rex::CLIAction actions[] = {
        REX_CLI_TOOL_ACTION(prepare, "Prepare a costume package for the launcher.")};
    return actions;
  }

  rex::Result<rex::i32> OnToolAction(const rex::CLIActionHit& hit) override {
    if (!hit.option.value || hit.option.value->empty())
      return static_cast<rex::i32>(rex::ExitCode::kUsage);
    try {
      lollipop::prepare_dlc_package(rex::string::to_path(*hit.option.value), staging_);
      return 0;
    } catch (const std::exception& error) {
      return rex::Err<rex::i32>(rex::ErrorCategory::kRuntime, error.what());
    }
  }

  std::filesystem::path staging_;
};
} // namespace

#ifdef _WIN32
int wmain(int argc, wchar_t** argv) try {
#else
int main(int argc, char** argv) try {
#endif
  if (argc != 4 || std::filesystem::path(argv[1]) != "prepare") {
    std::cerr << "Usage: lollipop_dlc_tool prepare <package> <new staging folder>\n";
    return static_cast<int>(rex::ExitCode::kUsage);
  }
  const std::filesystem::path staging(argv[3]);
  dlc_reader reader(staging);
  const auto root = staging.parent_path();
  const std::string args[] = {"--prepare=" + rex::string::PathToUTF8(argv[2]),
                              "--app.root=" + rex::string::PathToUTF8(root),
                              "--app.config_file=" + rex::string::PathToUTF8(root / "reader.toml")};
  (void)reader.Init(rex::CLIArgList::Parse(args));
  return reader.Shutdown();
} catch (const std::exception& error) {
  std::cerr << error.what() << '\n';
  return 1;
}
