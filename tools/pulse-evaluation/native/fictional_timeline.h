#pragma once

// A provider-owned fictional sequence of existing engineering presets.
// No drug/dose, device settings, or disease/therapy inference is accepted.
namespace simumonde_fictional_timeline {
constexpr unsigned Horizon=120000;
constexpr std::string_view Boundary="sample-before-command";
struct Change { unsigned at; std::string_view id; double value; };

bool issue(PhysiologyEngine& engine, const Change& change) {
  if(change.id=="exercise-level") {
    SEExercise event;
    event.GetIntensity().SetValue(change.value);
    return engine.ProcessAction(event);
  }
  if(change.id=="shunt-model-coefficient") {
    SEPulmonaryShuntExacerbation event;
    event.GetSeverity().SetValue(change.value);
    return engine.ProcessAction(event);
  }
  if(change.id=="fixed-virtual-support") {
    SESupplementalOxygen preset;
    preset.SetDevice(eSupplementalOxygen_Device::NasalCannula);
    return engine.ProcessAction(preset);
  }
  return false;
}

int run(int argc,char** argv) {
  constexpr int Arguments=10;
  if(argc<Arguments+6) return 2;
  const std::string_view sex(argv[3]), arm(argv[8]), count_raw(argv[9]);
  const bool active=arm=="commanded";
  if((sex!="male" && sex!="female") || (!active && arm!="reference")) return 2;
  const auto condition=number(argv[7],0.0,0.35);
  if(std::signbit(condition)) return 2;
  unsigned count=0;
  auto parsed=std::from_chars(count_raw.data(),count_raw.data()+count_raw.size(),count);
  if(parsed.ec!=std::errc{} || parsed.ptr!=count_raw.data()+count_raw.size() || count==0 || count>8) return 2;
  const auto first=Arguments+static_cast<int>(3*count);
  if(argc<first+3 || argc>first+16) return 2;
  std::vector<Change> commands;
  bool support_seen=false;
  for(int i=Arguments;i<first;i+=3) {
    const auto at=simumonde_asthma::offset(argv[i],Horizon);
    const std::string_view id(argv[i+1]), argument(argv[i+2]);
    if(at==0 || (!commands.empty() && at<=commands.back().at)) return 2;
    double v=0;
    if(id=="exercise-level" || id=="shunt-model-coefficient") {
      v=number(argv[i+2],0.0,id=="exercise-level" ? 0.3 : 0.35);
      if(std::signbit(v)) return 2;
    } else if(id=="fixed-virtual-support" && argument=="-" && !support_seen) {
      support_seen=true;
    } else return 2;
    commands.push_back(Change{at,id,v});
  }
  std::vector<unsigned> grid;
  for(int i=first;i<argc;++i) {
    const auto at=simumonde_asthma::offset(argv[i],Horizon);
    if(grid.empty() ? at!=0 : at<=grid.back()) return 2;
    grid.push_back(at);
  }
  if(commands.back().at>=grid.back()) return 2;
  for(const auto& change:commands)
    if(!std::binary_search(grid.begin(),grid.end(),change.at)) return 2;
  auto worker=simumonde_fibrosis::open_worker(std::filesystem::canonical(argv[2]),argv,condition);
  const auto dt=worker->GetTimeStep(TimeUnit::s);
  if(!std::isfinite(dt) || dt<0.001 || dt>0.1) return 3;
  const auto step=static_cast<unsigned>(std::lround(1000*dt));
  if(step==0 || 100%step || std::abs(dt-step/1000.0)>1e-12) return 3;
  const auto epoch=worker->GetSimulationTime(TimeUnit::s);
  if(!std::isfinite(epoch) || epoch<0) return 3;
  std::ostringstream result;
  result << std::setprecision(17) << "simumonde-native-fictional-timeline-v1\tpulse-4.4.0\t"
         << PulseBuildInformation::Version() << '\t' << PulseBuildInformation::Hash()
         << '\t' << arm << '\t' << condition << '\t' << step << '\t' << count
         << '\t' << grid.size() << '\t' << Boundary << '\n';
  unsigned now=0;
  std::size_t next=0;
  for(unsigned at:grid) {
    for(;now<at;now+=step) if(!worker->AdvanceModelTime()) return 4;
    const auto row=simumonde_fibrosis::observe_workload(*worker);
    for(double value:row) if(!std::isfinite(value) || value<0) return 5;
    if(std::abs((row[0]-epoch)-at/1000.0)>1e-8 || row[1]>1 || row[2]<=0) return 5;
    result << "observation\t" << at;
    for(double value:row) result << '\t' << value;
    result << '\n';
    if(next<commands.size() && commands[next].at==at) {
      const auto& change=commands[next++];
      if(active && !issue(*worker,change)) return 6;
      result << "command\t" << at << '\t' << change.id << '\t';
      if(change.id=="fixed-virtual-support") result << "-";
      else result << change.value;
      result << '\t' << (active ? "accepted-by-model" : "reference-no-action") << '\n';
    }
  }
  if(next!=commands.size()) return 7;
  result << "complete\t" << now << '\t' << Boundary << '\n';
  std::cout << result.str();
  return std::cout ? 0 : 7;
}
}  // namespace simumonde_fictional_timeline
