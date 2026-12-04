cmake_minimum_required(VERSION 3.31)
project(SimuMondePulseCandidate LANGUAGES CXX)

find_package(Pulse 4.4.0 EXACT CONFIG REQUIRED)
add_executable(pulse-profile-probe profile_probe.cpp)
target_compile_features(pulse-profile-probe PRIVATE cxx_std_17)
target_link_libraries(pulse-profile-probe PRIVATE Pulse::Pulse)
