#include "../native/phase_timing.h"
#include "../native/observations.h"
// Optional BioGears compatibility probe. Only fictional control/exercise inputs.
#include <biogears/engine/BioGearsPhysiologyEngine.h>
#include <biogears/cdm/patient/SEPatient.h>
#include <biogears/cdm/patient/actions/SEExercise.h>
#include <biogears/cdm/patient/actions/SEAsthmaAttack.h>
#include <biogears/cdm/properties/SEScalar0To1.h>
#include "../native/asthma_grid.h"
#include <biogears/cdm/properties/SEScalarLength.h>
#include <biogears/cdm/properties/SEScalarMass.h>
#include <biogears/cdm/properties/SEScalarFrequency.h>
#include <biogears/cdm/system/physiology/SECardiovascularSystem.h>
#include <biogears/cdm/system/physiology/SERespiratorySystem.h>
#include <biogears/cdm/utils/Logger.h>
#include <biogears/version.h>
#include <biogears/cdm/properties/SEScalarPressure.h>
#include <biogears/cdm/properties/SEScalarVolume.h>
#include <biogears/cdm/patient/conditions/SEChronicAnemia.h>
#include <biogears/cdm/system/physiology/SEBloodChemistrySystem.h>
#include <algorithm>
#include <array>
#include <charconv>
#include <cmath>
#include <iomanip>
#include <iostream>
#include <sstream>
#include <stdexcept>
#include <string>
#include <string_view>

using namespace biogears;

double input(const char* raw, double low, double high) {
    std::string text(raw);
    size_t end = 0;
    double v = std::stod(text, &end);
    if (end != text.size() || !std::isfinite(v) || v < low || v > high)
        throw std::invalid_argument("out of adapter range");
    return v;
}

std::array<double,3> observe(PhysiologyEngine& e) {
    const auto* cv=e.GetCardiovascularSystem();
    const auto* resp=e.GetRespiratorySystem();
    if (!cv || !resp) throw std::runtime_error("signals unavailable");
    std::array<double,3> v{e.GetSimulationTime(TimeUnit::s),
                          cv->GetHeartRate(FrequencyUnit::Per_min),
                          resp->GetRespirationRate(FrequencyUnit::Per_min)};
    if (!std::isfinite(v[0]) || !std::isfinite(v[1]) || !std::isfinite(v[2]) || v[1]<=0 || v[2]<=0)
        throw std::runtime_error("nonfinite signals");
    return v;
}

simumonde_signals::Snapshot selected_observations(PhysiologyEngine& engine,
                    const std::vector<simumonde_signals::Field>& selection) {
    const auto* cv = engine.GetCardiovascularSystem();
    const auto* resp = engine.GetRespiratorySystem();
    if (!cv || !resp) throw std::runtime_error("selected system unavailable");
    using Id = simumonde_signals::Id;
    return simumonde_signals::capture(engine.GetSimulationTime(TimeUnit::s), selection, [&](Id id) {
      switch (id) {
        case Id::Heart: return cv->GetHeartRate(FrequencyUnit::Per_min);
        case Id::Breath: return resp->GetRespirationRate(FrequencyUnit::Per_min);
        case Id::MeanPressure: return cv->GetMeanArterialPressure(PressureUnit::mmHg);
        case Id::Tidal: return resp->GetTidalVolume(VolumeUnit::mL);
      }
      throw std::invalid_argument("invalid observation identifier");
    });
}

std::array<double,3> starting_condition_observation(PhysiologyEngine& engine) {
    const auto* measurements=engine.GetBloodChemistrySystem();
    if (!measurements || !measurements->HasHemoglobinContent() || !measurements->HasHematocrit())
        throw std::runtime_error("native starting condition measurements unavailable");
    const auto g=measurements->GetHemoglobinContent(MassUnit::g);
    const auto fraction=measurements->GetHematocrit();
    const auto t=engine.GetSimulationTime(TimeUnit::s);
    if (!std::isfinite(t) || t<0.0 || !std::isfinite(g) || g<=0.0 ||
        !std::isfinite(fraction) || fraction<=0.0 || fraction>1.0)
        throw std::runtime_error("native starting condition measurement invalid");
    return {t,g,fraction};
}

unsigned exercise_offset(std::string_view text) {
    unsigned ms = 0;
    const auto parsed = std::from_chars(text.data(), text.data() + text.size(), ms);
    if (parsed.ec != std::errc{} || parsed.ptr != text.data() + text.size() ||
        ms > 60000 || ms % 100 != 0) throw std::invalid_argument("exercise offset");
    return ms;
}

int exercise_course(int argc, char** argv) {
    if (argc < 13 || argc > 25) return 2;
    const std::string_view sex(argv[2]);
    if (sex != "male" && sex != "female") return 2;
    const auto age = input(argv[3], 18, 65), height = input(argv[4], 1, 2.5), weight = input(argv[5], 30, 200);
    const auto start = exercise_offset(argv[6]), stop = exercise_offset(argv[7]);
    const auto level = input(argv[8], 0, 0.3);
    if (!start || stop <= start || std::signbit(level)) return 2;
    std::vector<unsigned> grid;
    for (int i = 9; i < argc; ++i) {
        const auto ms = exercise_offset(argv[i]);
        if (grid.empty() ? ms != 0 : ms <= grid.back()) return 2;
        grid.push_back(ms);
    }
    if (grid.back() <= stop || std::find(grid.begin(), grid.end(), start) == grid.end() ||
        std::find(grid.begin(), grid.end(), stop) == grid.end()) return 2;
    Logger logger("technical.log");
    logger.LogToConsole(false);
    logger.SetConsoleLogLevel(Logger::eFatal);
    auto e = CreateBioGearsEngine(&logger);
    if (!e) return 3;
    SEPatient patient(e->GetLogger());
    patient.SetName("simumonde-fictional-exercise-course");
    patient.SetSex(sex == "male" ? SESex::Male : SESex::Female);
    patient.GetAge().SetValue(age, TimeUnit::yr);
    patient.GetHeight().SetValue(height, LengthUnit::m);
    patient.GetWeight().SetValue(weight, MassUnit::kg);
    if (!e->InitializeEngine(patient)) return 4;
    const double dt = e->GetTimeStep(TimeUnit::s);
    if (!std::isfinite(dt) || dt < 0.001 || dt > 0.1) return 5;
    const auto step = static_cast<unsigned>(std::lround(1000 * dt));
    if (100 % step || std::abs(dt - step / 1000.0) > 1e-12) return 5;
    const double origin = e->GetSimulationTime(TimeUnit::s);
    if (!std::isfinite(origin) || origin < 0) return 5;
    std::ostringstream result;
    result << std::setprecision(17) << "simumonde-native-exercise-course-v1\tbiogears-8.2.0\t"
           << biogears::version_string() << '\t' << biogears::rev_hash()
           << '\t' << start << '\t' << stop << '\t' << level << '\t' << step << '\t' << grid.size()
           << "\tboundary-observed-before-control\n";
    unsigned current = 0;
    for (const auto wanted : grid) {
        while (current < wanted) {
            if (!e->AdvanceModelTime()) return 6;
            current += step;
        }
        const auto obs = observe(*e);
        const auto* cv = e->GetCardiovascularSystem();
        if (!cv || !cv->HasMeanArterialPressure()) return 7;
        const double map = cv->GetMeanArterialPressure(PressureUnit::mmHg);
        if (!std::isfinite(map) || map <= 0 ||
            std::abs((obs[0] - origin) - wanted / 1000.0) > 1e-8) return 7;
        result << "observation\t" << current << '\t' << obs[0] << '\t' << obs[1]
               << '\t' << obs[2] << '\t' << map << '\n';
        if (current == start || current == stop) {
            const double command = current == start ? level : 0.0;
            if (level > 0) {
                SEExercise::SEGeneric g;
                g.Intensity.SetValue(command);
                SEExercise event(g);
                if (!e->ProcessAction(event)) return 8;
            }
            result << "control\t" << current << '\t' << command << '\t'
                   << (level > 0 ? (current == start ? "begun" : "ended") : "reference") << '\n';
        }
    }
    result << "complete\t" << current << "\tboundary-observed-before-control\n";
    std::cout << result.str();
    return std::cout ? 0 : 9;
}

int asthma_grid(int argc,char** argv) {
  if(argc<13) return 2;
  const std::string_view sex(argv[2]);
  if(sex!="male" && sex!="female") return 2;
  const auto plan=simumonde_asthma::plan(argc,argv,6,input);
  Logger logger("technical.log");
  logger.LogToConsole(false);
  logger.SetConsoleLogLevel(Logger::eFatal);
  auto engine=CreateBioGearsEngine(&logger);
  if(!engine) return 3;
  SEPatient patient(engine->GetLogger());
  patient.SetName("simumonde-fictional-asthma-grid");
  patient.SetSex(sex=="male" ? SESex::Male : SESex::Female);
  patient.GetAge().SetValue(input(argv[3],18,65),TimeUnit::yr);
  patient.GetHeight().SetValue(input(argv[4],1,2.5),LengthUnit::m);
  patient.GetWeight().SetValue(input(argv[5],30,200),MassUnit::kg);
  if(!engine->InitializeEngine(patient)) return 4;
  return simumonde_asthma::run(plan,engine->GetTimeStep(TimeUnit::s),"biogears-8.2.0",biogears::version_string(),
    biogears::rev_hash(),[&]{return engine->AdvanceModelTime();},
    [&]{return simumonde_asthma::observation(*engine,TimeUnit::s,FrequencyUnit::Per_min,VolumeUnit::mL);},
    [&](double coefficient) {
      SEAsthmaAttack event;
      event.GetSeverity().SetValue(coefficient);
      return engine->ProcessAction(event);
    });
}

#include "quiet_respiratory_grid.h"

int main(int argc, char** argv) {
    try {
        if (biogears::version_string() != "8.2.0+1" || biogears::rev_hash() != "4195c28b") return 3;
        if (argc == 2 && std::string_view(argv[1]) == "--study-contract") {
            std::cout << "simumonde-native-study-contract-v1\t" << biogears::version_string()
                      << '\t' << biogears::rev_hash() << "\texercise-course,asthma-grid\tshowcase-not-compiled\n";
            return std::cout ? 0 : 9;
        }
        if (argc == 2 && std::string_view(argv[1]) == "--probe-info") {
            std::cout << "simumonde-native-probe-v1\tbiogears-8.2.0\t"
                      << biogears::version_string() << '\t' << biogears::rev_hash() << "\trun,observe,condition-baseline\n";
            return 0;
        }
        if (argc == 2 && std::string_view(argv[1]) == "--respiratory-quiet-contract") {
            std::cout << "simumonde-native-quiet-respiratory-contract-v1\tbiogears-8.2.0\t"
                      << biogears::version_string() << '\t' << biogears::rev_hash()
                      << "\tposture-unspecified\t120000\t13\t20\n";
            return std::cout ? 0 : 9;
        }
        if (argc >= 2 && std::string_view(argv[1]) == "--respiratory-quiet-grid")
            return simumonde_biogears_quiet::run(argc, argv);
        if (argc >= 2 && std::string_view(argv[1]) == "--asthma-grid") return asthma_grid(argc,argv);
        if (argc >= 2 && std::string_view(argv[1]) == "--exercise-course") return exercise_course(argc, argv);
        const bool phase_timing = argc >= 2 && std::string_view(argv[1]) == "--phase-timing";
        if (phase_timing) {
            --argc;
            ++argv;
            if (argc != 8) return 2;
        }
        const bool conditioned = argc >= 2 && std::string_view(argv[1]) == "--condition-baseline";
        if (conditioned) { --argc; ++argv; }
        if (conditioned && argc!=10) return 2;
        const std::string_view condition = conditioned ? argv[8] : "none";
        const auto model_parameter = conditioned ? input(argv[9],0,0.2) : 0.0;
        if (conditioned && !((condition=="none" && model_parameter==0.0) ||
                             (condition=="chronic-anemia" && model_parameter>=0.01))) return 2;
        const bool measuring = !conditioned && argc >= 2 && std::string_view(argv[1]) == "--observe";
        if (measuring) { --argc; ++argv; }
        if (!conditioned && (measuring ? (argc < 9 || argc > 12) : argc != 8)) return 2;
        const auto selection = measuring ? simumonde_signals::parse(8,argc,argv) : std::vector<simumonde_signals::Field>{};
        const std::string sex(argv[1]), action(argv[5]);
        if (sex != "male" && sex != "female") return 2;
        if (action != "none" && action != "exercise") return 2;
        const auto age=input(argv[2],18,65), height=input(argv[3],1,2.5), weight=input(argv[4],30,200);
        const auto intensity=input(argv[6],0,0.3), seconds=input(argv[7],0.1,10);
        if ((conditioned && action!="none") || (action=="none" && intensity!=0)) return 2;
        const auto setup = simumonde_phases::Clock::now();
        Logger logger("technical.log");
        logger.LogToConsole(false);
        logger.SetConsoleLogLevel(Logger::eFatal);
        auto e=CreateBioGearsEngine(&logger);
        if (!e) return 3;
        SEPatient patient(e->GetLogger());
        patient.SetName("simumonde-synthetic-probe");
        patient.SetSex(sex=="male" ? SESex::Male : SESex::Female);
        patient.GetAge().SetValue(age,TimeUnit::yr);
        patient.GetHeight().SetValue(height,LengthUnit::m);
        patient.GetWeight().SetValue(weight,MassUnit::kg);
        SEChronicAnemia anemia;
        std::vector<const SECondition*> initial;
        if (conditioned && condition == "chronic-anemia") {
            anemia.GetReductionFactor().SetValue(model_parameter);
            initial.push_back(&anemia);
        }
        const auto init = simumonde_phases::Clock::now();
        if (!e->InitializeEngine(patient, initial.empty() ? nullptr : &initial)) return 4;
        const auto ready = simumonde_phases::Clock::now();
        if (conditioned) {
            const auto before=starting_condition_observation(*e);
            if (!e->AdvanceModelTime(seconds,TimeUnit::s)) return 6;
            const auto after=starting_condition_observation(*e);
            if (after[0]<=before[0] || std::fabs((after[0]-before[0])-seconds)>1e-8) return 7;
            std::cout << std::setprecision(17) << "simumonde-native-condition-baseline-v1\tbiogears-8.2.0\t"
                      << biogears::version_string() << '\t' << biogears::rev_hash()
                      << '\t' << condition << '\t' << model_parameter;
            for (auto v: before) std::cout << '\t' << v;
            for (auto v: after) std::cout << '\t' << v;
            std::cout << '\n';
            return 0;
        }
        const auto before=observe(*e);
        const auto selected_before = measuring ? selected_observations(*e,selection) : simumonde_signals::Snapshot{};
        if (action=="exercise") {
            SEExercise::SEGeneric g;
            g.Intensity.SetValue(intensity);
            SEExercise event(g);
            if (!e->ProcessAction(event)) return 5;
        }
        const auto accepted = simumonde_phases::Clock::now();
        if (!e->AdvanceModelTime(seconds,TimeUnit::s)) return 6;
        if (phase_timing) {
            const auto first = simumonde_phases::Clock::now();
            const auto middle = e->GetSimulationTime(TimeUnit::s);
            if (!e->AdvanceModelTime(seconds,TimeUnit::s)) return 6;
            const auto second = simumonde_phases::Clock::now();
            const auto end = e->GetSimulationTime(TimeUnit::s);
            return simumonde_phases::emit("biogears-8.2.0", biogears::version_string(),
                biogears::rev_hash(), seconds, setup, init, ready, accepted, first, second,
                before[0], middle, end) ? 0 : 7;
        }
        if (measuring) {
            const auto selected_after = selected_observations(*e,selection);
            return simumonde_signals::emit("biogears-8.2.0",biogears::version_string(),biogears::rev_hash(),
                                          selection,selected_before,selected_after,seconds) ? 0 : 7;
        }
        const auto after=observe(*e);
        if (after[0]<=before[0]) return 7;
        std::cout << std::setprecision(17) << "biogears-candidate-v1\t" << biogears::version_string() << '\t' << biogears::rev_hash();
        for (auto v: before) std::cout << '\t' << v;
        for (auto v: after) std::cout << '\t' << v;
        std::cout << '\n';
        return 0;
    } catch (const std::exception& e) {
        std::cerr << "BioGears healthy-only compatibility probe: " << e.what() << '\n';
        return 8;
    }
}
