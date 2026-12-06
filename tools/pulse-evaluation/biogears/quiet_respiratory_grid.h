#pragma once

// A quiet native observation worker, not a posture model or a state adapter.
namespace simumonde_biogears_quiet {

inline int run(int argc, char** argv) {
    constexpr unsigned sample_clock_ms = 20;
    constexpr unsigned last_allowed_ms = 120000;
    constexpr int first = 7;
    if (argc < first + 3 || argc > first + 13) return 2;
    const std::string_view sex(argv[2]), posture(argv[6]);
    if ((sex != "male" && sex != "female") || posture != "unspecified") return 2;
    const auto age = input(argv[3], 18, 65);
    const auto height = input(argv[4], 1, 2.5);
    const auto weight = input(argv[5], 30, 200);
    std::vector<unsigned> grid;
    for (int i = first; i < argc; ++i) {
        const std::string_view word(argv[i]);
        unsigned at{};
        const auto result = std::from_chars(word.data(), word.data()+word.size(), at);
        if (result.ec != std::errc{} || result.ptr != word.data()+word.size()
            || (word.size() > 1 && word.front() == '0') || at > last_allowed_ms
            || at % sample_clock_ms || (grid.empty() ? at != 0 : at <= grid.back()))
            return 2;
        grid.push_back(at);
    }

    Logger logger("technical.log");
    logger.LogToConsole(false);
    logger.SetConsoleLogLevel(Logger::eFatal);
    auto engine = CreateBioGearsEngine(&logger);
    if (!engine) return 3;
    SEPatient patient(engine->GetLogger());
    patient.SetName("simumonde-fictional-quiet-grid");
    patient.SetSex(sex == "male" ? SESex::Male : SESex::Female);
    patient.GetAge().SetValue(age, TimeUnit::yr);
    patient.GetHeight().SetValue(height, LengthUnit::m);
    patient.GetWeight().SetValue(weight, MassUnit::kg);
    if (!engine->InitializeEngine(patient)) return 4;
    const double dt = engine->GetTimeStep(TimeUnit::s);
    const double epoch = engine->GetSimulationTime(TimeUnit::s);
    if (!std::isfinite(dt) || dt < .001 || dt > .02 || !std::isfinite(epoch) || epoch < 0.0)
        return 5;
    const auto step = static_cast<unsigned>(std::lround(1000 * dt));
    if (step == 0 || sample_clock_ms % step || std::abs(dt - step / 1000.0) > 1e-12)
        return 5;

    std::ostringstream result;
    result << std::setprecision(17)
           << "simumonde-native-quiet-respiratory-grid-v1\tbiogears-8.2.0\t"
           << biogears::version_string() << '\t' << biogears::rev_hash()
           << "\tposture-unspecified\tnative-derived-ventilation\t" << grid.size() << '\n';
    unsigned now = 0;
    for (const auto at : grid) {
        while (now < at) {
            if (!engine->AdvanceModelTime()) return 6;
            now += step;
        }
        const double time = engine->GetSimulationTime(TimeUnit::s);
        const auto* respiratory = engine->GetRespiratorySystem();
        if (!respiratory || !respiratory->HasRespirationRate() || !respiratory->HasTidalVolume()
            || !std::isfinite(time) || std::abs((time - epoch) - now / 1000.0) > 1e-8)
            return 7;
        const double rate = respiratory->GetRespirationRate(FrequencyUnit::Per_min);
        const double volume = respiratory->GetTidalVolume(VolumeUnit::mL);
        const double derived = rate * (volume / 1000.0);
        if (!std::isfinite(rate) || !std::isfinite(volume) || !std::isfinite(derived)
            || rate < 0.0 || volume < 0.0) return 7;
        result << "observation\t" << now << '\t' << time << '\t'
               << rate << '\t' << volume << '\t' << derived << '\n';
    }
    result << "complete\t" << now << '\n';
    std::cout << result.str();
    return std::cout ? 0 : 9;
}

} // namespace simumonde_biogears_quiet
