#pragma once
// Diagnostic performance evidence only; never used as a model input.
#include <chrono>
#include <cmath>
#include <iomanip>
#include <iostream>
#include <string_view>

namespace simumonde_phases {
using Clock = std::chrono::steady_clock;
using Point = Clock::time_point;
inline long long us(Point from, Point to) {
  return std::chrono::duration_cast<std::chrono::microseconds>(to-from).count();
}
inline bool emit(std::string_view id, std::string_view version, std::string_view revision,
                 double seconds, Point start, Point init, Point ready, Point applied,
                 Point first, Point second, double beginning, double middle, double end) {
  const auto duration_ms = std::lround(1000*seconds);
  if (!std::isfinite(beginning) || !std::isfinite(middle) || !std::isfinite(end) ||
      std::fabs(seconds-duration_ms/1000.0)>1e-8 ||
      std::fabs((middle-beginning)-seconds)>1e-8 ||
      std::fabs((end-middle)-seconds)>1e-8) return false;
  std::cout << std::setprecision(17) << "simumonde-native-phases-v1\t" << id << '\t' << version << '\t'
            << revision << '\t' << duration_ms << '\t'
            << us(start,init) << '\t' << us(init,ready) << '\t' << us(ready,applied) << '\t'
            << us(applied,first) << '\t' << us(first,second) << '\t'
            << beginning << '\t' << middle << '\t' << end << '\n';
  return static_cast<bool>(std::cout);
}
}
