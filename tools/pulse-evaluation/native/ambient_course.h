#pragma once
#include "cdm/properties/SEScalarPower.h"
#include "cdm/properties/SEScalarTemperature.h"
#include "cdm/system/environment/actions/SEChangeEnvironmentalConditions.h"
#include "cdm/system/environment/SEEnvironment.h"
#include "cdm/system/environment/SEEnvironmentalConditions.h"
#include "cdm/system/physiology/SEEnergySystem.h"

// Bounded room-temperature stimulus for the vendor thermal model, not
// exposure guidance, treatment, clinical interpretation, or new physiology.
namespace simumonde_ambient {
constexpr std::string_view boundary = "sample-before-ambient-change";

std::array<double,5> thermal_observation(const PhysiologyEngine& e) {
  const auto* env = e.GetEnvironment();
  const auto* energy = e.GetEnergySystem();
  if (!env || !energy || !env->HasEnvironmentalConditions() || !env->HasConvectiveHeatLoss() ||
      !energy->HasCoreTemperature() || !energy->HasSkinTemperature())
    throw std::runtime_error("native thermal properties unavailable");
  const auto* conditions = env->GetEnvironmentalConditions();
  if (!conditions || !conditions->HasAmbientTemperature())
    throw std::runtime_error("native ambient temperature unavailable");
  std::array<double,5> r{
      e.GetSimulationTime(TimeUnit::s),
      conditions->GetAmbientTemperature(TemperatureUnit::C),
      energy->GetCoreTemperature(TemperatureUnit::C),
      energy->GetSkinTemperature(TemperatureUnit::C),
      env->GetConvectiveHeatLoss(PowerUnit::W)};
  for(double val:r) if (!std::isfinite(val)) throw std::runtime_error("native thermal property invalid");
  if(r[0]<0 || r[1]<0 || r[2]<=0 || r[3]<=0) throw std::runtime_error("invalid thermal observation");
  return r;
}

bool change(PhysiologyEngine& e, double target) {
  SEChangeEnvironmentalConditions action;
  action.SetMergeType(eMergeType::Append);
  action.GetEnvironmentalConditions().GetAmbientTemperature().SetValue(target,TemperatureUnit::C);
  return e.ProcessAction(action);
}

int run(int argc,char** argv) {
  if(argc<14 || argc>26) return 2;
  const std::string_view sex(argv[3]);
  if(sex!="male" && sex!="female") return 2;
  const auto begin=simumonde_asthma::offset(argv[7]), end=simumonde_asthma::offset(argv[8]);
  const auto delta=number(argv[9],-4,4);
  if(!begin || end<=begin || (delta==0.0 && std::signbit(delta))) return 2;
  std::vector<unsigned> grid;
  for(int i=10;i<argc;++i) {
    auto at=simumonde_asthma::offset(argv[i]);
    if(grid.empty() ? at!=0 : at<=grid.back()) return 2;
    grid.push_back(at);
  }
  if(grid.back()<=end || !std::binary_search(grid.begin(),grid.end(),begin) ||
     !std::binary_search(grid.begin(),grid.end(),end)) return 2;
  auto engine=simumonde_respiratory::open_worker(argv[2],sex=="male",number(argv[4],18,65),
    number(argv[5],1,2.5),number(argv[6],30,200),nullptr);
  const auto dt=engine->GetTimeStep(TimeUnit::s);
  if(!std::isfinite(dt) || dt<0.001 || dt>0.1) return 3;
  const auto step=static_cast<unsigned>(std::lround(1000*dt));
  if(!step || 100%step || std::abs(dt-step/1000.0)>1e-12) return 3;
  const auto initial=thermal_observation(*engine);
  const auto base=initial[1], changed=base+delta;
  if(base<10 || base>35 || changed<10 || changed>35) return 3;
  std::ostringstream result;
  result << std::setprecision(17) << "simumonde-native-ambient-course-v1\tpulse-4.4.0\t"
         << PulseBuildInformation::Version() << '\t' << PulseBuildInformation::Hash()
         << '\t' << begin << '\t' << end << '\t' << delta << '\t' << base << '\t'
         << step << '\t' << grid.size() << '\t' << boundary << '\n';
  unsigned current=0;
  for(unsigned at:grid) {
    for(;current<at;current+=step) if(!engine->AdvanceModelTime()) return 4;
    const auto sample=thermal_observation(*engine);
    const auto expected=(at>begin && at<=end) ? changed : base;
    if(std::abs((sample[0]-initial[0])-at/1000.0)>1e-8 || std::abs(sample[1]-expected)>1e-10) return 5;
    result << "observation\t" << at;
    for(const double v:sample) result << '\t' << v;
    result << '\n';
    if(at==begin || at==end) {
      const auto target=at==begin ? changed : base;
      if(delta!=0.0 && !change(*engine,target)) return 6;
      result << "ambient-action\t" << at << '\t' << target << '\t'
             << (delta==0.0 ? "reference" : at==begin ? "applied" : "restored-ambient-only") << '\n';
    }
  }
  result << "complete\t" << current << '\t' << boundary << '\n';
  std::cout << result.str();
  return std::cout ? 0 : 7;
}
}  // namespace simumonde_ambient
