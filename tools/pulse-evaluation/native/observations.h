#pragma once

// Synthetic, explicitly selected vendor observations. This transport never
// estimates missing values or combines two different engines.
#include <algorithm>
#include <array>
#include <cmath>
#include <iomanip>
#include <iostream>
#include <stdexcept>
#include <string_view>
#include <vector>

namespace simumonde_signals {

enum class Id { Heart, Breath, MeanPressure, Tidal };
struct Field {
  Id id;
  std::string_view name;
  std::string_view unit;
};
constexpr std::array fields{
  Field{Id::Heart, "heart-rate", "1/min"},
  Field{Id::Breath, "respiration-rate", "1/min"},
  Field{Id::MeanPressure, "mean-arterial-pressure", "mmHg"},
  Field{Id::Tidal, "tidal-volume", "mL"},
};

inline std::vector<Field> parse(int start, int argc, char** argv) {
  if (argc-start < 1 || argc-start > static_cast<int>(fields.size()))
    throw std::invalid_argument("invalid observation count");
  std::vector<Field> result;
  for (int i = start; i < argc; ++i) {
    auto field = std::find_if(fields.begin(), fields.end(),
                              [&](const auto& candidate) { return candidate.name == argv[i]; });
    if (field == fields.end() ||
        std::any_of(result.begin(), result.end(), [&](const auto& current) { return current.id == field->id; }))
      throw std::invalid_argument("unknown or duplicate observation");
    result.push_back(*field);
  }
  return result;
}

struct Snapshot {
  double seconds;
  std::vector<double> values;
};

template<class Getter>
Snapshot capture(double seconds, const std::vector<Field>& selection, Getter value) {
  if (!std::isfinite(seconds) || seconds < 0.0) throw std::runtime_error("invalid observation time");
  Snapshot result{seconds, {}};
  for (const auto& field : selection) {
    const auto observed = value(field.id);
    if (!std::isfinite(observed) || observed <= 0.0)
      throw std::runtime_error("requested observation unavailable");
    result.values.push_back(observed);
  }
  return result;
}

inline bool emit(std::string_view provider, std::string_view version, std::string_view revision,
                 const std::vector<Field>& selection, const Snapshot& before, const Snapshot& after,
                 double duration) {
  if (after.seconds <= before.seconds || std::fabs((after.seconds-before.seconds)-duration) > 1e-8)
    return false;
  std::cout << std::setprecision(17) << "simumonde-native-observations-v1\t" << provider << '\t'
            << version << '\t' << revision << '\t' << before.seconds << '\t' << after.seconds << '\t'
            << selection.size() << '\n';
  for (std::size_t i = 0; i < selection.size(); ++i)
    std::cout << selection[i].name << '\t' << selection[i].unit << '\t'
              << before.values[i] << '\t' << after.values[i] << '\n';
  return static_cast<bool>(std::cout);
}
} // namespace simumonde_signals
