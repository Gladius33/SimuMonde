// Build separately against exact upstream source. No cells, scheduled
// administrations, models supplied by callers, or clinical quantities.
#include "addons/PhysiPKPD/src/PhysiPKPD_PK.h"

#include <array>
#include <charconv>
#include <cmath>
#include <iomanip>
#include <iostream>
#include <locale>
#include <string_view>

namespace {
constexpr int steps = 8;
constexpr double elapsed = 0.125;

bool line(char (&raw)[72]) {
    return static_cast<bool>(std::cin.getline(raw, sizeof(raw))) && !std::cin.eof()
        && static_cast<std::streamsize>(std::char_traits<char>::length(raw) + 1) == std::cin.gcount();
}

int integer(std::string_view input, std::string_view leader, int lo, int hi) {
    if (!input.starts_with(leader)) { return 0; }
    input.remove_prefix(leader.size());
    if (input.empty() || input.front() < '1' || input.front() > '9') { return 0; }
    int value = 0;
    const auto [end, error] = std::from_chars(input.data(), input.data() + input.size(), value);
    return error == std::errc{} && end == input.data() + input.size() && lo <= value && value <= hi
        ? value : 0;
}

void setup(Analytic1C_PK_Solver& source, int initial, int retention) {
    source.circulation_concentration = initial;
    source.M = retention / 1'000'000.0;
    // Do not call the upstream dosing, cell, or document APIs.
    source.max_doses = 0;
}

bool step(Analytic1C_PK_Solver& source, int tick) {
    if (source.max_doses != 0 || source.dose_count != 0
            || !source.dose_times.empty() || !source.dose_amounts.empty()) { return false; }
    source.advance(nullptr, tick * elapsed);
    const double observed = source.get_circulation_concentration();
    return source.dose_count == 0 && std::isfinite(observed) && observed >= 0.0;
}

int decay(int initial, int retention) {
    Analytic1C_PK_Solver source;
    setup(source, initial, retention);
    std::array<double, steps + 1> trace{};
    trace[0] = source.get_circulation_concentration();
    for (int tick = 1; tick <= steps; ++tick) {
        if (!step(source, tick)) { return 2; }
        trace[tick] = source.get_circulation_concentration();
    }
    std::cout << "simumonde-physipkpd-inert-native-v1\t1.14.2\t23e121a16d19\tno-events\n"
              << "initial\t" << initial << "\nretention-ppm\t" << retention << '\n'
              << std::setprecision(17);
    for (int tick = 0; tick <= steps; ++tick) {
        std::cout << "sample\t" << tick << '\t' << trace[tick] << '\n';
    }
    std::cout << "complete\t9\tunitless-math-only\n";
    return 0;
}
}  // namespace

int main() {
    std::cout.imbue(std::locale::classic());
    char raw[72]{};
    if (!line(raw) || std::string_view(raw) != "simumonde-physipkpd-inert-v1") { return 2; }
    if (!line(raw)) { return 2; }
    const int initial = integer(raw, "initial\t", 1, 64);
    if (!initial || !line(raw)) { return 2; }
    const int retention = integer(raw, "retention-ppm\t", 250000, 999999);
    if (!retention || std::cin.peek() != std::char_traits<char>::eof()) { return 2; }
    return decay(initial, retention);
}
