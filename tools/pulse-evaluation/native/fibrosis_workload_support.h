#pragma once

// Two independently initialized fictional fibrosis studies. Each receives
// the same exercise timeline; one receives the existing virtual support
// preset after exercise is already under way. This does not model efficacy.
namespace simumonde_workload_support {
int run(int argc,char** argv) {
  constexpr unsigned HorizonMs=120000;
  constexpr std::string_view Boundary="sample-before-action";
  constexpr int First=12;
  if(argc<First+6 || argc>First+17) return 2;
  const std::string_view sex(argv[3]), arm(argv[11]);
  const bool supported=arm=="fixed-virtual-support";
  if((sex!="male" && sex!="female") || (!supported && arm!="exercise-only")) return 2;
  const auto condition=number(argv[7],0.0,0.35);
  const auto start=simumonde_asthma::offset(argv[8],HorizonMs);
  const auto support=simumonde_asthma::offset(argv[9],HorizonMs);
  const auto stop=simumonde_asthma::offset(argv[10],HorizonMs);
  // A positive controlled exercise level is private protocol input after
  // the arm selector, so stock support never accepts any device setting.
  const auto level=number(argv[First],0.0,0.3);
  if(condition<=0 || level<=0 || start==0 || !(start<support && support<stop)) return 2;
  std::vector<unsigned> grid;
  for(int i=First+1;i<argc;++i) {
    auto t=simumonde_asthma::offset(argv[i],HorizonMs);
    if(grid.empty() ? t!=0 : t<=grid.back()) return 2;
    grid.push_back(t);
  }
  if(grid.size()<5 || grid.back()<=stop) return 2;
  for(auto boundary:{start,support,stop})
    if(!std::binary_search(grid.begin(),grid.end(),boundary)) return 2;
  const auto root=std::filesystem::canonical(argv[2]);
  auto worker=simumonde_fibrosis::open_worker(root,argv,condition);
  const auto dt=worker->GetTimeStep(TimeUnit::s);
  if(!std::isfinite(dt) || dt<0.001 || dt>0.1) return 3;
  const auto step=static_cast<unsigned>(std::lround(1000*dt));
  if(step==0 || 100%step || std::abs(dt-step/1000.0)>1e-12) return 3;
  const auto epoch=worker->GetSimulationTime(TimeUnit::s);
  if(!std::isfinite(epoch) || epoch<0) return 3;
  std::ostringstream result;
  result << std::setprecision(17) << "simumonde-native-fibrosis-workload-support-v1\tpulse-4.4.0\t"
         << PulseBuildInformation::Version() << '\t' << PulseBuildInformation::Hash()
         << '\t' << arm << '\t' << condition << '\t' << start << '\t' << support << '\t'
         << stop << '\t' << level << '\t' << step << '\t' << grid.size() << '\t' << Boundary << '\n';
  unsigned now=0;
  for(auto t:grid) {
    for(;now<t;now+=step) if(!worker->AdvanceModelTime()) return 4;
    const auto row=simumonde_fibrosis::observe_workload(*worker);
    for(double value:row) if(!std::isfinite(value) || value<0) return 5;
    if(std::abs((row[0]-epoch)-t/1000.0)>1e-8 || row[1]>1 || row[2]<=0) return 5;
    result << "observation\t" << t;
    for(double value:row) result << '\t' << value;
    result << '\n';
    if(t==start || t==stop) {
      SEExercise event;
      event.GetIntensity().SetValue(t==start ? level : 0.0);
      if(!worker->ProcessAction(event)) return 6;
      result << "command\t" << t << '\t' << (t==start ? "exercise-start" : "exercise-withdrawn") << '\n';
    }
    if(t==support) {
      if(supported) {
        SESupplementalOxygen preset;
        preset.SetDevice(eSupplementalOxygen_Device::NasalCannula);
        if(!worker->ProcessAction(preset)) return 6;
      }
      result << "command\t" << t << '\t' << (supported ? "fixed-virtual-support-accepted" : "no-support-command") << '\n';
    }
  }
  // Withdrawing the exercise never removes the support or resets the subject.
  result << "complete\t" << now << '\t' << Boundary << '\t'
         << (supported ? "support-not-withdrawn" : "no-support") << '\n';
  std::cout << result.str();
  return std::cout ? 0 : 7;
}
}  // namespace simumonde_workload_support
