#pragma once

// Neutral and initialized hydration states in the pinned training model.
// No command is applied after initialization; outputs are not prognoses.
#include "cdm/patient/conditions/SEDehydration.h"
#include "cdm/properties/SEScalarTemperature.h"
#include "cdm/properties/SEScalarVolumePerTime.h"
#include "cdm/system/physiology/SERenalSystem.h"
#include "cdm/system/physiology/SEEnergySystem.h"
#include "cdm/system/physiology/SETissueSystem.h"

namespace simumonde_fluid {
constexpr std::string_view Course = "pulse-hydration-initial-state-v1";
constexpr std::string_view Control = "none";

inline int run(int argc, char** argv, bool renal_course = false) {
  if (argc < 12 || argc > 25) return 2;
  const std::string_view sex(argv[3]), model(argv[7]);
  if ((sex != "male" && sex != "female") || (model != Course && model != Control)) return 2;
  const double age = number(argv[4], 18, 65);
  const double height = number(argv[5], 1, 2.5);
  const double weight = number(argv[6], 30, 200);
  const double shape = number(argv[8], 0, 0.25);
  if (std::signbit(shape) || (model == Control) != (shape == 0)) return 2;
  std::vector<unsigned> grid;
  for (int i = 9; i < argc; ++i) {
    const unsigned t = simumonde_airway::offset(argv[i]);
    if (grid.empty() ? t != 0 : t <= grid.back()) return 2;
    grid.push_back(t);
  }
  const auto root = std::filesystem::canonical(argv[2]);
  const auto manifest = root / "technical-data-manifest.json";
  if (!std::filesystem::is_regular_file(std::filesystem::symlink_status(manifest))) return 2;
  auto engine = CreatePulseEngine();
  if (!engine) return 3;
  engine->GetLogger()->LogToConsole(false);
  SEPatientConfiguration config(engine->GetLogger());
  config.SetDataRoot(root.string());
  auto& profile = config.GetPatient();
  profile.SetName("simumonde-fictional-fluid-course");
  profile.SetSex(sex == "male" ? ePatient_Sex::Male : ePatient_Sex::Female);
  profile.GetAge().SetValue(age, TimeUnit::yr);
  profile.GetHeight().SetValue(height, LengthUnit::m);
  profile.GetWeight().SetValue(weight, MassUnit::kg);
  if (model == Course) config.GetConditions().GetDehydration().GetSeverity().SetValue(shape);
  if (!engine->InitializeEngine(config)) return 4;
  const double dt = engine->GetTimeStep(TimeUnit::s);
  const double origin = engine->GetSimulationTime(TimeUnit::s);
  constexpr auto tick_ms = simumonde_airway::TickMs;
  if (!std::isfinite(dt) || std::abs(dt - tick_ms/1000.0) > 1e-12 ||
      !std::isfinite(origin) || origin < 0) return 5;
  std::ostringstream result;
  result << std::setprecision(17)
         << (renal_course ? "simumonde-native-renal-course-v1" : "simumonde-native-fluid-course-v1")
         << "\tpulse-4.4.0\t"
         << PulseBuildInformation::Version() << '\t' << PulseBuildInformation::Hash()
         << '\t' << model << '\t' << shape << '\t' << grid.size() << "\tno-runtime-actions\n";
  unsigned current = 0;
  for (auto wanted : grid) {
    while (current < wanted) {
      if (!engine->AdvanceModelTime()) return 6;
      current += tick_ms;
    }
    const auto* energy = engine->GetEnergySystem();
    const auto* tissue = engine->GetTissueSystem();
    const auto* cv = engine->GetCardiovascularSystem();
    if (!energy || !tissue || !cv || !energy->HasCoreTemperature() ||
        !tissue->HasTotalFluidVolume() || !cv->HasHeartRate()) return 7;
    const auto t = engine->GetSimulationTime(TimeUnit::s);
    const auto core = energy->GetCoreTemperature(TemperatureUnit::C);
    const auto fluid = tissue->GetTotalFluidVolume(VolumeUnit::L);
    const auto rate = cv->GetHeartRate(FrequencyUnit::Per_min);
    if (!std::isfinite(t) || std::abs((t-origin)-current/1000.0) > 1e-8 ||
        !std::isfinite(core) || !std::isfinite(fluid) || fluid <= 0 ||
        !std::isfinite(rate) || rate <= 0) return 7;
    result << "observation\t" << current << '\t' << t << '\t' << core << '\t'
           << fluid << '\t' << rate;
    if (renal_course) {
      const auto* renal = engine->GetRenalSystem();
      if (!renal || !renal->HasGlomerularFiltrationRate() || !renal->HasUrineProductionRate()) return 7;
      const auto filtration = renal->GetGlomerularFiltrationRate(VolumePerTimeUnit::mL_Per_min);
      const auto urine = renal->GetUrineProductionRate(VolumePerTimeUnit::mL_Per_min);
      if (!std::isfinite(filtration) || filtration < 0 || !std::isfinite(urine) || urine < 0) return 7;
      result << '\t' << filtration << '\t' << urine;
    }
    result << '\n';
  }
  result << "complete\t" << current << "\tno-runtime-actions\n";
  std::cout << result.str();
  return std::cout ? 0 : 9;
}
}  // namespace simumonde_fluid
