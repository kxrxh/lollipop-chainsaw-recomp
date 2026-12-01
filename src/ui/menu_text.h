#pragma once

#include <string_view>

namespace lollipop {

// Technical labels (FXAA, resolutions and numeric values) keep their original spelling.
const char* menu_text(const char* english, std::string_view language);

} // namespace lollipop
