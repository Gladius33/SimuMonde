#pragma once

// Neutral and initialized hydration states in the pinned training model.
// No command is applied after initialization; outputs are not prognoses.
#include "cdm/patient/conditions/SEDehydration.h"
#include "cdm/patient/actions/SEConsumeNutrients.h"
#include "cdm/system/physiology/SEGastrointestinalSystem.h"
#include "cdm/patient/conditions/SEChronicRenalStenosis.h"
#include "cdm/properties/SEScalarTemperature.h"
#include "cdm/properties/SEScalarMassPerVolume.h"
#include "cdm/substance/SESubstance.h"
#include "cdm/substance/SESubstanceManager.h"
#include "cdm/properties/SEScalarVolumePerTime.h"
#include "cdm/system/physiology/SERenalSystem.h"
#include "cdm/system/physiology/SEEnergySystem.h"
#include "cdm/system/physiology/SETissueSystem.h"

namespace simumonde_fluid {
constexpr std::string_view Course = "pulse-hydration-initial-state-v1";
constexpr std::string_view Stenosis = "pulse-renal-stenosis-initial-v1";
constexpr std::string_view Control = "none";

enum class Study { Fluid, Renal, Stenosis, Intake, Carbohydrate };
inline unsigned nutrition_offset(std::string_view text) {
  unsigned offset = 0;
  const auto parsed = std::from_chars(text.data(), text.data() + text.size(), offset);
  if (parsed.ec != std::errc{} || parsed.ptr != text.data() + text.size() ||
      offset > 120000 || offset % 100 != 0) throw std::invalid_argument("nutrition offset");
  return offset;
}
inline int run(int argc, char** argv, Study study = Study::Fluid) {
  const bool stenosis = study == Study::Stenosis;
  const bool renal_course = study != Study::Fluid;
  const bool carbohydrate = study == Study::Carbohydrate;
  const bool intake = study == Study::Intake || carbohydrate;
  const auto parse_offset = carbohydrate ? +[](const char* text) { return nutrition_offset(text); }
                                         : simumonde_airway::offset;
  const int first_sample = intake ? 11 : stenosis ? 10 : 9;
  if (argc < first_sample + 3 || argc > first_sample + 16) return 2;
  const std::string_view sex(argv[3]), model(argv[7]);
  if ((sex != "male" && sex != "female") ||
      (model != (stenosis ? Stenosis : Course) && model != Control)) return 2;
  const double age = number(argv[4], 18, 65);
  const double height = number(argv[5], 1, 2.5);
  const double weight = number(argv[6], 30, 200);
  const double shape = number(argv[8], 0, stenosis ? 0.6 : 0.25);
  const double right = stenosis ? number(argv[9], 0, 0.6) : 0;
  if (std::signbit(shape) || std::signbit(right) ||
      (model == Control) != (shape == 0 && right == 0)) return 2;
  const unsigned boundary = intake ? parse_offset(argv[9]) : 0U;
  const double amount = intake ? number(argv[10], 0, carbohydrate ? 30 : 100) : 0;
  if (intake && (boundary == 0 || std::signbit(amount))) return 2;
  std::vector<unsigned> grid;
  for (int i = first_sample; i < argc; ++i) {
    const unsigned t = parse_offset(argv[i]);
    if (grid.empty() ? t != 0 : t <= grid.back()) return 2;
    grid.push_back(t);
  }
  if (intake && (boundary >= grid.back() ||
      std::find(grid.begin(), grid.end(), boundary) == grid.end())) return 2;
  const auto root = std::filesystem::canonical(argv[2]);
  const auto manifest = root / "technical-data-manifest.json";
  if (!std::filesystem::is_regular_file(std::filesystem::symlink_status(manifest))) return 2;
  auto engine = CreatePulseEngine();
  if (!engine) return 3;
  engine->GetLogger()->LogToConsole(false);
  SEPatientConfiguration config(engine->GetLogger());
  config.SetDataRoot(root.string());
  auto& profile = config.GetPatient();
  profile.SetName("simumonde-fictional-fluid-course");
  profile.SetSex(sex == "male" ? ePatient_Sex::Male : ePatient_Sex::Female);
  profile.GetAge().SetValue(age, TimeUnit::yr);
  profile.GetHeight().SetValue(height, LengthUnit::m);
  profile.GetWeight().SetValue(weight, MassUnit::kg);
  if (model == Course) config.GetConditions().GetDehydration().GetSeverity().SetValue(shape);
  if (model == Stenosis) {
    auto& condition = config.GetConditions().GetChronicRenalStenosis();
    condition.GetLeftKidneySeverity().SetValue(shape);
    condition.GetRightKidneySeverity().SetValue(right);
  }
  if (!engine->InitializeEngine(config)) return 4;
  const double dt = engine->GetTimeStep(TimeUnit::s);
  const double origin = engine->GetSimulationTime(TimeUnit::s);
  constexpr auto tick_ms = simumonde_airway::TickMs;
  if (!std::isfinite(dt) || std::abs(dt - tick_ms/1000.0) > 1e-12 ||
      !std::isfinite(origin) || origin < 0) return 5;
  std::ostringstream result;
  result << std::setprecision(17)
         << (carbohydrate ? "simumonde-native-carbohydrate-course-v1" :
             intake ? "simumonde-native-digestive-intake-v1" :
             stenosis ? "simumonde-native-renal-stenosis-v1" :
             renal_course ? "simumonde-native-renal-course-v1" : "simumonde-native-fluid-course-v1")
         << "\tpulse-4.4.0\t"
         << PulseBuildInformation::Version() << '\t' << PulseBuildInformation::Hash()
         << '\t' << model << '\t' << shape;
  if (stenosis) result << '\t' << right;
  if (intake) result << '\t' << boundary << '\t' << amount;
  result << '\t' << grid.size()
         << (intake ? "\tboundary-observed-before-input\n" : "\tno-runtime-actions\n");
  unsigned current = 0;
  for (auto wanted : grid) {
    while (current < wanted) {
      if (!engine->AdvanceModelTime()) return 6;
      current += tick_ms;
    }
    const auto* energy = engine->GetEnergySystem();
    const auto* tissue = engine->GetTissueSystem();
    const auto* cv = engine->GetCardiovascularSystem();
    if (!energy || !tissue || !cv || !energy->HasCoreTemperature() ||
        !tissue->HasTotalFluidVolume() || !cv->HasHeartRate()) return 7;
    const auto t = engine->GetSimulationTime(TimeUnit::s);
    const auto core = energy->GetCoreTemperature(TemperatureUnit::C);
    const auto fluid = tissue->GetTotalFluidVolume(VolumeUnit::L);
    const auto rate = cv->GetHeartRate(FrequencyUnit::Per_min);
    if (!std::isfinite(t) || std::abs((t-origin)-current/1000.0) > 1e-8 ||
        !std::isfinite(core) || !std::isfinite(fluid) || fluid <= 0 ||
        !std::isfinite(rate) || rate <= 0) return 7;
    result << "observation\t" << current << '\t' << t << '\t' << core << '\t'
           << fluid << '\t' << rate;
    if (renal_course) {
      const auto* renal = engine->GetRenalSystem();
      if (!renal || !renal->HasGlomerularFiltrationRate() || !renal->HasUrineProductionRate()) return 7;
      const auto filtration = renal->GetGlomerularFiltrationRate(VolumePerTimeUnit::mL_Per_min);
      const auto urine = renal->GetUrineProductionRate(VolumePerTimeUnit::mL_Per_min);
      if (!std::isfinite(filtration) || filtration < 0 || !std::isfinite(urine) || urine < 0) return 7;
      result << '\t' << filtration << '\t' << urine;
      if (stenosis) {
        if (!renal->HasRenalBloodFlow()) return 7;
        const double flow = renal->GetRenalBloodFlow(VolumePerTimeUnit::mL_Per_min);
        if (!std::isfinite(flow) || flow < 0) return 7;
        result << '\t' << flow;
      }
    }
    if (intake) {
      const auto* gut = engine->GetGastrointestinalSystem();
      const auto* stomach = gut ? gut->GetStomachContents() : nullptr;
      if (!stomach) return 7;
      if (carbohydrate) {
        const auto* glucose = engine->GetSubstanceManager().GetSubstance("Glucose");
        if (!stomach->HasCarbohydrate() || !glucose || !glucose->HasBloodConcentration()) return 7;
        const double gastric = stomach->GetCarbohydrate(MassUnit::g);
        const double blood = glucose->GetBloodConcentration(MassPerVolumeUnit::mg_Per_dL);
        if (!std::isfinite(gastric) || gastric < 0 || !std::isfinite(blood) || blood <= 0) return 7;
        result << '\t' << gastric << '\t' << blood;
      } else {
        if (!stomach->HasWater()) return 7;
        const double water = stomach->GetWater(VolumeUnit::mL);
        if (!std::isfinite(water) || water < 0) return 7;
        result << '\t' << water;
      }
    }
    result << '\n';
    if (intake && current == boundary) {
      if (amount > 0) {
        SEConsumeNutrients input;
        if (carbohydrate)
          input.GetNutrition().GetCarbohydrate().SetValue(amount, MassUnit::g);
        else
          input.GetNutrition().GetWater().SetValue(amount, VolumeUnit::mL);
        if (!engine->ProcessAction(input)) return 8;
      }
      result << "input\t" << current << '\t' << amount << '\t'
             << (amount > 0 ? "applied" : "reference") << '\n';
    }
  }
  result << "complete\t" << current
         << (intake ? "\tboundary-observed-before-input\n" : "\tno-runtime-actions\n");
  std::cout << result.str();
  return std::cout ? 0 : 9;
}
}  // namespace simumonde_fluid
