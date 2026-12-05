#pragma once
#include "cdm/patient/actions/SEPulmonaryShuntExacerbation.h"
#include "cdm/properties/SEScalarVolumePerTime.h"

// Noninfectious vendor model probe. The user coefficient is not a measured
// shunt fraction, nor does the test predict patient response or a treatment.
namespace simumonde_shunt {
std::array<double,6> observe_native(const PhysiologyEngine& e) {
  const auto* cv=e.GetCardiovascularSystem();
  const auto* blood=e.GetBloodChemistrySystem();
  if(!cv || !blood || !cv->HasCardiacOutput() || !blood->HasOxygenSaturation() ||
     !blood->HasArterialOxygenPressure() || !blood->HasVenousOxygenPressure() ||
     !blood->HasArterialCarbonDioxidePressure())
    throw std::runtime_error("native shunt signals unavailable");
  return {e.GetSimulationTime(TimeUnit::s),blood->GetOxygenSaturation(),
    blood->GetArterialOxygenPressure(PressureUnit::mmHg),
    blood->GetVenousOxygenPressure(PressureUnit::mmHg),
    blood->GetArterialCarbonDioxidePressure(PressureUnit::mmHg),
    cv->GetCardiacOutput(VolumePerTimeUnit::L_Per_min)};
}
int run(int argc,char** argv) {
  if(argc<14) return 2;
  const std::string_view sex(argv[3]);
  if(sex!="male" && sex!="female") return 2;
  const auto plan=simumonde_asthma::plan(argc,argv,7,number);
  auto engine=simumonde_respiratory::open_worker(argv[2],sex=="male",number(argv[4],18,65),
    number(argv[5],1,2.5),number(argv[6],30,200),nullptr);
  return simumonde_asthma::run(plan,engine->GetTimeStep(TimeUnit::s),"pulse-4.4.0",PulseBuildInformation::Version(),
    PulseBuildInformation::Hash(),[&]{return engine->AdvanceModelTime();},
    [&]{return observe_native(*engine);},
    [&](double coefficient) {
      SEPulmonaryShuntExacerbation event;
      event.GetSeverity().SetValue(coefficient);
      return engine->ProcessAction(event);
    },"simumonde-native-shunt-course-v1");
}
}  // namespace simumonde_shunt
