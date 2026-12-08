//! Operator window over a fixed nonclinical virtual comparison.
pub const SCHEMA: &str = "simumonde-gim-factorial-window-request-v1";
pub const MAX_DOCUMENT: usize = 180;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Window {
    start: u16,
    end: u16,
}

impl Window {
    pub fn parse(raw: &[u8]) -> Option<Self> {
        if raw.len() > MAX_DOCUMENT {
            return None;
        }
        let mut lines = std::str::from_utf8(raw)
            .ok()?
            .strip_suffix('\n')?
            .split('\n');
        if lines.next()? != SCHEMA
            || lines.next()? != "profiles\tHealthy\tT1DM"
            || lines.next()? != "arms\tcontrol\tsource-event"
        {
            return None;
        }
        let mut selected = lines.next()?.split('\t');
        if selected.next()? != "window-minute" {
            return None;
        }
        let start = minute(selected.next()?)?;
        let end = minute(selected.next()?)?;
        (start < end && selected.next().is_none() && lines.next().is_none())
            .then_some(Self { start, end })
    }

    pub fn start(self) -> u16 {
        self.start
    }

    pub fn end(self) -> u16 {
        self.end
    }

    pub fn samples(self) -> u16 {
        self.end - self.start + 1
    }
}

fn minute(raw: &str) -> Option<u16> {
    if raw.is_empty()
        || raw.len() > 3
        || !raw.bytes().all(|b| b.is_ascii_digit())
        || (raw.len() > 1 && raw.starts_with('0'))
    {
        return None;
    }
    let val = raw.parse::<u16>().ok()?;
    (val <= 300).then_some(val)
}

#[cfg(test)]
mod tests {
    use super::*;
    pub(super) fn document(window: &str) -> String {
        format!(
            "{SCHEMA}\nprofiles\tHealthy\tT1DM\narms\tcontrol\tsource-event\nwindow-minute\t{window}\n"
        )
    }

    #[test]
    fn factorial_window_request_accepts_only_the_named_arms_and_canonical_minutes() {
        let w = Window::parse(document("12\t180").as_bytes()).unwrap();
        assert_eq!((w.start(), w.end(), w.samples()), (12, 180, 169));
        for row in [
            "180\t12", "12\t12", "0\t301", "01\t2", "1\t+2", "1\t2\tx", "1\t2\n",
        ] {
            assert!(Window::parse(document(row).as_bytes()).is_none());
        }
        let good = document("0\t300");
        for bad in [
            good.replace("T1DM", "arbitrary"),
            good.replace("source-event", "treatment"),
            good.replace('\n', "\r\n"),
            format!("{good}path\t/etc/example\n"),
        ] {
            assert!(Window::parse(bad.as_bytes()).is_none());
        }
    }
}

pub const NUMERIC_SCOPE: &str = "fixed-source-virtual-profile-event-numeric-contrast-only";
pub const MAX_RECEIPT: u64 = 4096;
const HEADER: &str = "simumonde-gim-factorial-window-proof-v1\tminute\tumol/L\tumol*minute/L";
const COMPLETE: &str = "complete\tnative-exact-fresh-repeat\tno-clinical-inference";

impl Window {
    /// Check the worker result's shape and arithmetic, not the model's scientific validity.
    pub fn validates(self, raw: &[u8]) -> bool {
        self.checked_endpoints(raw).is_some()
    }

    fn checked_endpoints(self, raw: &[u8]) -> Option<()> {
        if raw.len() as u64 > MAX_RECEIPT {
            return None;
        }
        let mut lines = std::str::from_utf8(raw)
            .ok()?
            .strip_suffix('\n')?
            .split('\n');
        if lines.next()? != HEADER
            || lines.next()?
                != format!(
                    "window-minute\t{}\t{}\t{}",
                    self.start,
                    self.end,
                    self.samples()
                )
        {
            return None;
        }
        let mut ends = [[0.0; 3]; 3];
        for (i, label) in ["Healthy", "T1DM", "difference-of-differences"]
            .into_iter()
            .enumerate()
        {
            for (j, observer) in ["glucose", "insulin", "glucagon"].into_iter().enumerate() {
                let mut row = lines.next()?.split('\t');
                if row.next()? != label || row.next()? != observer {
                    return None;
                }
                let imin = minute(row.next()?)?;
                let lo = scalar(row.next()?)?;
                let imax = minute(row.next()?)?;
                let hi = scalar(row.next()?)?;
                let last = scalar(row.next()?)?;
                let above = scalar(row.next()?)?;
                let below = scalar(row.next()?)?;
                let net = scalar(row.next()?)?;
                if !(self.start..=self.end).contains(&imin)
                    || !(self.start..=self.end).contains(&imax)
                    || !(lo..=hi).contains(&last)
                    || (lo == hi && (imin != self.start || imax != self.start))
                    || (lo != hi && imin == imax)
                    || above < 0.0
                    || below < 0.0
                    || above - below != net
                    || row.next().is_some()
                {
                    return None;
                }
                ends[i][j] = last;
            }
        }
        if (0..3).any(|i| ends[1][i] - ends[0][i] != ends[2][i])
            || lines.next()? != COMPLETE
            || lines.next().is_some()
        {
            return None;
        }
        Some(())
    }
}

fn scalar(raw: &str) -> Option<f64> {
    if raw.len() > 32
        || !raw
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'.' | b'-' | b'+' | b'e'))
    {
        return None;
    }
    let val = raw.parse::<f64>().ok()?;
    val.is_finite().then_some(val)
}

#[cfg(test)]
mod results {
    use super::*;
    use std::fmt::Write as _;

    #[test]
    fn factorial_window_numeric_receipt_refuses_bad_shape_bounds_or_arithmetic() {
        let w = Window::parse(tests::document("30\t180").as_bytes()).unwrap();
        let mut valid = format!("{HEADER}\nwindow-minute\t30\t180\t151\n");
        for (p, n) in [
            ("Healthy", 1),
            ("T1DM", 3),
            ("difference-of-differences", 2),
        ] {
            for obs in ["glucose", "insulin", "glucagon"] {
                writeln!(
                    valid,
                    "{p}\t{obs}\t30\t{n}\t30\t{n}\t{n}\t{}\t0\t{}",
                    n * 150,
                    n * 150
                )
                .unwrap();
            }
        }
        writeln!(valid, "{COMPLETE}").unwrap();
        assert!(w.validates(valid.as_bytes()));
        for bad in [
            valid.replace("151", "152"),
            valid.replace("umol/L", "mmol/L"),
            valid.replacen(
                "\t30\t1\t30\t1\t1\t150\t0\t150",
                "\t29\t1\t30\t1\t1\t150\t0\t150",
                1,
            ),
            valid.replacen("\t150\t0\t150", "\t150\t0\t151", 1),
            valid.replacen(
                "T1DM\tglucose\t30\t3\t30\t3\t3",
                "T1DM\tglucose\t30\t4\t30\t4\t4",
                1,
            ),
            valid.replace("\t150\t0\t150", "\t1e999\t0\t1e999"),
            valid.replace("T1DM\tinsulin", "T1DM\tglucose"),
            format!("{valid}extra\n"),
        ] {
            assert!(!w.validates(bad.as_bytes()), "{bad}");
        }
    }
}
