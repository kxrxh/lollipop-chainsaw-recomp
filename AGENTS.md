# Project rules

## C++ and layout

- Use C++23, two spaces and `.cpp` / `.h` pairs. Apply the root `.clang-format` to new or substantially edited code only.
- Keep `src/main.cpp` as the entry point and lifecycle code in `src/app/`. Group other code under `game/`, `input/`, `settings/`, `ui/` and `testing/` by responsibility.
- Keep headers beside implementations. Use source-root includes. Each header must compile independently. Prefer forward declarations to heavy includes.
- Put host APIs in `namespace lollipop` and private details in the translation unit. Prefer standard containers. Use `std::span` and `std::string_view` for borrowed data.

## Game integration

- Preserve guest hook symbols and signatures in `lollipop_manifest.toml`. Keep generated translations separate. Regenerate them after manifest edits. Never edit them by hand.
- Preserve validation, error handling and thread ownership. Use RAII for locks. Release runtime and registry locks before guest calls that may wait on another game thread.
- Settings changes must preserve native saves, pause state and input release.

## Builds and tests

- Support any checkout path, including spaces. Use checkout-relative defaults and explicit path arguments. Never hardcode local paths or sibling folders.
- Fetch public dependencies from documented, pinned sources. Never assume unpublished files are installed.
- Keep builds, tools and generated output in `out/`, game data in `game/`, saves in `user/` and caches in `cache/`.
- Never delete or overwrite existing game data or saves during setup, tests or cleanup.
- Update CMake sources, includes, tests and docs together after path changes.
- After code changes, [build and run CTest](docs/BUILDING.md#import-build-and-run). Add focused regression tests for parsing, migration, input or timing changes. Use [isolated saves](docs/DEVELOPMENT.md#live-tests) for in-game checks.

## Commits and releases

- Before committing, review the diff for stray files and local paths. Exclude game data, generated translations, binaries, captures, logs, prompts and session notes. Retain final assets and attribution. Avoid duplicate reports and implementation histories.
- Release descriptions contain only short Markdown bullets. Use one factual sentence per player-facing change, starting with a verb such as Added, Fixed, Improved or Removed.
- Omit headings, introductions, summaries, promotion, AI notices, development narration and test reports.
