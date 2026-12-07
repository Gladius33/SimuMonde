//! Two independent fictional profiles, both evaluated at both authored
//! exercise controls. This is not a dosage, disease or treatment API.
use crate::{
    exercise_course::{Course, MODEL_SCHEMA},
    scenario::ScenarioError,
};

pub const SCHEMA: &str = "simumonde-fictional-exercise-panel-v1";
pub const MAX_DOCUMENT: usize = 2048;

pub enum Provider {
    Pulse,
    BioGears,
}

impl Provider {
    pub fn id(&self) -> &'static str {
        match self {
            Self::Pulse => "pulse-4.4.0",
            Self::BioGears => "biogears-8.2.0",
        }
    }
}

pub struct Subject<'a> {
    pub label: &'a str,
    pub courses: [Course; 2],
}

pub struct Panel<'a> {
    pub provider: Provider,
    pub subjects: [Subject<'a>; 2],
    pub sample_count: usize,
}

fn subject(row: &str) -> Option<(&str, &str)> {
    let (label, profile) = row.strip_prefix("subject\t")?.split_once('\t')?;
    if !(1..=24).contains(&label.len())
        || !label.as_bytes()[0].is_ascii_lowercase()
        || !label.as_bytes().last()?.is_ascii_alphanumeric()
        || !label
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return None;
    }
    Some((label, profile))
}

fn level(row: &str) -> Option<(&str, f64)> {
    let value = row.strip_prefix("level\t")?;
    let parsed = value.parse::<f64>().ok()?;
    if !(0.0 < parsed && parsed <= 0.3) {
        return None;
    }
    Some((value, parsed))
}

impl<'a> Panel<'a> {
    pub fn parse(raw: &'a [u8]) -> Result<Self, ScenarioError> {
        use ScenarioError::{BadEncoding, BadSchema, BadValue, TooLarge};
        if raw.len() > MAX_DOCUMENT {
            return Err(TooLarge);
        }
        let body = std::str::from_utf8(raw)
            .ok()
            .filter(|s| {
                s.is_ascii()
                    && !s
                        .bytes()
                        .any(|b| b.is_ascii_control() && !matches!(b, b'\t' | b'\n'))
            })
            .ok_or(BadEncoding)?
            .strip_suffix('\n')
            .ok_or(BadSchema)?;
        let mut rows = body.split('\n');
        if rows.next() != Some(SCHEMA) {
            return Err(BadSchema);
        }
        let provider = match rows.next() {
            Some("engine\tpulse-4.4.0") => Provider::Pulse,
            Some("engine\tbiogears-8.2.0") => Provider::BioGears,
            _ => return Err(BadValue),
        };
        let left = subject(rows.next().ok_or(BadSchema)?).ok_or(BadValue)?;
        let right = subject(rows.next().ok_or(BadSchema)?).ok_or(BadValue)?;
        if left.0 == right.0 {
            return Err(BadValue);
        }
        let span = rows
            .next()
            .and_then(|row| row.strip_prefix("window-ms\t"))
            .ok_or(BadSchema)?;
        let (start, stop) = span.split_once('\t').ok_or(BadSchema)?;
        let low = level(rows.next().ok_or(BadSchema)?).ok_or(BadValue)?;
        let high = level(rows.next().ok_or(BadSchema)?).ok_or(BadValue)?;
        if low.1 >= high.1 {
            return Err(BadValue);
        }
        let mut samples = String::new();
        let mut sample_count = 0;
        for row in rows {
            let time = row.strip_prefix("sample-ms\t").ok_or(BadSchema)?;
            sample_count += 1;
            if sample_count > 16 {
                return Err(BadValue);
            }
            samples.push_str("sample\t");
            samples.push_str(time);
            samples.push('\n');
        }
        let convert = |(label, profile)| {
            let build = |strength| {
                Course::parse(
                    format!(
                        "{MODEL_SCHEMA}\nprofile\t{profile}\nexercise\t{start}\t{stop}\t{strength}\n{samples}"
                    )
                    .as_bytes(),
                )
            };
            Ok::<_, ScenarioError>(Subject {
                label,
                courses: [build(low.0)?, build(high.0)?],
            })
        };
        Ok(Self {
            provider,
            subjects: [convert(left)?, convert(right)?],
            sample_count,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    pub(crate) const REQUEST: &str = concat!(
        "simumonde-fictional-exercise-panel-v1\n",
        "engine\tpulse-4.4.0\n",
        "subject\tplum\tmale\t37\t1.81\t78\n",
        "subject\tlavender\tfemale\t48\t1.68\t65\n",
        "window-ms\t1000\t5000\nlevel\t0.09\nlevel\t0.25\n",
        "sample-ms\t0\nsample-ms\t1000\nsample-ms\t4000\nsample-ms\t5000\nsample-ms\t10000\n",
    );

    #[test]
    fn exercise_panel_requires_two_valid_fictional_profiles_and_one_explicit_engine() {
        let plan = Panel::parse(REQUEST.as_bytes()).unwrap();
        assert_eq!(plan.provider.id(), "pulse-4.4.0");
        assert_eq!(plan.sample_count, 5);
        assert_eq!(plan.subjects[0].label, "plum");
        assert_eq!(plan.subjects[1].label, "lavender");
        assert_eq!(plan.subjects[1].courses[0].command(), (1000, 5000, 0.09));
        assert_eq!(plan.subjects[0].courses[1].command(), (1000, 5000, 0.25));
        assert!(Panel::parse(REQUEST.replace("pulse-4.4.0", "biogears-8.2.0").as_bytes()).is_ok());
        for malformed in [
            REQUEST.replace("pulse-4.4.0", "automatic"),
            REQUEST.replace("subject\tlavender", "subject\tplum"),
            REQUEST.replace("\tfemale\t48", "\tfemale\t78"),
            REQUEST.replace("level\t0.25", "level\t0.09"),
            REQUEST.replace("level\t0.25", "level\tNaN"),
            REQUEST.replace("sample-ms\t5000\n", ""),
            REQUEST.replace("window-ms", "treatment"),
            REQUEST.replace("sample-ms\t10000", "diagnosis\tfictional"),
            REQUEST.replace("lavender", "bad/label"),
        ] {
            assert!(Panel::parse(malformed.as_bytes()).is_err());
        }
    }
}
