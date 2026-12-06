//! Optional, anonymous upstream numerical reference. Never a patient or treatment schema.
pub const REQUEST: &[u8] =
    b"simumonde-osp-transport-reference-request-v1\nstudy\tvendor-anonymous-pair-v1\n";
pub const SCOPE: &str = "anonymous-multicompartment-mathematics-only";
pub const WIRE_SCHEMA: &str = "simumonde-native-osp-case-matrix-v1";
pub const ARCHIVE: &str = "d74aad1b45c5431e8ef3165ce13bd5ea507a93ff0f7e92b995b4444cead3a51b";
pub const LIMIT: usize = 512 * 1024;
const DATES: usize = 241;
const IDS: [u16; 35] = [
    3, 9, 26, 32, 38, 50, 54, 58, 77, 83, 93, 97, 101, 107, 125, 131, 137, 145, 7, 13, 30, 36, 44,
    62, 81, 87, 105, 113, 129, 135, 143, 151, 190, 215, 243,
];
const STATES: usize = 18;
const CASES: [(&str, &str); 2] = [
    (
        "case-01",
        "6a8b8155a5a9e14c54248f9c142050bb1291b2f4a14fd5367ab95189f4415a8d",
    ),
    (
        "case-02",
        "99b622f803fee47a6709edd0032f2ff366dc2b44d4ee1469309401140a5fda90",
    ),
];

#[derive(Debug)]
pub struct TransportProof {
    pub dates_per_case: usize,
    pub states: usize,
    pub observers: usize,
    pub max_mass_residual: f64,
    pub max_observer_residual: f64,
}

pub fn accepts(raw: &[u8]) -> bool {
    raw == REQUEST
}

fn scalar(field: &str) -> Option<f64> {
    (1..=32)
        .contains(&field.len())
        .then(|| field.parse::<f64>().ok())
        .flatten()
        .filter(|value| value.is_finite() && (0.0..=1440.0).contains(value))
}

fn expected_date(index: usize) -> f64 {
    match index {
        2 => 10.,
        0 | 1 => 1440. * index as f64 / 239.,
        _ => 1440. * (index - 1) as f64 / 239.,
    }
}

fn columns() -> String {
    use std::fmt::Write as _;
    let mut line = "columns\tordinal\tnative-date".to_string();
    for (i, id) in IDS.iter().enumerate() {
        let kind = if i < STATES {
            "anonymous-state"
        } else {
            "anonymous-observer"
        };
        write!(line, "\t{kind}-{id}").unwrap();
    }
    line
}

pub fn verify(raw: &[u8]) -> Option<TransportProof> {
    if raw.len() >= LIMIT || !raw.is_ascii() {
        return None;
    }
    let body = std::str::from_utf8(raw).ok()?.strip_suffix('\n')?;
    let mut lines = body.split('\n');
    if lines.next()? != format!("{WIRE_SCHEMA}\tosp-simmodel-native\t{SCOPE}")
        || lines.next()? != format!("archive-sha256\t{ARCHIVE}")
        || lines.next()?
            != "units\tnative-model-time-unspecified\tnative-model-quantity-unspecified"
        || lines.next()? != columns()
    {
        return None;
    }
    let mut reference = Vec::with_capacity(DATES);
    let mut mass_max: f64 = 0.;
    let mut observer_max: f64 = 0.;
    for (case_index, (case, hash)) in CASES.iter().enumerate() {
        if lines.next()? != format!("case\t{case}\t{hash}") {
            return None;
        }
        let mut previous = None;
        for ordinal in 0..DATES {
            let line = lines.next()?;
            let mut cells = line.split('\t');
            if cells.next()? != "sample" || cells.next()? != ordinal.to_string() {
                return None;
            }
            let date = scalar(cells.next()?)?;
            let expected = expected_date(ordinal);
            if (date - expected).abs() > 2e-12
                || previous.is_some_and(|earlier| earlier >= date)
                || (matches!(ordinal, 0 | 2 | 240) && date != expected)
            {
                return None;
            }
            previous = Some(date);
            let mut data = [0.; IDS.len()];
            for quantity in &mut data {
                *quantity = scalar(cells.next()?)?;
            }
            if cells.next().is_some() {
                return None;
            }
            let inventory = data[..STATES].iter().sum::<f64>();
            let mass_wanted = if ordinal <= 2 { 26.5 } else { 36.5 };
            mass_max = mass_max.max((inventory - mass_wanted).abs());
            observer_max = observer_max.max((data[0] * 0.5 - data[STATES]).abs());
            let bits = (date.to_bits(), data.map(f64::to_bits));
            if case_index == 0 {
                reference.push(bits);
            } else if reference[ordinal] != bits {
                return None;
            }
        }
        if lines.next()? != format!("complete-case\t{case}\t{DATES}") {
            return None;
        }
    }
    if lines.next()? != "complete\t2\t241\t35\tno-patient-treatment-or-outcomes-inferred"
        || lines.next().is_some()
        || mass_max > 1e-10
        || observer_max > 1e-10
    {
        return None;
    }
    Some(TransportProof {
        dates_per_case: DATES,
        states: STATES,
        observers: IDS.len() - STATES,
        max_mass_residual: mass_max,
        max_observer_residual: observer_max,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fmt::Write as _;

    fn shaped() -> String {
        let mut out = format!(
            "{WIRE_SCHEMA}\tosp-simmodel-native\t{SCOPE}\narchive-sha256\t{ARCHIVE}\nunits\tnative-model-time-unspecified\tnative-model-quantity-unspecified\n{}\n",
            columns()
        );
        for (case, hash) in CASES {
            writeln!(out, "case\t{case}\t{hash}").unwrap();
            for index in 0..DATES {
                let quantity = if index <= 2 { 26.5 } else { 36.5 };
                write!(out, "sample\t{index}\t{}\t{quantity}", expected_date(index)).unwrap();
                for n in 1..IDS.len() {
                    let i = if n == STATES { quantity / 2. } else { 0. };
                    write!(out, "\t{i}").unwrap();
                }
                out.push('\n');
            }
            writeln!(out, "complete-case\t{case}\t{DATES}").unwrap();
        }
        out.push_str("complete\t2\t241\t35\tno-patient-treatment-or-outcomes-inferred\n");
        out
    }

    #[test]
    fn osp_transport_rust_checks_complete_alias_traces_and_every_physical_identity() {
        let document = shaped();
        assert_eq!(verify(document.as_bytes()).unwrap().dates_per_case, DATES);
        assert!(accepts(REQUEST));
        assert!(!accepts(
            b"simumonde-osp-transport-reference-request-v1\nmodel\tother.xml\n"
        ));
        for changed in [
            document.replacen("\t26.5\t", "\t36.5\t", 1),
            document.replace("\t13.25\t", "\tNaN\t"),
            document.replacen("\t13.25\t", "\t13.5\t", 1),
            document.replace("\t10\t26.5", "\t10.1\t26.5"),
            document.replace("native-model-time-unspecified", "seconds"),
            document.replace("sample\t240\t", "sample\t239\t"),
            document.replace("complete-case\tcase-02", "complete-case\tcase-03"),
            format!("{document}\n"),
        ] {
            assert!(verify(changed.as_bytes()).is_none());
        }
    }
}
