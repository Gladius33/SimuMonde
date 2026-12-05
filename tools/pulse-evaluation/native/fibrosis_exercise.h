#pragma once
#include "cdm/patient/conditions/SEPulmonaryFibrosis.h"

// Existing Pulse physiology, initialized with and without a fictional model
// coefficient. The simulated exercise action is a probe, not an intervention
// recommendation, fibrosis progression, or a treatment model.
namespace simumonde_fibrosis {
int run(int argc, char** argv) {
  if(argc < 15) return 2;
  const std::string_view sex(argv[3]);
  if(sex != "male" && sex != "female") return 2;
  const auto severity = number(argv[7], 0.0, 0.35);
  const auto plan = simumonde_asthma::plan(argc, argv, 8, number);
  if(std::signbit(severity) || plan.coefficient > 0.3) return 2;
  const auto root = std::filesystem::canonical(argv[2]);
  if(!std::filesystem::is_regular_file(std::filesystem::symlink_status(root / "technical-data-manifest.json")))
    return 2;
  auto engine = CreatePulseEngine();
  if(!engine) return 3;
  engine->GetLogger()->LogToConsole(false);
  SEPatientConfiguration config(engine->GetLogger());
  config.SetDataRoot(root.string());
  auto& patient = config.GetPatient();
  patient.SetName("simumonde-fictional-fibrosis-exercise");
  patient.SetSex(sex == "male" ? ePatient_Sex::Male : ePatient_Sex::Female);
  patient.GetAge().SetValue(number(argv[4],18,65),TimeUnit::yr);
  patient.GetHeight().SetValue(number(argv[5],1,2.5),LengthUnit::m);
  patient.GetWeight().SetValue(number(argv[6],30,200),MassUnit::kg);
  if(severity > 0) config.GetConditions().GetPulmonaryFibrosis().GetSeverity().SetValue(severity);
  if(!engine->InitializeEngine(config)) return 4;
  std::ostringstream result;
  result << std::setprecision(17) << "initial-model\tpulmonary-fibrosis\t" << severity
         << "\tmodel-coefficient-not-clinical-stage\n";
  auto observe = [&] {
    const auto* rs = engine->GetRespiratorySystem();
    if(!rs || !rs->HasTotalPulmonaryVentilation()) throw std::runtime_error("native ventilation unavailable");
    const auto gas = simumonde_shunt::observe_native(*engine);
    return std::array<double,7>{gas[0],gas[1],gas[2],gas[3],gas[4],gas[5],
      rs->GetTotalPulmonaryVentilation(VolumePerTimeUnit::L_Per_min)};
  };
  const auto status = simumonde_asthma::run(plan,engine->GetTimeStep(TimeUnit::s),"pulse-4.4.0",
    PulseBuildInformation::Version(),PulseBuildInformation::Hash(),[&]{return engine->AdvanceModelTime();},
    observe,[&](double level) {
      SEExercise event;
      event.GetIntensity().SetValue(level);
      return engine->ProcessAction(event);
    },"simumonde-native-fibrosis-exercise-v1",result);
  if(status != 0) return status;
  std::cout << result.str();
  return std::cout ? 0 : 7;
}
}  // namespace simumonde_fibrosis
