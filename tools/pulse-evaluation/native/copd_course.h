#pragma once
#include "cdm/patient/actions/SEChronicObstructivePulmonaryDiseaseExacerbation.h"
#include "cdm/properties/SEScalarPressureTimePerVolume.h"
#include <sstream>

// Pulse's own noninfectious exacerbation action, exposed for fictional
// parameter studies only. Inputs are model coefficients, not clinical grades.
namespace simumonde_copd {
constexpr std::string_view boundary = "sample-before-exacerbation";
constexpr std::string_view Reference = "no-support";
enum class Study { Course, Roundtrip, Support };

unsigned time_ms(std::string_view text) {
  unsigned n{};
  const auto parsed = std::from_chars(text.data(), text.data()+text.size(), n);
  if (parsed.ec != std::errc{} || parsed.ptr != text.data()+text.size() || n > 60000 || n % 100 != 0)
    throw std::invalid_argument("invalid COPD clock");
  return n;
}
std::array<double,3> shape(char** argv, int start) {
  std::array<double,3> values{};
  for (int i=0; i!=3; ++i) {
    values[i] = number(argv[start+i], 0, 0.6);
    if (std::signbit(values[i])) throw std::invalid_argument("invalid COPD coefficient");
  }
  return values;
}
void emit_shape(std::ostream& out, const std::array<double,3>& values) {
  for (const double value : values) out << '\t' << value;
}

std::array<double,5> observation(const PhysiologyEngine& engine) {
  const auto resp = simumonde_respiratory::inspect(engine);
  const auto heart = observe(engine)[1];
  const auto* rs = engine.GetRespiratorySystem();
  if (!rs || !rs->HasExpiratoryRespiratoryResistance())
    throw std::runtime_error("expiratory resistance unavailable");
  const auto resistance = rs->GetExpiratoryRespiratoryResistance(PressureTimePerVolumeUnit::cmH2O_s_Per_L);
  if (!std::isfinite(resistance) || resistance < 0 || heart <= 0)
    throw std::runtime_error("invalid observation");
  return {resp[0], heart, resp[1], resp[2], resistance};
}
void emit_observation(std::ostream& out, std::string_view kind, unsigned ms, const std::array<double,5>& row) {
  out << kind << '\t' << ms;
  for (const double value : row) out << '\t' << value;
  out << '\n';
}

struct RestartBranch {
  std::unique_ptr<PhysiologyEngine> engine;
  double origin_s{};
  unsigned snapshot_bytes{};
};
RestartBranch restart(const PhysiologyEngine& original, double dt) {
  std::string buffer;
  if (!original.SerializeToString(buffer, eSerializationFormat::BINARY) ||
      buffer.empty() || buffer.size() > 8U*1024U*1024U)
    throw std::runtime_error("native checkpoint unavailable");
  auto copy = CreatePulseEngine();
  if (!copy) throw std::runtime_error("cannot create independent native engine");
  copy->GetLogger()->LogToConsole(false);
  if (!copy->SerializeFromString(buffer, eSerializationFormat::BINARY) ||
      copy->GetTimeStep(TimeUnit::s) != dt)
    throw std::runtime_error("native restore refused");
  const auto time = copy->GetSimulationTime(TimeUnit::s);
  if (!std::isfinite(time) || time < 0) throw std::runtime_error("invalid restored time");
  return {std::move(copy), time, static_cast<unsigned>(buffer.size())};
}

int run(int argc, char** argv, Study study = Study::Course) {
  const bool roundtrip = study == Study::Roundtrip;
  const bool support = study == Study::Support;
  const int first = support ? 17 : roundtrip ? 16 : 15;
  if (argc < first + 3 || argc > first + 16) return 2;
  const std::string_view sex(argv[3]), arm(argv[7]);
  if ((sex != "male" && sex != "female") || (arm != "reference" && arm != "event")) return 2;
  const bool apply_event = arm == "event";
  const auto age = number(argv[4],18,65), height=number(argv[5],1,2.5), weight=number(argv[6],30,200);
  const auto at = time_ms(argv[8]);
  const auto initial = shape(argv,9), exacerbated = shape(argv,12);
  if (at == 0 || initial == exacerbated || std::all_of(initial.begin(),initial.end(),[](double x){return x==0.0;})) return 2;
  for (unsigned i=0; i!=3; ++i)
    if (initial[i] > 0.35 || exacerbated[i] < initial[i]) return 2;
  const auto cut = (roundtrip || support) ? time_ms(argv[15]) : 0U;
  const auto preset = support ? std::string_view(argv[16]) : Reference;
  const bool showcase = preset == simumonde_showcase::Preset;
  if (support && (preset != Reference && preset != simumonde_airway::VirtualSupport &&
                  (!showcase || !simumonde_showcase::Available))) return 2;
  std::vector<unsigned> grid;
  for (int i=first; i<argc; ++i) {
    const auto offset = time_ms(argv[i]);
    if (grid.empty() ? offset != 0 : offset <= grid.back()) return 2;
    grid.push_back(offset);
  }
  if (grid.back() <= at || std::find(grid.begin(),grid.end(),at) == grid.end()) return 2;

  if ((roundtrip || support) && (!apply_event || cut <= at || grid.back() <= cut ||
                    std::find(grid.begin(),grid.end(),cut) == grid.end())) return 2;
  const auto root = std::filesystem::canonical(argv[2]);
  if (roundtrip) std::filesystem::current_path(root);
  const auto root_text = root.string();
  auto engine = simumonde_respiratory::open_worker(root_text.c_str(),sex=="male",age,height,weight,&initial);
  const auto dt = engine->GetTimeStep(TimeUnit::s);
  if (!std::isfinite(dt) || dt < 0.001 || dt > 0.1) return 3;
  const auto step = static_cast<unsigned>(std::lround(1000 * dt));
  if (step == 0 || 100 % step || std::abs(dt-step/1000.0)>1e-12) return 3;
  const double origin = engine->GetSimulationTime(TimeUnit::s);
  if (!std::isfinite(origin) || origin < 0) return 3;
  std::ostringstream result;
  result << std::setprecision(17) << (support ? "simumonde-native-copd-support-v1" :
      roundtrip ? "simumonde-native-copd-roundtrip-v1" : "simumonde-native-copd-course-v1")
      << "\tpulse-4.4.0\t" << PulseBuildInformation::Version() << '\t' << PulseBuildInformation::Hash()
      << '\t' << arm << '\t' << at << '\t' << step << '\t' << grid.size();
  emit_shape(result,initial);
  emit_shape(result,exacerbated);
  result << '\t' << boundary;
  if (roundtrip || support) result << '\t' << cut;
  if (support) result << '\t' << preset;
  result << '\n';
  unsigned current = 0;
  RestartBranch copy;
  bool seen_showcase = false;
  for (unsigned wanted : grid) {
    for (; current<wanted; current+=step) {
      if (!engine->AdvanceModelTime() || (copy.engine && !copy.engine->AdvanceModelTime())) return 4;
      if (showcase && current >= cut && simumonde_showcase::active(*engine)) seen_showcase = true;
    }
    const auto row = observation(*engine);
    if (std::abs((row[0]-origin)-wanted/1000.0)>1e-8) return 5;
    emit_observation(result,"observation",wanted,row);
    if (support) {
      const auto* blood = engine->GetBloodChemistrySystem();
      if (!blood || !blood->HasOxygenSaturation()) return 5;
      const auto oxygen = blood->GetOxygenSaturation();
      if (!std::isfinite(oxygen) || oxygen < 0 || oxygen > 1) return 5;
      result << "oxygen\t" << wanted << '\t' << oxygen << '\n';
      if (wanted == cut) {
        if (showcase) {
          if (!simumonde_showcase::act(*engine,root_text)) return 8;
        } else if (preset == simumonde_airway::VirtualSupport) {
          SESupplementalOxygen device;
          device.SetDevice(eSupplementalOxygen_Device::NasalCannula);
          if (!engine->ProcessAction(device)) return 8;
        }
        result << "support\t" << wanted << '\t' << preset << '\n';
      }
    }
    if (roundtrip && wanted == cut) {
      copy = restart(*engine, dt);
      result << "checkpoint\t" << cut << '\t' << copy.snapshot_bytes << '\n';
    }
    if (copy.engine) {
      const auto restored = observation(*copy.engine);
      if (std::abs((restored[0]-copy.origin_s)-(wanted-cut)/1000.0)>1e-8) return 5;
      emit_observation(result,"restored",wanted,restored);
    }
    if (wanted == at) {
      if (apply_event) {
        SEChronicObstructivePulmonaryDiseaseExacerbation event;
        event.GetBronchitisSeverity().SetValue(exacerbated[0]);
        event.GetEmphysemaSeverity(eLungCompartment::LeftLung).SetValue(exacerbated[1]);
        event.GetEmphysemaSeverity(eLungCompartment::RightLung).SetValue(exacerbated[2]);
        if (!engine->ProcessAction(event)) return 6;
      }
      result << "event\t" << wanted << '\t' << (apply_event ? "applied" : "reference") << '\n';
    }
  }
  if (showcase && !seen_showcase) return 9;
  result << "complete\t" << current << '\t' << boundary;
  if (support) result << '\t' << (showcase ? "inhaler-observed" : preset == Reference ? "no-support" : "oxygen-action-accepted");
  result << '\n';
  std::cout << result.str();
  return std::cout ? 0 : 7;
}
}  // namespace simumonde_copd
