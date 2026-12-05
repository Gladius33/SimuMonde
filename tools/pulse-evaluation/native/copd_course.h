#pragma once
#include "cdm/patient/actions/SEChronicObstructivePulmonaryDiseaseExacerbation.h"
#include "cdm/properties/SEScalarPressureTimePerVolume.h"
#include <sstream>

// Pulse's own noninfectious exacerbation action, exposed for fictional
// parameter studies only. Inputs are model coefficients, not clinical grades.
namespace simumonde_copd {
constexpr std::string_view boundary = "sample-before-exacerbation";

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

int run(int argc, char** argv) {
  if (argc < 18 || argc > 31) return 2;
  const std::string_view sex(argv[3]), arm(argv[7]);
  if ((sex != "male" && sex != "female") || (arm != "reference" && arm != "event")) return 2;
  const bool apply_event = arm == "event";
  const auto age = number(argv[4],18,65), height=number(argv[5],1,2.5), weight=number(argv[6],30,200);
  const auto at = time_ms(argv[8]);
  const auto initial = shape(argv,9), exacerbated = shape(argv,12);
  if (at == 0 || initial == exacerbated || std::all_of(initial.begin(),initial.end(),[](double x){return x==0.0;})) return 2;
  for (unsigned i=0; i!=3; ++i)
    if (initial[i] > 0.35 || exacerbated[i] < initial[i]) return 2;
  std::vector<unsigned> grid;
  for (int i=15; i<argc; ++i) {
    const auto offset = time_ms(argv[i]);
    if (grid.empty() ? offset != 0 : offset <= grid.back()) return 2;
    grid.push_back(offset);
  }
  if (grid.back() <= at || std::find(grid.begin(),grid.end(),at) == grid.end()) return 2;

  auto engine = simumonde_respiratory::open_worker(argv[2],sex=="male",age,height,weight,&initial);
  const auto dt = engine->GetTimeStep(TimeUnit::s);
  if (!std::isfinite(dt) || dt < 0.001 || dt > 0.1) return 3;
  const auto step = static_cast<unsigned>(std::lround(1000 * dt));
  if (step == 0 || 100 % step || std::abs(dt-step/1000.0)>1e-12) return 3;
  const double origin = engine->GetSimulationTime(TimeUnit::s);
  if (!std::isfinite(origin) || origin < 0) return 3;
  std::ostringstream result;
  result << std::setprecision(17) << "simumonde-native-copd-course-v1\tpulse-4.4.0\t"
      << PulseBuildInformation::Version() << '\t' << PulseBuildInformation::Hash()
      << '\t' << arm << '\t' << at << '\t' << step << '\t' << grid.size();
  emit_shape(result,initial);
  emit_shape(result,exacerbated);
  result << '\t' << boundary << '\n';

  unsigned current = 0;
  for (unsigned wanted : grid) {
    for (; current<wanted; current+=step)
      if (!engine->AdvanceModelTime()) return 4;
    const auto resp = simumonde_respiratory::inspect(*engine);
    const auto heart = observe(*engine)[1];
    const auto* rs = engine->GetRespiratorySystem();
    if (!rs || !rs->HasExpiratoryRespiratoryResistance()) return 5;
    const auto resistance = rs->GetExpiratoryRespiratoryResistance(PressureTimePerVolumeUnit::cmH2O_s_Per_L);
    if (!std::isfinite(resistance) || resistance < 0 || heart <= 0 ||
        std::abs((resp[0]-origin)-wanted/1000.0)>1e-8) return 5;
    result << "observation\t" << wanted << '\t' << resp[0] << '\t' << heart << '\t'
           << resp[1] << '\t' << resp[2] << '\t' << resistance << '\n';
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
  result << "complete\t" << current << '\t' << boundary << '\n';
  std::cout << result.str();
  return std::cout ? 0 : 7;
}
}  // namespace simumonde_copd
