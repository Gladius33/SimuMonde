#pragma once
#include "cdm/system/physiology/SENervousSystem.h"
#ifdef _WIN32
#include <fcntl.h>
#include <io.h>
#endif

// Reuse existing opt-in vendor actions on independently initialized fictional
// physiology. No user-defined medication, dose, device setting or treatment
// recommendation is accepted.
namespace simumonde_fibrosis_support {
constexpr std::string_view Rest="no-support";
constexpr std::string_view Boundary="sample-before-support";

constexpr auto CheckpointMax = 8U*1024U*1024U;

// Both pipe ends are private children of the local Rust audit. The public
// transports accept a scenario, never native state bytes or a file path.
// Diagnose model arithmetic, not clinical physiology: this scope is only
// the two already modeled factors returned by the existing Pulse backend.
bool emit_cardiac_factors(std::ostream& out,const PhysiologyEngine& e) {
  const auto* cv=e.GetCardiovascularSystem();
  if(!cv || !cv->HasHeartRate() || !cv->HasHeartStrokeVolume()) return false;
  const auto rate=cv->GetHeartRate(FrequencyUnit::Per_min);
  const auto stroke=cv->GetHeartStrokeVolume(VolumeUnit::mL);
  if(!std::isfinite(rate) || rate<=0 || !std::isfinite(stroke) || stroke<0) return false;
  out << '\t' << rate << '\t' << stroke;
  return static_cast<bool>(out);
}

// Raw internal model quantities, intentionally unavailable on the public API.
bool emit_cycle_oxygen(std::ostream& out,const PhysiologyEngine& e) {
  const auto* cv=e.GetCardiovascularSystem();
  const auto* ns=e.GetNervousSystem();
  if(!cv || !ns || !ns->HasBaroreceptorHeartRateScale() || !ns->HasChemoreceptorHeartRateScale())
    return false;
  const std::array<double,8> values{
    e.GetPatient().GetHeartRateBaseline(FrequencyUnit::Per_min),
    static_cast<double>(ns->GetBaroreceptorFeedback()), ns->GetBaroreceptorHeartRateScale(),
    static_cast<double>(ns->GetChemoreceptorFeedback()), ns->GetChemoreceptorHeartRateScale(),
    cv->GetMeanArterialOxygenPartialPressure(PressureUnit::mmHg),
    cv->GetMeanArterialCarbonDioxidePartialPressure(PressureUnit::mmHg),
    cv->GetMeanArterialOxygenPartialPressureDelta(PressureUnit::mmHg)
  };
  if(!std::all_of(values.begin(),values.end(),[](double value){ return std::isfinite(value); }))
    return false;
  for(double value:values) out << '\t' << value;
  return static_cast<bool>(out);
}

enum class Mode { Continuous, SameProcess, Capture, Resume, FactorAudit, OxygenAudit };

int run(int argc,char** argv,Mode mode=Mode::Continuous) {
  const bool roundtrip = mode!=Mode::Continuous;
  const int first=roundtrip ? 11 : 10;
  if(argc < first+4 || argc > first+16) return 2;
  const std::string_view sex(argv[3]), arm(argv[8]);
  const bool clip=arm==simumonde_showcase::Preset;
  const bool oxygen=arm==simumonde_airway::VirtualSupport;
  if((sex!="male" && sex!="female") || (!oxygen && !clip && arm!=Rest) ||
     (clip && !simumonde_showcase::Available) || (roundtrip && !oxygen)) return 2;
  const auto severity=number(argv[7],0.0,0.35);
  const auto start=simumonde_asthma::offset(argv[9]);
  if(severity<=0 || start==0) return 2;
  const auto cut=roundtrip ? simumonde_asthma::offset(argv[10]) : 0U;
  std::vector<unsigned> grid;
  for(int i=first;i<argc;++i) {
    auto t=simumonde_asthma::offset(argv[i]);
    if(grid.empty() ? t!=0 : t<=grid.back()) return 2;
    grid.push_back(t);
  }
  if(grid.back()<=start || !std::binary_search(grid.begin(),grid.end(),start)) return 2;
  if(roundtrip && (cut<=start || grid.back()<=cut || !std::binary_search(grid.begin(),grid.end(),cut))) return 2;
  const auto root=std::filesystem::canonical(argv[2]);
  if(roundtrip) std::filesystem::current_path(root);
  if(mode==Mode::Resume) {
#ifdef _WIN32
    if(_setmode(_fileno(stdin),_O_BINARY)<0) return 7;
#endif
    // Do not stream unbounded bytes or expose native parse failures.
    std::string bytes(CheckpointMax+1U,'\0');
    std::cin.read(bytes.data(),static_cast<std::streamsize>(bytes.size()));
    const auto count=std::cin.gcount();
    if(std::cin.bad() || !std::cin.eof() || count<=0 || count>CheckpointMax) return 7;
    bytes.resize(static_cast<std::size_t>(count));
    auto worker=CreatePulseEngine();
    if(!worker) return 7;
    worker->GetLogger()->LogToConsole(false);
    if(!worker->SerializeFromString(bytes,eSerializationFormat::BINARY)) return 7;
    const auto dt=worker->GetTimeStep(TimeUnit::s);
    if(!std::isfinite(dt) || dt<0.001 || dt>0.1) return 3;
    const auto step=static_cast<unsigned>(std::lround(1000*dt));
    if(step==0 || 100%step || std::abs(dt-step/1000.0)>1e-12) return 3;
    const auto clock=worker->GetSimulationTime(TimeUnit::s);
    if(!std::isfinite(clock) || clock<0) return 5;
    std::ostringstream result;
    result << std::setprecision(17) << "simumonde-native-fibrosis-resume-v1\tpulse-4.4.0\t"
           << PulseBuildInformation::Version() << '\t' << PulseBuildInformation::Hash()
           << '\t' << cut << '\t' << step << '\t' << count << '\n';
    unsigned now=cut;
    for(auto at:grid) {
      if(at<cut) continue;
      for(;now<at;now+=step) if(!worker->AdvanceModelTime()) return 4;
      const auto obs=simumonde_fibrosis::observe_native(*worker);
      for(double value:obs) if(!std::isfinite(value) || value<0) return 5;
      if(std::abs((obs[0]-clock)-(at-cut)/1000.0)>1e-8 || obs[1]>1 || obs[2]<=0) return 5;
      result << "restored\t" << at;
      for(double value:obs) result << '\t' << value;
      result << '\n';
    }
    result << "complete\t" << now << '\n';
    std::cout << result.str();
    return std::cout ? 0 : 7;
  }
  auto engine=simumonde_fibrosis::open_worker(root,argv,severity);
  const auto dt=engine->GetTimeStep(TimeUnit::s);
  if(!std::isfinite(dt) || dt<0.001 || dt>0.1) return 3;
  const auto step=static_cast<unsigned>(std::lround(1000*dt));
  if(step==0 || 100%step || std::abs(dt-step/1000.0)>1e-12) return 3;
  const auto origin=simumonde_fibrosis::observe_native(*engine)[0];
  unsigned now=0;
  bool seen_clip=false;
  std::ostringstream out;
  simumonde_copd::RestartBranch copy;
  std::string checkpoint;
  const bool oxygen_audit=mode==Mode::OxygenAudit;
  const bool factor_audit=mode==Mode::FactorAudit || oxygen_audit;
  const bool same_process=mode==Mode::SameProcess || factor_audit;
  out << std::setprecision(17) << (oxygen_audit ? "simumonde-native-oxygen-cycle-restore-audit-v1"
       : factor_audit ? "simumonde-native-fibrosis-factor-audit-v1"
       : same_process ? "simumonde-native-fibrosis-support-restore-v1" : "simumonde-native-fibrosis-support-v1")
       << "\tpulse-4.4.0\t"
       << PulseBuildInformation::Version() << '\t' << PulseBuildInformation::Hash()
       << '\t' << severity << '\t' << arm << '\t' << start << '\t' << step << '\t'
       << grid.size() << '\t' << Boundary;
  if(same_process) out << '\t' << cut;
  out << '\n';
  for(auto target:grid) {
    for(;now<target;now+=step) {
      if(!engine->AdvanceModelTime() || (copy.engine && !copy.engine->AdvanceModelTime())) return 4;
      if(clip && now>=start && simumonde_showcase::active(*engine)) seen_clip=true;
    }
    const auto row=simumonde_fibrosis::observe_native(*engine);
    for(auto v:row) if(!std::isfinite(v) || v<0) return 5;
    if(std::abs((row[0]-origin)-target/1000.0)>1e-8 || row[1]>1 || row[2]<=0) return 5;
    out << "observation\t" << target;
    for(auto v:row) out << '\t' << v;
    if(factor_audit && !emit_cardiac_factors(out,*engine)) return 5;
    if(oxygen_audit && !emit_cycle_oxygen(out,*engine)) return 5;
    out << '\n';
    if(target==start) {
      if(oxygen) {
        SESupplementalOxygen preset;
        preset.SetDevice(eSupplementalOxygen_Device::NasalCannula);
        if(!engine->ProcessAction(preset)) return 6;
      } else if(clip && !simumonde_showcase::act(*engine,root.string())) return 6;
      out << "support\t" << start << '\t' << arm << '\n';
    }
    if(same_process && target==cut) {
      copy=simumonde_copd::restart(*engine,dt);
      out << "checkpoint\t" << cut << '\t' << copy.snapshot_bytes << '\n';
    }
    if(mode==Mode::Capture && target==cut &&
       (!engine->SerializeToString(checkpoint,eSerializationFormat::BINARY)
        || checkpoint.empty() || checkpoint.size()>CheckpointMax)) return 7;
    if(copy.engine) {
      const auto restored=simumonde_fibrosis::observe_native(*copy.engine);
      for(auto value:restored) if(!std::isfinite(value) || value<0) return 5;
      if(std::abs((restored[0]-origin)-target/1000.0)>1e-8 || restored[1]>1 || restored[2]<=0)
        return 5;
      out << "restored\t" << target;
      for(auto value:restored) out << '\t' << value;
      if(factor_audit && !emit_cardiac_factors(out,*copy.engine)) return 5;
      if(oxygen_audit && !emit_cycle_oxygen(out,*copy.engine)) return 5;
      out << '\n';
    }
  }
  if(clip && !seen_clip) return 7;
  out << "complete\t" << now << '\t' << Boundary << '\t'
      << (clip ? "inhaler-observed" : oxygen ? "oxygen-action-accepted" : "no-support") << '\n';
  const auto transcript=out.str();
  if(mode==Mode::Capture) {
#ifdef _WIN32
    if(_setmode(_fileno(stdout),_O_BINARY)<0) return 7;
#endif
    if(transcript.size()>16384 || checkpoint.empty()) return 7;
    std::cout << "simumonde-native-fibrosis-capture-frame-v1\t" << transcript.size()
              << '\t' << checkpoint.size() << '\n';
    std::cout.write(transcript.data(),static_cast<std::streamsize>(transcript.size()));
    std::cout.write(checkpoint.data(),static_cast<std::streamsize>(checkpoint.size()));
  } else std::cout << transcript;
  return std::cout ? 0 : 7;
}
}  // namespace simumonde_fibrosis_support
