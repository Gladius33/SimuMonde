// Unitless, cell-free numerical boundary; no biological or patient model.
#include "BioFVM/BioFVM.h"

#include <array>
#include <charconv>
#include <cmath>
#include <cstdint>
#include <cstring>
#include <iomanip>
#include <iostream>
#include <locale>
#include <limits>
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

bool read_state(std::string_view value,double& point) {
    static_assert(sizeof(double)==sizeof(std::uint64_t) && std::numeric_limits<double>::is_iec559,
                  "the mathematical checkpoint requires IEEE-754 binary64");
    if (value.size()!=16) { return false; }
    for (char c : value) {
        if (!((c>='0' && c<='9') || (c>='a' && c<='f'))) { return false; }
    }
    std::uint64_t raw{};
    const auto [end,error]=std::from_chars(value.data(),value.data()+value.size(),raw,16);
    if (end!=value.data()+value.size() || error!=std::errc{}) { return false; }
    std::memcpy(&point,&raw,sizeof(point));
    return std::isfinite(point) && !std::signbit(point) && point<=1.;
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
    if (!line(raw)) { return 2; }
    const std::string_view mode(raw);
    const bool restart=mode=="simumonde-inert-field-ledger-resume-input-v1";
    if (!restart && mode!="simumonde-inert-field-ledger-input-v1") { return 2; }
    std::array<std::int64_t,9> schedule{};
    for (std::size_t row=0; row<schedule.size(); ++row) {
        if (!line(raw)) { return 2; }
        const std::string marker="transfer\t"+std::to_string(row)+"\t";
        const std::string_view record(raw);
        if (record.substr(0,marker.size())!=marker
            || !read_amount(record.substr(marker.size()),schedule[row])
            || (row==0 ? schedule[row]!=0 : schedule[row]<schedule[row-1])) { return 2; }
    }
    std::array<std::array<double,N>,9> field{};
    std::size_t start=0;
    if (restart) {
        if (!line(raw)) { return 2; }
        constexpr std::string_view prefix="boundary\t";
        const std::string_view record(raw);
        if (record.size()!=prefix.size()+1 || record.substr(0,prefix.size())!=prefix
            || record.back()<'1' || record.back()>'7') { return 2; }
        start=static_cast<std::size_t>(record.back()-'0');
        double sum=0.;
        for (std::size_t j=0; j<N; ++j) {
            if (!line(raw)) { return 2; }
            const std::string key="state\t"+std::to_string(j)+"\t";
            const std::string_view row(raw);
            if (row.substr(0,key.size())!=key || !read_state(row.substr(key.size()),field[start][j])) { return 2; }
            sum+=field[start][j];
        }
        if (std::abs(sum-static_cast<double>(schedule[start])/unit)>2e-13) { return 2; }
    }
    if (std::cin.peek()!=std::char_traits<char>::eof()) { return 2; }
    {
        std::ostringstream diagnostics;
        ScopedStream quiet(std::cout,diagnostics.rdbuf());
        BioFVM::Microenvironment grid;
        grid.resize_space(0.,8.,0.,1.,0.,1.,N,1,1);
        if (grid.number_of_voxels()!=N || grid.mesh.dx!=1.) { return 2; }
        grid.set_density(0,"abstract-scalar","unitless",0.25,0.);
        grid.diffusion_decay_solver=BioFVM::diffusion_decay_solver__constant_coefficients_LOD_1D;
        for (int i=0;i<N;++i) { grid.density_vector(i)[0]=field[start][i]; }
        for (std::size_t row=start+1; row<field.size(); ++row) {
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
    std::cout << std::setprecision(17);
    if (restart) {
        std::cout << "simumonde-inert-field-ledger-resume-native-v1\t1.14.2\tunitless-math-only\n"
                  << "boundary\t" << start << '\n';
    } else {
        std::cout << "simumonde-inert-field-ledger-native-v1\t1.14.2\tunitless-math-only\n";
    }
    for (std::size_t row=start;row<field.size();++row) {
        std::cout << "sample\t" << row << '\t' << schedule[row];
        for (double value : field[row]) { std::cout << '\t' << value; }
        std::cout << '\n';
    }
    std::cout << "complete\t" << field.size()-start << "\t8\tend-credit-after-field-step-no-feedback\n";
}
