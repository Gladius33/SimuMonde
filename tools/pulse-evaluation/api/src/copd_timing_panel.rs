//! Two independently initialized fictional profiles on identical native
//! schedules. Only symbolic withdrawal timing changes within a profile;
//! nothing in this document authorizes clinical input or recommendations.
use crate::{
    copd_panel::subject,
    copd_timing::{self, TimingPair},
    scenario::ScenarioError,
};

pub const SCHEMA: &str = "simumonde-fictional-copd-timing-panel-v1";

pub fn is_panel_document(bytes: &[u8]) -> bool {
    bytes.split(|&v| v == b'\n').next() == Some(SCHEMA.as_bytes())
}

pub struct TimingPanel {
    labels: [String; 2],
    pairs: [TimingPair; 2],
}

impl TimingPanel {
    /// Resolve both profiles and both shared timing arms before calling a
    /// provider, and reject equal normalized inputs under distinct labels.
    pub fn parse(bytes: &[u8]) -> Result<Self, ScenarioError> {
        use ScenarioError::{BadEncoding, BadSchema, BadValue, TooLarge};
        if bytes.len() > copd_timing::MAX_DOCUMENT {
            return Err(TooLarge);
        }
        let source = std::str::from_utf8(bytes)
            .ok()
            .filter(|s| s.is_ascii())
            .ok_or(BadEncoding)?;
        let mut lines = source.splitn(4, '\n');
        if lines.next() != Some(SCHEMA) {
            return Err(BadSchema);
        }
        let (left, first) = subject(lines.next().ok_or(BadSchema)?).ok_or(BadValue)?;
        let (right, second) = subject(lines.next().ok_or(BadSchema)?).ok_or(BadValue)?;
        if left == right {
            return Err(BadValue);
        }
        let tail = lines.next().ok_or(BadSchema)?;
        let pair = |profile| {
            TimingPair::parse(
                format!("{}\nprofile\t{profile}\n{tail}", copd_timing::SCHEMA).as_bytes(),
            )
        };
        let pairs = [pair(first)?, pair(second)?];
        let [a, b] = pairs.each_ref().map(|p| p.plans()[0].synthetic_profile());
        if a.sex_model == b.sex_model
            && a.age_years == b.age_years
            && a.height_m == b.height_m
            && a.weight_kg == b.weight_kg
        {
            return Err(BadValue);
        }
        Ok(Self {
            labels: [left.to_owned(), right.to_owned()],
            pairs,
        })
    }

    pub const fn sample_count(&self) -> usize {
        self.pairs[0].sample_count()
    }

    pub const fn boundaries_ms(&self) -> [u32; 2] {
        self.pairs[0].boundaries_ms()
    }

    pub fn labels(&self) -> [&str; 2] {
        self.labels.each_ref().map(String::as_str)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    pub(super) const PANEL: &str = "simumonde-fictional-copd-timing-panel-v1\nsubject\talpha\tfemale\t43\t1.68\t65\nsubject\tbeta\tmale\t39\t1.76\t72\ninitial-shape\t0.1\t0.08\t0.06\nexacerbation\t1000\t0.35\t0.22\t0.18\nwithdrawal-pair\t2000\t4000\t6000\nsample\t0\nsample\t1000\nsample\t2000\nsample\t4000\nsample\t6000\nsample\t10000\n";

    #[test]
    fn timing_panel_preflights_two_distinct_profiles_and_both_windows() {
        let p = TimingPanel::parse(PANEL.as_bytes()).unwrap();
        assert_eq!(p.labels(), ["alpha", "beta"]);
        assert_eq!(p.boundaries_ms(), [4000, 6000]);
        assert_eq!(p.sample_count(), 6);
        for rejected in [
            PANEL.replace("beta", "alpha"),
            PANEL.replace("male\t39\t1.76\t72", "female\t43.0\t1.680\t65.0"),
            PANEL.replace("1.76", "NaN"),
            PANEL.replace("sample\t6000\n", ""),
            PANEL.replace("4000\t6000", "6000\t4000"),
            PANEL.replace("initial-shape", "diagnosis"),
            PANEL.replace("sample\t10000", "dose\t10"),
            PANEL.replace("beta", "béta"),
            PANEL.trim_end().to_owned(),
        ] {
            assert!(TimingPanel::parse(rejected.as_bytes()).is_err());
        }
    }
}
