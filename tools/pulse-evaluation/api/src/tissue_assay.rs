//! Bounded seed-sensitivity experiments; this is not a patient model or outcome API.
pub const SCHEMA: &str = "simumonde-fictional-tissue-assay-v1";
pub const LIMIT: usize = 128;
pub const WIRE_LIMIT: usize = 16384;
pub const SCOPE: &str = "seed-sensitivity-only-not-treatment";

pub struct Assay {
    pub seeds: [u32; 2],
    pub end_min: u32,
}

fn positive(v: &str, max: u32) -> Option<u32> {
    let n: u32 = v.parse().ok()?;
    (n > 0 && n <= max && n.to_string() == v).then_some(n)
}

pub fn parse(raw: &[u8]) -> Option<Assay> {
    if raw.len() > LIMIT || !raw.is_ascii() {
        return None;
    }
    let body = std::str::from_utf8(raw).ok()?.strip_suffix('\n')?;
    let mut rows = body.split('\n');
    if rows.next()? != SCHEMA {
        return None;
    }
    let left = positive(rows.next()?.strip_prefix("seed-left\t")?, 999_999_999)?;
    let right = positive(rows.next()?.strip_prefix("seed-right\t")?, 999_999_999)?;
    let end = positive(rows.next()?.strip_prefix("horizon-min\t")?, 180)?;
    (left != right && matches!(end, 60 | 120 | 180) && rows.next().is_none()).then_some(Assay {
        seeds: [left, right],
        end_min: end,
    })
}

fn count(value: &str) -> Option<u32> {
    let n: u32 = value.parse().ok()?;
    (n <= 4096 && n.to_string() == value).then_some(n)
}
fn scalar(value: &str) -> Option<f64> {
    (value.len() <= 32)
        .then(|| value.parse::<f64>().ok())
        .flatten()
        .filter(|v| v.is_finite() && (0.0..=1000.).contains(v))
}
fn digest(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

pub fn verify(raw: &[u8], assay: &Assay) -> bool {
    fn check(raw: &[u8], assay: &Assay) -> Option<()> {
        if raw.len() >= WIRE_LIMIT || !raw.is_ascii() {
            return None;
        }
        let text = std::str::from_utf8(raw).ok()?.strip_suffix('\n')?;
        let mut lines = text.split('\n');
        if lines.next()? != format!("simumonde-native-tissue-assay-v1\tPhysiCell\t1.14.2\t{SCOPE}")
            || lines.next()? != format!("horizon-min\t{}", assay.end_min)
            || lines.next()?
                != "columns\tminute\ttotal\tlive\tdead\tnative-scalar-min\tnative-scalar-max\tcell-sha256\tfield-sha256"
        {
            return None;
        }
        let mut pairs = [Vec::new(), Vec::new()];
        for (i, (label, seed)) in ["left", "right"].into_iter().zip(assay.seeds).enumerate() {
            if lines.next()? != format!("case\t{label}\t{seed}") {
                return None;
            }
            for t in (0..=assay.end_min).step_by(60) {
                let row: Vec<_> = lines.next()?.split('\t').collect();
                let ["sample", date, total, live, dead, low, high, cell, field] = row.as_slice()
                else {
                    return None;
                };
                let (total, live, dead) = (count(total)?, count(live)?, count(dead)?);
                if *date != t.to_string()
                    || total == 0
                    || live + dead != total
                    || scalar(low)? > scalar(high)?
                    || !digest(cell)
                    || !digest(field)
                {
                    return None;
                }
                pairs[i].push((i64::from(total), i64::from(dead)));
            }
        }
        for (index, t) in (0..=assay.end_min).step_by(60).enumerate() {
            let (lt, ld) = pairs[0][index];
            let (rt, rd) = pairs[1][index];
            if lines.next()? != format!("contrast\t{t}\t{}\t{}", rt - lt, rd - ld) {
                return None;
            }
        }
        let samples = 1 + assay.end_min / 60;
        (lines.next()?
            == format!("complete\t2\t{samples}\tno-patient-treatment-or-outcomes-inferred")
            && lines.next().is_none())
        .then_some(())
    }
    check(raw, assay).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tissue_assay_native_wire_verifies_authored_seed_order_and_descriptive_contrasts() {
        let request = format!("{SCHEMA}\nseed-left\t17\nseed-right\t29\nhorizon-min\t60\n");
        let p = parse(request.as_bytes()).unwrap();
        let marker = "a".repeat(64);
        let sample = |at, total, dead| {
            format!(
                "sample\t{at}\t{total}\t{}\t{dead}\t0\t30\t{marker}\t{marker}\n",
                total - dead
            )
        };
        let out = format!(
            "simumonde-native-tissue-assay-v1\tPhysiCell\t1.14.2\t{SCOPE}\nhorizon-min\t60\ncolumns\tminute\ttotal\tlive\tdead\tnative-scalar-min\tnative-scalar-max\tcell-sha256\tfield-sha256\ncase\tleft\t17\n{}{}case\tright\t29\n{}{}contrast\t0\t0\t0\ncontrast\t60\t-1\t1\ncomplete\t2\t2\tno-patient-treatment-or-outcomes-inferred\n",
            sample(0, 889, 0),
            sample(60, 895, 3),
            sample(0, 889, 0),
            sample(60, 894, 4)
        );
        assert!(verify(out.as_bytes(), &p));
        for fail in [
            out.replace("case\tright\t29", "case\tright\t17"),
            out.replace("contrast\t60\t-1\t1", "contrast\t60\t1\t-1"),
            out.replace("\t0\t30\t", "\t0\tNaN\t"),
            out.replace(
                "no-patient-treatment-or-outcomes-inferred",
                "clinical-efficacy",
            ),
        ] {
            assert!(!verify(fail.as_bytes(), &p));
        }
        assert!(parse(request.replace("seed-right\t29", "dose\t29").as_bytes()).is_none());
    }
}
