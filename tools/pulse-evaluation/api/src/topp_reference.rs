//! A bounded, intentionally nonclinical reference contract for the published Topp equations.
//! These are synthetic subsystem states, not profiles, medication amounts or recommendations.

pub const REQUEST_SCHEMA: &str = "simumonde-topp-reference-v1";
pub const AUTHORED_REQUEST_SCHEMA: &str = "simumonde-topp-reference-v2";
pub const SCOPE: &str = "fictional-metabolic-subsystem-only";
pub const CLOCK: &str = "topp-source-model-day";
pub const LIMIT: usize = 1024;
pub const HORIZON: u16 = 365;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct State(pub [f64; 3]);

#[derive(Clone, Debug, PartialEq)]
pub struct Case {
    initial: State,
    sensitivity: f64,
    grid: Vec<u16>,
    frontier: u16,
    production_ratio: f64,
    response_ratio: f64,
}

impl Case {
    pub fn initial(&self) -> State {
        self.initial
    }
    pub fn sensitivity(&self) -> f64 {
        self.sensitivity
    }
    pub fn grid(&self) -> &[u16] {
        &self.grid
    }
    pub fn frontier(&self) -> u16 {
        self.frontier
    }
    pub fn production_ratio(&self) -> f64 {
        self.production_ratio
    }
    pub fn response_ratio(&self) -> f64 {
        self.response_ratio
    }
}

fn bounded(raw: &str, low: f64, high: f64) -> Option<f64> {
    let (a, b) = raw.split_once('.').unwrap_or((raw, ""));
    if !a.is_empty()
        && a.len() <= 4
        && (a.len() == 1 || !a.starts_with('0'))
        && a.bytes().all(|c| c.is_ascii_digit())
        && b.len() <= 6
        && (!raw.contains('.') || !b.is_empty())
        && b.bytes().all(|c| c.is_ascii_digit())
    {
        let v = raw.parse::<f64>().ok()?;
        if (low..=high).contains(&v) {
            return Some(v);
        }
    }
    None
}

fn day(raw: &str) -> Option<u16> {
    if raw.is_empty()
        || raw.len() > 3
        || (raw.len() > 1 && raw.starts_with('0'))
        || !raw.bytes().all(|c| c.is_ascii_digit())
    {
        return None;
    }
    raw.parse::<u16>().ok().filter(|n| *n <= HORIZON)
}

fn one<'a>(row: &'a str, label: &str) -> Option<&'a str> {
    let (k, v) = row.split_once('\t')?;
    if k != label || v.contains('\t') {
        return None;
    }
    Some(v)
}

/// A source model day is not an alias for the generic router's millisecond clock.
pub fn parse(input: &[u8]) -> Option<Case> {
    if input.len() > LIMIT || !input.is_ascii() {
        return None;
    }
    let body = std::str::from_utf8(input).ok()?.strip_suffix('\n')?;
    let mut rows = body.split('\n');
    let authored = match rows.next()? {
        REQUEST_SCHEMA => false,
        AUTHORED_REQUEST_SCHEMA => true,
        _ => return None,
    };
    if one(rows.next()?, "clock")? != CLOCK {
        return None;
    }
    let mut state = rows.next()?.split('\t');
    if state.next()? != "synthetic-initial" {
        return None;
    }
    let initial = State([
        bounded(state.next()?, 1.0, 1000.0)?,
        bounded(state.next()?, 0.0, 100.0)?,
        bounded(state.next()?, 1.0, 1000.0)?,
    ]);
    if state.next().is_some() {
        return None;
    }
    let sensitivity = bounded(one(rows.next()?, "sensitivity-factor")?, 0.1, 1.0)?;
    let frontier = day(one(rows.next()?, "compare-after")?)?;
    let (production_ratio, response_ratio) = if authored {
        (
            bounded(one(rows.next()?, "production-ratio")?, 0.6, 1.2)?,
            bounded(one(rows.next()?, "response-ratio")?, 0.7, 1.8)?,
        )
    } else {
        (0.7, 1.6)
    };
    let mut grid = Vec::new();
    for row in rows {
        let t = day(one(row, "sample-model-day")?)?;
        if grid.len() == 16 || grid.last().is_some_and(|p| t <= *p) {
            return None;
        }
        grid.push(t);
    }
    if grid.len() < 3
        || grid.first() != Some(&0)
        || frontier == 0
        || grid.last().is_none_or(|t| frontier >= *t)
        || grid.binary_search(&frontier).is_err()
    {
        return None;
    }
    Some(Case {
        initial,
        sensitivity,
        grid,
        frontier,
        production_ratio,
        response_ratio,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    pub(crate) const CASE: &str = concat!(
        "simumonde-topp-reference-v1\nclock\ttopp-source-model-day\n",
        "synthetic-initial\t250\t2.8\t37\nsensitivity-factor\t0.45\n",
        "compare-after\t7\nsample-model-day\t0\nsample-model-day\t1\n",
        "sample-model-day\t7\nsample-model-day\t8\nsample-model-day\t30\n",
        "sample-model-day\t100\nsample-model-day\t365\n",
    );

    #[test]
    fn topp_contract_reads_synthetic_state_on_explicit_source_day_grid() {
        let a = parse(CASE.as_bytes()).unwrap();
        assert_eq!(a.initial(), State([250., 2.8, 37.]));
        assert_eq!(a.frontier(), 7);
        assert_eq!(a.grid(), [0, 1, 7, 8, 30, 100, 365]);
        let b = CASE.replace("250\t2.8\t37", "240\t3\t44");
        assert_ne!(parse(b.as_bytes()).unwrap().initial(), a.initial());
    }

    #[test]
    fn topp_contract_rejects_mislabeled_clock_unmodeled_fields_or_invalid_event_boundary() {
        let mutations = [
            CASE.replace(CLOCK, "hours"),
            CASE.replace("sample-model-day", "sample-ms"),
            CASE.replace("synthetic-initial", "patient-profile"),
            CASE.replace("sensitivity-factor", "drug-dose"),
            CASE.replace("0.45", "4.5e-1"),
            CASE.replace("0.45", "0.4500000"),
            CASE.replace("compare-after\t7", "compare-after\t6"),
            CASE.replace("compare-after\t7", "compare-after\t365"),
            CASE.replace("365", "366"),
            CASE.replace("sample-model-day\t8", "sample-model-day\t07"),
            CASE.replace("sample-model-day\t8", "sample-model-day\t7"),
            CASE.replace("\n", "\r\n"),
            format!("{CASE}\n"),
        ];
        for corrupt in mutations {
            assert!(parse(corrupt.as_bytes()).is_none(), "{corrupt:?}");
        }
    }
}

#[cfg(test)]
mod authored_tests {
    use super::*;

    fn authored() -> String {
        super::tests::CASE
            .replace(REQUEST_SCHEMA, AUTHORED_REQUEST_SCHEMA)
            .replace(
                "compare-after\t7\n",
                "compare-after\t7\nproduction-ratio\t0.88\nresponse-ratio\t1.22\n",
            )
    }

    #[test]
    fn topp_authored_v2_controls_both_abstract_ratios_with_old_defaults_unchanged() {
        let v1 = parse(super::tests::CASE.as_bytes()).unwrap();
        let v2 = parse(authored().as_bytes()).unwrap();
        assert_eq!((v1.production_ratio(), v1.response_ratio()), (0.7, 1.6));
        assert_eq!((v2.production_ratio(), v2.response_ratio()), (0.88, 1.22));
        assert_eq!(v2.frontier(), v1.frontier());
        assert_eq!(v2.grid(), v1.grid());
    }

    #[test]
    fn topp_authored_v2_refuses_missing_controls_unknown_controls_and_out_of_contract_values() {
        let contents = authored();
        for bad in [
            contents.replace("production-ratio\t0.88\n", ""),
            contents.replace("response-ratio", "dose"),
            contents.replace("0.88", "0.59"),
            contents.replace("1.22", "1.800001"),
            contents.replace(AUTHORED_REQUEST_SCHEMA, REQUEST_SCHEMA),
            contents.replace(
                "response-ratio\t1.22\n",
                "response-ratio\t1.22\nresponse-ratio\t1\n",
            ),
        ] {
            assert!(parse(bad.as_bytes()).is_none(), "{bad:?}");
        }
    }
}
