// Compatibility probe only. No diagnosis, treatment recommendations or new physiology.
#include "engine/PulseEngine.h"
#include "cdm/engine/SEPatientConfiguration.h"
#include "cdm/patient/SEPatient.h"
#include "cdm/patient/actions/SEAcuteStress.h"
#include "cdm/patient/actions/SEExercise.h"
#include "cdm/properties/SEScalar0To1.h"
#include "cdm/properties/SEScalarFrequency.h"
#include "cdm/properties/SEScalarLength.h"
#include "cdm/properties/SEScalarMass.h"
#include "cdm/properties/SEScalarTime.h"
#include "cdm/system/physiology/SECardiovascularSystem.h"
#include "cdm/system/physiology/SERespiratorySystem.h"
#include "cdm/utils/Logger.h"
#include <algorithm>
#include <array>
#include <cmath>
#include <filesystem>
#include <iomanip>
#include <iostream>
#include <stdexcept>
#include <string>

double number(const char* raw, double low, double high) {
  const std::string input(raw);
  std::size_t end = 0;
  const auto x = std::stod(input, &end);
  if (end != input.size() || !std::isfinite(x) || x < low || x > high)
    throw std::invalid_argument("out of probe range");
  return x;
}

std::array<double, 3> observe(const PhysiologyEngine& engine) {
  const auto* cv = engine.GetCardiovascularSystem();
  const auto* resp = engine.GetRespiratorySystem();
  if (!cv || !resp || !cv->HasHeartRate() || !resp->HasRespirationRate())
    throw std::runtime_error("requested signal not available");
  std::array<double, 3> result = {engine.GetSimulationTime(TimeUnit::s),
    cv->GetHeartRate(FrequencyUnit::Per_min), resp->GetRespirationRate(FrequencyUnit::Per_min)};
  for (auto v : result) if (!std::isfinite(v)) throw std::runtime_error("invalid generated observation");
  return result;
}

bool apply(PhysiologyEngine& engine, const std::string& action, double strength) {
  if (action == "none") return strength == 0;
  if (action == "exercise") {
    SEExercise event;
    event.GetIntensity().SetValue(strength);
    return engine.ProcessAction(event);
  }
  if (action == "acute-stress") {
    SEAcuteStress event;
    event.GetSeverity().SetValue(strength);
    return engine.ProcessAction(event);
  }
  return false;
}

int main(int argc, char** argv) {
  try {
    if (argc != 9) {
      std::cerr << "usage: profile_probe DATA_ROOT male|female AGE_YRS HEIGHT_M WEIGHT_KG ACTION STRENGTH SECONDS\n";
      return 2;
    }
    const auto root = std::filesystem::canonical(argv[1]);
    if (!std::filesystem::is_directory(root)) return 2;
    // Do not call native initialization on an absent/mispointed data bundle.
    // These are only structural guards; the experiment verifier checks hashes.
    for (const char* rel : {"technical-data-manifest.json", "patients/StandardMale.json",
         "patients/StandardFemale.json", "environments/Standard.json", "substances/Oxygen.json",
         "substances/CarbonDioxide.json", "substances/Nitrogen.json"}) {
      const auto path = root / rel;
      if (!std::filesystem::is_regular_file(std::filesystem::symlink_status(path))
          || std::filesystem::file_size(path) < 3) return 2;
    }
    const std::string sex(argv[2]), action(argv[6]);
    if ((sex != "male" && sex != "female") ||
        (action != "none" && action != "exercise" && action != "acute-stress")) return 2;
    const auto age = number(argv[3], 18, 65), height = number(argv[4], 1, 2.5);
    const auto weight = number(argv[5], 30, 200), strength = number(argv[7], 0, 0.3);
    const auto seconds = number(argv[8], 0.1, 10.0);
    if (action == "none" && strength != 0) return 2;
    auto engine = CreatePulseEngine();
    if (!engine) return 3;
    // Materialize Pulse's lazy controller on the concrete instance before
    // any early return or exception reaches the base destructor.
    engine->GetLogger()->LogToConsole(false);
    auto restarted = CreatePulseEngine();
    if (!restarted) return 3;
    restarted->GetLogger()->LogToConsole(false);
    SEPatientConfiguration config(engine->GetLogger());
    config.SetDataRoot(root.string());
    auto& p = config.GetPatient();
    p.SetName("simumonde-synthetic-probe");
    p.SetSex(sex == "male" ? ePatient_Sex::Male : ePatient_Sex::Female);
    p.GetAge().SetValue(age, TimeUnit::yr);
    p.GetHeight().SetValue(height, LengthUnit::m);
    p.GetWeight().SetValue(weight, MassUnit::kg);
    if (!engine->InitializeEngine(config)) return 3;
    const auto baseline = observe(*engine);
    std::string snapshot;
    if (!engine->SerializeToString(snapshot, eSerializationFormat::JSON) ||
        snapshot.empty() || !restarted->SerializeFromString(snapshot, eSerializationFormat::JSON)) return 4;
    if (!apply(*engine, action, strength) || !apply(*restarted, action, strength) ||
        !engine->AdvanceModelTime(seconds, TimeUnit::s) ||
        !restarted->AdvanceModelTime(seconds, TimeUnit::s)) return 5;
    const auto final = observe(*engine), replay = observe(*restarted);
    if (final[0] <= baseline[0] || std::fabs(final[0] - replay[0]) > 1e-8) return 6;
    std::array<double, 3> difference{};
    bool within = true;
    for (std::size_t i = 0; i < final.size(); ++i) {
      difference[i] = std::fabs(final[i] - replay[i]);
      if (difference[i] > 1e-9 * std::max(1.0, std::fabs(final[i]))) within = false;
    }
    // Observations correspond to the fresh run, not the reloaded branch.
    // Report restart discrepancies rather than passing them off as exact.
    std::cout << std::setprecision(17) << "pulse-candidate-v1\t" << PulseBuildInformation::Version()
      << '\t' << PulseBuildInformation::Hash() << '\t' << baseline[0] << '\t' << baseline[1]
      << '\t' << baseline[2] << '\t' << final[0] << '\t' << final[1] << '\t' << final[2]
      << '\t' << (within ? "replay-within-probe-tolerance" : "replay-drift-observed")
      << '\t' << difference[0] << '\t' << difference[1] << '\t' << difference[2] << '\n';
    return 0;
  } catch (const std::exception& e) {
    std::cerr << "profile probe rejected the input or engine state: " << e.what() << '\n';
    return 7;
  }
}
