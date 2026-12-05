//! Four independently initialized runs of one native model.
//! Presets are engineering controls, not clinical support recommendations.
use crate::{
    fictional_timeline::{self, Control},
    scenario::{MAX_SCENARIO_BYTES, ScenarioError},
};
pub const SCHEMA: &str = "simumonde-fictional-native-factorial-v1";
pub const ARMS: [&str; 4] = ["reference", "exercise-only", "virtual-support-only", "both"];

pub struct Plan {
    inner: fictional_timeline::Plan,
}

impl Plan {
    pub fn parse(raw: &[u8]) -> Result<Self, ScenarioError> {
        use ScenarioError::{BadEncoding, BadSchema, BadValue, TooLarge};
        if raw.len() > MAX_SCENARIO_BYTES {
            return Err(TooLarge);
        }
        let text = std::str::from_utf8(raw).map_err(|_| BadEncoding)?;
        let (header, rest) = text.split_once('\n').ok_or(BadSchema)?;
        if header != SCHEMA {
            return Err(BadSchema);
        }
        let inner = fictional_timeline::Plan::parse(
            format!("{}\n{rest}", fictional_timeline::SCHEMA).as_bytes(),
        )?;
        let [first, second] = inner.commands.as_slice() else {
            return Err(BadValue);
        };
        if !matches!(first.control, Control::Exercise(level) if level > 0.0)
            || second.control != Control::FixedVirtualSupport
            || !inner
                .grid
                .iter()
                .any(|t| first.at_ms < *t && *t < second.at_ms)
            || inner.grid.iter().filter(|t| **t > second.at_ms).count() < 2
        {
            return Err(BadValue);
        }
        Ok(Self { inner })
    }

    pub fn condition(&self) -> f64 {
        self.inner.condition
    }

    pub fn exercise(&self) -> (u32, f64) {
        let start = self.inner.commands[0];
        (start.at_ms, start.control.value().unwrap_or_default())
    }

    pub fn support_ms(&self) -> u32 {
        self.inner.commands[1].at_ms
    }

    pub fn grid(&self) -> &[u32] {
        &self.inner.grid
    }

    pub fn arm(&self, index: usize) -> Option<(u8, fictional_timeline::Plan)> {
        let mut plan = self.inner.clone();
        let native_kind = match index {
            0 => 0,
            1 => {
                plan.commands.truncate(1);
                1
            }
            2 => {
                plan.commands.remove(0);
                1
            }
            3 => 1,
            _ => return None,
        };
        Some((native_kind, plan))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    pub(super) const DOC: &str = "simumonde-fictional-native-factorial-v1\nprofile\tfemale\t43\t1.68\t65\ninitial-fibrosis\t0.3\ncommand\t1000\texercise-level\t0.23\ncommand\t4000\tfixed-virtual-support\t-\nsample-ms\t0\nsample-ms\t1000\nsample-ms\t2000\nsample-ms\t4000\nsample-ms\t5000\nsample-ms\t6000\n";

    #[test]
    fn native_factorial_builds_four_distinct_arms_without_clinical_inputs() {
        let p = Plan::parse(DOC.as_bytes()).unwrap();
        assert_eq!(p.exercise(), (1000, 0.23));
        assert_eq!(p.support_ms(), 4000);
        let commands = |idx| {
            let (kind, arm) = p.arm(idx).unwrap();
            (
                kind,
                arm.commands()
                    .iter()
                    .map(|r| r.control.id())
                    .collect::<Vec<_>>(),
            )
        };
        assert_eq!(
            commands(0),
            (0, vec!["exercise-level", "fixed-virtual-support"])
        );
        assert_eq!(commands(1), (1, vec!["exercise-level"]));
        assert_eq!(commands(2), (1, vec!["fixed-virtual-support"]));
        assert_eq!(
            commands(3),
            (1, vec!["exercise-level", "fixed-virtual-support"])
        );
        assert!(p.arm(4).is_none());
        for malformed in [
            DOC.replace("fixed-virtual-support\t-", "fixed-virtual-support\t2"),
            DOC.replace("exercise-level\t0.23", "exercise-level\t0"),
            DOC.replace("sample-ms\t2000\n", ""),
            DOC.replace("sample-ms\t5000\n", ""),
            DOC.replace("initial-fibrosis\t0.3", "diagnosis\tunknown"),
            DOC.replace("fixed-virtual-support\t-", "shunt-model-coefficient\t0.3"),
        ] {
            assert!(Plan::parse(malformed.as_bytes()).is_err());
        }
    }
}
