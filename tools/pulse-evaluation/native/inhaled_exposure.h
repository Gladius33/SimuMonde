#pragma once
#include "cdm/properties/SEScalarMassPerVolume.h"
#include "cdm/substance/SESubstance.h"
#include "cdm/substance/SESubstanceManager.h"
#include <sstream>

// Observes the native fate of an optional, hash-pinned vendor teaching
// compound. No administration parameters or patient advice are accepted.
namespace simumonde_exposure {
constexpr std::string_view boundary="sample-before-fixture";
constexpr std::string_view compound="Albuterol";
unsigned offset(std::string_view raw) {
  unsigned n{};
  const auto decoded=std::from_chars(raw.data(),raw.data()+raw.size(),n);
  if(decoded.ec!=std::errc{} || decoded.ptr!=raw.data()+raw.size() || n>180000 || n%1000)
    throw std::invalid_argument("invalid exposure grid");
  return n;
}
void optional_value(std::ostream& out,bool has,double value) {
  if(!has) out << "\t-";
  else {
    if(!std::isfinite(value) || value<0 || std::signbit(value))
      throw std::runtime_error("invalid native substance observation");
    out << '\t' << value;
  }
}
int run(int argc,char** argv) {
  if(!simumonde_showcase::Available || argc<13 || argc>25) return 2;
  const std::string_view sex(argv[3]),arm(argv[7]);
  if((sex!="male" && sex!="female") || (arm!="reference" && arm!="fixture")) return 2;
  const bool active_arm=arm=="fixture";
  const auto onset=offset(argv[8]);
  if(!onset) return 2;
  std::vector<unsigned> grid;
  for(int i=9;i<argc;++i) {
    auto at=offset(argv[i]);
    if(grid.empty() ? at!=0 : at<=grid.back()) return 2;
    grid.push_back(at);
  }
  if(grid.back()<=onset || !std::binary_search(grid.begin(),grid.end(),onset)) return 2;
  if(grid.size()<4) return 2;
  const auto root=std::filesystem::canonical(argv[2]).string();
  auto engine=simumonde_respiratory::open_worker(root.c_str(),sex=="male",number(argv[4],18,65),
    number(argv[5],1,2.5),number(argv[6],30,200),nullptr);
  const auto* sub=engine->GetSubstanceManager().GetSubstance(std::string(compound));
  if(!sub) return 3;
  const auto dt=engine->GetTimeStep(TimeUnit::s);
  if(!std::isfinite(dt) || dt<0.001 || dt>0.1) return 3;
  const auto step=static_cast<unsigned>(std::lround(1000*dt));
  const auto base=engine->GetSimulationTime(TimeUnit::s);
  if(!step || 1000%step || !std::isfinite(base) || base<0 || std::abs(dt-step/1000.0)>1e-12) return 3;
  std::ostringstream result;
  result << std::setprecision(17) << "simumonde-native-inhaled-exposure-v1\tpulse-4.4.0\t"
         << PulseBuildInformation::Version() << '\t' << PulseBuildInformation::Hash()
         << '\t' << compound << '\t' << arm << '\t' << onset << '\t' << step << '\t'
         << grid.size() << '\t' << boundary << '\n';
  unsigned current=0;
  bool seen=false;
  for(unsigned at:grid) {
    for(;current<at;current+=step) {
      if(!engine->AdvanceModelTime()) return 4;
      if(active_arm && current>=onset && simumonde_showcase::active(*engine)) {
#ifdef SIMUMONDE_HAS_PULSE_SHOWCASE
        const auto* equipment=engine->GetInhaler();
        if(!equipment || !equipment->GetSubstance() || std::string_view(equipment->GetSubstance()->GetName())!=compound) return 5;
#endif
        seen=true;
      }
    }
    const auto t=engine->GetSimulationTime(TimeUnit::s);
    if(!std::isfinite(t) || std::abs((t-base)-at/1000.0)>1e-8) return 5;
    result << "observation\t" << at << '\t' << t;
    optional_value(result,sub->HasPlasmaConcentration(),sub->GetPlasmaConcentration(MassPerVolumeUnit::ug_Per_L));
    optional_value(result,sub->HasMassInBlood(),sub->GetMassInBlood(MassUnit::ug));
    optional_value(result,sub->HasMassInTissue(),sub->GetMassInTissue(MassUnit::ug));
    result << '\n';
    if(at==onset) {
      if(active_arm && !simumonde_showcase::act(*engine,root)) return 6;
      result << "fixture\t" << at << '\t' << (active_arm ? "accepted" : "reference") << '\n';
    }
  }
  if(active_arm && !seen) return 7;
  result << "complete\t" << current << '\t' << (seen ? "inhaler-observed" : "no-fixture") << '\t' << boundary << '\n';
  std::cout << result.str();
  return std::cout ? 0 : 8;
}
}  // namespace simumonde_exposure
