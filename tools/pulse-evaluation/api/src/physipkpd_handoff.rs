//! A bounded non-clinical contract for one cell-free numerical handoff.
pub const SCHEMA: &str = "simumonde-physipkpd-biofvm-inert-v1";
pub const ENGINE: &str = "physipkpd-biofvm-inert-1.14.2";
pub const SCOPE: &str = "cell-free-unitless-transport-only";
pub const LIMIT: u64 = 16_384;
const ROWS: usize = 9;
const VOXELS: usize = 8;
const INLET: usize = 2;
const EPS: f64 = 5e-10;
const STEP_COEFF: f64 = 1.0 / 32.0;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Plan {
    initial: u32,
    retention: u32,
    handoff_tick: usize,
}

fn canonical(line: &str, leader: &str, min: u32, max: u32) -> Option<u32> {
    let val = line.strip_prefix(leader)?;
    if val.starts_with('0') || val.len() > 6 || !val.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    val.parse().ok().filter(|n| (min..=max).contains(n))
}

pub fn parse(input: &[u8]) -> Option<Plan> {
    if input.len() > 235 || !input.is_ascii() {
        return None;
    }
    let body = std::str::from_utf8(input).ok()?.strip_suffix('\n')?;
    let mut rows = body.split('\n');
    if rows.next()? != SCHEMA {
        return None;
    }
    let initial = canonical(rows.next()?, "initial\t", 1, 64)?;
    let retention = canonical(rows.next()?, "retention-ppm\t", 250_000, 999_999)?;
    let handoff_tick = canonical(rows.next()?, "handoff-tick\t", 2, 6)? as usize;
    (rows.next().is_none()).then_some(Plan {
        initial,
        retention,
        handoff_tick,
    })
}

impl Plan {
    pub fn fields(self) -> String {
        format!(
            "initial\t{}\nretention-ppm\t{}\nhandoff-tick\t{}\n",
            self.initial, self.retention, self.handoff_tick
        )
    }
}

fn scalar(value: &str) -> Option<f64> {
    if value.len() > 44 || !value.as_bytes().first()?.is_ascii_digit() {
        return None;
    }
    value.parse().ok().filter(|v| (0.0..=64.0).contains(v))
}

#[derive(Clone, Copy, Debug)]
pub struct Verified {
    pub numerical_values: usize,
    pub worst_residual: f64,
}

pub fn verify(plan: Plan, raw: &[u8]) -> Option<Verified> {
    if raw.len() as u64 > LIMIT || !raw.is_ascii() {
        return None;
    }
    let body = std::str::from_utf8(raw).ok()?.strip_suffix('\n')?;
    let mut rows = body.split('\n');
    if rows.next()? != "simumonde-physipkpd-biofvm-native-v1\t1.14.2\t23e121a16d19\tno-events" {
        return None;
    }
    if !plan
        .fields()
        .lines()
        .all(|field| rows.next() == Some(field))
        || rows.next()? != "scope\tone-moving-quarter\tvoxel-2\tinterval-before-move\tunitless"
    {
        return None;
    }
    let retention = f64::from(plan.retention) / 1e6;
    let mut previous_reference = f64::from(plan.initial);
    let mut previous_source = previous_reference;
    let mut previous_field = [0.0; VOXELS];
    let mut transferred = 0.0;
    let mut worst: f64 = 0.0;
    for tick in 0..ROWS {
        let row = rows.next()?;
        let mut items = row.split('\t');
        if items.next()? != "sample" || items.next()? != tick.to_string() {
            return None;
        }
        let mut numbers = [0.0; 4 + VOXELS * 2];
        for v in &mut numbers {
            *v = scalar(items.next()?)?;
        }
        if items.next().is_some() || numbers[4 + VOXELS..].iter().any(|&v| v != 0.0) {
            return None;
        }
        let [reference, before, after, moved, ..] = numbers;
        let field: [f64; VOXELS] = numbers[4..4 + VOXELS].try_into().ok()?;
        let step = if tick == 0 { 1.0 } else { retention };
        worst = worst
            .max((reference - previous_reference * step).abs())
            .max((before - previous_source * step).abs())
            .max((before - after - moved).abs());
        if tick == plan.handoff_tick {
            if moved <= 0.0
                || field[INLET] != moved
                || field
                    .iter()
                    .enumerate()
                    .any(|(i, &v)| i != INLET && v != 0.0)
            {
                return None;
            }
            worst = worst.max((moved - before / 4.0).abs());
            transferred = moved;
        } else {
            if moved != 0.0
                || before != after
                || (tick < plan.handoff_tick && field.iter().any(|&v| v != 0.0))
            {
                return None;
            }
            for i in 0..VOXELS {
                let left = field[i.saturating_sub(1)];
                let right = field[(i + 1).min(VOXELS - 1)];
                let implicit = field[i] + STEP_COEFF * (2.0 * field[i] - left - right);
                worst = worst.max((implicit - previous_field[i]).abs());
            }
        }
        worst = worst.max((field.iter().sum::<f64>() - transferred).abs());
        previous_field = field;
        previous_source = after;
        previous_reference = reference;
    }
    if rows.next()? != "complete\t9\t8\tno-cells-no-clinical-inference"
        || rows.next().is_some()
        || worst > EPS
    {
        return None;
    }
    Some(Verified {
        numerical_values: ROWS * (4 + 2 * VOXELS),
        worst_residual: worst,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_inert_handoff_plan_admits_only_explicit_unitless_inputs_and_one_boundary() {
        let request = format!("{SCHEMA}\ninitial\t8\nretention-ppm\t875000\nhandoff-tick\t4\n");
        let p = parse(request.as_bytes()).unwrap();
        assert_eq!(p.handoff_tick, 4);
        for bad in [
            request.replace("initial", "model"),
            request.replace("\t4\n", "\t04\n"),
            request.replace("875000", "1000000"),
            request.replace("\t4\n", "\t7\n"),
            format!("{request}subject\tfiction\n"),
        ] {
            assert!(parse(bad.as_bytes()).is_none());
        }
    }
}
