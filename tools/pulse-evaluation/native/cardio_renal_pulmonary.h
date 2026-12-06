#pragma once
#include "cdm/engine/SEEventManager.h"
#include <chrono>

// Two existing initialization coefficients in one training physiology.
// This is neither a clinical combined-condition model nor a stage/treatment score.
namespace simumonde_cardio_renal_pulmonary {
constexpr std::string_view Boundary="sample-before-exercise-command";
constexpr std::string_view Provider="simumonde-native-cardio-renal-pulmonary-v1";

enum class Audit { Sparse, Cycle, PathDecomposition, Restore, Capture, Resume, VirtualPreset, VirtualPresetTiming, InitialCapture, InitialResume };
constexpr std::size_t MaxSnapshot=8U*1024U*1024U;
struct Observation {
  double clock;
  std::array<double,9> values;
};
std::optional<Observation> observe(PhysiologyEngine& engine,double expected,double epoch) {
  const auto wet=simumonde_fibrosis::observe_native(engine);
  const auto* cv=engine.GetCardiovascularSystem();
  const auto* kidney=engine.GetRenalSystem();
  if(!cv || !cv->HasMeanArterialPressure() || !kidney || !kidney->HasRenalBloodFlow()
      || !kidney->HasGlomerularFiltrationRate() || !kidney->HasUrineProductionRate()) return {};
  const std::array<double,9> values{
    wet[1],wet[2],wet[4],wet[5],wet[6],cv->GetMeanArterialPressure(PressureUnit::mmHg),
    kidney->GetRenalBloodFlow(VolumePerTimeUnit::mL_Per_min),
    kidney->GetGlomerularFiltrationRate(VolumePerTimeUnit::mL_Per_min),
    kidney->GetUrineProductionRate(VolumePerTimeUnit::mL_Per_min)
  };
  if(!std::isfinite(wet[0]) || std::abs((wet[0]-epoch)-expected)>1e-8
     || !std::all_of(values.begin(),values.end(),[](double value){return std::isfinite(value);})
     || std::any_of(values.begin(),values.begin()+7,[](double value){return std::signbit(value);})
     || values[0]>1 || values[1]<=0 || values[5]<=0) return {};
  // Last two entries are signed circuit path diagnostics, not clinical kidney observations.
  return Observation{wet[0],values};
}

void emit(std::ostringstream& out,const char* tag,unsigned t,const Observation& sample) {
  out << tag << '\t' << t << '\t' << sample.clock;
  for(double value:sample.values) out << '\t' << value;
  out << '\n';
}

int run(int argc,char** argv,Audit mode=Audit::Sparse) {
  const bool restore=mode==Audit::Restore;
  const bool initial=mode==Audit::InitialCapture || mode==Audit::InitialResume;
  const bool capture=mode==Audit::Capture || mode==Audit::InitialCapture;
  const bool resume=mode==Audit::Resume || mode==Audit::InitialResume;
  const bool checkpoint=restore || capture || resume;
  const bool dense=mode==Audit::Cycle || mode==Audit::PathDecomposition;
  const bool timing=mode==Audit::VirtualPresetTiming;
  const bool preset=mode==Audit::VirtualPreset || timing;
  using wall=std::chrono::steady_clock;
  const auto wall_zero=wall::time_point{};
  auto advance_wall=wall::duration::zero();
  const int First=preset ? 15 : checkpoint && !initial ? 14 : 13;
  if(argc<First+5 || argc>First+16) return 2;
  const std::string_view sex(argv[3]);
  if(sex!="female" && sex!="male") return 2;
  const double age=number(argv[4],18,65), height=number(argv[5],1,2.5), weight=number(argv[6],30,200);
  const double pulmonary=number(argv[7],0,.35), left=number(argv[8],0,.6), right=number(argv[9],0,.6);
  const auto onset=simumonde_asthma::offset(argv[10],120000), stop=simumonde_asthma::offset(argv[11],120000);
  const double effort=number(argv[12],0,.3);
  if(std::signbit(pulmonary) || std::signbit(left) || std::signbit(right)
    || onset==0 || stop<=onset || effort<=0) return 2;
  std::vector<unsigned> grid;
  for(int i=First;i<argc;++i) {
    auto t=simumonde_asthma::offset(argv[i],120000);
    if(grid.empty() ? t!=0 : t<=grid.back()) return 2;
    grid.push_back(t);
  }
  if(!std::binary_search(grid.begin(),grid.end(),onset) || !std::binary_search(grid.begin(),grid.end(),stop)
      || grid.back()<=stop || !std::any_of(grid.begin(),grid.end(),[&](unsigned t){return onset<t && t<stop;}))
    return 2;
  const auto cut=checkpoint && !initial ? simumonde_asthma::offset(argv[13],120000) : 0U;
  // A cut is an observation strictly between command boundaries, never at an action.
  if(checkpoint && !initial && (cut==0 || cut==onset || cut==stop || cut>=grid.back()
        || !std::binary_search(grid.begin(),grid.end(),cut))) return 2;
  const auto preset_at=preset ? simumonde_asthma::offset(argv[13],120000) : 0U;
  const std::string_view preset_arm(preset ? argv[14] : "none");
  if(preset && (preset_at==0 || preset_at==onset || preset_at>=stop
        || !std::binary_search(grid.begin(),grid.end(),preset_at)
        || (preset_arm!="none" && preset_arm!="fixed"))) return 2;
  constexpr unsigned step=20;
  if(dense) {
    const auto horizon=grid.back();
    if(horizon>30000) return 2;
    grid.clear();
    for(unsigned t=0;t<=horizon;t+=step) grid.push_back(t);
  }
  const auto root=std::filesystem::canonical(argv[2]);
  if(!std::filesystem::is_regular_file(std::filesystem::symlink_status(root/"technical-data-manifest.json"))) return 2;
  if(checkpoint) std::filesystem::current_path(root);
  const auto begin_wall=timing ? wall::now() : wall_zero;
  auto engine=CreatePulseEngine();
  if(!engine) return 3;
  engine->GetLogger()->LogToConsole(false);
  std::size_t snapshot_bytes=0;
  if(resume) {
#ifdef _WIN32
    if(_setmode(_fileno(stdin),_O_BINARY)<0) return 7;
#endif
    std::string snapshot(MaxSnapshot+1U,'\0');
    std::cin.read(snapshot.data(),static_cast<std::streamsize>(snapshot.size()));
    const auto count=std::cin.gcount();
    if(std::cin.bad() || !std::cin.eof() || count<=0 || count>MaxSnapshot) return 7;
    snapshot.resize(static_cast<std::size_t>(count));
    snapshot_bytes=snapshot.size();
    if(!engine->SerializeFromString(snapshot,eSerializationFormat::BINARY)) return 7;
  } else {
    SEPatientConfiguration config(engine->GetLogger());
    config.SetDataRoot(root.string());
    auto& patient=config.GetPatient();
    patient.SetName("simumonde-fictional-cardio-renal-pulmonary");
    patient.SetSex(sex=="female" ? ePatient_Sex::Female : ePatient_Sex::Male);
    patient.GetAge().SetValue(age,TimeUnit::yr);
    patient.GetHeight().SetValue(height,LengthUnit::m);
    patient.GetWeight().SetValue(weight,MassUnit::kg);
    if(pulmonary>0) config.GetConditions().GetPulmonaryFibrosis().GetSeverity().SetValue(pulmonary);
    if(left>0 || right>0) {
      auto& renal=config.GetConditions().GetChronicRenalStenosis();
      renal.GetLeftKidneySeverity().SetValue(left);
      renal.GetRightKidneySeverity().SetValue(right);
    }
    if(!engine->InitializeEngine(config)) return 4;
  }
  const auto initialized_wall=timing ? wall::now() : wall_zero;
  const auto dt=engine->GetTimeStep(TimeUnit::s);
  const auto native_clock=engine->GetSimulationTime(TimeUnit::s);
  const auto epoch=native_clock-(resume ? cut/1000. : 0.);
  // An elapsed sum accumulated on the native clock need not equal cut/1000
  // bit-for-bit. The verifier measures raw clock bits against an independent origin.
  if(!std::isfinite(dt) || std::abs(dt-step/1000.0)>1e-12
     || !std::isfinite(native_clock) || native_clock<0 || epoch < (resume ? -1e-8 : 0.)) return 5;
  std::ostringstream out;
  out << std::setprecision(17)
      << (mode==Audit::PathDecomposition ? "simumonde-native-renal-path-decomposition-v1"
           : dense ? "simumonde-native-cardio-renal-cycle-audit-v1"
           : restore ? "simumonde-native-cardio-renal-restore-audit-v1"
           : resume && initial ? "simumonde-native-cardio-renal-initial-resume-v1"
           : resume ? "simumonde-native-cardio-renal-fresh-resume-v1"
           : preset ? "simumonde-native-cardio-renal-preset-v1" : Provider) << "\tpulse-4.4.0\t"
      << PulseBuildInformation::Version() << '\t' << PulseBuildInformation::Hash()
      << '\t' << pulmonary << '\t' << left << '\t' << right << '\t' << onset
      << '\t' << stop << '\t' << effort << '\t' << step << '\t' << grid.size()
      << '\t' << Boundary;
  if(restore || resume) out << '\t' << cut;
  if(resume) out << '\t' << snapshot_bytes;
  if(preset) out << '\t' << preset_at << '\t' << preset_arm;
  out << '\n';
  unsigned now=resume ? cut : 0;
  bool prior_event=false;
  simumonde_copd::RestartBranch copy;
  for(auto t:grid) {
    if(resume && t<cut) continue;
    if(now<t) {
      const auto step_begin=timing ? wall::now() : wall_zero;
      for(;now<t;now+=step)
        if(!engine->AdvanceModelTime() || (copy.engine && !copy.engine->AdvanceModelTime())) return 6;
      if(timing) advance_wall+=wall::now()-step_begin;
    }
    const auto sample=observe(*engine,t/1000.,epoch);
    if(!sample) return 7;
    if(capture && t==cut) {
      std::string snapshot;
      if(!engine->SerializeToString(snapshot,eSerializationFormat::BINARY)
          || snapshot.empty() || snapshot.size()>MaxSnapshot) return 7;
#ifdef _WIN32
      if(_setmode(_fileno(stdout),_O_BINARY)<0) return 7;
#endif
      std::cout.write(snapshot.data(),static_cast<std::streamsize>(snapshot.size()));
      return std::cout ? 0 : 7;
    }
    const auto& v=sample->values;
    if(dense) {
      const bool active=engine->GetEventManager().IsEventActive(eEvent::StartOfCardiacCycle);
      const bool edge=t!=0 && active && !prior_event;
      prior_event=active;
      if(mode==Audit::PathDecomposition) {
        const auto* kidney=engine->GetRenalSystem();
        if(!kidney->HasLeftGlomerularFiltrationRate() || !kidney->HasRightGlomerularFiltrationRate()) return 7;
        // The vendor forms the total from path getters in mL/s, before unit conversion.
        const std::array<double,3> paths{
          kidney->GetLeftGlomerularFiltrationRate(VolumePerTimeUnit::mL_Per_s),
          kidney->GetRightGlomerularFiltrationRate(VolumePerTimeUnit::mL_Per_s),
          kidney->GetGlomerularFiltrationRate(VolumePerTimeUnit::mL_Per_s)
        };
        if(!std::all_of(paths.begin(),paths.end(),[](double x){return std::isfinite(x);})) return 7;
        out << "path-tick\t" << t << '\t' << sample->clock << '\t' << (edge ? "1" : "0");
        for(double x:paths) out << '\t' << x;
        out << '\n';
      } else {
        out << "tick\t" << t << '\t' << sample->clock << '\t' << (edge ? "1" : "0")
            << '\t' << v[7] << '\t' << v[8] << '\n';
      }
    } else {
      emit(out,resume ? "restored" : "observation",t,*sample);
    }
    if(restore && t==cut) {
      copy=simumonde_copd::restart(*engine,dt);
      if(!copy.engine || copy.snapshot_bytes==0 || copy.snapshot_bytes>MaxSnapshot) return 7;
      out << "restore-checkpoint\t" << cut << '\t' << copy.snapshot_bytes << '\n';
    }
    if(copy.engine) {
      const auto restored=observe(*copy.engine,t/1000.,epoch);
      if(!restored) return 7;
      emit(out,"restored",t,*restored);
    }
    if(preset && t==preset_at) {
      if(preset_arm=="fixed") {
        // Use the simulator's fixed virtual preset. No author device or flow settings.
        SESupplementalOxygen virtual_preset;
        virtual_preset.SetDevice(eSupplementalOxygen_Device::NasalCannula);
        if(!engine->ProcessAction(virtual_preset)) return 8;
      }
      out << "virtual-preset\t" << t << '\t' << preset_arm << "\tfictional-model-only\n";
    }
    if(t==onset || t==stop) {
      SEExercise command;
      const double level=t==onset ? effort : 0.;
      command.GetIntensity().SetValue(level);
      if(!engine->ProcessAction(command) || (copy.engine && !copy.engine->ProcessAction(command))) return 8;
      out << "exercise\t" << t << '\t' << level << "\taccepted-by-model\n";
    }
  }
  out << "complete\t" << now << '\t' << Boundary << '\n';
  if(timing) {
    const auto ns=[](wall::duration d){return std::chrono::duration_cast<std::chrono::nanoseconds>(d).count();};
    const auto init=ns(initialized_wall-begin_wall);
    const auto advance=ns(advance_wall);
    const auto total=ns(wall::now()-begin_wall);
    if(init<0 || advance<0 || total<init || total-init<advance) return 7;
    out << "native-timing\tsteady-clock-ns\t" << init << '\t' << advance
        << '\t' << total << '\t' << now << '\t' << now/step << '\n';
  }
  std::cout << out.str();
  return std::cout ? 0 : 9;
}
}
