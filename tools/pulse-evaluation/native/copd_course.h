#pragma once
#include "cdm/patient/actions/SEChronicObstructivePulmonaryDiseaseExacerbation.h"
#include "cdm/engine/SEActionManager.h"
#include "cdm/engine/SEPatientActionCollection.h"
#include "cdm/properties/SEScalarPressureTimePerVolume.h"
#include <sstream>
#if defined(_WIN32) && defined(SIMUMONDE_PRIVATE_COPD_REPLAY)
#include <cstdio>
#include <fcntl.h>
#include <io.h>
#endif

// Pulse's own noninfectious exacerbation action, exposed for fictional
// parameter studies only. Inputs are model coefficients, not clinical grades.
namespace simumonde_copd {
constexpr std::string_view boundary = "sample-before-exacerbation";
constexpr std::string_view Reference = "no-support";
enum class Study {
  Course, Roundtrip, Support, PhasedRoundtrip, SupportWindow,
#ifdef SIMUMONDE_PRIVATE_COPD_REPLAY
  PrivateSupportReplay,
#endif
};

std::string_view checkpoint_phase(unsigned cut, unsigned at) {
  return cut < at ? "before-event" : cut == at ? "at-event-before-action" : "after-event";
}

unsigned time_ms(std::string_view text) {
  unsigned n{};
  const auto parsed = std::from_chars(text.data(), text.data()+text.size(), n);
  if (parsed.ec != std::errc{} || parsed.ptr != text.data()+text.size() || n > 60000 || n % 100 != 0)
    throw std::invalid_argument("invalid COPD clock");
  return n;
}
std::array<double,3> shape(char** argv, int start) {
  std::array<double,3> values{};
  for (int i=0; i!=3; ++i) {
    values[i] = number(argv[start+i], 0, 0.6);
    if (std::signbit(values[i])) throw std::invalid_argument("invalid COPD coefficient");
  }
  return values;
}
void emit_shape(std::ostream& out, const std::array<double,3>& values) {
  for (const double value : values) out << '\t' << value;
}

std::array<double,5> observation(const PhysiologyEngine& engine) {
  const auto resp = simumonde_respiratory::inspect(engine);
  const auto heart = observe(engine)[1];
  const auto* rs = engine.GetRespiratorySystem();
  if (!rs || !rs->HasExpiratoryRespiratoryResistance())
    throw std::runtime_error("expiratory resistance unavailable");
  const auto resistance = rs->GetExpiratoryRespiratoryResistance(PressureTimePerVolumeUnit::cmH2O_s_Per_L);
  if (!std::isfinite(resistance) || resistance < 0 || heart <= 0)
    throw std::runtime_error("invalid observation");
  return {resp[0], heart, resp[1], resp[2], resistance};
}
void emit_observation(std::ostream& out, std::string_view kind, unsigned ms, const std::array<double,5>& row) {
  out << kind << '\t' << ms;
  for (const double value : row) out << '\t' << value;
  out << '\n';
}

struct RestartBranch {
  std::unique_ptr<PhysiologyEngine> engine;
  double origin_s{};
  unsigned snapshot_bytes{};
};
constexpr std::size_t checkpoint_limit=8U*1024U*1024U;

std::string snapshot(const PhysiologyEngine& original) {
  std::string buffer;
  if (!original.SerializeToString(buffer, eSerializationFormat::BINARY) ||
      buffer.empty() || buffer.size() > checkpoint_limit)
    throw std::runtime_error("native checkpoint unavailable");
  return buffer;
}

RestartBranch restore_snapshot(const std::string& buffer, double dt) {
  auto copy = CreatePulseEngine();
  if (!copy) throw std::runtime_error("cannot create independent native engine");
  copy->GetLogger()->LogToConsole(false);
  if (!copy->SerializeFromString(buffer, eSerializationFormat::BINARY) ||
      copy->GetTimeStep(TimeUnit::s) != dt)
    throw std::runtime_error("native restore refused");
  const auto time = copy->GetSimulationTime(TimeUnit::s);
  if (!std::isfinite(time) || time < 0) throw std::runtime_error("invalid restored time");
  return {std::move(copy), time, static_cast<unsigned>(buffer.size())};
}

RestartBranch restart(const PhysiologyEngine& original, double dt) {
  return restore_snapshot(snapshot(original),dt);
}

#ifdef SIMUMONDE_PRIVATE_COPD_REPLAY
constexpr std::string_view capture_frame="simumonde-native-copd-private-frame-v1";
constexpr std::string_view resume_frame="simumonde-native-copd-private-resume-input-v1";

bool replay_token(std::string_view token) {
  return token.size()==64 && std::all_of(token.begin(),token.end(),[](char c) {
    return (c>='0' && c<='9') || (c>='a' && c<='f');
  });
}

std::string read_private_snapshot(std::string_view token) {
#ifdef _WIN32
  if (_setmode(_fileno(stdin),_O_BINARY)<0) throw std::runtime_error("local binary pipe unavailable");
#endif
  const auto prefix=std::string(resume_frame)+'\t'+std::string(token)+'\t';
  std::string header;
  for (int c; (c=std::cin.get())!='\n';) {
    if(c==EOF || header.size()>=160) throw std::runtime_error("private checkpoint frame header");
    header.push_back(static_cast<char>(c));
  }
  std::size_t n{};
  if(header.compare(0,prefix.size(),prefix)!=0) throw std::runtime_error("private checkpoint binding");
  const auto rest=std::string_view(header).substr(prefix.size());
  const auto parsed=std::from_chars(rest.data(),rest.data()+rest.size(),n);
  if(rest.empty() || rest[0]=='0' || parsed.ec!=std::errc{} || parsed.ptr!=rest.data()+rest.size() ||
     n==0 || n>checkpoint_limit) throw std::runtime_error("private checkpoint length");
  std::string bytes(n,'\0');
  if(!std::cin.read(bytes.data(),static_cast<std::streamsize>(n)) || std::cin.get()!=EOF)
    throw std::runtime_error("private checkpoint frame not exact");
  return bytes;
}

int private_resume(int argc,char** argv) {
  if(argc<9 || argc>23) return 2;
  const auto cut=time_ms(argv[3]);
  const auto step=number(argv[4],1,100);
  if(step!=std::floor(step) || 100U%static_cast<unsigned>(step) || cut==0) return 2;
  const auto source_clock=number(argv[5],0,1000000000.0);
  const std::string_view token(argv[6]);
  if(!replay_token(token)) return 2;
  std::vector<unsigned> grid;
  for(int i=7;i<argc;++i) {
    const auto at=time_ms(argv[i]);
    if(grid.empty() ? at!=cut : at<=grid.back()) return 2;
    grid.push_back(at);
  }
  const auto root=std::filesystem::canonical(argv[2]);
  std::filesystem::current_path(root);
  const auto snapshot=read_private_snapshot(token);
  auto branch=restore_snapshot(snapshot,step/1000.0);
  if(std::abs(branch.origin_s-source_clock)>1e-8) return 5;
  std::ostringstream result;
  result << std::setprecision(17) << "simumonde-native-copd-private-resume-v1\tpulse-4.4.0\t"
         << PulseBuildInformation::Version() << '\t' << PulseBuildInformation::Hash()
         << '\t' << cut << '\t' << static_cast<unsigned>(step) << '\t' << grid.size() << '\t' << token << '\n';
  unsigned current=cut;
  for(const auto wanted:grid) {
    for(;current<wanted;current+=static_cast<unsigned>(step))
      if(!branch.engine->AdvanceModelTime()) return 4;
    const auto row=observation(*branch.engine);
    if(std::abs((row[0]-branch.origin_s)-(wanted-cut)/1000.0)>1e-8) return 5;
    emit_observation(result,"fresh",wanted,row);
  }
  result << "complete\t" << current << '\t' << boundary << '\n';
  std::cout << result.str();
  return std::cout ? 0 : 7;
}
#endif

int run(int argc, char** argv, Study study = Study::Course) {
#ifdef SIMUMONDE_PRIVATE_COPD_REPLAY
  const bool capture=std::string_view(argv[1])=="--copd-private-capture";
  std::string_view token;
  std::string checkpoint;
  if(capture) {
    if(argc<20) return 2;
    token=argv[--argc];
    if(!replay_token(token)) return 2;
  }
#endif
#ifdef SIMUMONDE_PRIVATE_COPD_REPLAY
  const bool window_replay = study == Study::PrivateSupportReplay;
#else
  constexpr bool window_replay = false;
#endif
  const bool phased = study == Study::PhasedRoundtrip;
  const bool roundtrip = study == Study::Roundtrip || phased || window_replay;
  const bool window = study == Study::SupportWindow || window_replay;
  const bool support = study == Study::Support || window;
  const int first = window_replay ? 19 : window ? 18 : support ? 17 : roundtrip ? 16 : 15;
  if (argc < first + 3 || argc > first + 16) return 2;
  const std::string_view sex(argv[3]), arm(argv[7]);
  if ((sex != "male" && sex != "female") || (arm != "reference" && arm != "event")) return 2;
  const bool apply_event = arm == "event";
  const auto age = number(argv[4],18,65), height=number(argv[5],1,2.5), weight=number(argv[6],30,200);
  const auto at = time_ms(argv[8]);
  const auto initial = shape(argv,9), exacerbated = shape(argv,12);
  if (at == 0 || initial == exacerbated || std::all_of(initial.begin(),initial.end(),[](double x){return x==0.0;})) return 2;
  for (unsigned i=0; i!=3; ++i)
    if (initial[i] > 0.35 || exacerbated[i] < initial[i]) return 2;
  const auto cut = (roundtrip || support) ? time_ms(argv[15]) : 0U;
  const auto off = window ? time_ms(argv[16]) : 0U;
  const auto restart_at = window_replay ? time_ms(argv[18]) : cut;
  const auto preset = support ? std::string_view(argv[window ? 17 : 16]) : Reference;
  if (window && (off <= cut || (preset != Reference &&
      preset != simumonde_airway::VirtualSupport && preset != simumonde_airway::AlternateSupport))) return 2;
  const auto device_id = preset == simumonde_airway::VirtualSupport ?
      eSupplementalOxygen_Device::NasalCannula : eSupplementalOxygen_Device::SimpleMask;
  const bool showcase = preset == simumonde_showcase::Preset;
  if (support && !window && (preset != Reference && preset != simumonde_airway::VirtualSupport &&
                  (!showcase || !simumonde_showcase::Available))) return 2;
  std::vector<unsigned> grid;
  for (int i=first; i<argc; ++i) {
    const auto offset = time_ms(argv[i]);
    if (grid.empty() ? offset != 0 : offset <= grid.back()) return 2;
    grid.push_back(offset);
  }
  if (grid.back() <= at || std::find(grid.begin(),grid.end(),at) == grid.end()) return 2;

  if ((roundtrip || support) && (!apply_event || cut == 0 || (!phased && cut <= at) ||
                    grid.back() <= cut || std::find(grid.begin(),grid.end(),cut) == grid.end())) return 2;
  if (window && (grid.back() <= off || std::find(grid.begin(),grid.end(),off) == grid.end())) return 2;
  if (window_replay && (restart_at == 0 || grid.back() <= restart_at ||
      std::find(grid.begin(),grid.end(),restart_at) == grid.end())) return 2;
  const auto root = std::filesystem::canonical(argv[2]);
  if (roundtrip) std::filesystem::current_path(root);
  const auto root_text = root.string();
  auto engine = simumonde_respiratory::open_worker(root_text.c_str(),sex=="male",age,height,weight,&initial);
  const auto dt = engine->GetTimeStep(TimeUnit::s);
  if (!std::isfinite(dt) || dt < 0.001 || dt > 0.1) return 3;
  const auto step = static_cast<unsigned>(std::lround(1000 * dt));
  if (step == 0 || 100 % step || std::abs(dt-step/1000.0)>1e-12) return 3;
  const double origin = engine->GetSimulationTime(TimeUnit::s);
  if (!std::isfinite(origin) || origin < 0) return 3;
  std::ostringstream result;
  result << std::setprecision(17) << (window_replay ? "simumonde-native-copd-private-support-replay-v1" :
      window ? "simumonde-native-copd-support-window-v1" :
      support ? "simumonde-native-copd-support-v1" :
      phased ? "simumonde-native-copd-phased-roundtrip-v1" :
      roundtrip ? "simumonde-native-copd-roundtrip-v1" : "simumonde-native-copd-course-v1")
      << "\tpulse-4.4.0\t" << PulseBuildInformation::Version() << '\t' << PulseBuildInformation::Hash()
      << '\t' << arm << '\t' << at << '\t' << step << '\t' << grid.size();
  emit_shape(result,initial);
  emit_shape(result,exacerbated);
  result << '\t' << boundary;
  if (roundtrip || support) result << '\t' << cut;
  if (phased) result << '\t' << checkpoint_phase(cut, at);
  if (window) result << '\t' << off;
  if (support) result << '\t' << preset;
  if (window_replay) result << '\t' << restart_at;
  result << '\n';
  unsigned current = 0;
  RestartBranch copy;
  bool seen_showcase = false;
  for (unsigned wanted : grid) {
    for (; current<wanted; current+=step) {
      if (!engine->AdvanceModelTime() || (copy.engine && !copy.engine->AdvanceModelTime())) return 4;
      if (showcase && current >= cut && simumonde_showcase::active(*engine)) seen_showcase = true;
    }
    const auto row = observation(*engine);
    if (std::abs((row[0]-origin)-wanted/1000.0)>1e-8) return 5;
    emit_observation(result,"observation",wanted,row);
    if (support) {
      const auto* blood = engine->GetBloodChemistrySystem();
      if (!blood || !blood->HasOxygenSaturation()) return 5;
      const auto oxygen = blood->GetOxygenSaturation();
      if (!std::isfinite(oxygen) || oxygen < 0 || oxygen > 1) return 5;
      result << "oxygen\t" << wanted << '\t' << oxygen << '\n';
      if (window) {
        const auto& actions = engine->GetActionManager().GetPatientActions();
        const auto* installed = actions.GetSupplementalOxygen();
        const bool selected = installed && actions.HasSupplementalOxygen() &&
            installed->GetDevice() != eSupplementalOxygen_Device::None;
        const bool expected = preset != Reference && wanted > cut && wanted <= off;
        if (selected != expected || (selected && installed->GetDevice() != device_id)) return 8;
        result << "selection\t" << wanted << '\t' << (selected ? preset : Reference) << '\n';
      }
    }
    if (roundtrip && wanted == restart_at) {
      const auto bytes=snapshot(*engine);
      copy = restore_snapshot(bytes, dt);
      if ((phased || window_replay) && std::abs(copy.origin_s - row[0]) > 1e-8) return 5;
#ifdef SIMUMONDE_PRIVATE_COPD_REPLAY
      if(capture) checkpoint=bytes;
#endif
      result << "checkpoint\t" << restart_at << '\t' << copy.snapshot_bytes << '\n';
    }
    if (copy.engine) {
      const auto restored = observation(*copy.engine);
      if (std::abs((restored[0]-copy.origin_s)-(wanted-restart_at)/1000.0)>1e-8) return 5;
      emit_observation(result,"restored",wanted,restored);
      if (window_replay) {
        const auto* blood = copy.engine->GetBloodChemistrySystem();
        if (!blood || !blood->HasOxygenSaturation()) return 5;
        const auto oxygen = blood->GetOxygenSaturation();
        if (!std::isfinite(oxygen) || oxygen < 0 || oxygen > 1) return 5;
        const auto& actions = copy.engine->GetActionManager().GetPatientActions();
        const auto* installed = actions.GetSupplementalOxygen();
        const bool selected = installed && actions.HasSupplementalOxygen() &&
            installed->GetDevice() != eSupplementalOxygen_Device::None;
        const bool expected = preset != Reference && wanted > cut && wanted <= off;
        if (selected != expected || (selected && installed->GetDevice() != device_id)) return 8;
        result << "restored-oxygen\t" << wanted << '\t' << oxygen << '\n';
        result << "restored-selection\t" << wanted << '\t' << (selected ? preset : Reference) << '\n';
      }
    }
    if (support) {
      if (wanted == cut) {
        if (showcase) {
          if (!simumonde_showcase::act(*engine,root_text)) return 8;
        } else if (preset == simumonde_airway::VirtualSupport || (window && preset == simumonde_airway::AlternateSupport)) {
          SESupplementalOxygen device;
          device.SetDevice(device_id);
          if (!engine->ProcessAction(device) || (window_replay && copy.engine && !copy.engine->ProcessAction(device))) return 8;
        }
        result << "support\t" << wanted << '\t' << preset << '\n';
      }
      if (window && wanted == off) {
        if (preset != Reference) {
          SESupplementalOxygen device;
          device.SetDevice(eSupplementalOxygen_Device::None);
          if (!engine->ProcessAction(device) || (window_replay && copy.engine && !copy.engine->ProcessAction(device))) return 8;
        }
        result << "withdraw\t" << wanted << '\t' << preset << '\n';
      }
    }
    if (wanted == at) {
      if (apply_event) {
        SEChronicObstructivePulmonaryDiseaseExacerbation event;
        event.GetBronchitisSeverity().SetValue(exacerbated[0]);
        event.GetEmphysemaSeverity(eLungCompartment::LeftLung).SetValue(exacerbated[1]);
        event.GetEmphysemaSeverity(eLungCompartment::RightLung).SetValue(exacerbated[2]);
        if (!engine->ProcessAction(event)) return 6;
        if ((phased || window_replay) && copy.engine && !copy.engine->ProcessAction(event)) return 6;
      }
      result << "event\t" << wanted << '\t' << (apply_event ? "applied" : "reference");
      if (phased) result << '\t' << (copy.engine ? "reapplied-to-restored" : "before-checkpoint");
      result << '\n';
    }
  }
  if (showcase && !seen_showcase) return 9;
  result << "complete\t" << current << '\t' << boundary;
  if (window) result << '\t' << (preset == Reference ? "no-support-window" : "selection-observed-start-and-withdrawal");
  else if (support) result << '\t' << (showcase ? "inhaler-observed" : preset == Reference ? "no-support" : "oxygen-action-accepted");
  result << '\n';
#ifdef SIMUMONDE_PRIVATE_COPD_REPLAY
  if(capture) {
#ifdef _WIN32
    if(_setmode(_fileno(stdout),_O_BINARY)<0) return 7;
#endif
    const auto trace=result.str();
    if(trace.empty() || trace.size()>16384 || checkpoint.empty()) return 7;
    std::cout << capture_frame << '\t' << token << '\t' << trace.size() << '\t' << checkpoint.size() << '\n';
    std::cout.write(trace.data(),static_cast<std::streamsize>(trace.size()));
    std::cout.write(checkpoint.data(),static_cast<std::streamsize>(checkpoint.size()));
    return std::cout ? 0 : 7;
  }
#endif
  std::cout << result.str();
  return std::cout ? 0 : 7;
}
}  // namespace simumonde_copd
