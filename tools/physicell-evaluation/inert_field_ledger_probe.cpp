// Unitless, cell-free numerical boundary; no biological or patient model.
#include "BioFVM/BioFVM.h"

#include <array>
#include <charconv>
#include <cmath>
#include <cstdint>
#include <iomanip>
#include <iostream>
#include <locale>
#include <sstream>
#include <string>
#include <string_view>

namespace {
constexpr int N=8;
constexpr std::int64_t unit=1'000'000'000'000LL;
constexpr double dt=0.125;

bool line(char (&raw)[72]) {
    return static_cast<bool>(std::cin.getline(raw, sizeof(raw))) && !std::cin.eof()
        && static_cast<std::streamsize>(std::char_traits<char>::length(raw) + 1) == std::cin.gcount();
}

bool read_amount(std::string_view value,std::int64_t& amount) {
    if (value.empty() || value.size()>13 || (value.size()>1 && value.front()=='0')) { return false; }
    const auto [end,error]=std::from_chars(value.data(),value.data()+value.size(),amount);
    return error==std::errc{} && end==value.data()+value.size()
        && value.front()>='0' && value.front()<='9' && amount>=0 && amount<=unit;
}

struct ScopedStream {
    ScopedStream(std::ostream& out,std::streambuf* into):out(out),saved(out.rdbuf(into)) {}
    ~ScopedStream() { out.rdbuf(saved); }
    std::ostream& out;
    std::streambuf* saved;
};
}

int main() {
    std::cout.imbue(std::locale::classic());
    char raw[72]{};
    if (!line(raw) || std::string_view(raw)!="simumonde-inert-field-ledger-input-v1") { return 2; }
    std::array<std::int64_t,9> schedule{};
    for (std::size_t row=0; row<schedule.size(); ++row) {
        if (!line(raw)) { return 2; }
        const std::string marker="transfer\t"+std::to_string(row)+"\t";
        const std::string_view record(raw);
        if (record.substr(0,marker.size())!=marker
            || !read_amount(record.substr(marker.size()),schedule[row])
            || (row==0 ? schedule[row]!=0 : schedule[row]<schedule[row-1])) { return 2; }
    }
    if (std::cin.peek()!=std::char_traits<char>::eof()) { return 2; }
    std::array<std::array<double,N>,9> field{};
    {
        std::ostringstream diagnostics;
        ScopedStream quiet(std::cout,diagnostics.rdbuf());
        BioFVM::Microenvironment grid;
        grid.resize_space(0.,8.,0.,1.,0.,1.,N,1,1);
        if (grid.number_of_voxels()!=N || grid.mesh.dx!=1.) { return 2; }
        grid.set_density(0,"abstract-scalar","unitless",0.25,0.);
        grid.diffusion_decay_solver=BioFVM::diffusion_decay_solver__constant_coefficients_LOD_1D;
        for (int i=0;i<N;++i) { grid.density_vector(i)[0]=0.; }
        for (std::size_t row=1; row<field.size(); ++row) {
            // Existing stock diffuses during the interval; newly transferred stock is
            // credited at its END boundary, never propagated before it is received.
            grid.simulate_diffusion_decay(dt);
            grid.density_vector(0)[0]+=static_cast<double>(schedule[row]-schedule[row-1])/unit;
            for (int i=0;i<N;++i) {
                const double amount=grid.density_vector(i)[0];
                if (!std::isfinite(amount) || amount<0. || amount>1.) { return 2; }
                field[row][i]=amount;
            }
        }
        if (diagnostics.str().find("Error:")!=std::string::npos) { return 2; }
    }
    std::cout << "simumonde-inert-field-ledger-native-v1\t1.14.2\tunitless-math-only\n"
              << std::setprecision(17);
    for (std::size_t row=0;row<field.size();++row) {
        std::cout << "sample\t" << row << '\t' << schedule[row];
        for (double value : field[row]) { std::cout << '\t' << value; }
        std::cout << '\n';
    }
    std::cout << "complete\t9\t8\tend-credit-after-field-step-no-feedback\n";
}
