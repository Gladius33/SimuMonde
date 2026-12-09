//! One shared authored schedule on two separate fictional profiles.
//! Reuses the bounded native study parser; does not accept a disease label,
//! real patient identifiers, drug names, dosages or treatment decisions.
use crate::{
    copd_support::{Plan, SCHEMA as SUPPORT_SCHEMA},
    scenario::ScenarioError,
};

pub const SCHEMA: &str = "simumonde-fictional-copd-panel-v1";
pub const MAX_DOCUMENT: usize = 2048;

pub struct Panel {
    labels: [String; 2],
    plans: [Plan; 2],
    samples: usize,
}

fn subject(row: &str) -> Option<(&str, &str)> {
    let (label, profile) = row.strip_prefix("subject\t")?.split_once('\t')?;
    if !(1..=24).contains(&label.len())
        || !label.as_bytes().first()?.is_ascii_lowercase()
        || !label.as_bytes().last()?.is_ascii_alphanumeric()
        || !label
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return None;
    }
    Some((label, profile))
}

impl Panel {
    /// Fully preflight both profiles and the shared schedule before any
    /// code calls or even loads a provider. The label is display-only.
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
        let plan = |profile| {
            Plan::parse(format!("{SUPPORT_SCHEMA}\nprofile\t{profile}\n{tail}").as_bytes())
        };
        let plans = [plan(first)?, plan(second)?];
        let [a, b] = plans.each_ref().map(Plan::synthetic_profile);
        if a.sex_model == b.sex_model
            && a.age_years == b.age_years
            && a.height_m == b.height_m
            && a.weight_kg == b.weight_kg
        {
            return Err(BadValue);
        }
        let samples = tail
            .lines()
            .filter(|line| line.starts_with("sample\t"))
            .count();
        Ok(Self {
            labels: [left.to_owned(), right.to_owned()],
            plans,
            samples,
        })
    }

    pub fn tracks(&self) -> impl Iterator<Item = (&str, &Plan)> {
        self.labels.iter().map(String::as_str).zip(&self.plans)
    }

    pub const fn sample_count(&self) -> usize {
        self.samples
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    pub(super) const EXAMPLE: &[u8] = b"simumonde-fictional-copd-panel-v1\nsubject\talpha\tfemale\t43\t1.68\t65\nsubject\tbeta\tmale\t39\t1.76\t72\ninitial-shape\t0.1\t0.08\t0.06\nexacerbation\t1000\t0.35\t0.22\t0.18\nsupport\t2000\nsample\t0\nsample\t1000\nsample\t2000\nsample\t10000\n";

    #[test]
    fn fictional_copd_panel_requires_two_valid_profiles_and_one_complete_schedule() {
        let p = Panel::parse(EXAMPLE).unwrap();
        let tracks: Vec<_> = p
            .tracks()
            .map(|(name, plan)| (name, plan.support_ms()))
            .collect();
        assert_eq!(tracks, [("alpha", 2000), ("beta", 2000)]);
        assert_eq!(p.sample_count(), 4);
        let source = std::str::from_utf8(EXAMPLE).unwrap();
        for bad in [
            source.replace("beta", "alpha"),
            source.replace("male\t39\t1.76\t72", "male\tNaN\t1.76\t72"),
            source.replace("male\t39\t1.76\t72", "female\t43.0\t1.680\t65.0"),
            source.replace("support\t2000", "support\t1000"),
            source.replace("sample\t10000", "drug\t30"),
            source.trim_end().to_owned(),
        ] {
            assert!(Panel::parse(bad.as_bytes()).is_err());
        }
    }
}
