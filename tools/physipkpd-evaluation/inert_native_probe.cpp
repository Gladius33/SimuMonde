// Build separately against exact upstream source. No cells, scheduled
// administrations, models supplied by callers, or clinical quantities.
#include "addons/PhysiPKPD/src/PhysiPKPD_PK.h"
#include "BioFVM/BioFVM.h"

#include <array>
#include <charconv>
#include <cmath>
#include <iomanip>
#include <iostream>
#include <locale>
#include <sstream>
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

constexpr int voxels = 8;
constexpr int inlet = 2;

struct Sample {
    double reference;
    double before;
    double after;
    double moved;
    std::array<double, voxels> field;
    std::array<double, voxels> control;
};

struct Quiet {
    std::ostringstream diagnostics;
    std::streambuf* out = std::cout.rdbuf(diagnostics.rdbuf());
    ~Quiet() { std::cout.rdbuf(out); }
};

bool configure(BioFVM::Microenvironment& grid) {
    grid.resize_space(0., voxels, 0., 1., 0., 1., voxels, 1, 1);
    if (grid.number_of_voxels() != voxels || grid.mesh.dx != 1.) { return false; }
    grid.set_density(0, "abstract-scalar", "unitless", 0.25, 0.);
    grid.diffusion_decay_solver = BioFVM::diffusion_decay_solver__constant_coefficients_LOD_1D;
    for (int i = 0; i < voxels; ++i) { grid.density_vector(i)[0] = 0.; }
    return true;
}

int transfer(int initial, int retention, int handoff_tick) {
    Analytic1C_PK_Solver reference;
    Analytic1C_PK_Solver source;
    setup(reference, initial, retention);
    setup(source, initial, retention);
    std::array<Sample, steps + 1> trace{};
    {
        Quiet quiet;
        BioFVM::Microenvironment field;
        BioFVM::Microenvironment control;
        if (!configure(field) || !configure(control)) { return 2; }
        for (int tick = 0; tick <= steps; ++tick) {
            if (tick > 0) {
                if (!step(reference, tick) || !step(source, tick)) { return 2; }
                field.simulate_diffusion_decay(elapsed);
                control.simulate_diffusion_decay(elapsed);
            }
            Sample& row = trace[tick];
            row.reference = reference.get_circulation_concentration();
            row.before = source.get_circulation_concentration();
            // The interval ending at this tick is already committed. The
            // quarter move cannot diffuse until the interval after the tick.
            if (tick == handoff_tick) {
                row.moved = row.before * 0.25;
                source.circulation_concentration -= row.moved;
                field.density_vector(inlet)[0] += row.moved;
            }
            row.after = source.get_circulation_concentration();
            for (int i = 0; i < voxels; ++i) {
                row.field[i] = field.density_vector(i)[0];
                row.control[i] = control.density_vector(i)[0];
                if (!std::isfinite(row.field[i]) || row.field[i] < 0.
                        || row.control[i] != 0.) { return 2; }
            }
        }
        if (quiet.diagnostics.str().find("Error:") != std::string::npos) { return 2; }
    }
    std::cout << "simumonde-physipkpd-biofvm-native-v1\t1.14.2\t23e121a16d19\tno-events\n"
              << "initial\t" << initial << "\nretention-ppm\t" << retention
              << "\nhandoff-tick\t" << handoff_tick << "\n"
              << "scope\tone-moving-quarter\tvoxel-2\tinterval-before-move\tunitless\n"
              << std::setprecision(17);
    for (int tick = 0; tick <= steps; ++tick) {
        const auto& row = trace[tick];
        std::cout << "sample\t" << tick << '\t' << row.reference << '\t' << row.before
                  << '\t' << row.after << '\t' << row.moved;
        for (double v : row.field) { std::cout << '\t' << v; }
        for (double v : row.control) { std::cout << '\t' << v; }
        std::cout << '\n';
    }
    std::cout << "complete\t9\t8\tno-cells-no-clinical-inference\n";
    return 0;
}
}  // namespace

int main() {
    std::cout.imbue(std::locale::classic());
    char raw[72]{};
    if (!line(raw)) { return 2; }
    const std::string_view schema(raw);
    const bool paired = schema == "simumonde-physipkpd-biofvm-inert-v1";
    if (!paired && schema != "simumonde-physipkpd-inert-v1") { return 2; }
    if (!line(raw)) { return 2; }
    const int initial = integer(raw, "initial\t", 1, 64);
    if (!initial || !line(raw)) { return 2; }
    const int retention = integer(raw, "retention-ppm\t", 250000, 999999);
    if (!retention) { return 2; }
    if (paired) {
        if (!line(raw)) { return 2; }
        const int boundary = integer(raw, "handoff-tick\t", 2, 6);
        if (!boundary || std::cin.peek() != std::char_traits<char>::eof()) { return 2; }
        return transfer(initial, retention, boundary);
    }
    if (std::cin.peek() != std::char_traits<char>::eof()) { return 2; }
    return decay(initial, retention);
}
