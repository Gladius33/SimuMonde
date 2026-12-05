#pragma once

// Optional Pulse-native proof only: one externally triggered, fictional airway
// event. No therapy driver, clinical interpretation, or endogenous prognosis.
#include "cdm/patient/actions/SEAsthmaAttack.h"
#include "cdm/patient/actions/SESupplementalOxygen.h"
#include <sstream>
#include "showcase_action.h"

namespace simumonde_airway {
constexpr std::string_view Event = "pulse-airway-obstruction-v1";
constexpr std::string_view Null = "none";
constexpr std::string_view VirtualSupport = "pulse-default-virtual-support-v1";
constexpr std::string_view AlternateSupport = "pulse-alternate-virtual-support-v1";
constexpr unsigned TickMs = 20;
constexpr unsigned LimitMs = 60000;

inline unsigned offset(const char* raw) {
  const std::string_view token(raw);
  unsigned value = 0;
  const auto [end, error] = std::from_chars(token.data(), token.data() + token.size(), value);
  if (error != std::errc{} || end != token.data() + token.size() ||
      value > LimitMs || value % TickMs != 0)
    throw std::invalid_argument("invalid fictional observation grid");
  return value;
}

inline int run(int argc, char** argv, bool with_support_comparison = false) {
  const int first_sample = with_support_comparison ? 12 : 10;
  if (argc < first_sample + 3 || argc > first_sample + 16) return 2;
  const std::string_view sex(argv[3]), model(argv[7]);
  if ((sex != "male" && sex != "female") || (model != Event && model != Null)) return 2;
  const auto age = number(argv[4], 18, 65);
  const auto height = number(argv[5], 1, 2.5);
  const auto weight = number(argv[6], 30, 200);
  const auto event_time = offset(argv[8]);
  const auto magnitude = number(argv[9], 0, 0.5);
  if (event_time == 0 || std::signbit(magnitude) || (model == Null) != (magnitude == 0)) return 2;
  const std::string_view support = with_support_comparison ? argv[10] : Null;
  const auto support_time = with_support_comparison ? offset(argv[11]) : 0U;
  if (with_support_comparison &&
      (model != Event || (support != Null && support != VirtualSupport && support != AlternateSupport &&
       support != simumonde_showcase::Preset) || support_time <= event_time)) return 2;
  const bool showcase = support == simumonde_showcase::Preset;
  if (showcase && !simumonde_showcase::Available) return 11;
  std::vector<unsigned> grid;
  for (int i = first_sample; i < argc; ++i) {
    auto t = offset(argv[i]);
    if (grid.empty() ? t != 0 : t <= grid.back()) return 2;
    grid.push_back(t);
  }
  if (grid.back() <= event_time || !std::binary_search(grid.begin(), grid.end(), event_time)) return 2;
  if (with_support_comparison &&
      (grid.back() <= support_time || !std::binary_search(grid.begin(), grid.end(), support_time))) return 2;

  const auto root = std::filesystem::canonical(argv[2]);
  if (!std::filesystem::is_directory(root)) return 2;
  for (const char* rel : {"technical-data-manifest.json", "patients/StandardMale.json",
         "patients/StandardFemale.json", "environments/Standard.json", "substances/Oxygen.json",
         "substances/CarbonDioxide.json", "substances/Nitrogen.json"}) {
    const auto path = root / rel;
    if (!std::filesystem::is_regular_file(std::filesystem::symlink_status(path))
        || std::filesystem::file_size(path) < 3) return 2;
  }
  auto engine = CreatePulseEngine();
  if (!engine) return 3;
  engine->GetLogger()->LogToConsole(false);
  SEPatientConfiguration config(engine->GetLogger());
  config.SetDataRoot(root.string());
  auto& profile = config.GetPatient();
  profile.SetName("simumonde-synthetic-airway-transition");
  profile.SetSex(sex == "male" ? ePatient_Sex::Male : ePatient_Sex::Female);
  profile.GetAge().SetValue(age, TimeUnit::yr);
  profile.GetHeight().SetValue(height, LengthUnit::m);
  profile.GetWeight().SetValue(weight, MassUnit::kg);
  if (!engine->InitializeEngine(config)) return 4;
  const double dt = engine->GetTimeStep(TimeUnit::s);
  const double origin = engine->GetSimulationTime(TimeUnit::s);
  if (!std::isfinite(dt) || std::abs(dt - TickMs/1000.0) > 1e-12 ||
      !std::isfinite(origin) || origin < 0) return 5;

  std::ostringstream result;
  result << std::setprecision(17)
         << (with_support_comparison ? "simumonde-native-airway-support-arm-v1\tpulse-4.4.0\t" :
                                       "simumonde-native-airway-transition-v1\tpulse-4.4.0\t")
         << PulseBuildInformation::Version() << '\t' << PulseBuildInformation::Hash()
         << '\t' << model << '\t' << event_time << '\t' << magnitude << '\t' << grid.size();
  if (with_support_comparison) result << '\t' << support << '\t' << support_time;
  result << "\tboundary-observed-before-event\n";
  auto observe_at = [&](unsigned elapsed) {
    const auto* cv = engine->GetCardiovascularSystem();
    const auto* respiration = engine->GetRespiratorySystem();
    const auto* blood = engine->GetBloodChemistrySystem();
    if (!cv || !respiration || !blood || !cv->HasHeartRate() ||
        !respiration->HasRespirationRate() || !respiration->HasTidalVolume() ||
        !blood->HasOxygenSaturation()) return false;
    const bool modeled_pause_can_be_observed = showcase && elapsed > support_time;
    const auto t = engine->GetSimulationTime(TimeUnit::s);
    const auto oxygen = blood->GetOxygenSaturation();
    const auto heart_rate = cv->GetHeartRate(FrequencyUnit::Per_min);
    const auto respiratory_rate = respiration->GetRespirationRate(FrequencyUnit::Per_min);
    const auto tidal_volume = respiration->GetTidalVolume(VolumeUnit::mL);
    if (!std::isfinite(t) || std::abs((t-origin)-elapsed/1000.0) > 1e-8 ||
        !std::isfinite(oxygen) || oxygen < 0 || oxygen > 1 || !std::isfinite(heart_rate) || heart_rate <= 0 ||
        !std::isfinite(respiratory_rate) || std::signbit(respiratory_rate) ||
        !std::isfinite(tidal_volume) || std::signbit(tidal_volume) ||
        (!modeled_pause_can_be_observed && (respiratory_rate == 0 || tidal_volume == 0))) return false;
    result << "observation\t" << elapsed << '\t' << t << '\t' << oxygen << '\t'
           << heart_rate << '\t' << respiratory_rate << '\t' << tidal_volume << '\n';
    return true;
  };

  unsigned current = 0;
  bool event_acknowledged = false;
  bool support_acknowledged = false;
  bool showcase_observed = false;
  for (auto wanted : grid) {
    while (current < wanted) {
      if (!engine->AdvanceModelTime()) return 6;
      current += TickMs;
      if (showcase && support_acknowledged && simumonde_showcase::active(*engine))
        showcase_observed = true;
    }
    if (!observe_at(current)) return 7;
    // Boundary observation is always captured before changing the native model.
    if (current == event_time && model == Event) {
      SEAsthmaAttack event;
      event.GetSeverity().SetValue(magnitude);
      if (!engine->ProcessAction(event)) return 8;
      event_acknowledged = true;
    }
    if (with_support_comparison && current == support_time && support != Null) {
      if (showcase) {
        if (!simumonde_showcase::act(*engine, root.string())) return 10;
      } else {
        SESupplementalOxygen device;
        device.SetDevice(support == VirtualSupport ? eSupplementalOxygen_Device::NasalCannula
                                                   : eSupplementalOxygen_Device::SimpleMask);
        if (!engine->ProcessAction(device)) return 10;
      }
      support_acknowledged = true;
    }
  }
  if (event_acknowledged != (model == Event) ||
      support_acknowledged != (with_support_comparison && support != Null)) return 8;
  if (showcase && !showcase_observed) return 12;
  result << "complete\t" << current << '\t' << (event_acknowledged ? "event-accepted" : "no-event");
  if (with_support_comparison)
    result << '\t' << (showcase_observed ? "inhaler-observed" :
                        support_acknowledged ? "support-accepted" : "no-support");
  result << '\n';
  std::cout << result.str();
  return std::cout ? 0 : 9;
}
}  // namespace simumonde_airway
