//! Optional fixed numerical component; not a patient simulation provider.
pub const SCHEMA: &str = "simumonde-windkessel-reference-stdin-v1";
pub const MAX_INPUT: usize = 128;
pub const MAX_NATIVE: usize = 65536;
pub const UNIT_DECLARATION: &str = "units\telapsed-ms\tPa\tm3/s\tPa\tPa";
const HEADER: &str = "simumonde-windkessel-native-wire-v1";
const CONDUCTANCE: f64 = 8.100_665_019_133_1e-9;
const MAX_RESIDUAL: f64 = 1e-11;
pub const SAMPLES: usize = 251;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Setting {
    KnownPhase,
    UniformFine,
}

impl Setting {
    pub fn label(self) -> &'static str {
        match self {
            Self::KnownPhase => "known-phase",
            Self::UniformFine => "uniform-fine",
        }
    }

    pub fn call_count(self) -> u32 {
        match self {
            Self::KnownPhase => 5034,
            Self::UniformFine => 1_000_000,
        }
    }
}

pub fn parse(input: &[u8]) -> Option<Setting> {
    if input.len() > MAX_INPUT || !input.is_ascii() {
        return None;
    }
    let body = std::str::from_utf8(input).ok()?.strip_suffix('\n')?;
    let (schema, setting) = body.split_once('\n')?;
    if schema != SCHEMA {
        return None;
    }
    match setting.strip_prefix("setting\t")? {
        "known-phase" => Some(Setting::KnownPhase),
        "uniform-fine" => Some(Setting::UniformFine),
        _ => None,
    }
}

pub fn valid_sha256(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|x| x.is_ascii_digit() || matches!(x, b'a'..=b'f'))
}

#[derive(Clone, Copy, Debug)]
pub struct Sample {
    pub elapsed_ms: u32,
    pub pressure_pa: f64,
    pub flow_m3s: f64,
    pub inlet_pa: f64,
    pub outlet_pa: f64,
}

pub fn verify(raw: &[u8], setting: Setting, expected_sha: &str) -> Option<Vec<Sample>> {
    if raw.len() > MAX_NATIVE || !raw.is_ascii() || !valid_sha256(expected_sha) {
        return None;
    }
    let body = std::str::from_utf8(raw).ok()?.strip_suffix('\n')?;
    let mut lines = body.split('\n');
    if lines.next()?
        != format!(
            "{HEADER}\tPhysiolibrary-3.0.0\t{expected_sha}\tfixed-educational-component-only"
        )
        || lines.next()? != format!("setting\t{}\t{}", setting.label(), setting.call_count())
        || lines.next()? != UNIT_DECLARATION
    {
        return None;
    }
    samples(lines)
}

pub fn verify_direct(raw: &[u8], manifest_sha: &str, artifact_sha: &str) -> Option<Vec<Sample>> {
    if raw.len() > MAX_NATIVE
        || !raw.is_ascii()
        || !valid_sha256(manifest_sha)
        || !valid_sha256(artifact_sha)
    {
        return None;
    }
    let body = std::str::from_utf8(raw).ok()?.strip_suffix('\n')?;
    let mut lines = body.split('\n');
    if lines.next()?
        != format!(
            "simumonde-windkessel-direct-wire-v1\t{manifest_sha}\t{artifact_sha}\tfixed-educational-component-only"
        )
        || lines.next()? != UNIT_DECLARATION
    {
        return None;
    }
    samples(lines)
}

fn samples<'a>(lines: impl Iterator<Item = &'a str>) -> Option<Vec<Sample>> {
    let mut lines = lines;
    let number = |v: &str| {
        if v.len() > 30
            || !v
                .bytes()
                .all(|b| b.is_ascii_digit() || matches!(b, b'.' | b'-' | b'+' | b'e'))
        {
            return None;
        }
        v.parse::<f64>().ok().filter(|x| x.is_finite())
    };
    let mut output = Vec::with_capacity(SAMPLES);
    for i in 0..SAMPLES {
        let mut f = lines.next()?.split('\t');
        let elapsed_ms = u32::try_from(i).ok()? * 20;
        if f.next()? != "sample" || f.next()? != elapsed_ms.to_string() {
            return None;
        }
        let (pressure_pa, flow_m3s, inlet_pa, outlet_pa) = (
            number(f.next()?)?,
            number(f.next()?)?,
            number(f.next()?)?,
            number(f.next()?)?,
        );
        if f.next().is_some()
            || (flow_m3s - CONDUCTANCE * (inlet_pa - outlet_pa)).abs() > MAX_RESIDUAL
        {
            return None;
        }
        output.push(Sample {
            elapsed_ms,
            pressure_pa,
            flow_m3s,
            inlet_pa,
            outlet_pa,
        });
    }
    (lines.next()? == "complete\t251\tno-patient-treatment-or-outcomes" && lines.next().is_none())
        .then_some(output)
}

pub const PRESSURE_BOUND_PA: f64 = 1.0;
pub const FLOW_BOUND_M3S: f64 = 1e-8;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct FixedComparison {
    pub max_pressure_error_pa: f64,
    pub max_flow_error_m3s: f64,
    pub pressure_error_time_ms: u32,
    pub flow_error_time_ms: u32,
    pub accepts_numeric_fixture: bool,
}

pub fn compare(direct: &[Sample], fmi: &[Sample]) -> Option<FixedComparison> {
    if direct.len() != SAMPLES || fmi.len() != SAMPLES {
        return None;
    }
    let mut result = FixedComparison {
        max_pressure_error_pa: 0.,
        max_flow_error_m3s: 0.,
        pressure_error_time_ms: 0,
        flow_error_time_ms: 0,
        accepts_numeric_fixture: false,
    };
    for (i, (a, b)) in direct.iter().zip(fmi).enumerate() {
        let t = u32::try_from(i).ok()? * 20;
        if a.elapsed_ms != t || b.elapsed_ms != t {
            return None;
        }
        let p = (a.pressure_pa - b.pressure_pa).abs();
        let q = (a.flow_m3s - b.flow_m3s).abs();
        if !p.is_finite() || !q.is_finite() {
            return None;
        }
        if p > result.max_pressure_error_pa {
            result.max_pressure_error_pa = p;
            result.pressure_error_time_ms = t;
        }
        if q > result.max_flow_error_m3s {
            result.max_flow_error_m3s = q;
            result.flow_error_time_ms = t;
        }
    }
    result.accepts_numeric_fixture = result.max_pressure_error_pa <= PRESSURE_BOUND_PA
        && result.max_flow_error_m3s <= FLOW_BOUND_M3S;
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fmt::Write as _;
    const REQUEST: &[u8] = b"simumonde-windkessel-reference-stdin-v1\nsetting\tknown-phase\n";
    #[test]
    fn windkessel_reference_checks_all_grid_times_units_and_the_fixed_conductor_relation() {
        let selected = parse(REQUEST).unwrap();
        let h = "a".repeat(64);
        let mut reply = format!(
            "{HEADER}\tPhysiolibrary-3.0.0\t{h}\tfixed-educational-component-only\nsetting\tknown-phase\t5034\n{UNIT_DECLARATION}\n"
        );
        for i in 0..SAMPLES {
            writeln!(&mut reply, "sample\t{}\t1234\t0\t101325\t101325", i * 20).unwrap();
        }
        reply.push_str("complete\t251\tno-patient-treatment-or-outcomes\n");
        assert_eq!(verify(reply.as_bytes(), selected, &h).unwrap().len(), 251);
        for wrong in [
            reply.replace("elapsed-ms\tPa", "elapsed-ms\tmmHg"),
            reply.replace("sample\t60\t", "sample\t61\t"),
            reply.replace("\t0\t101325\t101325", "\t0.1\t101325\t101325"),
            reply.replace("known-phase", "uniform-fine"),
            reply.replace(&h, &"b".repeat(64)),
        ] {
            assert!(verify(wrong.as_bytes(), selected, &h).is_none());
        }
    }

    #[test]
    fn windkessel_comparison_keeps_fixed_numeric_thresholds_even_for_well_formed_traces() {
        let mut baseline = format!(
            "simumonde-windkessel-direct-wire-v1\t{}\t{}\tfixed-educational-component-only\n{UNIT_DECLARATION}\n",
            "a".repeat(64),
            "b".repeat(64)
        );
        for i in 0..SAMPLES {
            writeln!(&mut baseline, "sample\t{}\t1234\t0\t101325\t101325", i * 20).unwrap();
        }
        baseline.push_str("complete\t251\tno-patient-treatment-or-outcomes\n");
        let a = verify_direct(baseline.as_bytes(), &"a".repeat(64), &"b".repeat(64)).unwrap();
        assert!(verify_direct(baseline.as_bytes(), &"a".repeat(64), &"c".repeat(64)).is_none());
        let mut b = a.clone();
        b[80].pressure_pa += 2.;
        let diff = compare(&a, &b).unwrap();
        assert!(!diff.accepts_numeric_fixture);
        assert_eq!(diff.max_pressure_error_pa, 2.);
        assert_eq!(diff.pressure_error_time_ms, 1600);
        b[80].pressure_pa -= 1.5;
        assert!(compare(&a, &b).unwrap().accepts_numeric_fixture);
        b[80].elapsed_ms += 1;
        assert!(compare(&a, &b).is_none());
    }
}
