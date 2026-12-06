cmake_minimum_required(VERSION 3.31)
project(SimuMondePulseCandidate LANGUAGES CXX)

find_package(Pulse 4.4.0 EXACT CONFIG REQUIRED)
add_executable(pulse-profile-probe profile_probe.cpp)
target_compile_features(pulse-profile-probe PRIVATE cxx_std_17)
target_link_libraries(pulse-profile-probe PRIVATE Pulse::Pulse)

# Optional, operator-supplied upstream fixture. Do not fetch or ship it.
set(SIMUMONDE_PULSE_SHOWCASE "" CACHE FILEPATH "Pinned upstream Pulse training showcase")
if(SIMUMONDE_PULSE_SHOWCASE)
  file(SHA256 "${SIMUMONDE_PULSE_SHOWCASE}" showcase_hash)
  if(NOT showcase_hash STREQUAL "9a2b1163ff55a0999da288cc0abf8484c2b1ef4d01db61d80fa1c5ae13f8f605")
    message(FATAL_ERROR "Unexpected Pulse training showcase SHA-256")
  endif()
  set_property(DIRECTORY APPEND PROPERTY CMAKE_CONFIGURE_DEPENDS "${SIMUMONDE_PULSE_SHOWCASE}")
  file(READ "${SIMUMONDE_PULSE_SHOWCASE}" SHOWCASE_WIRE)
  configure_file(showcase_fixture.h.in showcase_fixture.h @ONLY)
  target_include_directories(pulse-profile-probe PRIVATE "${CMAKE_CURRENT_BINARY_DIR}")
  target_compile_definitions(pulse-profile-probe PRIVATE SIMUMONDE_HAS_PULSE_SHOWCASE)
endif()

# Private software experiments are not part of the production probe or router.
option(SIMUMONDE_PRIVATE_COPD_REPLAY "Enable private local COPD replay worker" OFF)
if(SIMUMONDE_PRIVATE_COPD_REPLAY)
  target_compile_definitions(pulse-profile-probe PRIVATE SIMUMONDE_PRIVATE_COPD_REPLAY)
endif()
