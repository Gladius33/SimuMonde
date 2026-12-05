//! Fictional mathematics only. This is not a physiological provider.
pub const REQUEST_BYTES: u64 = 512;
pub const RESPONSE_BYTES: u64 = 8192;
pub const SAMPLE_COUNT: usize = 21;
pub const MAX_ABSOLUTE_ERROR: f64 = 2e-7;
pub const PROVIDER_ARCHIVE: &str =
    "d74aad1b45c5431e8ef3165ce13bd5ea507a93ff0f7e92b995b4444cead3a51b";

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Arm {
    pub initial: f64,
    pub coefficient: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pair {
    pub reference: Arm,
    pub alternative: Arm,
}

fn number(raw: &str) -> Option<f64> {
    if raw.is_empty()
        || raw.len() > 40
        || !raw
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'.' | b'-' | b'+' | b'e' | b'E'))
    {
        return None;
    }
    raw.parse::<f64>().ok().filter(|v| v.is_finite())
}

fn row(line: &str, label: &str) -> Option<Arm> {
    let mut fields = line.split('\t');
    if fields.next()? != label {
        return None;
    }
    let initial = number(fields.next()?)?;
    let coefficient = number(fields.next()?)?;
    if fields.next().is_some()
        || !(1.0..=20.0).contains(&initial)
        || !(0.1..=2.0).contains(&coefficient)
    {
        return None;
    }
    Some(Arm {
        initial,
        coefficient,
    })
}

pub fn parse_request(raw: &[u8]) -> Option<Pair> {
    if raw.len() as u64 > REQUEST_BYTES
        || !raw.is_ascii()
        || !raw.ends_with(b"\n")
        || raw.contains(&b'\r')
    {
        return None;
    }
    let mut lines = std::str::from_utf8(raw).ok()?.lines();
    if lines.next()? != "simumonde-inert-reference-v1" {
        return None;
    }
    let reference = row(lines.next()?, "reference")?;
    let alternative = row(lines.next()?, "alternative")?;
    if lines.next().is_some() || reference == alternative {
        return None;
    }
    Some(Pair {
        reference,
        alternative,
    })
}

pub fn canonical(pair: Pair) -> String {
    format!(
        "simumonde-inert-reference-v1\nreference\t{}\t{}\nalternative\t{}\t{}\n",
        pair.reference.initial,
        pair.reference.coefficient,
        pair.alternative.initial,
        pair.alternative.coefficient
    )
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sample {
    pub time_milli: u32,
    pub reference: f64,
    pub alternative: f64,
}

pub fn verify_response(raw: &[u8], pair: Pair) -> Option<Vec<Sample>> {
    if raw.len() as u64 > RESPONSE_BYTES
        || !raw.is_ascii()
        || !raw.ends_with(b"\n")
        || raw.contains(&b'\r')
    {
        return None;
    }
    let mut lines = std::str::from_utf8(raw).ok()?.lines();
    if lines
        .next()?
        .strip_prefix("simumonde-osp-inert-native-v1\t")?
        != PROVIDER_ARCHIVE
        || row(lines.next()?, "reference")? != pair.reference
        || row(lines.next()?, "alternative")? != pair.alternative
    {
        return None;
    }
    let mut samples = Vec::with_capacity(SAMPLE_COUNT);
    for idx in 0..SAMPLE_COUNT {
        let mut fields = lines.next()?.split('\t');
        if fields.next()? != "sample" {
            return None;
        }
        let time_milli = idx as u32 * 200;
        if fields.next()? != time_milli.to_string() {
            return None;
        }
        let reference = number(fields.next()?)?;
        let alternative = number(fields.next()?)?;
        if fields.next().is_some() {
            return None;
        }
        for (observed, arm) in [(reference, pair.reference), (alternative, pair.alternative)] {
            let time = f64::from(time_milli) / 1000.0;
            let expected = arm.initial * (-arm.coefficient * time).exp();
            if observed < 0.0 || (expected - observed).abs() > MAX_ABSOLUTE_ERROR {
                return None;
            }
        }
        samples.push(Sample {
            time_milli,
            reference,
            alternative,
        });
    }
    if lines.next()? != "complete\t21\tsynthetic-mathematical-reference-only"
        || lines.next().is_some()
    {
        return None;
    }
    Some(samples)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fmt::Write as _;

    const BODY: &[u8] = b"simumonde-inert-reference-v1\nreference\t7\t0.25\nalternative\t12\t1.1\n";

    #[test]
    fn inert_reference_contract_refuses_clinical_fields_and_duplicate_arms() {
        let pair = parse_request(BODY).unwrap();
        assert_eq!(parse_request(canonical(pair).as_bytes()), Some(pair));
        let raw = std::str::from_utf8(BODY).unwrap();
        for wrong in [
            raw.replace("12\t1.1", "7.0\t.25"),
            raw.replace("0.25", "NaN"),
            raw.replace("0.25", "0.01"),
            raw.replace("alternative", "treatment"),
            format!("{raw}age\t54\n"),
            raw.replace('\n', "\r\n"),
        ] {
            assert_eq!(parse_request(wrong.as_bytes()), None);
        }
    }

    #[test]
    fn inert_reference_requires_exact_grid_echo_and_independent_native_values() {
        let pair = parse_request(BODY).unwrap();
        let mut text = format!(
            "simumonde-osp-inert-native-v1\t{PROVIDER_ARCHIVE}\nreference\t7\t0.25\nalternative\t12\t1.1\n"
        );
        for i in 0..21 {
            let t = f64::from(i) / 5.0;
            writeln!(
                text,
                "sample\t{}\t{}\t{}",
                i * 200,
                7.0 * (-0.25 * t).exp(),
                12.0 * (-1.1 * t).exp()
            )
            .unwrap();
        }
        text.push_str("complete\t21\tsynthetic-mathematical-reference-only\n");
        assert_eq!(verify_response(text.as_bytes(), pair).unwrap().len(), 21);
        for wrong in [
            text.replace(PROVIDER_ARCHIVE, "unknown"),
            text.replace("reference\t7", "reference\t8"),
            text.replace("sample\t200\t", "sample\t201\t"),
            text.replace("sample\t0\t7\t12", "sample\t0\t7\t10"),
            text.replace("synthetic-mathematical-reference-only", "treatment-model"),
        ] {
            assert!(verify_response(wrong.as_bytes(), pair).is_none());
        }
    }
}
