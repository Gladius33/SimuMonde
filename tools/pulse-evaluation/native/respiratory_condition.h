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

inline auto open_worker(const char* path, bool male, double age, double length,
                        double mass, const std::array<double,3>* shape) {
  const auto root = std::filesystem::canonical(path);
  const auto manifest = root / "technical-data-manifest.json";
  if (!std::filesystem::is_regular_file(std::filesystem::symlink_status(manifest))) throw std::invalid_argument("missing technical data");
  auto engine = CreatePulseEngine();
  if (!engine) throw std::runtime_error("engine unavailable");
  engine->GetLogger()->LogToConsole(false);
  SEPatientConfiguration config(engine->GetLogger());
  config.SetDataRoot(root.string());
  auto& patient = config.GetPatient();
  patient.SetName("simumonde-fictional-respiratory-baseline");
  patient.SetSex(male ? ePatient_Sex::Male : ePatient_Sex::Female);
  patient.GetAge().SetValue(age, TimeUnit::yr);
  patient.GetHeight().SetValue(length, LengthUnit::m);
  patient.GetWeight().SetValue(mass, MassUnit::kg);
  if (shape) {
    auto& condition = config.GetConditions().GetChronicObstructivePulmonaryDisease();
    condition.GetBronchitisSeverity().SetValue((*shape)[0]);
    condition.GetEmphysemaSeverity(eLungCompartment::LeftLung).SetValue((*shape)[1]);
    condition.GetEmphysemaSeverity(eLungCompartment::RightLung).SetValue((*shape)[2]);
  }
  if (!engine->InitializeEngine(config)) throw std::runtime_error("engine did not stabilize");
  return engine;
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
  auto engine = open_worker(argv[2], sex == "male", age, length, mass, conditioned ? &shape : nullptr);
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
// Each row applies only the vendor's normalized fictional exercise
// command, then advances the same one native model to a checked frontier.
inline int run_controls(int argc, char** argv) {
  constexpr unsigned max_steps=8;
  if (argc < 12 || argc > 11+static_cast<int>(max_steps) ||
      std::string_view(argv[7]) != model_id) return 2;
  const std::string_view sex(argv[3]);
  if (sex != "male" && sex != "female") return 2;
  const auto age=number(argv[4],18,65), length=number(argv[5],1,2.5), mass=number(argv[6],30,200);
  std::array<double,3> shape{};
  for (unsigned i=0; i!=shape.size(); ++i) shape[i]=number(argv[8+i],0.0,0.35);
  if (std::none_of(shape.begin(),shape.end(),[](double x){return x>0.0;})) return 2;
  struct Planned { unsigned end; double level; };
  std::vector<Planned> plan;
  unsigned prior=0;
  for (int i=11; i<argc; ++i) {
    std::string_view raw(argv[i]);
    const auto at=raw.find(':');
    if (at==raw.npos || at==0 || raw.find(':',at+1)!=raw.npos) return 2;
    unsigned end=0;
    const auto parse=std::from_chars(raw.data(),raw.data()+at,end);
    if (parse.ec!=std::errc{} || parse.ptr!=raw.data()+at || end>10000 || end%20!=0 ||
        end<=prior || end-prior<100) return 2;
    const auto level=number(argv[i]+at+1,0,0.3);
    plan.push_back({end,level});
    prior=end;
  }
  auto engine=open_worker(argv[2],sex=="male",age,length,mass,&shape);
  const auto baseline=inspect(*engine);
  std::vector<std::array<double,4>> observed;
  prior=0;
  for (const auto& step : plan) {
    SEExercise event;
    event.GetIntensity().SetValue(step.level);
    if (!engine->ProcessAction(event) || !engine->AdvanceModelTime((step.end-prior)/1000.0,TimeUnit::s)) return 4;
    auto row=inspect(*engine);
    if (std::abs((row[0]-baseline[0])-step.end/1000.0)>1e-8) return 4;
    observed.push_back(row);
    prior=step.end;
  }
  std::cout << std::setprecision(17) << "simumonde-native-respiratory-controls-v1\tpulse-4.4.0\t"
            << PulseBuildInformation::Version() << '\t' << PulseBuildInformation::Hash()
            << '\t' << model_id << '\t' << plan.size();
  for (double v:shape) std::cout << '\t' << v;
  std::cout << "\nbaseline";
  for(double v:baseline) std::cout << '\t' << v;
  for (size_t i=0; i<plan.size(); ++i) {
    std::cout << "\nstep\t" << plan[i].end << '\t' << plan[i].level;
    for(double v:observed[i]) std::cout << '\t' << v;
  }
  std::cout << '\n';
  return std::cout ? 0 : 7;
}


inline int quiet_contract() {
  std::cout << "simumonde-native-quiet-respiratory-contract-v1\tpulse-4.4.0\t"
            << PulseBuildInformation::Version() << '\t' << PulseBuildInformation::Hash()
            << "\tposture-unspecified\t120000\t13\t20\n";
  return std::cout ? 0 : 7;
}

// Bounded quiet observations with no positional or clinical claim.
inline int run_quiet_grid(int argc, char** argv) {
  constexpr int first = 8;
  constexpr unsigned max_offset = 120000;
  constexpr unsigned step_ms = 20;
  if (argc < first + 3 || argc > first + 13) return 2;
  const std::string_view sex(argv[3]), posture(argv[7]);
  if ((sex != "male" && sex != "female") || posture != "unspecified") return 2;
  const auto age = number(argv[4], 18, 65);
  const auto length = number(argv[5], 1, 2.5);
  const auto mass = number(argv[6], 30, 200);
  std::vector<unsigned> grid;
  for (int i = first; i < argc; ++i) {
    const std::string_view raw(argv[i]);
    unsigned at = 0;
    const auto parsed = std::from_chars(raw.data(), raw.data()+raw.size(), at);
    if (parsed.ec != std::errc{} || parsed.ptr != raw.data()+raw.size()
        || (raw.size() > 1 && raw.front() == '0') || at > max_offset || at % step_ms
        || (grid.empty() ? at != 0 : at <= grid.back())) return 2;
    grid.push_back(at);
  }
  auto engine = open_worker(argv[2], sex == "male", age, length, mass, nullptr);
  const auto dt = engine->GetTimeStep(TimeUnit::s);
  if (!std::isfinite(dt) || std::abs(dt - 0.02) > 1e-12) return 3;
  const auto start = engine->GetSimulationTime(TimeUnit::s);
  std::ostringstream result;
  result << std::setprecision(17) << "simumonde-native-quiet-respiratory-grid-v1\tpulse-4.4.0\t"
         << PulseBuildInformation::Version() << '\t' << PulseBuildInformation::Hash()
         << "\tposture-unspecified\tnative-derived-ventilation\t" << grid.size() << '\n';
  unsigned elapsed = 0;
  for (unsigned at : grid) {
    for (; elapsed < at; elapsed += step_ms) if (!engine->AdvanceModelTime()) return 4;
    const auto row = inspect(*engine);
    if (!std::isfinite(start) || std::abs((row[0]-start)-at/1000.0) > 1e-8) return 3;
    result << "observation\t" << at;
    for (double value : row) result << '\t' << value;
    result << '\n';
  }
  result << "complete\t" << elapsed << '\n';
  std::cout << result.str();
  return std::cout ? 0 : 7;
}
}
