//! Native performance diagnostics, distinct from numerical or clinical validation.
use crate::{NativeAdapter, SimulationError};

#[derive(Debug)]
pub struct NativePhaseTrace {
    pub provider: &'static str,
    pub version: &'static str,
    pub revision: String,
    pub per_advance_ms: u32,
    pub setup_us: u64,
    pub initialization_us: u64,
    pub control_us: u64,
    pub first_advance_us: u64,
    pub second_advance_us: u64,
    pub clocks_seconds: [f64; 3],
}

pub(crate) fn decode(
    raw: &[u8],
    duration_ms: u32,
    adapter: NativeAdapter,
) -> Result<NativePhaseTrace, SimulationError> {
    use SimulationError::{InvalidProviderOutput as Invalid, UnexpectedProvider};
    let text = std::str::from_utf8(raw).map_err(|_| Invalid)?;
    let line = text.strip_suffix('\n').ok_or(Invalid)?;
    let fields = line
        .strip_suffix('\r')
        .unwrap_or(line)
        .split('\t')
        .collect::<Vec<_>>();
    let [
        schema,
        provider,
        version,
        revision,
        duration,
        setup,
        initialize,
        control,
        first,
        second,
        before,
        middle,
        after,
    ] = fields.as_slice()
    else {
        return Err(Invalid);
    };
    let (wanted_id, wanted_version, _, _) = adapter.identity();
    if *schema != "simumonde-native-phases-v1"
        || *provider != wanted_id
        || *version != wanted_version
        || !adapter.accepts_revision(revision)
    {
        return Err(UnexpectedProvider);
    }
    if duration.parse::<u32>() != Ok(duration_ms) {
        return Err(Invalid);
    }
    let time = |value: &str| {
        value
            .parse::<u64>()
            .ok()
            .filter(|n| *n <= 120_000_000)
            .ok_or(Invalid)
    };
    let t = [
        time(setup)?,
        time(initialize)?,
        time(control)?,
        time(first)?,
        time(second)?,
    ];
    let clock = |value: &str| {
        value
            .parse::<f64>()
            .ok()
            .filter(|x| x.is_finite() && *x >= 0.0)
            .ok_or(Invalid)
    };
    let clocks = [clock(before)?, clock(middle)?, clock(after)?];
    let expected = f64::from(duration_ms) / 1000.0;
    if [t[1], t[3], t[4]].contains(&0)
        || t.iter().sum::<u64>() > 120_000_000
        || !clocks
            .windows(2)
            .all(|p| p[0] < p[1] && ((p[1] - p[0]) - expected).abs() <= 1e-8)
    {
        return Err(Invalid);
    }
    Ok(NativePhaseTrace {
        provider: wanted_id,
        version: wanted_version,
        revision: (*revision).to_string(),
        per_advance_ms: duration_ms,
        setup_us: t[0],
        initialization_us: t[1],
        control_us: t[2],
        first_advance_us: t[3],
        second_advance_us: t[4],
        clocks_seconds: clocks,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_phases_require_exact_provider_and_two_advancing_clocks() {
        let wire = "simumonde-native-phases-v1\tpulse-4.4.0\t4.4.0\t5e29e5b\t1000\t20\t400000\t6\t3000\t4333\t0\t1\t2\n";
        let trace = decode(wire.as_bytes(), 1000, NativeAdapter::Pulse).unwrap();
        assert_eq!(
            (trace.initialization_us, trace.second_advance_us),
            (400000, 4333)
        );
        assert!(decode(wire.as_bytes(), 1000, NativeAdapter::BioGears).is_err());
        assert!(decode(wire.as_bytes(), 1200, NativeAdapter::Pulse).is_err());
        for malformed in [
            wire.replace("\t0\t1\t2\n", "\t0\t1\t3\n"),
            wire.replace("\t400000\t", "\t0\t"),
            wire.replace("\t4333\t", "\t-1\t"),
            wire.replace("\t4333\t", "\t200000000\t"),
            wire.to_owned() + "extra\n",
        ] {
            assert!(decode(malformed.as_bytes(), 1000, NativeAdapter::Pulse).is_err());
        }
    }
}
