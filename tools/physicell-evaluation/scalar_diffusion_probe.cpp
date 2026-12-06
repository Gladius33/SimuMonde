// Reference to pinned BioFVM: no user file, cells, state, source, decay, or physical units.
#include "BioFVM/BioFVM.h"

#include <array>
#include <cmath>
#include <iomanip>
#include <iostream>
#include <locale>
#include <sstream>
#include <string>
#include <string_view>

namespace {
constexpr int N = 8;
constexpr double dt = 0.125;
constexpr std::array<int, 4> snapshots = {0, 1, 4, 8};
constexpr double pi = 3.14159265358979323846264338327950288;

bool line(char (&raw)[72]) {
    return static_cast<bool>(std::cin.getline(raw, sizeof(raw))) && !std::cin.eof()
        && static_cast<std::streamsize>(std::char_traits<char>::length(raw) + 1) == std::cin.gcount();
}

struct ScopedStream {
    ScopedStream(std::ostream& out, std::streambuf* into) : out(out), saved(out.rdbuf(into)) {}
    ~ScopedStream() { out.rdbuf(saved); }
    std::ostream& out;
    std::streambuf* saved;
};
}


namespace {
const std::string_view convergence_request = "simumonde-biofvm-scalar-refinement-v1";

int coefficient(const std::string_view input) {
    return input == "coefficient-milli\t125" ? 125 :
           input == "coefficient-milli\t250" ? 250 :
           input == "coefficient-milli\t500" ? 500 : 0;
}

struct Refined {
    const char* family;
    int cells;
    int steps;
};

constexpr std::array<Refined, 6> grid_cases = {{
    {"joint", 8, 64}, {"joint", 16, 256}, {"joint", 32, 1024},
    {"time-only", 16, 16}, {"time-only", 16, 32}, {"time-only", 16, 64},
}};

int run_refinement() {
    char raw[72]{};
    if (!line(raw)) { return 2; }
    const int ratio = coefficient(raw);
    if (ratio == 0 || std::cin.peek() != std::char_traits<char>::eof()) { return 2; }
    std::array<std::array<double, 32>, grid_cases.size()> trace{};
    {
        std::ostringstream diagnostics;
        ScopedStream quiet(std::cout, diagnostics.rdbuf());
        for (std::size_t row=0; row<grid_cases.size(); ++row) {
            const Refined mesh = grid_cases[row];
            BioFVM::Microenvironment grid;
            grid.resize_space(0., 1., 0., 1., 0., 1., mesh.cells, 1, 1);
            if (grid.number_of_voxels() != static_cast<unsigned>(mesh.cells)
                    || grid.mesh.dx != 1. / mesh.cells) { return 2; }
            grid.set_density(0, "abstract-scalar", "unitless", ratio / 1000., 0.);
            grid.diffusion_decay_solver = BioFVM::diffusion_decay_solver__constant_coefficients_LOD_1D;
            for (int i=0; i<mesh.cells; ++i) {
                grid.density_vector(i)[0] = 1. + 0.25 * std::cos(pi * (i + 0.5)/mesh.cells);
            }
            const double step = 1. / mesh.steps;
            for (int i=0; i<mesh.steps; ++i) { grid.simulate_diffusion_decay(step); }
            for (int i=0; i<mesh.cells; ++i) {
                const double amount = grid.density_vector(i)[0];
                if (!std::isfinite(amount) || amount <= 0.) { return 2; }
                trace[row][i] = amount;
            }
        }
        if (diagnostics.str().find("Error:") != std::string::npos) { return 2; }
    }
    std::cout << "simumonde-biofvm-scalar-refinement-native-v1\t1.14.2\tcell-free-mathematical-reference-only\n"
              << "coefficient-milli\t" << ratio << '\n' << std::setprecision(17);
    for (std::size_t row=0; row<grid_cases.size(); ++row) {
        const auto mesh = grid_cases[row];
        std::cout << "row\t" << mesh.family << '\t' << mesh.cells << '\t' << mesh.steps;
        for (int i=0; i<mesh.cells; ++i) { std::cout << '\t' << trace[row][i]; }
        std::cout << '\n';
    }
    std::cout << "complete\t6\t104\tno-biological-model\n";
    return 0;
}
}

int main() {
    std::cout.imbue(std::locale::classic());
    char raw[72]{};
    if (!line(raw)) { return 2; }
    if (std::string_view(raw) == convergence_request) { return run_refinement(); }
    if (std::string_view(raw) != "simumonde-biofvm-scalar-diffusion-v1") { return 2; }
    if (!line(raw)) {
        return 2;
    }
    const std::string mode_line(raw);
    const int mode = mode_line == "mode\t1" ? 1 : mode_line == "mode\t2" ? 2 : 0;
    if (mode == 0 || !line(raw)) {
        return 2;
    }
    const std::string ratio_line(raw);
    const int ratio = coefficient(ratio_line);
    if (ratio == 0 || std::cin.peek() != std::char_traits<char>::eof()) {
        return 2;
    }
    std::array<std::array<double, N>, snapshots.size()> trace{};
    {
        std::ostringstream diagnostics;
        ScopedStream quiet(std::cout, diagnostics.rdbuf());
        BioFVM::Microenvironment grid;
        grid.resize_space(0., 8., 0., 1., 0., 1., N, 1, 1);
        if (grid.number_of_voxels() != N || grid.mesh.dx != 1.) {
            return 2;
        }
        grid.set_density(0, "abstract-scalar", "unitless", ratio / 1000., 0.);
        grid.diffusion_decay_solver = BioFVM::diffusion_decay_solver__constant_coefficients_LOD_1D;
        for (int i = 0; i < N; ++i) {
            grid.density_vector(i)[0] = 1. + 0.25 * std::cos(pi * mode * (i + 0.5) / N);
        }
        int elapsed=0;
        for (std::size_t row=0; row<snapshots.size(); ++row) {
            while (elapsed < snapshots[row]) {
                grid.simulate_diffusion_decay(dt);
                ++elapsed;
            }
            for (int i=0;i<N;++i) {
                const double amount=grid.density_vector(i)[0];
                if (!std::isfinite(amount) || amount<=0.) {
                    return 2;
                }
                trace[row][i]=amount;
            }
        }
        if (diagnostics.str().find("Error:")!=std::string::npos) {
            return 2;
        }
    }
    std::cout << "simumonde-biofvm-scalar-native-v1\t1.14.2\tcell-free-mathematical-reference-only\n"
              << mode_line << '\n' << ratio_line << '\n' << std::setprecision(17);
    for (std::size_t row=0; row<snapshots.size(); ++row) {
        std::cout << "row\t" << snapshots[row];
        for (const auto value : trace[row]) {
            std::cout << '\t' << value;
        }
        std::cout << '\n';
    }
    std::cout << "complete\t4\t8\tnot-a-biological-model\n";
}
