# LibRaw en DLL séparée (ADR-03), sans aucune modification de son code.
# Lancé par scripts/libraw.ps1. zlib et libjpeg-turbo sont liés dedans.
cmake_minimum_required(VERSION 3.24)
project(teraphoto_libraw LANGUAGES C CXX)

set(CMAKE_CXX_STANDARD 17)
# Aucune dépendance à installer sur l'ordinateur de l'utilisateur.
set(CMAKE_MSVC_RUNTIME_LIBRARY MultiThreaded)

set(ZLIB_SOURCES ${SOURCES}/zlib)
add_library(z STATIC
  ${ZLIB_SOURCES}/adler32.c ${ZLIB_SOURCES}/crc32.c ${ZLIB_SOURCES}/inffast.c
  ${ZLIB_SOURCES}/inflate.c ${ZLIB_SOURCES}/inftrees.c ${ZLIB_SOURCES}/zutil.c
  ${ZLIB_SOURCES}/deflate.c ${ZLIB_SOURCES}/trees.c ${ZLIB_SOURCES}/compress.c
  ${ZLIB_SOURCES}/uncompr.c)
target_include_directories(z PUBLIC ${ZLIB_SOURCES})

file(GLOB_RECURSE RAW ${SOURCES}/LibRaw/src/*.cpp)
# Variantes vides, prévues pour une compilation réduite.
list(FILTER RAW EXCLUDE REGEX "_ph\\.cpp$")
add_library(raw SHARED ${RAW})
set_target_properties(raw PROPERTIES OUTPUT_NAME tp-raw PREFIX "")
target_compile_definitions(raw PRIVATE
  LIBRAW_BUILDLIB USE_JPEG USE_JPEG8 USE_ZLIB WIN32 _CRT_SECURE_NO_WARNINGS)
target_include_directories(raw PRIVATE ${SOURCES}/LibRaw ${JPEG}/include)
target_compile_options(raw PRIVATE /EHsc /W0 /guard:cf)
target_link_options(raw PRIVATE /guard:cf /DYNAMICBASE /HIGHENTROPYVA)
target_link_libraries(raw PRIVATE z ${JPEG}/lib/jpeg-static.lib ws2_32)
