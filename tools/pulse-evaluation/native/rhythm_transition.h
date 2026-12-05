#pragma once
#include "cdm/patient/actions/SEArrhythmia.h"

// Reuse the pinned Pulse sinus-rhythm scenario mechanics. No shock, drugs,
// diagnosis, measured ECG, or patient-specific intervention is modeled here.
namespace simumonde_rhythm {
double reported(eHeartRhythm value) {
  switch(value) {
    case eHeartRhythm::NormalSinus: return 0.0;
    case eHeartRhythm::SinusBradycardia: return 1.0;
    case eHeartRhythm::SinusTachycardia: return 2.0;
    default: return 3.0; // Other engine-reported category, not looked up/inferred.
  }
}
std::array<double,8> observe_native(const PhysiologyEngine& e) {
  const auto* cv=e.GetCardiovascularSystem();
  const auto* blood=e.GetBloodChemistrySystem();
  if(!cv || !blood || !blood->HasOxygenSaturation() || !cv->HasHeartRate() ||
     !cv->HasMeanArterialPressure() || !cv->HasCardiacOutput() ||
     !cv->HasCentralVenousPressure() || !cv->HasHeartStrokeVolume())
    throw std::runtime_error("native rhythm readout unavailable");
  return {e.GetSimulationTime(TimeUnit::s),blood->GetOxygenSaturation(),
    cv->GetHeartRate(FrequencyUnit::Per_min),cv->GetMeanArterialPressure(PressureUnit::mmHg),
    cv->GetCardiacOutput(VolumePerTimeUnit::L_Per_min),cv->GetCentralVenousPressure(PressureUnit::mmHg),
    cv->GetHeartStrokeVolume(VolumeUnit::mL),reported(cv->GetHeartRhythm())};
}
int play(PhysiologyEngine& engine, const simumonde_asthma::Plan& plan, std::string_view wire) {
  return simumonde_asthma::run(plan,engine.GetTimeStep(TimeUnit::s),"pulse-4.4.0",PulseBuildInformation::Version(),
    PulseBuildInformation::Hash(),[&]{return engine.AdvanceModelTime();},
    [&]{return observe_native(engine);},[&](double transition) {
      SEArrhythmia event;
      event.SetRhythm(transition>0.0 ? eHeartRhythm::SinusTachycardia : eHeartRhythm::NormalSinus);
      return engine.ProcessAction(event);
    },wire);
}
int run(int argc,char** argv) {
  if(argc<14) return 2;
  const std::string_view sex(argv[3]);
  if(sex!="male" && sex!="female") return 2;
  const auto plan=simumonde_asthma::plan(argc,argv,7,number,420000);
  // 0 and 0.5 are private arm selectors required by the shared causal wire.
  // They never determine severity, rhythm magnitude, or any physiologic input.
  if(plan.coefficient!=0.0 && plan.coefficient!=0.5) return 2;
  auto engine=simumonde_respiratory::open_worker(argv[2],sex=="male",number(argv[4],18,65),
    number(argv[5],1,2.5),number(argv[6],30,200),nullptr);
  return play(*engine,plan,"simumonde-native-sinus-rhythm-transition-v1");
}

// Fixed upstream synthetic verification fixture, not a profile default or
// a simulation API path. The local verifier pins the technical data and
// compares this trajectory only to the same vendor's rounded archived CSV.
int upstream_standard(int argc,char** argv) {
  if(argc!=3) return 2;
  const auto root=std::filesystem::canonical(argv[2]);
  if(!std::filesystem::is_regular_file(std::filesystem::symlink_status(root / "technical-data-manifest.json"))
     || !std::filesystem::is_regular_file(std::filesystem::symlink_status(root / "patients/StandardMale.json"))) return 7;
  auto engine=CreatePulseEngine();
  if(!engine) return 7;
  engine->GetLogger()->LogToConsole(false);
  SEPatientConfiguration config(engine->GetLogger());
  config.SetDataRoot(root.string());
  config.SetPatientFile("StandardMale.json");
  if(!engine->InitializeEngine(config)) return 7;
  const simumonde_asthma::Plan vendor{30000,150000,0.5,{0,30000,60000,120000,150000,180000,240000,390000}};
  return play(*engine,vendor,"simumonde-native-upstream-standard-sinus-v1");
}

}  // namespace simumonde_rhythm
