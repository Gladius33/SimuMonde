//! Paired training-only runs through the native gastrointestinal input model.
use std::process::{Command, Stdio};

use crate::{
    Pulse440, RUN_TIMEOUT, SexModel, SimulationError, SimulationProvider,
    airway_transition::offset,
    fluid_course::{Course, SCHEMA as FLUID_SCHEMA},
    run_bounded_with_cap,
    scenario::{MAX_SCENARIO_BYTES, ScenarioError},
};
pub const SCHEMA: &str = "simumonde-synthetic-digestive-intake-v1";
pub const CARBOHYDRATE_SCHEMA: &str = "simumonde-synthetic-carbohydrate-course-v1";
const BOUNDARY: &str = "boundary-observed-before-input";
const MAX_WATER_ML: f64 = 100.0;
const MAX_MODEL_CARBOHYDRATE_G: f64 = 30.0;

fn nutrition_offset(raw: &str) -> Result<u32, ScenarioError> {
    if raw.is_empty() || !raw.bytes().all(|x| x.is_ascii_digit()) {
        return Err(ScenarioError::BadValue);
    }
    raw.parse()
        .ok()
        .filter(|x| *x <= 120000 && x % 100 == 0)
        .ok_or(ScenarioError::BadValue)
}

pub struct Intake {
    course: Course,
    boundary: u32,
    amount: f64,
    carbohydrate: bool,
}

impl Intake {
    pub fn parse(bytes: &[u8]) -> Result<Self, ScenarioError> {
        use ScenarioError::{BadEncoding, BadSchema, BadValue, TooLarge};
        if bytes.len() > MAX_SCENARIO_BYTES {
            return Err(TooLarge);
        }
        let input = std::str::from_utf8(bytes)
            .ok()
            .filter(|x| x.is_ascii())
            .ok_or(BadEncoding)?;
        let mut lines = input.splitn(5, '\n');
        let carbohydrate = match lines.next() {
            Some(SCHEMA) => false,
            Some(CARBOHYDRATE_SCHEMA) => true,
            _ => return Err(BadSchema),
        };
        let profile = lines.next().ok_or(BadSchema)?;
        let initial = lines.next().ok_or(BadSchema)?;
        let input = lines.next().ok_or(BadSchema)?;
        let grid = lines.next().ok_or(BadSchema)?;
        let mut row = input.split('\t');
        let (Some(action), Some(boundary), Some(amount), None) =
            (row.next(), row.next(), row.next(), row.next())
        else {
            return Err(BadSchema);
        };
        let keyword = if carbohydrate {
            "carbohydrate-input"
        } else {
            "water-input"
        };
        if action != keyword {
            return Err(BadSchema);
        }
        let parse_offset = if carbohydrate {
            nutrition_offset
        } else {
            offset
        };
        let maximum = if carbohydrate {
            MAX_MODEL_CARBOHYDRATE_G
        } else {
            MAX_WATER_ML
        };
        let boundary = parse_offset(boundary)?;
        let amount = amount.parse::<f64>().map_err(|_| BadValue)?;
        let course = Course::parse_on_grid(
            format!("{FLUID_SCHEMA}\n{profile}\n{initial}\n{grid}").as_bytes(),
            parse_offset,
        )?;
        if boundary == 0
            || !course.grid.contains(&boundary)
            || course.grid.last() == Some(&boundary)
            || !(0.0..=maximum).contains(&amount)
            || amount <= 0.0
        {
            return Err(BadValue);
        }
        Ok(Self {
            course,
            boundary,
            amount,
            carbohydrate,
        })
    }

    pub const fn is_carbohydrate(&self) -> bool {
        self.carbohydrate
    }

    pub fn plan(&self) -> (&'static str, u32, f64) {
        (self.course.model, self.boundary, self.amount)
    }
}

#[derive(Debug)]
pub struct Row {
    pub offset_ms: u32,
    pub native_clock_s: f64,
    /// Core degC, fluid L, heart/min, GFR and urine mL/min, gastric input (g or mL).
    pub values: [f64; 6],
    pub blood_glucose_mg_dl: Option<f64>,
}

#[derive(Debug)]
pub struct Trace {
    pub revision: String,
    pub reference: Vec<Row>,
    pub intake: Vec<Row>,
}

fn finite(raw: &str) -> Option<f64> {
    raw.parse::<f64>().ok().filter(|v| v.is_finite())
}

fn decode(
    bytes: &[u8],
    plan: &Intake,
    amount: f64,
    revision: &str,
) -> Result<Vec<Row>, SimulationError> {
    use SimulationError::InvalidProviderOutput as Invalid;
    let mut lines = std::str::from_utf8(bytes)
        .ok()
        .and_then(|s| s.strip_suffix('\n'))
        .ok_or(Invalid)?
        .split('\n');
    let header = lines.next().ok_or(Invalid)?.split('\t').collect::<Vec<_>>();
    let [
        schema,
        "pulse-4.4.0",
        "4.4.0",
        rev,
        model,
        severity,
        boundary,
        input,
        count,
        BOUNDARY,
    ] = header.as_slice()
    else {
        return Err(Invalid);
    };
    let expected = if plan.carbohydrate {
        "simumonde-native-carbohydrate-course-v1"
    } else {
        "simumonde-native-digestive-intake-v1"
    };
    if *schema != expected
        || *rev != revision
        || *model != plan.course.model
        || finite(severity).map(f64::to_bits) != Some(plan.course.shape.to_bits())
        || boundary.parse::<u32>() != Ok(plan.boundary)
        || finite(input).map(f64::to_bits) != Some(amount.to_bits())
        || count.parse::<usize>() != Ok(plan.course.grid.len())
    {
        return Err(Invalid);
    }
    let mut origin = None;
    let mut results = Vec::with_capacity(plan.course.grid.len());
    for &offset_ms in &plan.course.grid {
        let row: Vec<_> = lines.next().ok_or(Invalid)?.split('\t').collect();
        let ["observation", stamp, clock, values @ ..] = row.as_slice() else {
            return Err(Invalid);
        };
        let native_clock_s = finite(clock).filter(|x| *x >= 0.0).ok_or(Invalid)?;
        let start = *origin.get_or_insert(native_clock_s);
        if stamp.parse::<u32>() != Ok(offset_ms)
            || values.len() != (if plan.carbohydrate { 7 } else { 6 })
            || ((native_clock_s - start) - f64::from(offset_ms) / 1000.0).abs() > 1e-8
        {
            return Err(Invalid);
        }
        let mut parsed = [0.0; 6];
        for (i, value) in values[..6].iter().enumerate() {
            parsed[i] = finite(value).ok_or(Invalid)?;
            if (i > 0 && parsed[i] < 0.0) || ((i == 1 || i == 2) && parsed[i] == 0.0) {
                return Err(Invalid);
            }
        }
        let blood_glucose_mg_dl = if plan.carbohydrate {
            Some(finite(values[6]).filter(|x| *x > 0.0).ok_or(Invalid)?)
        } else {
            None
        };
        results.push(Row {
            offset_ms,
            native_clock_s,
            values: parsed,
            blood_glucose_mg_dl,
        });
        if offset_ms == plan.boundary {
            let item: Vec<_> = lines.next().ok_or(Invalid)?.split('\t').collect();
            let ["input", time, value, state] = item.as_slice() else {
                return Err(Invalid);
            };
            let expected = if amount > 0.0 { "applied" } else { "reference" };
            if time.parse::<u32>() != Ok(offset_ms)
                || *state != expected
                || finite(value).map(f64::to_bits) != Some(amount.to_bits())
            {
                return Err(Invalid);
            }
        }
    }
    let last = plan.course.grid.last().ok_or(Invalid)?;
    if lines.next() != Some(format!("complete\t{last}\t{BOUNDARY}").as_str())
        || lines.next().is_some()
    {
        return Err(Invalid);
    }
    Ok(results)
}

fn paired(reference: &[Row], intake: &[Row], boundary: u32) -> bool {
    reference.len() == intake.len()
        && reference.iter().zip(intake).all(|(a, b)| {
            a.offset_ms == b.offset_ms
                && a.native_clock_s.to_bits() == b.native_clock_s.to_bits()
                && (a.offset_ms > boundary
                    || (a.values.map(f64::to_bits) == b.values.map(f64::to_bits)
                        && a.blood_glucose_mg_dl.map(f64::to_bits)
                            == b.blood_glucose_mg_dl.map(f64::to_bits)))
        })
}

impl Pulse440 {
    pub fn run_digestive_intake(&self, plan: &Intake) -> Result<Trace, SimulationError> {
        let native = self.inspect_native()?;
        let reference = self.execute_intake_arm(plan, 0.0, &native.revision)?;
        let intake = self.execute_intake_arm(plan, plan.amount, &native.revision)?;
        if !paired(&reference, &intake, plan.boundary) {
            return Err(SimulationError::InvalidProviderOutput);
        }
        Ok(Trace {
            revision: native.revision,
            reference,
            intake,
        })
    }
    fn execute_intake_arm(
        &self,
        plan: &Intake,
        amount: f64,
        revision: &str,
    ) -> Result<Vec<Row>, SimulationError> {
        let p = plan.course.profile;
        let sex = if p.sex_model == SexModel::Male {
            "male"
        } else {
            "female"
        };
        let mut probe = Command::new(&self.executable);
        probe
            .current_dir(&self.data_root)
            .arg(if plan.carbohydrate {
                "--carbohydrate-course"
            } else {
                "--digestive-intake"
            })
            .arg(&self.data_root)
            .arg(sex)
            .arg(p.age_years.to_string())
            .arg(p.height_m.to_string())
            .arg(p.weight_kg.to_string())
            .arg(plan.course.model)
            .arg(plan.course.shape.to_string())
            .arg(plan.boundary.to_string())
            .arg(amount.to_string())
            .args(plan.course.grid.iter().map(u32::to_string))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .env("LC_ALL", "C");
        let raw = run_bounded_with_cap(probe, RUN_TIMEOUT, 4096)?;
        decode(&raw, plan, amount, revision)
    }

    pub fn run_digestive_intake_set(&self, plan: &IntakeSet) -> Result<SetTrace, SimulationError> {
        let native = self.inspect_native()?;
        let (reference, arms) = run_set(plan, |arm, amount| {
            self.execute_intake_arm(arm, amount, &native.revision)
        })?;
        Ok(SetTrace {
            revision: native.revision,
            reference,
            arms,
        })
    }
}

pub struct NamedRows {
    pub id: String,
    pub boundary_ms: u32,
    pub amount_ml: f64,
    pub rows: Vec<Row>,
}

pub struct SetTrace {
    pub revision: String,
    pub reference: Vec<Row>,
    pub arms: Vec<NamedRows>,
}

fn run_set<F>(
    set: &IntakeSet,
    mut execute: F,
) -> Result<(Vec<Row>, Vec<NamedRows>), SimulationError>
where
    F: FnMut(&Intake, f64) -> Result<Vec<Row>, SimulationError>,
{
    let (_, first) = set
        .arms
        .first()
        .ok_or(SimulationError::InvalidProviderOutput)?;
    let reference = execute(first, 0.0)?;
    let mut arms = Vec::with_capacity(set.arms.len());
    for (name, plan) in &set.arms {
        let rows = execute(plan, plan.amount)?;
        if !paired(&reference, &rows, plan.boundary) {
            return Err(SimulationError::InvalidProviderOutput);
        }
        arms.push(NamedRows {
            id: name.clone(),
            boundary_ms: plan.boundary,
            amount_ml: plan.amount,
            rows,
        });
    }
    Ok((reference, arms))
}

#[cfg(test)]
mod tests {
    use super::*;
    const DOC: &str = "simumonde-synthetic-digestive-intake-v1\nprofile\tmale\t39\t1.76\t72\ninitial-state\tnone\t0\nwater-input\t1000\t35\nsample\t0\nsample\t1000\nsample\t2000\n";
    const NATIVE: &str = "simumonde-native-digestive-intake-v1\tpulse-4.4.0\t4.4.0\t5e29e5b\tnone\t0\t1000\t35\t3\tboundary-observed-before-input\nobservation\t0\t0\t37\t40\t72\t90\t0\t10\nobservation\t1000\t1\t37\t40\t72\t90\t0\t9\ninput\t1000\t35\tapplied\nobservation\t2000\t2\t37\t40\t72\t90\t0\t44\ncomplete\t2000\tboundary-observed-before-input\n";

    #[test]
    fn intake_requires_causal_boundary_and_exact_native_receipt() {
        let plan = Intake::parse(DOC.as_bytes()).unwrap();
        for bad in [
            DOC.replace("\t1000\t35", "\t2000\t35"),
            DOC.replace("\t35", "\t101"),
            DOC.replace("\t35", "\t0"),
        ] {
            assert!(Intake::parse(bad.as_bytes()).is_err());
        }
        let trace = decode(NATIVE.as_bytes(), &plan, 35., "5e29e5b").unwrap();
        assert_eq!(trace[2].values[5], 44.);
        for bad in [
            NATIVE.replace("\t35\tapplied", "\t36\tapplied"),
            NATIVE.replace("applied", "reference"),
            NATIVE.replace("\t44", "\tNaN"),
        ] {
            assert!(decode(bad.as_bytes(), &plan, 35., "5e29e5b").is_err());
        }
        let before = decode(
            NATIVE.replace("\t0\t9", "\t0\t8").as_bytes(),
            &plan,
            35.,
            "5e29e5b",
        )
        .unwrap();
        assert!(!paired(&trace, &before, plan.boundary));
        let after = decode(
            NATIVE.replace("\t44", "\t45").as_bytes(),
            &plan,
            35.,
            "5e29e5b",
        )
        .unwrap();
        assert!(paired(&trace, &after, plan.boundary));
    }
    #[test]
    fn carbohydrate_course_requires_a_separate_grid_and_a_real_glucose_measurement() {
        let doc = DOC
            .replace(SCHEMA, CARBOHYDRATE_SCHEMA)
            .replace("water-input\t1000\t35", "carbohydrate-input\t1000\t12")
            .replace("sample\t2000", "sample\t120000");
        let plan = Intake::parse(doc.as_bytes()).unwrap();
        assert!(plan.is_carbohydrate());
        assert!(Intake::parse(doc.replace("120000", "120100").as_bytes()).is_err());
        assert!(
            Intake::parse(doc.replace("carbohydrate-input", "water-input").as_bytes()).is_err()
        );
        let native = NATIVE
            .replace("native-digestive-intake", "native-carbohydrate-course")
            .replace("\t35", "\t12")
            .replace("\t2000\t2", "\t120000\t120")
            .replace("complete\t2000", "complete\t120000")
            .replace("\t10\n", "\t10\t95\n")
            .replace("\t9\n", "\t9\t96\n")
            .replace("\t44\n", "\t44\t97\n");
        let trace = decode(native.as_bytes(), &plan, 12.0, "5e29e5b").unwrap();
        assert_eq!(trace[2].blood_glucose_mg_dl, Some(97.0));
        for bad in [
            native.replace("\t97\n", "\n"),
            native.replace("\t97\n", "\tNaN\n"),
        ] {
            assert!(decode(bad.as_bytes(), &plan, 12.0, "5e29e5b").is_err());
        }
    }
}

pub const SET_SCHEMA: &str = "simumonde-synthetic-digestive-intake-set-v1";
const MIN_INPUT_ARMS: usize = 2;
const MAX_INPUT_ARMS: usize = 3;

pub struct IntakeSet {
    arms: Vec<(String, Intake)>,
}

impl IntakeSet {
    pub fn parse(bytes: &[u8]) -> Result<Self, ScenarioError> {
        use ScenarioError::{BadEncoding, BadSchema, BadValue, TooLarge};
        if bytes.len() > MAX_SCENARIO_BYTES {
            return Err(TooLarge);
        }
        let text = std::str::from_utf8(bytes)
            .ok()
            .filter(|x| x.is_ascii())
            .ok_or(BadEncoding)?
            .strip_suffix('\n')
            .ok_or(BadSchema)?;
        let mut lines = text.split('\n').peekable();
        if lines.next() != Some(SET_SCHEMA) {
            return Err(BadSchema);
        }
        let profile = lines.next().ok_or(BadSchema)?;
        let initial = lines.next().ok_or(BadSchema)?;
        let mut declarations = Vec::new();
        while lines.peek().is_some_and(|row| row.starts_with("arm\t")) {
            if declarations.len() == MAX_INPUT_ARMS {
                return Err(BadValue);
            }
            let row = lines
                .next()
                .ok_or(BadSchema)?
                .split('\t')
                .collect::<Vec<_>>();
            let ["arm", id, boundary, amount] = row.as_slice() else {
                return Err(BadSchema);
            };
            let name = id.as_bytes();
            if name.is_empty()
                || name.len() > 24
                || !name[0].is_ascii_lowercase()
                || !name
                    .iter()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-')
                || *id == "reference"
                || declarations.iter().any(|(old, _, _)| old == id)
            {
                return Err(BadValue);
            }
            declarations.push((*id, *boundary, *amount));
        }
        if declarations.len() < MIN_INPUT_ARMS {
            return Err(BadValue);
        }
        let grid = lines.collect::<Vec<_>>().join("\n");
        let mut arms: Vec<(String, Intake)> = Vec::with_capacity(declarations.len());
        for (name, boundary, amount) in declarations {
            let doc = format!(
                "{SCHEMA}\n{profile}\n{initial}\nwater-input\t{boundary}\t{amount}\n{grid}\n"
            );
            let plan = Intake::parse(doc.as_bytes())?;
            if arms.iter().any(|(_, other)| {
                plan.boundary == other.boundary && plan.amount.to_bits() == other.amount.to_bits()
            }) {
                return Err(BadValue);
            }
            arms.push((name.to_owned(), plan));
        }
        Ok(Self { arms })
    }

    pub fn declarations(&self) -> impl Iterator<Item = (&str, u32, f64)> {
        self.arms
            .iter()
            .map(|(name, plan)| (name.as_str(), plan.boundary, plan.amount))
    }
}

#[cfg(test)]
mod set_tests {
    use super::*;
    const SET: &str = "simumonde-synthetic-digestive-intake-set-v1\nprofile\tmale\t39\t1.76\t72\ninitial-state\tnone\t0\narm\tearly\t1000\t30\narm\tlater\t2000\t30\nsample\t0\nsample\t1000\nsample\t2000\nsample\t10000\n";
    #[test]
    fn intake_set_admits_distinct_named_experiments_on_a_shared_grid() {
        let set = IntakeSet::parse(SET.as_bytes()).unwrap();
        assert_eq!(
            set.declarations().collect::<Vec<_>>(),
            [("early", 1000, 30.), ("later", 2000, 30.)]
        );
        for bad in [
            SET.replace("arm\tlater\t2000\t30\n", ""),
            SET.replace("arm\tlater", "arm\tearly"),
            SET.replace("arm\tlater", "arm\treference"),
            SET.replace("arm\tlater", "arm\tLate"),
            SET.replace("2000\t30", "1000\t30.00"),
            SET.replace("2000\t30", "10000\t30"),
            SET.replace("2000\t30", "2000\t-0"),
            SET.replace(
                "sample\t0",
                "arm\tthird\t1000\t40\narm\tfourth\t1000\t50\nsample\t0",
            ),
        ] {
            assert!(IntakeSet::parse(bad.as_bytes()).is_err());
        }
    }
    #[test]
    fn intake_set_uses_one_reference_and_rejects_late_arm_causal_mismatch() {
        let set = IntakeSet::parse(SET.as_bytes()).unwrap();
        let mut calls = Vec::new();
        let rows = |flip: bool| {
            [0, 1000, 2000, 10000]
                .into_iter()
                .map(|t| Row {
                    offset_ms: t,
                    native_clock_s: f64::from(t) / 1000.0,
                    blood_glucose_mg_dl: None,
                    values: [if flip && t == 2000 { 1. } else { 0. }; 6],
                })
                .collect()
        };
        let (_, arms) = run_set(&set, |plan, amount| {
            calls.push((plan.boundary, amount));
            Ok(rows(plan.boundary == 1000 && amount > 0.0))
        })
        .unwrap();
        assert_eq!(calls, [(1000, 0.), (1000, 30.), (2000, 30.)]);
        assert_eq!(
            arms.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(),
            ["early", "later"]
        );
        assert!(run_set(&set, |plan, _| Ok(rows(plan.boundary == 2000))).is_err());
    }
}
