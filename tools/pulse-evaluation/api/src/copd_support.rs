//! Two distinct vendor actions tested independently on the same fictional
//! COPD event. This cannot choose a treatment or accept care settings.
use std::{
    fmt::Write as _,
    process::{Command, Stdio},
};

use crate::{
    NativeProbeInfo, Pulse440, RUN_TIMEOUT, SexModel, SimulationError, SimulationProvider,
    airway_transition::{SHOWCASE_SUPPORT, VIRTUAL_SUPPORT},
    copd_course::{self, BOUNDARY, Course, Row},
    run_bounded_with_cap,
    scenario::{MAX_SCENARIO_BYTES, ScenarioError},
};

pub const SCHEMA: &str = "simumonde-synthetic-copd-support-v1";
pub const REFERENCE: &str = "no-support";
pub const PRESETS: [&str; 3] = [REFERENCE, VIRTUAL_SUPPORT, SHOWCASE_SUPPORT];

pub struct Plan {
    course: Course,
    onset_ms: u32,
}

impl Plan {
    pub fn parse(bytes: &[u8]) -> Result<Self, ScenarioError> {
        use ScenarioError::{BadEncoding, BadSchema, BadValue, TooLarge};
        if bytes.len() > MAX_SCENARIO_BYTES {
            return Err(TooLarge);
        }
        let doc = std::str::from_utf8(bytes)
            .ok()
            .filter(|x| x.is_ascii())
            .ok_or(BadEncoding)?;
        let mut lines = doc.splitn(6, '\n');
        if lines.next() != Some(SCHEMA) {
            return Err(BadSchema);
        }
        let profile = lines.next().ok_or(BadSchema)?;
        let initial = lines.next().ok_or(BadSchema)?;
        let event = lines.next().ok_or(BadSchema)?;
        let onset_ms = lines
            .next()
            .and_then(|row| row.strip_prefix("support\t"))
            .and_then(copd_course::time_ms)
            .ok_or(BadSchema)?;
        let tail = lines.next().ok_or(BadSchema)?;
        let course = Course::parse(
            format!(
                "{}\n{profile}\n{initial}\n{event}\n{tail}",
                copd_course::SCHEMA
            )
            .as_bytes(),
        )?;
        if onset_ms <= course.onset_ms()
            || !course.grid.contains(&onset_ms)
            || course.grid.last() == Some(&onset_ms)
        {
            return Err(BadValue);
        }
        Ok(Self { course, onset_ms })
    }

    pub const fn support_ms(&self) -> u32 {
        self.onset_ms
    }

    pub const fn exacerbation_ms(&self) -> u32 {
        self.course.onset_ms()
    }
}

#[derive(Debug)]
pub struct SupportedRow {
    pub physiology: Row,
    pub oxygen_saturation_fraction: f64,
}

#[derive(Debug)]
pub struct Arm {
    pub preset: &'static str,
    pub witness: &'static str,
    pub rows: Vec<SupportedRow>,
}

#[derive(Debug)]
pub struct Study {
    pub revision: String,
    pub step_ms: u32,
    pub arms: [Arm; 3],
}

fn decode(
    raw: &[u8],
    plan: &Plan,
    preset: &'static str,
    native: &NativeProbeInfo,
) -> Result<(u32, Arm), SimulationError> {
    use SimulationError::InvalidProviderOutput as Invalid;
    let input = std::str::from_utf8(raw)
        .ok()
        .and_then(|s| s.strip_suffix('\n'))
        .ok_or(Invalid)?;
    let mut lines = input.split('\n');
    let header: Vec<_> = lines.next().ok_or(Invalid)?.split('\t').collect();
    let ["simumonde-native-copd-support-v1", rest @ .., time, found] = header.as_slice() else {
        return Err(Invalid);
    };
    if time.parse::<u32>() != Ok(plan.onset_ms) || *found != preset {
        return Err(Invalid);
    }
    let mut course_trace = format!("simumonde-native-copd-course-v1\t{}\n", rest.join("\t"));
    let mut oxygen = Vec::new();
    for &offset in &plan.course.grid {
        writeln!(course_trace, "{}", lines.next().ok_or(Invalid)?).unwrap();
        let row: Vec<_> = lines.next().ok_or(Invalid)?.split('\t').collect();
        let ["oxygen", time, value] = row.as_slice() else {
            return Err(Invalid);
        };
        if time.parse::<u32>() != Ok(offset) {
            return Err(Invalid);
        }
        oxygen.push(
            value
                .parse::<f64>()
                .ok()
                .filter(|v| (0.0..=1.0).contains(v))
                .ok_or(Invalid)?,
        );
        if offset == plan.onset_ms {
            let row: Vec<_> = lines.next().ok_or(Invalid)?.split('\t').collect();
            let ["support", time, id] = row.as_slice() else {
                return Err(Invalid);
            };
            if time.parse::<u32>() != Ok(offset) || *id != preset {
                return Err(Invalid);
            }
        }
        if offset == plan.course.onset_ms() {
            writeln!(course_trace, "{}", lines.next().ok_or(Invalid)?).unwrap();
        }
    }
    let row: Vec<_> = lines.next().ok_or(Invalid)?.split('\t').collect();
    let ["complete", end, BOUNDARY, proof] = row.as_slice() else {
        return Err(Invalid);
    };
    let witness = match preset {
        REFERENCE => "no-support",
        VIRTUAL_SUPPORT => "oxygen-action-accepted",
        SHOWCASE_SUPPORT => "inhaler-observed",
        _ => return Err(Invalid),
    };
    if lines.next().is_some() || *proof != witness {
        return Err(Invalid);
    }
    writeln!(course_trace, "complete\t{end}\t{BOUNDARY}").unwrap();
    let (step, rows) = copd_course::decode(course_trace.as_bytes(), &plan.course, true, native)?;
    if rows.len() != oxygen.len() {
        return Err(Invalid);
    }
    Ok((
        step,
        Arm {
            preset,
            witness,
            rows: rows
                .into_iter()
                .zip(oxygen)
                .map(|(physiology, oxygen_saturation_fraction)| SupportedRow {
                    physiology,
                    oxygen_saturation_fraction,
                })
                .collect(),
        },
    ))
}

fn matches_reference(reference: &Arm, other: &Arm, end: u32) -> bool {
    reference.rows.len() == other.rows.len()
        && reference.rows.iter().zip(&other.rows).all(|(a, b)| {
            a.physiology.offset_ms == b.physiology.offset_ms
                && a.physiology.native_clock_s.to_bits() == b.physiology.native_clock_s.to_bits()
                && (a.physiology.offset_ms > end
                    || (a.physiology.values.map(f64::to_bits)
                        == b.physiology.values.map(f64::to_bits)
                        && a.oxygen_saturation_fraction.to_bits()
                            == b.oxygen_saturation_fraction.to_bits()))
        })
}

impl Pulse440 {
    pub fn run_copd_support(&self, plan: &Plan) -> Result<Study, SimulationError> {
        let native = self.inspect_native()?;
        self.check_upstream_showcase(&native.revision)?;
        let profile = plan.course.profile;
        let sex = if profile.sex_model == SexModel::Male {
            "male"
        } else {
            "female"
        };
        let (initial, event) = plan.course.shapes();
        let execute = |preset| {
            let mut probe = Command::new(&self.executable);
            probe
                .current_dir(&self.data_root)
                .arg("--copd-support")
                .arg(&self.data_root)
                .arg(sex)
                .arg(profile.age_years.to_string())
                .arg(profile.height_m.to_string())
                .arg(profile.weight_kg.to_string())
                .arg("event")
                .arg(plan.course.onset_ms().to_string())
                .args(initial.into_iter().chain(event).map(|x| x.to_string()))
                .arg(plan.onset_ms.to_string())
                .arg(preset)
                .args(plan.course.grid.iter().map(u32::to_string))
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .env("LC_ALL", "C");
            let raw = run_bounded_with_cap(probe, RUN_TIMEOUT, 8192)?;
            decode(&raw, plan, preset, &native)
        };
        let (step_ms, reference) = execute(REFERENCE)?;
        let (oxygen_step, oxygen) = execute(VIRTUAL_SUPPORT)?;
        let (vendor_step, vendor) = execute(SHOWCASE_SUPPORT)?;
        if step_ms != oxygen_step
            || step_ms != vendor_step
            || !matches_reference(&reference, &oxygen, plan.onset_ms)
            || !matches_reference(&reference, &vendor, plan.onset_ms)
        {
            return Err(SimulationError::InvalidProviderOutput);
        }
        Ok(Study {
            revision: native.revision,
            step_ms,
            arms: [reference, oxygen, vendor],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const DOC: &str = "simumonde-synthetic-copd-support-v1\nprofile\tfemale\t43\t1.68\t65\ninitial-shape\t0.1\t0.08\t0.06\nexacerbation\t1000\t0.35\t0.22\t0.18\nsupport\t2000\nsample\t0\nsample\t1000\nsample\t2000\nsample\t3000\n";
    const NATIVE: &str = "simumonde-native-copd-support-v1\tpulse-4.4.0\t4.4.0\t5e29e5b\tevent\t1000\t20\t4\t0.1\t0.08\t0.06\t0.35\t0.22\t0.18\tsample-before-exacerbation\t2000\tpulse-default-virtual-support-v1\nobservation\t0\t0\t72\t12\t500\t2\noxygen\t0\t0.97\nobservation\t1000\t1\t72\t12\t500\t2\noxygen\t1000\t0.97\nevent\t1000\tapplied\nobservation\t2000\t2\t73\t13\t509\t2.2\noxygen\t2000\t0.96\nsupport\t2000\tpulse-default-virtual-support-v1\nobservation\t3000\t3\t74\t13\t502\t2.3\noxygen\t3000\t0.98\ncomplete\t3000\tsample-before-exacerbation\toxygen-action-accepted\n";

    #[test]
    fn copd_support_pairs_distinct_confirmed_actions_and_rejects_bad_oxygen_or_prefix() {
        let native = NativeProbeInfo {
            provider: "pulse-4.4.0",
            version: "4.4.0",
            revision: "5e29e5b".into(),
            operations: &[],
            checked_local_layout: "test",
        };
        let plan = Plan::parse(DOC.as_bytes()).unwrap();
        let parse = |raw: &str| decode(raw.as_bytes(), &plan, VIRTUAL_SUPPORT, &native);
        let (_, trial) = parse(NATIVE).unwrap();
        assert_eq!(trial.rows[3].oxygen_saturation_fraction, 0.98);
        let (_, changed) = parse(&NATIVE.replace("1000\t0.97", "1000\t0.96")).unwrap();
        assert!(!matches_reference(&trial, &changed, 2000));
        for bad in [
            NATIVE.replace("3000\t0.98", "3000\tNaN"),
            NATIVE.replace("2000\t0.96", "2000\t1.1"),
            NATIVE.replace("oxygen-action-accepted", "inhaler-observed"),
            NATIVE.replace("support\t2000", "support\t1000"),
        ] {
            assert!(parse(&bad).is_err());
        }
        assert!(Plan::parse(DOC.replace("support\t2000", "support\t3000").as_bytes()).is_err());
    }
}
