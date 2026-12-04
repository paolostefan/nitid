cmake_minimum_required(VERSION 3.10)
project(nitid_runtime C)

set(CMAKE_C_STANDARD 17)
set(CMAKE_C_STANDARD_REQUIRED ON)

option(BUILD_TESTS "Build runtime tests" OFF)

add_library(nitid_runtime STATIC
    nitid/arena.c
    nitid/array.c
    nitid/string.c
    nitid/string16.c
    nitid/string32.c
    3rd_party/gl.c
)

target_include_directories(nitid_runtime PUBLIC
                           ${CMAKE_CURRENT_SOURCE_DIR}
                           ${CMAKE_CURRENT_SOURCE_DIR}/3rd_party
)

# SDL3 and GL are optional for the core runtime. The shims need SDL3 headers,
# and the CI runtime job has no SDL3 installed; skip them when absent instead
# of failing the whole runtime build. Generated graphics programs still need
# SDL3, and their own CMake adds the shims when the header is found.
find_path(NITID_SDL3_INCLUDE_DIR SDL3/SDL.h)
if(NITID_SDL3_INCLUDE_DIR)
    target_sources(nitid_runtime PRIVATE
        nitid/sdl_event.c
        nitid/gl_shim.c
    )
    target_include_directories(nitid_runtime PUBLIC ${NITID_SDL3_INCLUDE_DIR})
else()
    message(STATUS "SDL3 headers not found: skipping SDL/GL runtime shims")
endif()

if(BUILD_TESTS)
    enable_testing()
    add_subdirectory(tests)
endif()
