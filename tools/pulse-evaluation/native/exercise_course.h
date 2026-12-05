#pragma once
#include <sstream>

// Native Pulse independent training course; no cross-provider state exchange.
namespace simumonde_exercise {
unsigned exercise_offset(std::string_view text) {
    unsigned ms = 0;
    const auto parsed = std::from_chars(text.data(), text.data() + text.size(), ms);
    if (parsed.ec != std::errc{} || parsed.ptr != text.data() + text.size() ||
        ms > 60000 || ms % 100 != 0) throw std::invalid_argument("exercise offset");
    return ms;
}

inline int run(int argc, char** argv) {
    if (argc < 14 || argc > 26) return 2;
    const std::string_view sex(argv[3]);
    if (sex != "male" && sex != "female") return 2;
    const auto age = number(argv[4], 18, 65), height = number(argv[5], 1, 2.5), weight = number(argv[6], 30, 200);
    const auto start = exercise_offset(argv[7]), stop = exercise_offset(argv[8]);
    const auto level = number(argv[9], 0, 0.3);
    if (!start || stop <= start || std::signbit(level)) return 2;
    std::vector<unsigned> grid;
    for (int i = 10; i < argc; ++i) {
        const auto ms = exercise_offset(argv[i]);
        if (grid.empty() ? ms != 0 : ms <= grid.back()) return 2;
        grid.push_back(ms);
    }
    if (grid.back() <= stop || std::find(grid.begin(), grid.end(), start) == grid.end() ||
        std::find(grid.begin(), grid.end(), stop) == grid.end()) return 2;
    const auto root = std::filesystem::canonical(argv[2]);
    const auto manifest = root / "technical-data-manifest.json";
    if (!std::filesystem::is_regular_file(std::filesystem::symlink_status(manifest))) return 2;
    auto e = CreatePulseEngine();
    if (!e) return 3;
    e->GetLogger()->LogToConsole(false);
    SEPatientConfiguration config(e->GetLogger());
    config.SetDataRoot(root.string());
    auto& patient = config.GetPatient();
    patient.SetName("simumonde-fictional-exercise-course");
    patient.SetSex(sex == "male" ? ePatient_Sex::Male : ePatient_Sex::Female);
    patient.GetAge().SetValue(age, TimeUnit::yr);
    patient.GetHeight().SetValue(height, LengthUnit::m);
    patient.GetWeight().SetValue(weight, MassUnit::kg);
    if (!e->InitializeEngine(config)) return 4;
    const double dt = e->GetTimeStep(TimeUnit::s);
    if (!std::isfinite(dt) || dt < 0.001 || dt > 0.1) return 5;
    const auto step = static_cast<unsigned>(std::lround(1000 * dt));
    if (100 % step || std::abs(dt - step / 1000.0) > 1e-12) return 5;
    const double origin = e->GetSimulationTime(TimeUnit::s);
    if (!std::isfinite(origin) || origin < 0) return 5;
    std::ostringstream result;
    result << std::setprecision(17) << "simumonde-native-exercise-course-v1\tpulse-4.4.0\t"
           << PulseBuildInformation::Version() << '\t' << PulseBuildInformation::Hash()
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
        if (!std::isfinite(map) || map <= 0 || obs[1] <= 0 || obs[2] <= 0 ||
            std::abs((obs[0] - origin) - wanted / 1000.0) > 1e-8) return 7;
        result << "observation\t" << current << '\t' << obs[0] << '\t' << obs[1]
               << '\t' << obs[2] << '\t' << map << '\n';
        if (current == start || current == stop) {
            const double command = current == start ? level : 0.0;
            if (level > 0) {
                if (!apply(*e, "exercise", command)) return 8;
            }
            result << "control\t" << current << '\t' << command << '\t'
                   << (level > 0 ? (current == start ? "begun" : "ended") : "reference") << '\n';
        }
    }
    result << "complete\t" << current << "\tboundary-observed-before-control\n";
    std::cout << result.str();
    return std::cout ? 0 : 9;
}

}  // namespace simumonde_exercise
