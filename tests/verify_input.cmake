if(NOT EXISTS "${GAME_XEX}")
    message(FATAL_ERROR "Missing game executable: ${GAME_XEX}")
endif()
file(SHA256 "${GAME_XEX}" actual_hash)
if(NOT actual_hash STREQUAL "a687f47d537b011600146c665e59f5d2b4d4243284799d84fee7da45cdd2df26"
   AND NOT actual_hash STREQUAL "3af1746b8d8e42f8e964ab89c9aec2a7a387a0fca02fee068b1bb55a50dc86e7")
    message(FATAL_ERROR "Unsupported default.xex: ${actual_hash}. Function addresses require the verified disc build.")
endif()
