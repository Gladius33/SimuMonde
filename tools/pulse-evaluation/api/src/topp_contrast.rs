//! Numerical contrasts across independently verified branches, never a clinical ranking.

use crate::{
    topp_numerics::{self, BRANCHES, MAX_REPLY},
    topp_reference::{self, CLOCK, LIMIT, SCOPE},
};
use std::fmt::Write as _;

pub const REQUEST: &str = "simumonde-topp-contrast-request-v1";
pub const RESULT: &str = "simumonde-topp-contrast-result-v1";
pub const MAX_INPUT: usize = LIMIT + MAX_REPLY + 128;

fn size(raw: &str, max: usize) -> Option<usize> {
    if raw.is_empty()
        || raw.len() > 5
        || raw.starts_with('0')
        || !raw.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    raw.parse::<usize>().ok().filter(|n| *n <= max)
}

pub fn compare(raw: &[u8]) -> Option<String> {
    if raw.len() > MAX_INPUT || !raw.is_ascii() {
        return None;
    }
    let raw = std::str::from_utf8(raw).ok()?;
    let (header, bytes) = raw.split_once('\n')?;
    let mut keys = header.split('\t');
    if keys.next()? != REQUEST {
        return None;
    }
    let a = size(keys.next()?, LIMIT)?;
    let b = size(keys.next()?, MAX_REPLY)?;
    if keys.next().is_some() || bytes.len() != a.checked_add(b)? {
        return None;
    }
    let (request, trace) = bytes.as_bytes().split_at(a);
    let case = topp_reference::parse(request)?;
    let [control, production, response] = topp_numerics::verify(trace, &case)?;
    let mut out = format!(
        "{RESULT}\t{SCOPE}\t{CLOCK}\t{}\tverified-native-trace-only\n",
        case.frontier()
    );
    out.push_str("columns\tbranch\tsource-model-day\tdelta-glucose-mg-per-dl\tdelta-insulin-uu-per-ml\tdelta-beta-cell-mass-mg\n");
    for (branch, samples) in [(BRANCHES[1], production), (BRANCHES[2], response)] {
        let mut first = None;
        for (c, a) in control.iter().zip(samples) {
            let delta: [f64; 3] = std::array::from_fn(|i| a.state.0[i] - c.state.0[i]);
            if delta.iter().any(|d| *d != 0.0) && first.is_none() {
                first = Some(c.day);
            }
            writeln!(
                out,
                "delta\t{branch}\t{}\t{:.16e}\t{:.16e}\t{:.16e}",
                c.day, delta[0], delta[1], delta[2]
            )
            .ok()?;
        }
        let verdict = first.map_or_else(|| "none".to_owned(), |d| d.to_string());
        writeln!(out, "first-nonzero-sampled-delta\t{branch}\t{verdict}").ok()?;
    }
    writeln!(out, "complete\t{}", control.len() * 2).ok()?;
    Some(out)
}
