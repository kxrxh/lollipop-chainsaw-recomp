cmake_minimum_required(VERSION 3.25)
project(lollipop LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 23)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)

if(CMAKE_HOST_WIN32 AND CMAKE_GENERATOR MATCHES "Ninja")
    # Keep object paths containing shell metacharacters out of cmd.exe commands.
    set(CMAKE_NINJA_FORCE_RESPONSE_FILE ON)
    # Shorten nested SDK object names early enough for Ninja's .obj.rsp files.
    set(CMAKE_OBJECT_PATH_MAX 235)
endif()

find_package(rexglue 0.16.1 EXACT REQUIRED CONFIG)

if(NOT ANDROID)
    include(FetchContent)
    set(ach_revision ba51afdb16f59bd6bb3a7171a39c9b7ef2ae96f6)
    FetchContent_Declare(ach
        # Ninja appends .rsp to object paths. Leave room under the Windows path limit.
        BINARY_DIR "${CMAKE_BINARY_DIR}/ach"
        URL https://codeload.github.com/elripalda/RecompAchievements/tar.gz/${ach_revision}
        URL_HASH SHA256=bd41354c79eddff9b3aaae96958799b4709735a59e9cde07be0dbeb8cc067cc4
        DOWNLOAD_EXTRACT_TIMESTAMP TRUE
        SOURCE_SUBDIR sdk)
    FetchContent_MakeAvailable(ach)
    if(NOT TARGET rl_achievements)
        # Brackets in the install path can prevent CMake from stripping the archive root.
        add_subdirectory("${ach_SOURCE_DIR}/RecompAchievements-${ach_revision}/sdk" "${ach_BINARY_DIR}")
    endif()

    get_target_property(ach_sdk rl_achievements SOURCE_DIR)
    if(ach_sdk MATCHES "\\[")
        # The SDK's own glob also treats literal brackets as a character class.
        string(REPLACE "[" "[[]" ach_glob "${ach_sdk}/third_party/rcheevos/src")
        file(GLOB ach_runtime "${ach_glob}/runtime/*.c" "${ach_glob}/util/*.c")
        target_sources(rl_achievements PRIVATE ${ach_runtime})
    endif()
endif()

set(LOLLIPOP_MANIFEST "${CMAKE_CURRENT_SOURCE_DIR}/lollipop_manifest.toml"
    CACHE FILEPATH "Code-generation manifest")
set(LOLLIPOP_GAME_DIR "${CMAKE_CURRENT_SOURCE_DIR}/game"
    CACHE PATH "Extracted supported game data")
set(LOLLIPOP_GENERATED_DIR "${CMAKE_CURRENT_SOURCE_DIR}/out/generated"
    CACHE PATH "Local ReXGlue codegen output")
set(original_hash "a687f47d537b011600146c665e59f5d2b4d4243284799d84fee7da45cdd2df26")
set(actual_hash "${original_hash}")
if(EXISTS "${LOLLIPOP_GAME_DIR}/default.xex")
    file(SHA256 "${LOLLIPOP_GAME_DIR}/default.xex" actual_hash)
endif()
if(actual_hash STREQUAL "3af1746b8d8e42f8e964ab89c9aec2a7a387a0fca02fee068b1bb55a50dc86e7")
    add_compile_definitions(LOLLIPOP_JAPAN_PREMIUM)
elseif(NOT actual_hash STREQUAL original_hash)
    message(FATAL_ERROR "Unsupported default.xex: ${actual_hash}")
endif()
set_property(SOURCE src/app/application.cpp APPEND PROPERTY COMPILE_DEFINITIONS
    "LOLLIPOP_XEX_SHA256=\"${actual_hash}\"")
set_property(DIRECTORY APPEND PROPERTY CMAKE_CONFIGURE_DEPENDS src/settings/profile.txt)
file(READ "${CMAKE_CURRENT_SOURCE_DIR}/src/settings/profile.txt" profile)
file(CONFIGURE OUTPUT profile_rules.h CONTENT
    "#pragma once\nnamespace lollipop { inline constexpr char profile_rules[] = R\"profile(@profile@)profile\"; }\n" @ONLY)
if(NOT EXISTS "${LOLLIPOP_GENERATED_DIR}/sources.cmake")
    message(FATAL_ERROR "Run rexglue codegen lollipop_manifest.toml first, or use python tools.py build")
endif()
include("${LOLLIPOP_GENERATED_DIR}/sources.cmake")

add_custom_target(lollipop_codegen
    COMMAND $<TARGET_FILE:rex::rexglue> codegen "${LOLLIPOP_MANIFEST}"
    WORKING_DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}"
    VERBATIM)

if(ANDROID)
    # TitleRuntime reads the complete mappings from lollipop_init.cpp. The unused
    # standalone registrar produces a single 51k-call function on ARM64.
    list(REMOVE_ITEM GENERATED_SOURCES "${LOLLIPOP_GENERATED_DIR}/lollipop_register.cpp")
endif()
add_library(lollipop_recomp OBJECT ${GENERATED_SOURCES})
target_include_directories(lollipop_recomp PRIVATE "${LOLLIPOP_GENERATED_DIR}")
target_link_libraries(lollipop_recomp PRIVATE rex::sdk)
rexglue_recomp_options(recomp_options optimized)
target_compile_options(lollipop_recomp PRIVATE ${recomp_options})
target_precompile_headers(lollipop_recomp PRIVATE "${LOLLIPOP_GENERATED_DIR}/lollipop_pch.h")
rexglue_apply_target_settings(lollipop_recomp)

add_library(lollipop_host_sdk STATIC src/settings/runtime_settings.cpp src/game/asset_file.cpp)
if(WIN32)
    target_link_libraries(lollipop_host_sdk PUBLIC bcrypt)
    set(prompt_renderer gdiplus)
elseif(ANDROID)
    target_link_libraries(lollipop_host_sdk PUBLIC SDL3::SDL3)
else()
    find_package(OpenSSL REQUIRED COMPONENTS Crypto)
    find_package(PkgConfig REQUIRED)
    pkg_check_modules(Cairo REQUIRED IMPORTED_TARGET cairo)
    target_link_libraries(lollipop_host_sdk PUBLIC OpenSSL::Crypto)
    set(prompt_renderer PkgConfig::Cairo)
endif()
target_include_directories(lollipop_host_sdk PUBLIC src "${CMAKE_CURRENT_BINARY_DIR}")
target_link_libraries(lollipop_host_sdk PUBLIC rex::sdk rex::ui rex::filesystem rex::gpu rex::hid)

add_library(lollipop_guest_hooks STATIC src/game/combat_timing.cpp src/game/timing_hooks.cpp
    src/input/mouse_camera.cpp)
target_link_libraries(lollipop_guest_hooks PUBLIC lollipop_host_sdk)

add_library(lollipop_shader_support STATIC src/game/package_lzx.cpp)
target_link_libraries(lollipop_shader_support PUBLIC lollipop_host_sdk)

if(ANDROID)
    add_library(lollipop SHARED src/main.cpp src/input/touch_controls.cpp)
    target_link_options(lollipop PRIVATE -Wl,--strip-debug)
    target_link_libraries(lollipop PRIVATE ${CMAKE_DL_LIBS})
else()
    target_sources(lollipop_shader_support PRIVATE src/game/shader_inventory.cpp src/game/shader_metadata.cpp)
    add_executable(lollipop WIN32 src/main.cpp src/game/launcher_achievements.cpp src/input/keyboard_controls.cpp)
    target_link_libraries(lollipop PRIVATE ${prompt_renderer} rl_achievements)
endif()
target_sources(lollipop PRIVATE
    src/app/application.cpp
    src/game/game_settings.cpp
    src/game/cheats.cpp
    src/game/costume_dlc.cpp
    src/game/game_bridge.cpp
    src/game/game_menus.cpp
    src/game/languages.cpp
    src/game/native_quit_dialog.cpp
    src/game/main_menu.cpp
    src/game/post_process.cpp
    src/game/shadow_settings.cpp
    src/game/startup_hooks.cpp
    src/input/prompt_artwork.cpp
    src/input/live_prompts.cpp
    src/settings/pc_settings.cpp
    src/testing/test_bridge.cpp
    src/ui/menu_text.cpp
    src/ui/settings_menu.cpp
    src/ui/cheats_menu.cpp
    src/ui/exit_flow.cpp
    src/ui/shader_loading.cpp)
if(WIN32)
    # Select UTF-8 before CMake's staging batch changes to a Unicode build path.
    add_custom_command(TARGET lollipop POST_BUILD COMMAND "$ENV{SystemRoot}/System32/chcp.com" 65001
        WORKING_DIRECTORY "$ENV{SystemRoot}" VERBATIM)
    enable_language(RC)
    target_sources(lollipop PRIVATE assets/lollipop.rc assets/windows.manifest)
    set_property(SOURCE assets/lollipop.rc APPEND PROPERTY OBJECT_DEPENDS
        "${CMAKE_CURRENT_SOURCE_DIR}/launcher/assets/lollipop.ico")
    set_property(SOURCE assets/lollipop.rc APPEND PROPERTY OBJECT_DEPENDS
        "${CMAKE_CURRENT_SOURCE_DIR}/assets/shaders/pipelines.txt")
    target_include_directories(lollipop PRIVATE "${CMAKE_CURRENT_SOURCE_DIR}/assets")
elseif(NOT ANDROID)
    target_link_libraries(lollipop PRIVATE SDL3::SDL3)
    set(pipeline_inventory "${CMAKE_CURRENT_SOURCE_DIR}/assets/shaders/pipelines.txt")
    set_property(TARGET lollipop APPEND PROPERTY LINK_DEPENDS "${pipeline_inventory}")
    add_custom_command(TARGET lollipop POST_BUILD
        COMMAND "${CMAKE_COMMAND}" -E copy_if_different "${pipeline_inventory}"
            "$<TARGET_FILE_DIR:lollipop>/pipelines.txt" VERBATIM)
endif()
target_include_directories(lollipop PRIVATE "${LOLLIPOP_GENERATED_DIR}")
target_link_libraries(lollipop PRIVATE lollipop_recomp lollipop_guest_hooks lollipop_shader_support)
rexglue_configure_target(lollipop)
if(ANDROID)
    # ReXGlue 0.16.1 uses this template for the activity and native library list.
    set(_rexglue_android_manifest "${CMAKE_CURRENT_SOURCE_DIR}/src/app/AndroidManifest.xml.in")
    rexglue_add_android_apk(lollipop_android TARGET lollipop
        PACKAGE org.lcrecomp.lollipop LABEL "Lollipop Chainsaw")
    return()
endif()

add_custom_command(TARGET lollipop POST_BUILD
    COMMAND "${CMAKE_COMMAND}" -E touch
        "$<TARGET_FILE_DIR:lollipop>/shader-precompile-v1.ready"
        "$<TARGET_FILE_DIR:lollipop>/shader-precompile-headless-v1.ready"
    VERBATIM)

add_executable(lollipop_shader_tool src/app/shader_tool.cpp)
target_link_libraries(lollipop_shader_tool PRIVATE lollipop_shader_support)

add_executable(lollipop_dlc_tool src/app/dlc_tool.cpp src/game/dlc_package.cpp)
target_link_libraries(lollipop_dlc_tool PRIVATE lollipop_host_sdk)

# Helpers also cross SDK module boundaries in player builds without tests.
foreach(target IN ITEMS lollipop_shader_tool lollipop_dlc_tool)
    if(WIN32)
        target_sources(${target} PRIVATE assets/windows.manifest)
    endif()
    rexglue_link_host_allocator(${target})
    if(UNIX AND NOT APPLE)
        rexglue_set_rpath(${target} "$ORIGIN")
    endif()
endforeach()

include(CTest)
if(BUILD_TESTING)
    include(tests/CMakeLists.txt)
endif()
