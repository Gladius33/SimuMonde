#pragma once

// Reuse existing opt-in vendor actions on independently initialized fictional
// physiology. No user-defined medication, dose, device setting or treatment
// recommendation is accepted.
namespace simumonde_fibrosis_support {
constexpr std::string_view Rest="no-support";
constexpr std::string_view Boundary="sample-before-support";

int run(int argc,char** argv,bool roundtrip=false) {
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
  out << std::setprecision(17) << (roundtrip ? "simumonde-native-fibrosis-support-restore-v1" : "simumonde-native-fibrosis-support-v1")
       << "\tpulse-4.4.0\t"
       << PulseBuildInformation::Version() << '\t' << PulseBuildInformation::Hash()
       << '\t' << severity << '\t' << arm << '\t' << start << '\t' << step << '\t'
       << grid.size() << '\t' << Boundary;
  if(roundtrip) out << '\t' << cut;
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
    out << '\n';
    if(target==start) {
      if(oxygen) {
        SESupplementalOxygen preset;
        preset.SetDevice(eSupplementalOxygen_Device::NasalCannula);
        if(!engine->ProcessAction(preset)) return 6;
      } else if(clip && !simumonde_showcase::act(*engine,root.string())) return 6;
      out << "support\t" << start << '\t' << arm << '\n';
    }
    if(roundtrip && target==cut) {
      copy=simumonde_copd::restart(*engine,dt);
      out << "checkpoint\t" << cut << '\t' << copy.snapshot_bytes << '\n';
    }
    if(copy.engine) {
      const auto restored=simumonde_fibrosis::observe_native(*copy.engine);
      for(auto value:restored) if(!std::isfinite(value) || value<0) return 5;
      if(std::abs((restored[0]-origin)-target/1000.0)>1e-8 || restored[1]>1 || restored[2]<=0)
        return 5;
      out << "restored\t" << target;
      for(auto value:restored) out << '\t' << value;
      out << '\n';
    }
  }
  if(clip && !seen_clip) return 7;
  out << "complete\t" << now << '\t' << Boundary << '\t'
      << (clip ? "inhaler-observed" : oxygen ? "oxygen-action-accepted" : "no-support") << '\n';
  std::cout << out.str();
  return std::cout ? 0 : 7;
}
}  // namespace simumonde_fibrosis_support
