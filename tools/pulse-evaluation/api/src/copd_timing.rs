//! Isolate one difference in a fictional native experiment: the authored
//! instant at which a symbolic support selection is withdrawn.
use crate::{
    copd_course::time_ms,
    copd_support::{Plan, WINDOW_SCHEMA},
    scenario::ScenarioError,
};

pub const SCHEMA: &str = "simumonde-fictional-copd-timing-pair-v1";
pub const MAX_DOCUMENT: usize = 2048;

pub struct TimingPair {
    plans: [Plan; 2],
    boundaries_ms: [u32; 2],
    samples: usize,
}

impl TimingPair {
    /// Compile one profile, one perturbation, and one shared time grid.
    /// Both boundaries must be observed and the grid must extend beyond both.
    pub fn parse(bytes: &[u8]) -> Result<Self, ScenarioError> {
        use ScenarioError::{BadEncoding, BadSchema, BadValue, TooLarge};
        if bytes.len() > MAX_DOCUMENT {
            return Err(TooLarge);
        }
        let source = std::str::from_utf8(bytes)
            .ok()
            .filter(|s| {
                s.is_ascii()
                    && !s
                        .bytes()
                        .any(|b| b.is_ascii_control() && !matches!(b, b'\t' | b'\n'))
            })
            .ok_or(BadEncoding)?;
        if !source.ends_with('\n') {
            return Err(BadSchema);
        }
        let mut lines = source.splitn(6, '\n');
        if lines.next() != Some(SCHEMA) {
            return Err(BadSchema);
        }
        let profile = lines.next().ok_or(BadSchema)?;
        let initial = lines.next().ok_or(BadSchema)?;
        let event = lines.next().ok_or(BadSchema)?;
        let interval = lines.next().ok_or(BadSchema)?;
        let tail = lines.next().ok_or(BadSchema)?;
        let fields: Vec<_> = interval.split('\t').collect();
        let ["withdrawal-pair", start, first, second] = fields.as_slice() else {
            return Err(BadSchema);
        };
        let early = time_ms(first).ok_or(BadValue)?;
        let late = time_ms(second).ok_or(BadValue)?;
        if early >= late {
            return Err(BadValue);
        }
        let make = |off| {
            Plan::parse(
                format!(
                    "{WINDOW_SCHEMA}\n{profile}\n{initial}\n{event}\nsupport-window\t{start}\t{off}\n{tail}"
                )
                .as_bytes(),
            )
        };
        let plans = [make(early)?, make(late)?];
        let samples = tail.lines().count();
        Ok(Self {
            plans,
            boundaries_ms: [early, late],
            samples,
        })
    }

    pub const fn plans(&self) -> &[Plan; 2] {
        &self.plans
    }

    pub const fn boundaries_ms(&self) -> [u32; 2] {
        self.boundaries_ms
    }

    pub const fn sample_count(&self) -> usize {
        self.samples
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    pub(super) const EXAMPLE: &str = "simumonde-fictional-copd-timing-pair-v1\nprofile\tfemale\t43\t1.68\t65\ninitial-shape\t0.1\t0.08\t0.06\nexacerbation\t1000\t0.35\t0.22\t0.18\nwithdrawal-pair\t2000\t4000\t6000\nsample\t0\nsample\t1000\nsample\t2000\nsample\t4000\nsample\t6000\nsample\t10000\n";

    #[test]
    fn fictional_timing_pair_validates_both_boundaries_before_native_selection() {
        let p = TimingPair::parse(EXAMPLE.as_bytes()).unwrap();
        assert_eq!(p.boundaries_ms(), [4000, 6000]);
        assert_eq!(p.sample_count(), 6);
        for (plan, boundary) in p.plans().iter().zip(p.boundaries_ms()) {
            assert_eq!(plan.support_ms(), 2000);
            assert_eq!(plan.withdrawal_ms(), Some(boundary));
        }
        for bad in [
            EXAMPLE.replace("4000\t6000", "6000\t4000"),
            EXAMPLE.replace("4000\t6000", "4000\t4000"),
            EXAMPLE.replace("sample\t6000\n", ""),
            EXAMPLE.replace("sample\t10000\n", ""),
            EXAMPLE.replace("exacerbation", "diagnosis"),
            EXAMPLE.replace("sample\t10000", "dose\t10"),
        ] {
            assert!(TimingPair::parse(bad.as_bytes()).is_err());
        }
    }
}
