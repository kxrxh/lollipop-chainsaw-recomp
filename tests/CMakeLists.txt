add_executable(lollipop_costume_dlc_test tests/costume_dlc_test.cpp
    src/game/costume_dlc.cpp src/game/game_bridge.cpp)
target_link_libraries(lollipop_costume_dlc_test PRIVATE lollipop_host_sdk)
add_test(NAME lollipop_costume_dlc COMMAND lollipop_costume_dlc_test)

add_executable(lollipop_shader_inventory_test tests/shader_inventory_test.cpp)
target_link_libraries(lollipop_shader_inventory_test PRIVATE lollipop_shader_support)
add_test(NAME lollipop_shader_inventory COMMAND lollipop_shader_inventory_test
    "${CMAKE_CURRENT_BINARY_DIR}/shader-inventory-test")
set_tests_properties(lollipop_shader_inventory PROPERTIES TIMEOUT 30)

add_executable(lollipop_native_pipeline_cache_test tests/native_pipeline_cache_test.cpp)
target_link_libraries(lollipop_native_pipeline_cache_test PRIVATE lollipop_host_sdk)
add_test(NAME lollipop_native_pipeline_cache COMMAND lollipop_native_pipeline_cache_test
    "${CMAKE_CURRENT_BINARY_DIR}/native-pipeline-cache-test")

add_executable(lollipop_copy_export_test tests/copy_export_test.cpp)
target_link_libraries(lollipop_copy_export_test PRIVATE lollipop_host_sdk)
add_test(NAME lollipop_checkpoint_copy_export COMMAND lollipop_copy_export_test)

add_executable(lollipop_readback_lifetime_test tests/readback_lifetime_test.cpp)
target_link_libraries(lollipop_readback_lifetime_test PRIVATE lollipop_host_sdk)
add_test(NAME lollipop_readback_lifetime COMMAND lollipop_readback_lifetime_test)

add_executable(lollipop_pipeline_creation_test tests/pipeline_creation_test.cpp)
target_link_libraries(lollipop_pipeline_creation_test PRIVATE lollipop_host_sdk)
add_test(NAME lollipop_pipeline_creation COMMAND lollipop_pipeline_creation_test)
set_tests_properties(lollipop_pipeline_creation PROPERTIES TIMEOUT 30)

add_executable(lollipop_imgui_repaint_test tests/imgui_repaint_test.cpp)
target_link_libraries(lollipop_imgui_repaint_test PRIVATE lollipop_host_sdk)
add_test(NAME lollipop_imgui_repaint COMMAND lollipop_imgui_repaint_test)

add_executable(lollipop_achievements_test tests/launcher_achievements_test.cpp
    src/game/launcher_achievements.cpp)
target_include_directories(lollipop_achievements_test PRIVATE
    "${ach_SOURCE_DIR}/sdk/include")
target_link_libraries(lollipop_achievements_test PRIVATE lollipop_host_sdk)
add_test(NAME lollipop_launcher_achievements COMMAND lollipop_achievements_test)

set(LOLLIPOP_HEADERS
    game/launcher_achievements.h game/addresses.h game/combat_timing.h game/guest_memory.h
    game/dlc_package.h game/costume_dlc.h
    app/application.h game/game_settings.h game/game_bridge.h game/game_menus.h game/languages.h game/cheats.h
    game/native_quit_dialog.h game/main_menu.h game/package_lzx.h game/asset_file.h
    game/startup_hooks.h game/timing_hooks.h game/shadow_settings.h game/post_process.h
    game/shader_inventory.h game/shader_metadata.h ui/shader_loading.h
    input/keyboard_controls.h input/live_prompts.h input/prompt_artwork.h input/mouse_camera.h
    settings/pc_settings.h settings/runtime_settings.h testing/test_bridge.h ui/menu_text.h ui/settings_menu.h ui/exit_flow.h ui/cheats_menu.h)
set(header_checks)
foreach(header IN LISTS LOLLIPOP_HEADERS)
    string(REPLACE "/" "_" check_name "${header}")
    set(check_file "${CMAKE_CURRENT_BINARY_DIR}/header-check/${check_name}.cpp")
    file(GENERATE OUTPUT "${check_file}" CONTENT "#include \"${header}\"\n")
    list(APPEND header_checks "${check_file}")
endforeach()
add_library(lollipop_header_check OBJECT ${header_checks})
target_link_libraries(lollipop_header_check PRIVATE lollipop_host_sdk)

add_executable(lollipop_game_settings_test tests/game_settings_test.cpp src/game/game_settings.cpp)
target_link_libraries(lollipop_game_settings_test PRIVATE lollipop_host_sdk)
add_test(NAME lollipop_game_settings COMMAND lollipop_game_settings_test)

add_executable(lollipop_settings_test tests/pc_settings_test.cpp src/settings/pc_settings.cpp src/ui/menu_text.cpp)
target_link_libraries(lollipop_settings_test PRIVATE lollipop_host_sdk)
if(WIN32)
    target_sources(lollipop_settings_test PRIVATE assets/windows.manifest)
endif()
add_test(NAME lollipop_pc_settings COMMAND lollipop_settings_test
    "${CMAKE_CURRENT_BINARY_DIR}/settings-test/pc-settings.toml")
add_test(NAME lollipop_frame_csv COMMAND lollipop_settings_test
    "${CMAKE_CURRENT_BINARY_DIR}/settings-test/frames Ж.csv" --frame-log)
set(frame_log_env "${CMAKE_CURRENT_BINARY_DIR}/settings-test/environment.csv")
add_test(NAME lollipop_frame_csv_environment COMMAND lollipop_settings_test
    "${frame_log_env}" --frame-log-env)
set_tests_properties(lollipop_frame_csv_environment PROPERTIES
    ENVIRONMENT "REX_LOLLIPOP_PERF_LOG_CSV=${frame_log_env}"
    ENVIRONMENT_MODIFICATION "REX_PERF_COUNTERS_CSV=unset:")

add_executable(lollipop_languages_test tests/languages_test.cpp src/game/languages.cpp
    src/game/game_bridge.cpp)
target_link_libraries(lollipop_languages_test PRIVATE lollipop_host_sdk)
add_test(NAME lollipop_languages COMMAND lollipop_languages_test
    "${CMAKE_CURRENT_BINARY_DIR}/language-test")
add_test(NAME lollipop_settings_save_locks COMMAND lollipop_settings_test
    "${CMAKE_CURRENT_BINARY_DIR}/settings-test/save-locks.toml" --save-locks)
add_test(NAME lollipop_settings_migration COMMAND lollipop_settings_test
    "${CMAKE_CURRENT_BINARY_DIR}/settings-test/legacy-settings.toml" --legacy)
add_test(NAME lollipop_settings_legacy_60fps COMMAND lollipop_settings_test
    "${CMAKE_CURRENT_BINARY_DIR}/settings-test/legacy-60fps.toml" --legacy-60)
add_test(NAME lollipop_settings_fps_precedence COMMAND lollipop_settings_test
    "${CMAKE_CURRENT_BINARY_DIR}/settings-test/fps-precedence.toml" --fps-precedence)
add_test(NAME lollipop_settings_retired_fps COMMAND lollipop_settings_test
    "${CMAKE_CURRENT_BINARY_DIR}/settings-test/retired-fps.toml" --retired-fps)
add_test(NAME lollipop_settings_duplicates COMMAND lollipop_settings_test
    "${CMAKE_CURRENT_BINARY_DIR}/settings-test/duplicate-settings.toml" --duplicate)
add_test(NAME lollipop_settings_overrides COMMAND lollipop_settings_test
    "${CMAKE_CURRENT_BINARY_DIR}/settings-test/overrides.toml" --overrides)
add_test(NAME lollipop_settings_shader COMMAND lollipop_settings_test
    "${CMAKE_CURRENT_BINARY_DIR}/settings-test/shader.toml" --shader-settings)

add_executable(lollipop_post_process_test tests/post_process_test.cpp src/game/post_process.cpp)
target_link_libraries(lollipop_post_process_test PRIVATE lollipop_host_sdk)
add_test(NAME lollipop_post_process COMMAND lollipop_post_process_test)

add_executable(lollipop_shadow_test tests/shadow_settings_test.cpp src/game/shadow_settings.cpp)
target_link_libraries(lollipop_shadow_test PRIVATE lollipop_host_sdk)
add_test(NAME lollipop_shadow_settings COMMAND lollipop_shadow_test)

add_executable(lollipop_keyboard_test tests/keyboard_controls_test.cpp
    src/input/keyboard_controls.cpp src/input/prompt_artwork.cpp
    src/game/main_menu.cpp)
target_include_directories(lollipop_keyboard_test PRIVATE assets)
target_link_libraries(lollipop_keyboard_test PRIVATE lollipop_shader_support ${prompt_renderer})
add_test(NAME lollipop_keyboard_controls COMMAND lollipop_keyboard_test
    "${LOLLIPOP_GAME_DIR}/AshGame/CookedXbox360/Startup.xxx"
    "${CMAKE_CURRENT_BINARY_DIR}/keyboard-test-assets")
add_test(NAME lollipop_input_identity
    COMMAND "${CMAKE_COMMAND}"
        "-DGAME_XEX=${LOLLIPOP_GAME_DIR}/default.xex"
        "-DEXPECTED_HASH=${actual_hash}"
        -P "${CMAKE_CURRENT_SOURCE_DIR}/tests/verify_input.cmake")

add_executable(lollipop_main_menu_test tests/main_menu_test.cpp src/game/main_menu.cpp)
target_include_directories(lollipop_main_menu_test PRIVATE assets)
target_link_libraries(lollipop_main_menu_test PRIVATE lollipop_shader_support)
add_test(NAME lollipop_main_menu COMMAND lollipop_main_menu_test
    "${LOLLIPOP_GAME_DIR}/AshGame/CookedXbox360/MENU_PL.xxx"
    "${LOLLIPOP_GAME_DIR}/AshGame/CookedXbox360/OptionMenu_kis_common.xxx"
    "${CMAKE_CURRENT_BINARY_DIR}/options-menu-test")

add_executable(lollipop_timing_test tests/timing_test.cpp)
target_link_libraries(lollipop_timing_test PRIVATE lollipop_guest_hooks)
add_test(NAME lollipop_timing_hooks COMMAND lollipop_timing_test "${CMAKE_CURRENT_BINARY_DIR}/tick-test.csv")
add_test(NAME lollipop_timing_legacy_cli COMMAND lollipop_timing_test --legacy-cli)
add_test(NAME lollipop_timing_fps_cli COMMAND lollipop_timing_test --fps-cli)

add_executable(lollipop_combat_timing_test tests/combat_timing_test.cpp)
target_link_libraries(lollipop_combat_timing_test PRIVATE lollipop_guest_hooks)
add_test(NAME lollipop_combat_timing COMMAND lollipop_combat_timing_test)

add_executable(lollipop_input_test tests/input_concurrency_test.cpp)
target_link_libraries(lollipop_input_test PRIVATE lollipop_host_sdk SDL3::SDL3)
add_test(NAME lollipop_concurrent_input COMMAND lollipop_input_test)
set_tests_properties(lollipop_concurrent_input PROPERTIES TIMEOUT 30)
add_test(NAME lollipop_sdl_input COMMAND lollipop_input_test --sdl)
set_tests_properties(lollipop_sdl_input PROPERTIES TIMEOUT 10)

add_executable(lollipop_exit_flow_test tests/exit_flow_test.cpp src/ui/exit_flow.cpp)
target_link_libraries(lollipop_exit_flow_test PRIVATE lollipop_host_sdk)
add_test(NAME lollipop_exit_flow COMMAND lollipop_exit_flow_test)

add_executable(lollipop_bridge_test tests/test_bridge_test.cpp
    src/testing/test_bridge.cpp src/game/game_settings.cpp src/game/game_bridge.cpp
    src/ui/menu_text.cpp src/game/native_quit_dialog.cpp src/game/startup_hooks.cpp
    src/game/cheats.cpp)
target_link_libraries(lollipop_bridge_test PRIVATE lollipop_guest_hooks)
add_test(NAME lollipop_test_bridge COMMAND lollipop_bridge_test)

add_executable(lollipop_cheats_test tests/cheats_test.cpp src/game/cheats.cpp)
target_link_libraries(lollipop_cheats_test PRIVATE lollipop_host_sdk)
add_test(NAME lollipop_cheats COMMAND lollipop_cheats_test)

add_executable(lollipop_cheats_menu_test tests/cheats_menu_test.cpp
    src/ui/cheats_menu.cpp src/ui/settings_menu.cpp src/ui/exit_flow.cpp
    src/settings/pc_settings.cpp src/game/cheats.cpp src/game/game_bridge.cpp
    src/game/game_settings.cpp src/ui/menu_text.cpp src/game/native_quit_dialog.cpp src/game/startup_hooks.cpp
    src/testing/test_bridge.cpp)
target_link_libraries(lollipop_cheats_menu_test PRIVATE lollipop_guest_hooks)
add_test(NAME lollipop_cheats_menu COMMAND lollipop_cheats_menu_test)

add_executable(lollipop_settings_menu_test tests/settings_menu_test.cpp
    src/ui/settings_menu.cpp src/ui/menu_text.cpp src/settings/pc_settings.cpp)
target_link_libraries(lollipop_settings_menu_test PRIVATE lollipop_host_sdk)
add_test(NAME lollipop_settings_menu COMMAND lollipop_settings_menu_test
    "${CMAKE_CURRENT_BINARY_DIR}/settings-test/gamepad.toml")

add_executable(lollipop_shader_loading_test tests/shader_loading_test.cpp src/ui/shader_loading.cpp)
target_link_libraries(lollipop_shader_loading_test PRIVATE lollipop_host_sdk)
add_test(NAME lollipop_shader_cancellation COMMAND lollipop_shader_loading_test)

add_executable(lollipop_startup_test tests/startup_hooks_test.cpp src/game/startup_hooks.cpp)
target_link_libraries(lollipop_startup_test PRIVATE lollipop_host_sdk)
add_test(NAME lollipop_offline_startup COMMAND lollipop_startup_test)

add_executable(lollipop_mouse_camera_test tests/mouse_camera_test.cpp
    src/input/keyboard_controls.cpp)
target_link_libraries(lollipop_mouse_camera_test PRIVATE lollipop_guest_hooks)
add_test(NAME lollipop_mouse_camera COMMAND lollipop_mouse_camera_test)

add_executable(lollipop_touch_controls_test tests/touch_controls_test.cpp src/input/touch_controls.cpp)
target_link_libraries(lollipop_touch_controls_test PRIVATE lollipop_host_sdk SDL3::SDL3)
add_test(NAME lollipop_touch_controls COMMAND lollipop_touch_controls_test)

# Every executable exchanging C++ objects with SDK modules must use the SDK allocator.
get_property(lollipop_targets DIRECTORY PROPERTY BUILDSYSTEM_TARGETS)
foreach(target IN LISTS lollipop_targets)
    if(target MATCHES "^lollipop_.*_test$")
        rexglue_link_host_allocator(${target})
    endif()
endforeach()

option(LOLLIPOP_SCRIPT_TESTS "Run development Python script checks" ON)
if(LOLLIPOP_SCRIPT_TESTS)
    find_package(Python3 3.10 REQUIRED COMPONENTS Interpreter)
    get_filename_component(lollipop_compiler_directory "${CMAKE_CXX_COMPILER}" DIRECTORY)
    add_test(NAME lollipop_installed_launch
        COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tests/installed_launch.py"
            "$<TARGET_FILE:lollipop>" "$<TARGET_FILE:rex::rexglue>")
    add_test(NAME lollipop_frame_analysis
        COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tools.py"
            check --pattern perf_analysis_test.py)
    add_test(NAME lollipop_game_import
        COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tools.py"
            check --pattern prepare_game_test.py)
    add_test(NAME lollipop_android_deploy
        COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tools.py"
            check --pattern deploy_android_test.py)
    add_test(NAME lollipop_portable_tooling
        COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tools.py"
            check --pattern tooling_test.py)
    add_test(NAME lollipop_project_paths
        COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tools.py" check-project
            --rexglue-directory "${rexglue_DIR}"
            --generated-directory "${LOLLIPOP_GENERATED_DIR}"
            --llvm-directory "${lollipop_compiler_directory}")
    set_tests_properties(lollipop_project_paths PROPERTIES TIMEOUT 1200)
endif()

find_program(CARGO_EXECUTABLE NAMES cargo REQUIRED)
add_custom_target(lollipop_setup_check ALL
    COMMAND "${CARGO_EXECUTABLE}" test --locked --no-run
        --manifest-path "${CMAKE_CURRENT_SOURCE_DIR}/launcher/Cargo.toml"
    WORKING_DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}"
    VERBATIM)
add_dependencies(lollipop_setup_check lollipop_settings_test)
add_test(NAME lollipop_standalone_setup
    COMMAND "${CARGO_EXECUTABLE}" test --locked
        --manifest-path "${CMAKE_CURRENT_SOURCE_DIR}/launcher/Cargo.toml")
set_tests_properties(lollipop_standalone_setup PROPERTIES
    TIMEOUT 180 WORKING_DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}")
add_test(NAME lollipop_launcher_native_settings
    COMMAND "${CMAKE_COMMAND}" -E env
        "LOLLIPOP_SETTINGS_TEST=$<TARGET_FILE:lollipop_settings_test>"
        "${CARGO_EXECUTABLE}" test --locked
        --manifest-path "${CMAKE_CURRENT_SOURCE_DIR}/launcher/Cargo.toml"
        --test core settings::native_loader_accepts_the_launcher_profile_when_available -- --ignored)
set_tests_properties(lollipop_launcher_native_settings PROPERTIES
    TIMEOUT 180 WORKING_DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}")
