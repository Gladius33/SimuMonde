#include "phase_timing.h"
#include "observations.h"
// Compatibility probe only. No diagnosis, treatment recommendations or new physiology.
#include "engine/PulseEngine.h"
#include "cdm/engine/SEPatientConfiguration.h"
#include "cdm/patient/SEPatient.h"
#include "cdm/patient/actions/SEAcuteStress.h"
#include "cdm/patient/actions/SEExercise.h"
#include "cdm/properties/SEScalar0To1.h"
#include "cdm/properties/SEScalarFrequency.h"
#include "cdm/properties/SEScalarLength.h"
#include "cdm/properties/SEScalarMass.h"
#include "cdm/properties/SEScalarTime.h"
#include "cdm/system/physiology/SECardiovascularSystem.h"
#include "cdm/system/physiology/SERespiratorySystem.h"
#include "cdm/utils/Logger.h"
#include <algorithm>
#include <cdm/properties/SEScalarPressure.h>
#include <cdm/properties/SEScalarVolume.h>
#include "cdm/engine/SEConditionManager.h"
#include "cdm/patient/conditions/SEChronicAnemia.h"
#include "cdm/system/physiology/SEBloodChemistrySystem.h"
#include <array>
#include <charconv>
#include <cmath>
#include <filesystem>
#include <iomanip>
#include <iostream>
#include <stdexcept>
#include <string_view>
#include <vector>
#include <string>

double number(const char* raw, double low, double high) {
  const std::string input(raw);
  std::size_t end = 0;
  const auto x = std::stod(input, &end);
  if (end != input.size() || !std::isfinite(x) || x < low || x > high)
    throw std::invalid_argument("out of probe range");
  return x;
}

#include "respiratory_condition.h"
#include "quiet_replay_audit.h"
#include "airway_transition.h"
#include "fluid_course.h"

std::array<double, 3> observe(const PhysiologyEngine& engine) {
  const auto* cv = engine.GetCardiovascularSystem();
  const auto* resp = engine.GetRespiratorySystem();
  if (!cv || !resp || !cv->HasHeartRate() || !resp->HasRespirationRate())
    throw std::runtime_error("requested signal not available");
  std::array<double, 3> result = {engine.GetSimulationTime(TimeUnit::s),
    cv->GetHeartRate(FrequencyUnit::Per_min), resp->GetRespirationRate(FrequencyUnit::Per_min)};
  for (auto v : result) if (!std::isfinite(v)) throw std::runtime_error("invalid generated observation");
  return result;
}

bool apply(PhysiologyEngine& engine, const std::string& action, double strength) {
  if (action == "none") return strength == 0;
  if (action == "exercise") {
    SEExercise event;
    event.GetIntensity().SetValue(strength);
    return engine.ProcessAction(event);
  }
  if (action == "acute-stress") {
    SEAcuteStress event;
    event.GetSeverity().SetValue(strength);
    return engine.ProcessAction(event);
  }
  return false;
}

unsigned offset_ms(const char* raw, bool allow_zero = false) {
  const std::string_view t(raw);
  unsigned value = 0;
  const auto [end, error] = std::from_chars(t.data(), t.data()+t.size(), value);
  if (error != std::errc{} || end != t.data()+t.size() || (!allow_zero && value == 0) || value > 10000)
    throw std::invalid_argument("out of sample range");
  return value;
}

struct ControlChange {
  unsigned offset;
  double level;
};

ControlChange change(const std::string& raw) {
  const auto separator = raw.find(':');
  if (separator == std::string::npos || raw.find(':', separator+1) != std::string::npos)
    throw std::invalid_argument("invalid scheduled control");
  const auto clock = raw.substr(0, separator), value = raw.substr(separator+1);
  return {offset_ms(clock.c_str(), true), number(value.c_str(), 0, 0.3)};
}

struct AppliedControl { unsigned offset; double level; double time; };

int series(PhysiologyEngine& engine, const std::vector<unsigned>& offsets,
           const std::string& action, double strength,
           const std::vector<ControlChange>& changes, std::string_view condition,
           double model_parameter, bool audit_program) {
  const auto baseline = observe(engine);
  const double dt = engine.GetTimeStep(TimeUnit::s);
  if (!std::isfinite(dt) || dt < 0.001 || dt > 1.0) return 8;
  std::vector<unsigned> target_steps;
  target_steps.reserve(offsets.size());
  for (auto offset : offsets) {
    const double seconds = offset / 1000.0;
    const auto count = static_cast<unsigned>(std::lround(seconds / dt));
    if (count == 0 || count > 10000 || std::fabs(seconds - count*dt) > 1e-8)
      return 8;
    if (!target_steps.empty() && count <= target_steps.back()) return 8;
    target_steps.push_back(count);
  }
  std::vector<unsigned> change_steps;
  change_steps.reserve(changes.size());
  for (const auto& event : changes) {
    const double seconds = event.offset / 1000.0;
    const auto count = static_cast<unsigned>(std::lround(seconds / dt));
    if (count >= target_steps.back() || std::fabs(seconds - count*dt) > 1e-8 ||
        (!change_steps.empty() && count <= change_steps.back())) return 8;
    change_steps.push_back(count);
  }
  if (changes.empty() && !apply(engine, action, strength)) return 5;
  std::vector<std::array<double,3>> samples{baseline};
  samples.reserve(offsets.size()+1);
  std::vector<AppliedControl> applied;
  if (audit_program) applied.reserve(changes.size());
  unsigned completed = 0;
  std::size_t next_change = 0;
  for (std::size_t i = 0; i < offsets.size(); ++i) {
    while (completed < target_steps[i]) {
      if (next_change < change_steps.size() && change_steps[next_change] == completed) {
        const auto& item = changes[next_change];
        if (!apply(engine, action, item.level)) return 5;
        if (audit_program) {
          const auto time = engine.GetSimulationTime(TimeUnit::s);
          if (!std::isfinite(time) || std::fabs((time-baseline[0])-item.offset/1000.0) > 1e-8)
            return 6;
          applied.push_back({item.offset, item.level, time});
        }
        ++next_change;
      }
      if (!engine.AdvanceModelTime()) return 5;
      ++completed;
    }
    const auto current = observe(engine);
    if (current[0] <= samples.back()[0] ||
        std::fabs((current[0]-baseline[0]) - offsets[i]/1000.0) > 1e-8)
      return 6;
    samples.push_back(current);
  }
  if (next_change != change_steps.size()) return 8;
  // No rows are emitted until all certified steps and observations succeeded.
  std::cout << std::setprecision(17)
            << (audit_program ? "pulse-conditioned-audit-v1\t" :
                   !condition.empty() ? "pulse-conditioned-program-v1\t" :
                   changes.empty() ? "pulse-series-v1\t" : "pulse-program-v1\t") << PulseBuildInformation::Version()
            << '\t' << PulseBuildInformation::Hash() << '\t' << samples.size();
  if (!condition.empty()) std::cout << '\t' << condition << '\t' << model_parameter;
  if (audit_program) std::cout << '\t' << action << '\t' << applied.size();
  std::cout << '\n';
  for (std::size_t i = 0; i < samples.size(); ++i) {
    std::cout << (i == 0 ? 0 : offsets[i-1]);
    for (auto v : samples[i]) std::cout << '\t' << v;
    std::cout << '\n';
  }
  for (const auto& event : applied) {
    std::cout << "accepted-control\t" << event.offset << '\t' << event.level << '\t'
              << event.time << '\n';
  }
  return 0;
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
  const auto* measurements = engine.GetBloodChemistrySystem();
  if (!measurements || !measurements->HasHemoglobinContent() || !measurements->HasHematocrit())
    throw std::runtime_error("native starting condition measurements unavailable");
  const auto g = measurements->GetHemoglobinContent(MassUnit::g);
  const auto fraction = measurements->GetHematocrit();
  const auto t = engine.GetSimulationTime(TimeUnit::s);
  if (!std::isfinite(t) || t < 0.0 || !std::isfinite(g) || g <= 0.0 ||
      !std::isfinite(fraction) || fraction <= 0.0 || fraction > 1.0)
    throw std::runtime_error("native starting condition measurement invalid");
  return {t,g,fraction};
}


int warm_session(PhysiologyEngine& engine, std::string_view condition, double model_parameter) {
  const auto baseline = observe(engine);
  const auto engine_step = engine.GetTimeStep(TimeUnit::s);
  if (!std::isfinite(engine_step) || engine_step < 0.001 || engine_step > 1.0) return 8;
  const auto markers = condition.empty() ? std::array<double,3>{} : starting_condition_observation(engine);
  std::cout << std::setprecision(17)
            << (condition.empty() ? "simumonde-native-warm-session-v1\t" :
                                    "simumonde-native-conditioned-warm-session-v1\t")
            << PulseBuildInformation::Version() << '\t' << PulseBuildInformation::Hash()
            << '\t' << baseline[0];
  if (!condition.empty()) {
    std::cout << '\t' << condition << '\t' << model_parameter
              << '\t' << markers[1] << '\t' << markers[2];
  }
  std::cout << '\n' << std::flush;
  unsigned elapsed = 0, count = 0;
  while (true) {
    // At most one bounded record per step. No malformed or partial line is
    // applied. The caller owns transport deadlines and process lifetime.
    std::string row;
    while (true) {
      const auto c = std::cin.get();
      if (c == '\n') break;
      if (c == EOF || row.size() == 128 || (c != '\t' && (c < 0x20 || c > 0x7e)))
        return 2;
      row.push_back(static_cast<char>(c));
    }
    if (row == "quit") {
      if (count == 0) return 2;
      std::cout << "complete\t" << count << '\t' << elapsed << '\n' << std::flush;
      return static_cast<bool>(std::cout) ? 0 : 7;
    }
    if (count == 16 || row.compare(0,5,"step\t") != 0) return 2;
    const auto tab = row.find('\t',5);
    if (tab == std::string::npos || row.find('\t',tab+1) != std::string::npos) return 2;
    const auto end_text = std::string_view(row).substr(5,tab-5);
    unsigned end = 0;
    const auto [pos, error] = std::from_chars(end_text.data(), end_text.data()+end_text.size(), end);
    if (error != std::errc{} || pos != end_text.data()+end_text.size() || end <= elapsed || end > 60000 ||
        end-elapsed < 100 || end-elapsed > 10000) return 2;
    const auto level = number(row.substr(tab+1).c_str(),0,0.3);
    const auto seconds = (end-elapsed)/1000.0;
    const auto steps = std::lround(seconds/engine_step);
    if (steps < 1 || std::fabs(seconds-steps*engine_step) > 1e-8) return 2;
    const auto started = simumonde_phases::Clock::now();
    // The duration overload truncates a floating quotient in fixed-step mode.
    // Once the aligned tick count is verified, advance by exactly that count.
    if (!apply(engine,"exercise",level)) return 5;
    for (long tick = 0; tick < steps; ++tick)
      if (!engine.AdvanceModelTime()) return 5;
    const auto finished = simumonde_phases::Clock::now();
    const auto sample = observe(engine);
    if (std::fabs((sample[0]-baseline[0])-end/1000.0) > 1e-8) return 6;
    elapsed = end;
    ++count;
    std::cout << "step\t" << elapsed << '\t' << level;
    for (auto v : sample) std::cout << '\t' << v;
    std::cout << '\t' << simumonde_phases::us(started,finished) << '\n' << std::flush;
    if (!std::cout) return 7;
  }
}

#include "exercise_course.h"
#include "copd_course.h"

#include "asthma_grid.h"
#include "ambient_course.h"
int asthma_grid(int argc,char** argv) {
  if(argc<14) return 2;
  const std::string_view sex(argv[3]);
  if(sex!="male" && sex!="female") return 2;
  const auto plan=simumonde_asthma::plan(argc,argv,7,number);
  auto engine=simumonde_respiratory::open_worker(argv[2],sex=="male",number(argv[4],18,65),
    number(argv[5],1,2.5),number(argv[6],30,200),nullptr);
  return simumonde_asthma::run(plan,engine->GetTimeStep(TimeUnit::s),"pulse-4.4.0",PulseBuildInformation::Version(),
    PulseBuildInformation::Hash(),[&]{return engine->AdvanceModelTime();},
    [&]{return simumonde_asthma::observation(*engine,TimeUnit::s,FrequencyUnit::Per_min,VolumeUnit::mL);},
    [&](double coefficient) {
      SEAsthmaAttack event;
      event.GetSeverity().SetValue(coefficient);
      return engine->ProcessAction(event);
    });
}

#include "shunt_course.h"
#include "rhythm_transition.h"
#include "fibrosis_exercise.h"
#include "fibrosis_support.h"
#include "fibrosis_workload_support.h"
#include "fictional_timeline.h"
#include "cardio_renal_pulmonary.h"
#include "inhaled_exposure.h"

int main(int argc, char** argv) {
  try {
    if (argc >= 2 && std::string_view(argv[1]) == "--upstream-standard-sinus-reference") return simumonde_rhythm::upstream_standard(argc,argv);
    if (argc >= 2 && std::string_view(argv[1]) == "--sinus-rhythm-transition") return simumonde_rhythm::run(argc,argv);
    if (argc >= 2 && std::string_view(argv[1]) == "--asthma-grid") return asthma_grid(argc,argv);
    if (argc >= 2 && std::string_view(argv[1]) == "--fibrosis-support-capture-worker") return simumonde_fibrosis_support::run(argc,argv,simumonde_fibrosis_support::Mode::Capture);
    if (argc >= 2 && std::string_view(argv[1]) == "--fibrosis-support-resume-worker") return simumonde_fibrosis_support::run(argc,argv,simumonde_fibrosis_support::Mode::Resume);
    if (argc >= 2 && std::string_view(argv[1]) == "--fibrosis-support-factor-audit") return simumonde_fibrosis_support::run(argc,argv,simumonde_fibrosis_support::Mode::FactorAudit);
    if (argc >= 2 && std::string_view(argv[1]) == "--oxygen-cycle-restore-audit") return simumonde_fibrosis_support::run(argc,argv,simumonde_fibrosis_support::Mode::OxygenAudit);
    if (argc >= 2 && std::string_view(argv[1]) == "--fibrosis-support-restore") return simumonde_fibrosis_support::run(argc,argv,simumonde_fibrosis_support::Mode::SameProcess);
    if (argc >= 2 && std::string_view(argv[1]) == "--fibrosis-support") return simumonde_fibrosis_support::run(argc,argv);
    if (argc >= 2 && std::string_view(argv[1]) == "--fictional-native-timeline") return simumonde_fictional_timeline::run(argc,argv);
    if (argc >= 2 && std::string_view(argv[1]) == "--cardio-renal-pulmonary") return simumonde_cardio_renal_pulmonary::run(argc,argv);
    if (argc >= 2 && std::string_view(argv[1]) == "--cardio-renal-restore-audit") return simumonde_cardio_renal_pulmonary::run(argc,argv,simumonde_cardio_renal_pulmonary::Audit::Restore);
    if (argc >= 2 && std::string_view(argv[1]) == "--cardio-renal-capture-worker") return simumonde_cardio_renal_pulmonary::run(argc,argv,simumonde_cardio_renal_pulmonary::Audit::Capture);
    if (argc >= 2 && std::string_view(argv[1]) == "--cardio-renal-resume-worker") return simumonde_cardio_renal_pulmonary::run(argc,argv,simumonde_cardio_renal_pulmonary::Audit::Resume);
    if (argc >= 2 && std::string_view(argv[1]) == "--cardio-renal-preset") return simumonde_cardio_renal_pulmonary::run(argc,argv,simumonde_cardio_renal_pulmonary::Audit::VirtualPreset);
    if (argc >= 2 && std::string_view(argv[1]) == "--cardio-renal-preset-timing") return simumonde_cardio_renal_pulmonary::run(argc,argv,simumonde_cardio_renal_pulmonary::Audit::VirtualPresetTiming);
    if (argc == 2 && std::string_view(argv[1]) == "--cardio-renal-preset-contract") {
      std::cout << "simumonde-native-cardio-renal-preset-contract-v1\t" << PulseBuildInformation::Version()
                << '\t' << PulseBuildInformation::Hash() << "\tfictional-model-only\n";
      return std::cout ? 0 : 9;
    }
    if (argc >= 2 && std::string_view(argv[1]) == "--cardio-renal-initial-capture-worker") return simumonde_cardio_renal_pulmonary::run(argc,argv,simumonde_cardio_renal_pulmonary::Audit::InitialCapture);
    if (argc >= 2 && std::string_view(argv[1]) == "--cardio-renal-initial-resume-worker") return simumonde_cardio_renal_pulmonary::run(argc,argv,simumonde_cardio_renal_pulmonary::Audit::InitialResume);
    if (argc >= 2 && std::string_view(argv[1]) == "--cardio-renal-cycle-audit") return simumonde_cardio_renal_pulmonary::run(argc,argv,simumonde_cardio_renal_pulmonary::Audit::Cycle);
    if (argc >= 2 && std::string_view(argv[1]) == "--renal-path-decomposition") return simumonde_cardio_renal_pulmonary::run(argc,argv,simumonde_cardio_renal_pulmonary::Audit::PathDecomposition);
    if (argc == 2 && std::string_view(argv[1]) == "--cardio-renal-pulmonary-contract") {
      std::cout << "simumonde-native-cardio-renal-pulmonary-contract-v1\t" << PulseBuildInformation::Version()
                << '\t' << PulseBuildInformation::Hash() << "\tfictional-model-only\n";
      return std::cout ? 0 : 9;
    }
    if (argc >= 2 && std::string_view(argv[1]) == "--fibrosis-workload-support") return simumonde_workload_support::run(argc,argv);
    if (argc >= 2 && std::string_view(argv[1]) == "--fibrosis-workload") return simumonde_fibrosis::run(argc,argv,true);
    if (argc >= 2 && std::string_view(argv[1]) == "--fibrosis-exercise") return simumonde_fibrosis::run(argc,argv);
    if (argc >= 2 && std::string_view(argv[1]) == "--shunt-course") return simumonde_shunt::run(argc,argv);
    if (argc >= 2 && std::string_view(argv[1]) == "--inhaled-exposure") return simumonde_exposure::run(argc,argv);
    if (argc >= 2 && std::string_view(argv[1]) == "--ambient-course") return simumonde_ambient::run(argc,argv);
    if (argc >= 2 && std::string_view(argv[1]) == "--exercise-course") return simumonde_exercise::run(argc, argv);
#ifdef SIMUMONDE_PRIVATE_COPD_REPLAY
    if (argc >= 2 && std::string_view(argv[1]) == "--copd-private-support-replay")
      return simumonde_copd::run(argc, argv, simumonde_copd::Study::PrivateSupportReplay);
    if (argc >= 2 && std::string_view(argv[1]) == "--copd-private-capture")
      return simumonde_copd::run(argc, argv, simumonde_copd::Study::Roundtrip);
    if (argc >= 2 && std::string_view(argv[1]) == "--copd-private-resume")
      return simumonde_copd::private_resume(argc, argv);
#endif
    if (argc >= 2 && std::string_view(argv[1]) == "--copd-phased-roundtrip") return simumonde_copd::run(argc, argv, simumonde_copd::Study::PhasedRoundtrip);
    if (argc >= 2 && std::string_view(argv[1]) == "--copd-roundtrip") return simumonde_copd::run(argc, argv, simumonde_copd::Study::Roundtrip);
    if (argc >= 2 && std::string_view(argv[1]) == "--copd-support-window") return simumonde_copd::run(argc, argv, simumonde_copd::Study::SupportWindow);
    if (argc >= 2 && std::string_view(argv[1]) == "--copd-support") return simumonde_copd::run(argc, argv, simumonde_copd::Study::Support);
    if (argc >= 2 && std::string_view(argv[1]) == "--copd-course") return simumonde_copd::run(argc, argv);
    if (argc == 2 && std::string_view(argv[1]) == "--study-contract") {
      std::cout << "simumonde-native-study-contract-v1\t" << PulseBuildInformation::Version()
                << '\t' << PulseBuildInformation::Hash()
                << "\tfluid-course,airway-support-comparison,airway-support-set,renal-course,renal-stenosis,digestive-intake-pair,carbohydrate-course,copd-course,copd-roundtrip,copd-phased-roundtrip,copd-support-comparison,copd-support-window,asthma-grid,exercise-course,ambient-course,shunt-course,inhaled-exposure,fibrosis-exercise,fibrosis-support,fibrosis-support-restore,fibrosis-workload,fibrosis-process-restore,sinus-rhythm-transition,fibrosis-workload-support,fictional-native-timeline\t"
                << (simumonde_showcase::Available ? "showcase-compiled" : "showcase-not-compiled") << '\n';
      return std::cout ? 0 : 9;
    }
    if (argc == 2 && std::string_view(argv[1]) == "--inhaled-training-contract") {
      if (!simumonde_showcase::Available) return 11;
      std::cout << "simumonde-native-inhaled-training-contract-v1\t" << PulseBuildInformation::Hash()
                << '\t' << simumonde_showcase::Preset << '\n';
      return std::cout ? 0 : 9;
    }
    if (argc >= 2 && std::string_view(argv[1]) == "--airway-transition")
      return simumonde_airway::run(argc, argv);
    if (argc >= 2 && std::string_view(argv[1]) == "--carbohydrate-course")
      return simumonde_fluid::run(argc, argv, simumonde_fluid::Study::Carbohydrate);
    if (argc >= 2 && std::string_view(argv[1]) == "--digestive-intake")
      return simumonde_fluid::run(argc, argv, simumonde_fluid::Study::Intake);
    if (argc >= 2 && std::string_view(argv[1]) == "--renal-stenosis")
      return simumonde_fluid::run(argc, argv, simumonde_fluid::Study::Stenosis);
    if (argc >= 2 && std::string_view(argv[1]) == "--renal-course")
      return simumonde_fluid::run(argc, argv, simumonde_fluid::Study::Renal);
    if (argc >= 2 && std::string_view(argv[1]) == "--fluid-course")
      return simumonde_fluid::run(argc, argv);
    if (argc >= 2 && std::string_view(argv[1]) == "--airway-support-comparison-arm")
      return simumonde_airway::run(argc, argv, true);
    if (argc == 2 && std::string_view(argv[1]) == "--respiratory-contract")
      return simumonde_respiratory::contract();
    if (argc == 2 && std::string_view(argv[1]) == "--respiratory-quiet-contract")
      return simumonde_respiratory::quiet_contract();
    if (argc >= 2 && std::string_view(argv[1]) == "--respiratory-quiet-replay-audit")
      return simumonde_quiet_replay::run(argc,argv);
    if (argc >= 2 && std::string_view(argv[1]) == "--respiratory-quiet-grid")
      return simumonde_respiratory::run_quiet_grid(argc,argv);
    if (argc >= 2 && std::string_view(argv[1]) == "--respiratory-baseline")
      return simumonde_respiratory::run(argc,argv);
    if (argc >= 2 && std::string_view(argv[1]) == "--respiratory-controls")
      return simumonde_respiratory::run_controls(argc, argv);
    if (argc == 2 && std::string_view(argv[1]) == "--probe-info") {
      // Report the linked build without creating a physiology instance or reading inputs.
      std::cout << "simumonde-native-probe-v1\tpulse-4.4.0\t" << PulseBuildInformation::Version()
                << '\t' << PulseBuildInformation::Hash() << "\trun,series,program,observe,condition-baseline,condition-program\n";
      return 0;
    }

    const bool warm_conditioned = argc >= 2 && std::string_view(argv[1]) == "--warm-conditioned-session";
    const bool warm = warm_conditioned || (argc >= 2 && std::string_view(argv[1]) == "--warm-session");
    if (warm_conditioned && argc != 12) return 2;
    const std::string_view warm_condition = warm_conditioned ? argv[2] : "";
    const auto warm_parameter = warm_conditioned ? number(argv[3], 0.01, 0.2) : 0.0;
    if (warm_conditioned) {
      if (warm_condition != "chronic-anemia") return 2;
      argc -= 3;
      argv += 3;
    } else if (warm) {
      --argc;
      ++argv;
    }
    if (warm && argc != 9) return 2;
    const bool phase_timing = argc >= 2 && std::string_view(argv[1]) == "--phase-timing";
    if (phase_timing) {
      --argc;
      ++argv;
      if (argc != 9) return 2;
    }
    const bool audit_program = argc >= 2 && std::string_view(argv[1]) == "--audit-condition-program";
    const bool conditioned_program = audit_program ||
      (argc >= 2 && std::string_view(argv[1]) == "--condition-program");
    if (conditioned_program && argc < 13) return 2;
    const std::string_view program_condition = conditioned_program ? argv[2] : "";
    const auto program_parameter = conditioned_program ? number(argv[3],0.01,0.2) : 0.0;
    if (conditioned_program) {
      if (program_condition != "chronic-anemia") return 2;
      argc -= 3;
      argv += 3;
    }
    const bool conditioned = !conditioned_program && argc >= 2 && std::string_view(argv[1]) == "--condition-baseline";
    if (conditioned) { --argc; ++argv; }
    if (conditioned && argc != 11) return 2;
    const std::string_view condition = warm_conditioned ? warm_condition :
      conditioned_program ? program_condition : conditioned ? argv[9] : "none";
    const auto model_parameter = warm_conditioned ? warm_parameter :
      conditioned_program ? program_parameter : conditioned ? number(argv[10],0.0,0.2) : 0.0;
    if (conditioned && !((condition == "none" && model_parameter == 0.0) ||
                          (condition == "chronic-anemia" && model_parameter >= 0.01))) return 2;
    const bool measuring = !conditioned_program && !conditioned && argc >= 2 && std::string_view(argv[1]) == "--observe";
    if (measuring) { --argc; ++argv; }
    if (measuring && (argc < 10 || argc > 13)) return 2;
    const auto selection = measuring ? simumonde_signals::parse(9,argc,argv) : std::vector<simumonde_signals::Field>{};
    const bool program = !conditioned && !measuring && argc >= 9 && std::string_view(argv[8]) == "program";
    if (conditioned_program && !program) return 2;
    const bool samples = program || (!conditioned && !measuring && argc >= 9 && std::string_view(argv[8]) == "series");
    if (!conditioned && !measuring && ((!samples && argc != 9) || (samples && (argc < 10 || argc > (program ? 50 : 41))))) {
      std::cerr << "usage: profile_probe DATA_ROOT male|female AGE HEIGHT WEIGHT ACTION STRENGTH (SECONDS | series OFFSET_MS... | program CHANGE_MS:LEVEL... -- OFFSET_MS...)\n";
      return 2;
    }
    std::vector<unsigned> offsets;
    std::vector<ControlChange> changes;
    int first_sample = 9;
    if (program) {
      while (first_sample < argc && std::string_view(argv[first_sample]) != "--") {
        if (changes.size() == 8) return 2;
        const auto next = change(argv[first_sample]);
        if (changes.empty() ? next.offset != 0 : next.offset <= changes.back().offset)
          return 2;
        changes.push_back(next);
        ++first_sample;
      }
      if (changes.empty() || first_sample >= argc) return 2;
      ++first_sample;
    }
    if (samples) {
      if (argc-first_sample < 1 || argc-first_sample > 32) return 2;
      for (int i = first_sample; i < argc; ++i) {
        const auto next = offset_ms(argv[i]);
        if (!offsets.empty() && next <= offsets.back()) return 2;
        offsets.push_back(next);
      }
      if (offsets.back() < 100 || (program && changes.back().offset >= offsets.back())) return 2;
    }
    const auto root = std::filesystem::canonical(argv[1]);
    if (!std::filesystem::is_directory(root)) return 2;
    // Do not call native initialization on an absent/mispointed data bundle.
    // These are only structural guards; the experiment verifier checks hashes.
    for (const char* rel : {"technical-data-manifest.json", "patients/StandardMale.json",
         "patients/StandardFemale.json", "environments/Standard.json", "substances/Oxygen.json",
         "substances/CarbonDioxide.json", "substances/Nitrogen.json"}) {
      const auto path = root / rel;
      if (!std::filesystem::is_regular_file(std::filesystem::symlink_status(path))
          || std::filesystem::file_size(path) < 3) return 2;
    }
    const std::string sex(argv[2]), action(argv[6]);
    if ((sex != "male" && sex != "female") ||
        (action != "none" && action != "exercise" && action != "acute-stress")) return 2;
    const auto age = number(argv[3], 18, 65), height = number(argv[4], 1, 2.5);
    const auto weight = number(argv[5], 30, 200), strength = number(argv[7], 0, 0.3);
    const auto seconds = samples ? 0.0 : number(argv[8], 0.1, 10.0);
    if ((conditioned && action != "none") || (action == "none" && strength != 0) || (program && (action != "exercise" || strength != 0))) return 2;
    if (warm && (action != "none" || strength != 0 || samples)) return 2;
    const auto setup = simumonde_phases::Clock::now();
    auto engine = CreatePulseEngine();
    if (!engine) return 3;
    // Materialize Pulse's lazy controller on the concrete instance before
    // any early return or exception reaches the base destructor.
    engine->GetLogger()->LogToConsole(false);
    SEPatientConfiguration config(engine->GetLogger());
    config.SetDataRoot(root.string());
    auto& p = config.GetPatient();
    p.SetName("simumonde-synthetic-probe");
    p.SetSex(sex == "male" ? ePatient_Sex::Male : ePatient_Sex::Female);
    p.GetAge().SetValue(age, TimeUnit::yr);
    p.GetHeight().SetValue(height, LengthUnit::m);
    p.GetWeight().SetValue(weight, MassUnit::kg);
    if ((conditioned || conditioned_program || warm_conditioned) && condition == "chronic-anemia")
      config.GetConditions().GetChronicAnemia().GetReductionFactor().SetValue(model_parameter);
    const auto init = simumonde_phases::Clock::now();
    if (!engine->InitializeEngine(config)) return 3;
    const auto ready = simumonde_phases::Clock::now();
    if (warm) return warm_session(*engine, warm_conditioned ? condition : "", model_parameter);
    if (phase_timing) {
      const auto beginning = engine->GetSimulationTime(TimeUnit::s);
      if (!apply(*engine, action, strength)) return 5;
      const auto accepted = simumonde_phases::Clock::now();
      if (!engine->AdvanceModelTime(seconds, TimeUnit::s)) return 5;
      const auto first = simumonde_phases::Clock::now();
      const auto middle = engine->GetSimulationTime(TimeUnit::s);
      if (!engine->AdvanceModelTime(seconds, TimeUnit::s)) return 5;
      const auto second = simumonde_phases::Clock::now();
      const auto end = engine->GetSimulationTime(TimeUnit::s);
      return simumonde_phases::emit("pulse-4.4.0", PulseBuildInformation::Version(),
          PulseBuildInformation::Hash(), seconds, setup, init, ready, accepted, first, second,
          beginning, middle, end) ? 0 : 6;
    }

    if (conditioned) {
      const auto before = starting_condition_observation(*engine);
      if (!engine->AdvanceModelTime(seconds, TimeUnit::s)) return 5;
      const auto after = starting_condition_observation(*engine);
      if (after[0] <= before[0] || std::fabs((after[0]-before[0])-seconds) > 1e-8) return 6;
      std::cout << std::setprecision(17) << "simumonde-native-condition-baseline-v1\tpulse-4.4.0\t"
                << PulseBuildInformation::Version() << '\t' << PulseBuildInformation::Hash()
                << '\t' << condition << '\t' << model_parameter;
      for (auto v : before) std::cout << '\t' << v;
      for (auto v : after) std::cout << '\t' << v;
      std::cout << '\n';
      return 0;
    }
    if (samples) return series(*engine, offsets, action, strength, changes,
                               conditioned_program ? condition : "", model_parameter, audit_program);
    if (measuring) {
      const auto before = selected_observations(*engine,selection);
      if (!apply(*engine,action,strength) || !engine->AdvanceModelTime(seconds,TimeUnit::s)) return 5;
      const auto after = selected_observations(*engine,selection);
      return simumonde_signals::emit("pulse-4.4.0",PulseBuildInformation::Version(),PulseBuildInformation::Hash(),
                                    selection,before,after,seconds) ? 0 : 6;
    }
    auto restarted = CreatePulseEngine();
    if (!restarted) return 3;
    restarted->GetLogger()->LogToConsole(false);
    const auto baseline = observe(*engine);
    std::string snapshot;
    if (!engine->SerializeToString(snapshot, eSerializationFormat::JSON) ||
        snapshot.empty() || !restarted->SerializeFromString(snapshot, eSerializationFormat::JSON)) return 4;
    if (!apply(*engine, action, strength) || !apply(*restarted, action, strength) ||
        !engine->AdvanceModelTime(seconds, TimeUnit::s) ||
        !restarted->AdvanceModelTime(seconds, TimeUnit::s)) return 5;
    const auto final = observe(*engine), replay = observe(*restarted);
    if (final[0] <= baseline[0] || std::fabs(final[0] - replay[0]) > 1e-8) return 6;
    std::array<double, 3> difference{};
    bool within = true;
    for (std::size_t i = 0; i < final.size(); ++i) {
      difference[i] = std::fabs(final[i] - replay[i]);
      if (difference[i] > 1e-9 * std::max(1.0, std::fabs(final[i]))) within = false;
    }
    // Observations correspond to the fresh run, not the reloaded branch.
    // Report restart discrepancies rather than passing them off as exact.
    std::cout << std::setprecision(17) << "pulse-candidate-v1\t" << PulseBuildInformation::Version()
      << '\t' << PulseBuildInformation::Hash() << '\t' << baseline[0] << '\t' << baseline[1]
      << '\t' << baseline[2] << '\t' << final[0] << '\t' << final[1] << '\t' << final[2]
      << '\t' << (within ? "replay-within-probe-tolerance" : "replay-drift-observed")
      << '\t' << difference[0] << '\t' << difference[1] << '\t' << difference[2] << '\n';
    return 0;
  } catch (const std::exception& e) {
    std::cerr << "profile probe rejected the input or engine state: " << e.what() << '\n';
    return 7;
  }
}
