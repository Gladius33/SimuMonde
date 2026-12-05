//! Private Pulse reference: two independent initialization coefficients,
//! a shared fictional effort schedule, and typed observed system outputs.
use crate::{
    NativeProbeInfo, Pulse440, RUN_TIMEOUT, SexModel, SimulationError, SimulationProvider,
    SyntheticProfile, run_bounded_with_cap,
    scenario::{MAX_SCENARIO_BYTES, ScenarioError, profile},
};
use std::process::{Command, Stdio};

pub const SCHEMA: &str = "simumonde-fictional-cardio-renal-pulmonary-v1";
pub const PRESET_SCHEMA: &str = "simumonde-fictional-cardio-renal-preset-v1";
pub const ARMS: [&str; 4] = ["reference", "pulmonary-only", "renal-only", "combined"];
pub const PRESET_ARMS: [&str; 4] = [
    "reference-no-preset",
    "reference-fixed-preset",
    "combined-no-preset",
    "combined-fixed-preset",
];
pub const BOUNDARY: &str = "sample-before-exercise-command";
pub const SIGNALS: [(&str, &str); 9] = [
    ("oxygen-saturation", "fraction"),
    ("arterial-oxygen-partial-pressure", "mmHg"),
    ("arterial-carbon-dioxide-partial-pressure", "mmHg"),
    ("cardiac-output", "L/min"),
    ("pulmonary-ventilation", "L/min"),
    ("mean-arterial-pressure", "mmHg"),
    ("renal-blood-flow", "mL/min"),
    ("native-glomerular-net-path-flow", "mL/min"),
    ("native-averaged-ureter-path-flow", "mL/min"),
];

fn number(v: &str) -> Option<f64> {
    v.parse::<f64>()
        .ok()
        .filter(|v| v.is_finite() && !v.is_sign_negative())
}

fn bounded(v: &str, max: f64) -> Result<f64, ScenarioError> {
    number(v)
        .filter(|v| *v <= max)
        .ok_or(ScenarioError::BadValue)
}

fn time(v: &str) -> Result<u32, ScenarioError> {
    v.parse::<u32>()
        .ok()
        .filter(|t| *t <= 120_000 && t % 100 == 0 && t.to_string() == v)
        .ok_or(ScenarioError::BadValue)
}

pub struct Plan {
    profile: SyntheticProfile,
    coefficients: [f64; 3],
    onset: u32,
    stop: u32,
    effort: f64,
    preset_at: Option<u32>,
    grid: Vec<u32>,
    projection: Option<Vec<usize>>,
}

impl Plan {
    pub fn parse(raw: &[u8]) -> Result<Self, ScenarioError> {
        use ScenarioError::{BadEncoding, BadSchema, BadValue, TooLarge};
        if raw.len() > MAX_SCENARIO_BYTES {
            return Err(TooLarge);
        }
        let mut lines = std::str::from_utf8(raw)
            .ok()
            .filter(|s| {
                s.is_ascii()
                    && !s
                        .bytes()
                        .any(|b| b.is_ascii_control() && b != b'\n' && b != b'\t')
            })
            .ok_or(BadEncoding)?
            .strip_suffix('\n')
            .ok_or(BadSchema)?
            .split('\n');
        let preset = match lines.next() {
            Some(SCHEMA) => false,
            Some(PRESET_SCHEMA) => true,
            _ => return Err(BadSchema),
        };
        let p = profile(lines.next().ok_or(BadSchema)?)?;
        if !(18.0..=65.0).contains(&p.age_years)
            || !(1.0..=2.5).contains(&p.height_m)
            || !(30.0..=200.0).contains(&p.weight_kg)
        {
            return Err(BadValue);
        }
        let init: Vec<_> = lines.next().ok_or(BadSchema)?.split('\t').collect();
        let ["initial-model", lung, left, right] = init.as_slice() else {
            return Err(BadSchema);
        };
        let coefficients = [
            bounded(lung, 0.35)?,
            bounded(left, 0.6)?,
            bounded(right, 0.6)?,
        ];
        let window: Vec<_> = lines.next().ok_or(BadSchema)?.split('\t').collect();
        let ["exercise-window", onset, stop, effort] = window.as_slice() else {
            return Err(BadSchema);
        };
        let onset = time(onset)?;
        let stop = time(stop)?;
        let effort = bounded(effort, 0.3)?;
        let preset_at = if preset {
            let at = lines
                .next()
                .and_then(|row| row.strip_prefix("virtual-preset\t"))
                .ok_or(BadSchema)?;
            Some(time(at)?)
        } else {
            None
        };
        let mut grid = Vec::new();
        let mut projection = Vec::new();
        for row in lines {
            if let Some(id) = row.strip_prefix("observe\t") {
                if !grid.is_empty() || projection.len() == SIGNALS.len() {
                    return Err(BadSchema);
                }
                let index = SIGNALS
                    .iter()
                    .position(|(name, _)| *name == id)
                    .ok_or(BadValue)?;
                if projection.contains(&index) {
                    return Err(BadValue);
                }
                projection.push(index);
                continue;
            }
            let at = time(row.strip_prefix("sample-ms\t").ok_or(BadSchema)?)?;
            if grid.len() == 16 || grid.last().is_some_and(|last| at <= *last) {
                return Err(BadValue);
            }
            grid.push(at);
        }
        if coefficients[0] <= 0.0
            || coefficients[1] + coefficients[2] <= 0.0
            || effort <= 0.0
            || onset == 0
            || stop <= onset
            || grid.first() != Some(&0)
            || !grid.contains(&onset)
            || !grid.contains(&stop)
            || preset_at
                .is_some_and(|at| at == 0 || at == onset || at >= stop || !grid.contains(&at))
            || !grid.iter().any(|at| onset < *at && *at < stop)
            || grid.iter().filter(|at| **at > stop).count() < 2
        {
            return Err(BadValue);
        }
        Ok(Self {
            profile: p,
            coefficients,
            onset,
            stop,
            effort,
            preset_at,
            grid,
            projection: (!projection.is_empty()).then_some(projection),
        })
    }

    pub const fn window(&self) -> (u32, u32, f64) {
        (self.onset, self.stop, self.effort)
    }

    pub const fn coefficients(&self) -> [f64; 3] {
        self.coefficients
    }

    pub fn grid(&self) -> &[u32] {
        &self.grid
    }

    pub fn projection(&self) -> Option<&[usize]> {
        self.projection.as_deref()
    }

    pub fn selected_signals(
        &self,
    ) -> impl Iterator<Item = (usize, &'static str, &'static str)> + '_ {
        let count = self.projection.as_ref().map_or(SIGNALS.len(), Vec::len);
        (0..count).map(|pos| {
            let i = self.projection.as_ref().map_or(pos, |chosen| chosen[pos]);
            let (name, unit) = SIGNALS[i];
            (i, name, unit)
        })
    }

    pub const fn preset_at(&self) -> Option<u32> {
        self.preset_at
    }

    pub const fn arm_names(&self) -> [&'static str; 4] {
        if self.preset_at.is_some() {
            PRESET_ARMS
        } else {
            ARMS
        }
    }

    fn preset_flag(&self, arm: usize) -> Option<&'static str> {
        self.preset_at.map(|_| {
            if arm.is_multiple_of(2) {
                "none"
            } else {
                "fixed"
            }
        })
    }

    pub const fn arm_coefficients(&self, index: usize) -> Option<[f64; 3]> {
        let [lung, left, right] = self.coefficients;
        if self.preset_at.is_some() {
            return match index {
                0 | 1 => Some([0.; 3]),
                2 | 3 => Some(self.coefficients),
                _ => None,
            };
        }
        match index {
            0 => Some([0., 0., 0.]),
            1 => Some([lung, 0., 0.]),
            2 => Some([0., left, right]),
            3 => Some(self.coefficients),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Sample {
    pub at_ms: u32,
    pub native_clock_s: f64,
    pub values: [f64; 9],
}
pub struct Study {
    pub revision: String,
    pub arms: [Vec<Sample>; 4],
}

fn decode(
    raw: &[u8],
    plan: &Plan,
    identity: &NativeProbeInfo,
    arm: usize,
) -> Result<Vec<Sample>, SimulationError> {
    use SimulationError::InvalidProviderOutput as Inv;
    let mut rows = std::str::from_utf8(raw)
        .map_err(|_| Inv)?
        .strip_suffix('\n')
        .ok_or(Inv)?
        .split('\n');
    let header: Vec<_> = rows.next().ok_or(Inv)?.split('\t').collect();
    let expected_schema = if plan.preset_at.is_some() {
        "simumonde-native-cardio-renal-preset-v1"
    } else {
        "simumonde-native-cardio-renal-pulmonary-v1"
    };
    let [
        schema,
        provider,
        version,
        rev,
        lung,
        left,
        right,
        onset,
        stop,
        effort,
        "20",
        samples,
        BOUNDARY,
        extension @ ..,
    ] = header.as_slice()
    else {
        return Err(Inv);
    };
    let coefficients = plan.arm_coefficients(arm).ok_or(Inv)?;
    let correct_extension = match plan.preset_at {
        Some(at) => {
            extension.len() == 2
                && time(extension[0]).ok() == Some(at)
                && Some(extension[1]) == plan.preset_flag(arm)
        }
        None => extension.is_empty(),
    };
    if *schema != expected_schema
        || !correct_extension
        || *provider != identity.provider
        || *version != identity.version
        || *rev != identity.revision
        || [lung, left, right]
            .into_iter()
            .zip(coefficients)
            .any(|(s, v)| number(s).map(f64::to_bits) != Some(v.to_bits()))
        || time(onset).ok() != Some(plan.onset)
        || time(stop).ok() != Some(plan.stop)
        || number(effort).map(f64::to_bits) != Some(plan.effort.to_bits())
        || samples.parse::<usize>() != Ok(plan.grid.len())
    {
        return Err(Inv);
    }
    let mut out = Vec::new();
    let mut epoch = None;
    for &at in &plan.grid {
        let parts: Vec<_> = rows.next().ok_or(Inv)?.split('\t').collect();
        let ["observation", reported, clock, values @ ..] = parts.as_slice() else {
            return Err(Inv);
        };
        let clock = number(clock).ok_or(Inv)?;
        let origin = *epoch.get_or_insert(clock);
        if time(reported).ok() != Some(at)
            || values.len() != 9
            || ((clock - origin) - f64::from(at) / 1000.).abs() > 1e-8
        {
            return Err(Inv);
        }
        let mut signals = [0.; 9];
        for (i, (signal, raw)) in signals.iter_mut().zip(values).enumerate() {
            *signal = if i >= 7 {
                raw.parse::<f64>().ok().filter(|v| v.is_finite())
            } else {
                number(raw)
            }
            .ok_or(Inv)?;
        }
        if signals[0] > 1. || signals[1] <= 0. || signals[5] <= 0. {
            return Err(Inv);
        }
        out.push(Sample {
            at_ms: at,
            native_clock_s: clock,
            values: signals,
        });
        if plan.preset_at == Some(at) {
            let row = rows.next().ok_or(Inv)?;
            let flag = plan.preset_flag(arm).ok_or(Inv)?;
            if row != format!("virtual-preset\t{at}\t{flag}\tfictional-model-only") {
                return Err(Inv);
            }
        }
        if at == plan.onset || at == plan.stop {
            let entry: Vec<_> = rows.next().ok_or(Inv)?.split('\t').collect();
            let ["exercise", when, intensity, "accepted-by-model"] = entry.as_slice() else {
                return Err(Inv);
            };
            let expected = if at == plan.onset { plan.effort } else { 0.0 };
            if time(when).ok() != Some(at)
                || number(intensity).map(f64::to_bits) != Some(expected.to_bits())
            {
                return Err(Inv);
            }
        }
    }
    if rows.next()
        != Some(format!("complete\t{}\t{BOUNDARY}", plan.grid.last().ok_or(Inv)?).as_str())
        || rows.next().is_some()
    {
        return Err(Inv);
    }
    Ok(out)
}

impl Pulse440 {
    pub fn inspect_cardio_renal_contract(&self) -> Result<NativeProbeInfo, SimulationError> {
        self.inspect_matched_cardio_renal_contract(false)
    }

    pub fn inspect_matched_cardio_renal_contract(
        &self,
        preset: bool,
    ) -> Result<NativeProbeInfo, SimulationError> {
        use SimulationError::UnsupportedAction;
        let driver = if preset {
            "cardio-renal-preset"
        } else {
            "cardio-renal-pulmonary"
        };

        let identity = self.inspect_native()?;
        let mut inspect = Command::new(&self.executable);
        inspect
            .current_dir(&self.data_root)
            .arg(format!("--{driver}-contract"))
            .env("LC_ALL", "C")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let reply = run_bounded_with_cap(inspect, std::time::Duration::from_secs(5), 256)?;
        if reply
            != format!(
                "simumonde-native-{driver}-contract-v1\t{}\t{}\tfictional-model-only\n",
                identity.version, identity.revision
            )
            .into_bytes()
        {
            return Err(UnsupportedAction);
        }
        Ok(identity)
    }

    pub fn run_cardio_renal_pulmonary(&self, plan: &Plan) -> Result<Study, SimulationError> {
        use SimulationError::InvalidProviderOutput as Inv;
        let identity = self.inspect_matched_cardio_renal_contract(plan.preset_at.is_some())?;
        let mut arms = [Vec::new(), Vec::new(), Vec::new(), Vec::new()];
        for (index, slot) in arms.iter_mut().enumerate() {
            let p = plan.profile;
            let mut probe = Command::new(&self.executable);
            probe
                .current_dir(&self.data_root)
                .arg(if plan.preset_at.is_some() {
                    "--cardio-renal-preset"
                } else {
                    "--cardio-renal-pulmonary"
                })
                .arg(&self.data_root)
                .arg(if p.sex_model == SexModel::Female {
                    "female"
                } else {
                    "male"
                })
                .args([
                    p.age_years.to_string(),
                    p.height_m.to_string(),
                    p.weight_kg.to_string(),
                ])
                .args(
                    plan.arm_coefficients(index)
                        .ok_or(Inv)?
                        .map(|v| v.to_string()),
                )
                .args([
                    plan.onset.to_string(),
                    plan.stop.to_string(),
                    plan.effort.to_string(),
                ]);
            if let Some(at) = plan.preset_at {
                probe
                    .arg(at.to_string())
                    .arg(plan.preset_flag(index).ok_or(Inv)?);
            }
            probe
                .args(plan.grid.iter().map(u32::to_string))
                .env("LC_ALL", "C")
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null());
            *slot = decode(
                &run_bounded_with_cap(probe, RUN_TIMEOUT, 16384)?,
                plan,
                &identity,
                index,
            )?;
        }
        if let Some(at) = plan.preset_at {
            for [a, b] in [[0, 1], [2, 3]] {
                for (left, right) in arms[a]
                    .iter()
                    .zip(&arms[b])
                    .take_while(|(l, _)| l.at_ms <= at)
                {
                    if left.native_clock_s.to_bits() != right.native_clock_s.to_bits()
                        || left.values.map(f64::to_bits) != right.values.map(f64::to_bits)
                    {
                        return Err(Inv);
                    }
                }
            }
        }
        Ok(Study {
            revision: identity.revision,
            arms,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fmt::Write as _;
    const DOC: &str = "simumonde-fictional-cardio-renal-pulmonary-v1\nprofile\tfemale\t43\t1.68\t65\ninitial-model\t0.21\t0.23\t0.19\nexercise-window\t2000\t5000\t0.16\nsample-ms\t0\nsample-ms\t2000\nsample-ms\t3500\nsample-ms\t5000\nsample-ms\t5500\nsample-ms\t6000\n";
    #[test]
    fn fixed_virtual_preset_uses_matched_controls_and_rejects_unsampled_or_care_fields() {
        let authored = DOC
            .replace(SCHEMA, PRESET_SCHEMA)
            .replace("sample-ms\t0", "virtual-preset\t3500\nsample-ms\t0");
        let p = Plan::parse(authored.as_bytes()).unwrap();
        assert_eq!(p.preset_at(), Some(3500));
        assert_eq!(p.arm_names(), PRESET_ARMS);
        assert_eq!(p.arm_coefficients(0), p.arm_coefficients(1));
        assert_eq!(p.arm_coefficients(2), p.arm_coefficients(3));
        for v in [
            "virtual-preset\t2000",
            "virtual-preset\t3700",
            "virtual-preset\t3500\tdevice",
            "virtual-preset\t5000",
        ] {
            assert!(Plan::parse(authored.replace("virtual-preset\t3500", v).as_bytes()).is_err());
        }
    }

    #[test]
    fn native_projection_is_bounded_ordered_and_rejects_unmodeled_observations() {
        let select = |names: &str| DOC.replace("sample-ms\t0", &format!("{names}sample-ms\t0"));
        let valid = select("observe\tcardiac-output\nobserve\toxygen-saturation\n");
        let p = Plan::parse(valid.as_bytes()).unwrap();
        assert_eq!(
            p.selected_signals().collect::<Vec<_>>(),
            [
                (3, "cardiac-output", "L/min"),
                (0, "oxygen-saturation", "fraction")
            ]
        );
        assert!(Plan::parse(DOC.as_bytes()).unwrap().projection().is_none());
        for malformed in [
            select("observe\tarrhythmia-risk-score\n"),
            select("observe\tcardiac-output\nobserve\tcardiac-output\n"),
            DOC.replace(
                "sample-ms\t3500",
                "observe\tcardiac-output\nsample-ms\t3500",
            ),
        ] {
            assert!(Plan::parse(malformed.as_bytes()).is_err());
        }
    }

    #[test]
    fn cardio_renal_pulmonary_separates_named_model_coefficients_and_shared_schedule() {
        let plan = Plan::parse(DOC.as_bytes()).unwrap();
        assert_eq!(plan.arm_coefficients(2), Some([0., 0.23, 0.19]));
        assert_eq!(plan.arm_coefficients(1), Some([0.21, 0., 0.]));
        for bad in [
            DOC.replace("initial-model", "diagnosis"),
            DOC.replace("0.21\t0.23\t0.19", "0.21\t0\t0"),
            DOC.replace("sample-ms\t3500\n", ""),
            DOC.replace("0.16", "0.35"),
        ] {
            assert!(Plan::parse(bad.as_bytes()).is_err());
        }
    }
    #[test]
    fn cardio_renal_pulmonary_binds_arm_step_exercise_and_zero_urine() {
        let plan = Plan::parse(DOC.as_bytes()).unwrap();
        let identity = NativeProbeInfo {
            provider: "pulse-4.4.0",
            version: "4.4.0",
            revision: "5e29e5b".into(),
            operations: &[],
            checked_local_layout: "test",
        };
        let mut body="simumonde-native-cardio-renal-pulmonary-v1\tpulse-4.4.0\t4.4.0\t5e29e5b\t0.21\t0.23\t0.19\t2000\t5000\t0.16\t20\t6\tsample-before-exercise-command\n".to_string();
        for &t in plan.grid() {
            writeln!(
                body,
                "observation\t{t}\t{}\t0.98\t90\t42\t5\t8\t85\t1000\t105\t0",
                f64::from(t) / 1000.0
            )
            .unwrap();
            if t == 2000 {
                body.push_str("exercise\t2000\t0.16\taccepted-by-model\n")
            }
            if t == 5000 {
                body.push_str("exercise\t5000\t0\taccepted-by-model\n")
            }
        }
        body.push_str("complete\t6000\tsample-before-exercise-command\n");
        assert_eq!(
            decode(body.as_bytes(), &plan, &identity, 3).unwrap()[0].values[8],
            0.
        );
        assert!(decode(body.as_bytes(), &plan, &identity, 2).is_err());
        let signed = body.replace("105\t0", "-25.15\t-2.42e-17");
        let actual = decode(signed.as_bytes(), &plan, &identity, 3).unwrap();
        assert_eq!(actual[0].values[7..], [-25.15, -2.42e-17]);

        for wrong in [
            body.replace("exercise\t5000\t0", "exercise\t5000\t0.16"),
            body.replace("105\t0", "105\tNaN"),
            body.replace("observation\t5500\t5.5", "observation\t5500\t5.4"),
        ] {
            assert!(decode(wrong.as_bytes(), &plan, &identity, 3).is_err());
        }
    }
}
