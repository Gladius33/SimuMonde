#pragma once
#include "cdm/patient/conditions/SEChronicObstructivePulmonaryDisease.h"
#include "cdm/properties/SEScalarVolumePerTime.h"

// This probe wires an existing declared Pulse model; no new physiology,
// clinical severity mapping or interventions are implemented here.
namespace simumonde_respiratory {
constexpr std::string_view model_id = "chronic-obstructive-pulmonary-disease";
inline int contract() {
  std::cout << "simumonde-native-respiratory-contract-v1\tpulse-4.4.0\t"
            << PulseBuildInformation::Version() << '\t' << PulseBuildInformation::Hash()
            << '\t' << model_id << "\tbronchitis,left-emphysema,right-emphysema\n";
  return std::cout ? 0 : 7;
}

inline std::array<double, 4> inspect(const PhysiologyEngine& engine) {
  const auto* rs = engine.GetRespiratorySystem();
  if (!rs || !rs->HasRespirationRate() || !rs->HasTidalVolume() || !rs->HasTotalPulmonaryVentilation())
    throw std::runtime_error("requested respiratory output unavailable");
  std::array<double, 4> out{
      engine.GetSimulationTime(TimeUnit::s), rs->GetRespirationRate(FrequencyUnit::Per_min),
      rs->GetTidalVolume(VolumeUnit::mL), rs->GetTotalPulmonaryVentilation(VolumePerTimeUnit::L_Per_min)};
  for (const auto v : out) if (!std::isfinite(v) || v < 0.0) throw std::runtime_error("invalid respiratory output");
  return out;
}

inline int run(int argc, char** argv) {
  if (argc != 9 && argc != 12) return 2;
  const std::string_view mode(argv[7]), sex(argv[3]);
  if ((sex != "male" && sex != "female")
      || (argc == 9 && mode != "plain") || (argc == 12 && mode != model_id)) return 2;
  const auto age = number(argv[4], 18, 65), length = number(argv[5], 1, 2.5), mass = number(argv[6], 30, 200);
  const std::string_view elapsed_text(argv[8]);
  unsigned elapsed{};
  const auto got = std::from_chars(elapsed_text.data(), elapsed_text.data()+elapsed_text.size(), elapsed);
  if (got.ec != std::errc{} || got.ptr != elapsed_text.data()+elapsed_text.size()
      || elapsed < 100 || elapsed > 10000 || elapsed % 20 != 0) return 2;
  std::array<double,3> shape{};
  const bool conditioned = mode == model_id;
  if (conditioned) {
    for (unsigned i = 0; i != shape.size(); ++i) shape[i] = number(argv[9+i], 0.0, 0.35);
    if (std::none_of(shape.begin(),shape.end(),[](double x){return x > 0.0;})) return 2;
  }
  const auto root = std::filesystem::canonical(argv[2]);
  const auto manifest = root / "technical-data-manifest.json";
  if (!std::filesystem::is_regular_file(std::filesystem::symlink_status(manifest))) return 2;
  auto engine = CreatePulseEngine();
  if (!engine) return 3;
  engine->GetLogger()->LogToConsole(false);
  SEPatientConfiguration config(engine->GetLogger());
  config.SetDataRoot(root.string());
  auto& patient = config.GetPatient();
  patient.SetName("simumonde-fictional-respiratory-baseline");
  patient.SetSex(sex == "male" ? ePatient_Sex::Male : ePatient_Sex::Female);
  patient.GetAge().SetValue(age, TimeUnit::yr);
  patient.GetHeight().SetValue(length, LengthUnit::m);
  patient.GetWeight().SetValue(mass, MassUnit::kg);
  if (conditioned) {
    auto& condition = config.GetConditions().GetChronicObstructivePulmonaryDisease();
    condition.GetBronchitisSeverity().SetValue(shape[0]);
    condition.GetEmphysemaSeverity(eLungCompartment::LeftLung).SetValue(shape[1]);
    condition.GetEmphysemaSeverity(eLungCompartment::RightLung).SetValue(shape[2]);
  }
  if (!engine->InitializeEngine(config)) return 3;
  const auto before = inspect(*engine);
  if (!engine->AdvanceModelTime(elapsed/1000.0, TimeUnit::s)) return 3;
  const auto after = inspect(*engine);
  if (std::abs((after[0]-before[0])-elapsed/1000.0) > 1e-8) return 3;
  std::cout << std::setprecision(17) << "simumonde-native-respiratory-baseline-v1\tpulse-4.4.0\t"
            << PulseBuildInformation::Version() << '\t' << PulseBuildInformation::Hash() << '\t'
            << mode << '\t' << elapsed;
  if (conditioned) for(double v:shape) std::cout << '\t' << v;
  std::cout << "\nbefore";
  for(double v:before) std::cout << '\t' << v;
  std::cout << "\nafter";
  for(double v:after) std::cout << '\t' << v;
  std::cout << '\n';
  return std::cout ? 0 : 7;
}
}
