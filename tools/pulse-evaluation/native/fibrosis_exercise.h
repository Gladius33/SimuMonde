#pragma once
#include "cdm/patient/conditions/SEPulmonaryFibrosis.h"

// Existing Pulse physiology, initialized with and without a fictional model
// coefficient. The simulated exercise action is a probe, not an intervention
// recommendation, fibrosis progression, or a treatment model.
namespace simumonde_fibrosis {
auto open_worker(const std::filesystem::path& root,char** argv,double severity) {
  if(!std::filesystem::is_regular_file(std::filesystem::symlink_status(root / "technical-data-manifest.json")))
    throw std::runtime_error("technical data manifest unavailable");
  auto engine = CreatePulseEngine();
  if(!engine) throw std::runtime_error("native engine unavailable");
  engine->GetLogger()->LogToConsole(false);
  SEPatientConfiguration config(engine->GetLogger());
  config.SetDataRoot(root.string());
  auto& patient = config.GetPatient();
  patient.SetName("simumonde-fictional-fibrosis-exercise");
  patient.SetSex(std::string_view(argv[3]) == "male" ? ePatient_Sex::Male : ePatient_Sex::Female);
  patient.GetAge().SetValue(number(argv[4],18,65),TimeUnit::yr);
  patient.GetHeight().SetValue(number(argv[5],1,2.5),LengthUnit::m);
  patient.GetWeight().SetValue(number(argv[6],30,200),MassUnit::kg);
  if(severity > 0) config.GetConditions().GetPulmonaryFibrosis().GetSeverity().SetValue(severity);
  if(!engine->InitializeEngine(config)) throw std::runtime_error("native fibrosis model did not stabilize");
  return engine;
}

std::array<double,7> observe_native(const PhysiologyEngine& engine) {
  const auto* rs = engine.GetRespiratorySystem();
  if(!rs || !rs->HasTotalPulmonaryVentilation()) throw std::runtime_error("native ventilation unavailable");
  const auto gas = simumonde_shunt::observe_native(engine);
  return {gas[0],gas[1],gas[2],gas[3],gas[4],gas[5],
    rs->GetTotalPulmonaryVentilation(VolumePerTimeUnit::L_Per_min)};
}

int run(int argc, char** argv) {
  if(argc < 15) return 2;
  const std::string_view sex(argv[3]);
  if(sex != "male" && sex != "female") return 2;
  const auto severity = number(argv[7], 0.0, 0.35);
  const auto plan = simumonde_asthma::plan(argc, argv, 8, number);
  if(std::signbit(severity) || plan.coefficient > 0.3) return 2;
  const auto root = std::filesystem::canonical(argv[2]);
  auto engine = open_worker(root,argv,severity);
  std::ostringstream result;
  result << std::setprecision(17) << "initial-model\tpulmonary-fibrosis\t" << severity
         << "\tmodel-coefficient-not-clinical-stage\n";
  const auto status = simumonde_asthma::run(plan,engine->GetTimeStep(TimeUnit::s),"pulse-4.4.0",
    PulseBuildInformation::Version(),PulseBuildInformation::Hash(),[&]{return engine->AdvanceModelTime();},
    [&]{return observe_native(*engine);},[&](double level) {
      SEExercise event;
      event.GetIntensity().SetValue(level);
      return engine->ProcessAction(event);
    },"simumonde-native-fibrosis-exercise-v1",result);
  if(status != 0) return status;
  std::cout << result.str();
  return std::cout ? 0 : 7;
}
}  // namespace simumonde_fibrosis
