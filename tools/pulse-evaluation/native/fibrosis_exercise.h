#pragma once
#include "cdm/patient/conditions/SEPulmonaryFibrosis.h"
#include "cdm/system/physiology/SEEnergySystem.h"
#include "cdm/properties/SEScalarPower.h"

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

// Do not label metabolic power as external mechanical power. Pulse exposes
// achieved command fraction and normalized work rate, not ergometer watts.
std::array<double,11> observe_workload(const PhysiologyEngine& engine) {
  const auto base = observe_native(engine);
  const auto* energy = engine.GetEnergySystem();
  if(!energy || !energy->HasTotalWorkRateLevel() || !energy->HasTotalMetabolicRate())
    throw std::runtime_error("native workload unavailable");
  const auto reported = energy->HasAchievedExerciseLevel();
  return {base[0],base[1],base[2],base[3],base[4],base[5],base[6],
    energy->GetTotalWorkRateLevel(), energy->GetTotalMetabolicRate(PowerUnit::W),
    reported ? 1.0 : 0.0, reported ? energy->GetAchievedExerciseLevel() : 0.0};
}

int run(int argc, char** argv, bool with_workload=false) {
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
  auto apply = [&](double level) {
      SEExercise event;
      event.GetIntensity().SetValue(level);
      return engine->ProcessAction(event);
  };
  auto advance = [&]{ return engine->AdvanceModelTime(); };
  const auto dt = engine->GetTimeStep(TimeUnit::s);
  const auto version = PulseBuildInformation::Version();
  const auto revision = PulseBuildInformation::Hash();
  const auto status = with_workload
    ? simumonde_asthma::run(plan,dt,"pulse-4.4.0",version,revision,advance,
        [&]{return observe_workload(*engine);},apply,"simumonde-native-fibrosis-workload-v1",result)
    : simumonde_asthma::run(plan,dt,"pulse-4.4.0",version,revision,advance,
        [&]{return observe_native(*engine);},apply,"simumonde-native-fibrosis-exercise-v1",result);
  if(status != 0) return status;
  std::cout << result.str();
  return std::cout ? 0 : 7;
}
}  // namespace simumonde_fibrosis
