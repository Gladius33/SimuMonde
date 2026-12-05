#pragma once
#include <algorithm>
#include <array>
#include <charconv>
#include <cmath>
#include <iomanip>
#include <iostream>
#include <sstream>
#include <stdexcept>
#include <string_view>
#include <vector>

// Shared causal protocol only. Neither physiology nor state is shared.
namespace simumonde_asthma {
constexpr std::string_view Boundary = "sample-before-action";
unsigned offset(std::string_view raw, unsigned horizon_ms=60000) {
  unsigned n{};
  const auto decoded=std::from_chars(raw.data(),raw.data()+raw.size(),n);
  if (decoded.ec!=std::errc{} || decoded.ptr!=raw.data()+raw.size() || n>horizon_ms || n%100)
    throw std::invalid_argument("invalid asthma grid");
  return n;
}
struct Plan {
  unsigned start, stop;
  double coefficient;
  std::vector<unsigned> grid;
};
template<class Number>
Plan plan(int argc, char** argv, int base, Number number, unsigned horizon_ms=60000) {
  const int first = base+3;
  if (argc<first+4 || argc>first+16) throw std::invalid_argument("invalid asthma length");
  Plan plan{offset(argv[base],horizon_ms),offset(argv[base+1],horizon_ms),number(argv[base+2],0.0,0.5),{}};
  if (plan.start==0 || plan.stop<=plan.start || std::signbit(plan.coefficient))
    throw std::invalid_argument("invalid asthma action");
  for(int i=first;i<argc;++i) {
    const auto at=offset(argv[i],horizon_ms);
    if(plan.grid.empty() ? at!=0 : at<=plan.grid.back()) throw std::invalid_argument("invalid sample ordering");
    plan.grid.push_back(at);
  }
  if(plan.grid.back()<=plan.stop ||
     !std::binary_search(plan.grid.begin(),plan.grid.end(),plan.start) ||
     !std::binary_search(plan.grid.begin(),plan.grid.end(),plan.stop))
    throw std::invalid_argument("unsampled asthma boundary");
  return plan;
}

template<class Advance,class Observe,class Apply>
int run(const Plan& plan, double dt, std::string_view id, std::string_view version, std::string_view revision,
        Advance advance, Observe observe, Apply apply,
        std::string_view wire="simumonde-native-asthma-grid-v1", std::ostream& output=std::cout) {
  if(!std::isfinite(dt) || dt<0.001 || dt>0.1) return 3;
  const auto step=static_cast<unsigned>(std::lround(1000*dt));
  if(step==0 || 100%step || std::abs(dt-step/1000.0)>1e-12) return 3;
  const auto origin=observe()[0];
  if(!std::isfinite(origin) || origin<0) return 3;

  std::ostringstream result;
  result << std::setprecision(17) << wire << '\t' << id << '\t' << version << '\t' << revision
      << '\t' << plan.start << '\t' << plan.stop << '\t' << plan.coefficient << '\t' << step
      << '\t' << plan.grid.size() << '\t' << Boundary << '\n';
  unsigned current=0;
  for(unsigned target:plan.grid) {
    for(;current<target;current+=step) if(!advance()) return 4;
    const auto row=observe();
    for(const double value:row) if(!std::isfinite(value) || value<0) return 5;
    if(std::abs((row[0]-origin)-target/1000.0)>1e-8 || row[1]>1 || row[2]<=0) return 5;
    result << "observation\t" << target;
    for(const double value:row) result << '\t' << value;
    result << '\n';
    if(target==plan.start || target==plan.stop) {
      const auto coefficient=target==plan.start ? plan.coefficient : 0.0;
      if(plan.coefficient>0 && !apply(coefficient)) return 6;
      result << "action\t" << target << '\t' << coefficient << '\t'
             << (plan.coefficient==0 ? "reference" : target==plan.start ? "applied" : "withdrawn") << '\n';
    }
  }
  result << "complete\t" << current << '\t' << Boundary << '\n';
  output << result.str();
  return output ? 0 : 7;
}

template<class Engine,class Time,class Rate,class Volume>
std::array<double,5> observation(Engine& e,const Time& sec,const Rate& bpm,const Volume& ml) {
  const auto* cv=e.GetCardiovascularSystem();
  const auto* rs=e.GetRespiratorySystem();
  const auto* blood=e.GetBloodChemistrySystem();
  if(!cv || !rs || !blood || !cv->HasHeartRate() || !rs->HasRespirationRate() ||
     !rs->HasTidalVolume() || !blood->HasOxygenSaturation()) throw std::runtime_error("native signal unavailable");
  return {e.GetSimulationTime(sec),blood->GetOxygenSaturation(),cv->GetHeartRate(bpm),
          rs->GetRespirationRate(bpm),rs->GetTidalVolume(ml)};
}
}  // namespace simumonde_asthma
