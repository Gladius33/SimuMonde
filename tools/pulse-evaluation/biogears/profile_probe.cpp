// Optional BioGears compatibility probe. Only fictional control/exercise inputs.
#include <biogears/engine/BioGearsPhysiologyEngine.h>
#include <biogears/cdm/patient/SEPatient.h>
#include <biogears/cdm/patient/actions/SEExercise.h>
#include <biogears/cdm/properties/SEScalarLength.h>
#include <biogears/cdm/properties/SEScalarMass.h>
#include <biogears/cdm/properties/SEScalarFrequency.h>
#include <biogears/cdm/system/physiology/SECardiovascularSystem.h>
#include <biogears/cdm/system/physiology/SERespiratorySystem.h>
#include <biogears/cdm/utils/Logger.h>
#include <biogears/version.h>
#include <array>
#include <cmath>
#include <iomanip>
#include <iostream>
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

int main(int argc, char** argv) {
    try {
        if (biogears::version_string() != "8.2.0+1" || biogears::rev_hash() != "4195c28b") return 3;
        if (argc == 2 && std::string_view(argv[1]) == "--probe-info") {
            std::cout << "simumonde-native-probe-v1\tbiogears-8.2.0\t"
                      << biogears::version_string() << '\t' << biogears::rev_hash() << "\trun\n";
            return 0;
        }
        if (argc != 8) return 2;
        const std::string sex(argv[1]), action(argv[5]);
        if (sex != "male" && sex != "female") return 2;
        if (action != "none" && action != "exercise") return 2;
        const auto age=input(argv[2],18,65), height=input(argv[3],1,2.5), weight=input(argv[4],30,200);
        const auto intensity=input(argv[6],0,0.3), seconds=input(argv[7],0.1,10);
        if (action=="none" && intensity!=0) return 2;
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
        if (!e->InitializeEngine(patient)) return 4;
        const auto before=observe(*e);
        if (action=="exercise") {
            SEExercise::SEGeneric g;
            g.Intensity.SetValue(intensity);
            SEExercise event(g);
            if (!e->ProcessAction(event)) return 5;
        }
        if (!e->AdvanceModelTime(seconds,TimeUnit::s)) return 6;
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
