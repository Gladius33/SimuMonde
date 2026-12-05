//! Declared external airway event and measured synthetic observations.
//! This is an optional pinned Pulse adapter, not disease prognosis or therapy.
use std::process::{Command, Stdio};

use crate::{
    NativeAdapter, Pulse440, RUN_TIMEOUT, SexModel, SimulationError, SimulationProvider,
    SyntheticProfile, run_bounded_with_cap,
    scenario::{MAX_SCENARIO_BYTES, ScenarioError, profile},
};

mod support;
pub use support::{
    ALTERNATE_SUPPORT, AirwaySetTrace, AirwaySupportComparison, AirwaySupportSet,
    AirwaySupportTrace, SHOWCASE_SUPPORT, SUPPORT_SCHEMA, SUPPORT_SET_SCHEMA, VIRTUAL_SUPPORT,
};

pub const SCHEMA: &str = "simumonde-synthetic-airway-transition-v1";
pub const EVENT: &str = "pulse-airway-obstruction-v1";
pub(crate) const TICK_MS: u32 = 20;
pub(crate) const LIMIT_MS: u32 = 60_000;
pub(crate) const MAX_SAMPLES: usize = 16;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AirwayEvent {
    None,
    Obstruction,
}

impl AirwayEvent {
    pub fn id(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Obstruction => EVENT,
        }
    }
}

pub struct AirwayPlan {
    profile: SyntheticProfile,
    event: AirwayEvent,
    onset_ms: u32,
    level: f64,
    grid: Vec<u32>,
}

pub(crate) fn offset(s: &str) -> Result<u32, ScenarioError> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return Err(ScenarioError::BadValue);
    }
    s.parse::<u32>()
        .ok()
        .filter(|t| *t <= LIMIT_MS && t.is_multiple_of(TICK_MS))
        .ok_or(ScenarioError::BadValue)
}

impl AirwayPlan {
    pub fn parse(bytes: &[u8]) -> Result<Self, ScenarioError> {
        use ScenarioError::{BadEncoding, BadSchema, BadValue, TooLarge};
        if bytes.len() > MAX_SCENARIO_BYTES {
            return Err(TooLarge);
        }
        let text = std::str::from_utf8(bytes)
            .ok()
            .filter(|text| text.is_ascii())
            .ok_or(BadEncoding)?
            .strip_suffix('\n')
            .ok_or(BadSchema)?;
        let mut lines = text.split('\n');
        if lines.next() != Some(SCHEMA) {
            return Err(BadSchema);
        }
        let profile = profile(lines.next().ok_or(BadSchema)?)?;
        if !(18.0..=65.0).contains(&profile.age_years)
            || !(1.0..=2.5).contains(&profile.height_m)
            || !(30.0..=200.0).contains(&profile.weight_kg)
        {
            return Err(BadValue);
        }
        let event_row: Vec<_> = lines.next().ok_or(BadSchema)?.split('\t').collect();
        let ["event", event_id, onset, magnitude] = event_row.as_slice() else {
            return Err(BadSchema);
        };
        let event = match *event_id {
            "none" => AirwayEvent::None,
            EVENT => AirwayEvent::Obstruction,
            _ => return Err(BadValue),
        };
        let onset_ms = offset(onset)?;
        let level = magnitude.parse::<f64>().map_err(|_| BadValue)?;
        if onset_ms == 0
            || !(0.0..=0.5).contains(&level)
            || level.is_sign_negative()
            || (event == AirwayEvent::None) != (level == 0.0)
        {
            return Err(BadValue);
        }
        let mut grid = Vec::new();
        for row in lines {
            let parts: Vec<_> = row.split('\t').collect();
            let ["sample", t] = parts.as_slice() else {
                return Err(BadSchema);
            };
            let t = offset(t)?;
            if grid.len() == MAX_SAMPLES || grid.last().is_some_and(|last| t <= *last) {
                return Err(BadValue);
            }
            grid.push(t);
        }
        if grid.len() < 3
            || grid.first() != Some(&0)
            || grid.last().is_none_or(|last| *last <= onset_ms)
            || grid.binary_search(&onset_ms).is_err()
        {
            return Err(BadValue);
        }
        Ok(Self {
            profile,
            event,
            onset_ms,
            level,
            grid,
        })
    }

    pub fn event(&self) -> AirwayEvent {
        self.event
    }

    pub fn onset_ms(&self) -> u32 {
        self.onset_ms
    }

    pub fn normalized_level(&self) -> f64 {
        self.level
    }
}

#[derive(Clone, Copy, Debug)]
pub struct AirwayObservation {
    pub offset_ms: u32,
    pub native_clock_s: f64,
    pub modeled_blood_oxygen_saturation: f64,
    pub heart_rate_per_min: f64,
    pub respiration_per_min: f64,
    pub tidal_volume_ml: f64,
}

#[derive(Debug)]
pub struct AirwayTrace {
    pub revision: String,
    pub event_accepted: bool,
    pub observations: Vec<AirwayObservation>,
}

fn nonnegative(token: &str) -> Result<f64, SimulationError> {
    token
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite() && !value.is_sign_negative())
        .ok_or(SimulationError::InvalidProviderOutput)
}

fn decode(bytes: &[u8], plan: &AirwayPlan, revision: &str) -> Result<AirwayTrace, SimulationError> {
    decode_native_observations(bytes, plan, revision, None)
}

fn decode_native_observations(
    bytes: &[u8],
    plan: &AirwayPlan,
    revision: &str,
    modeled_pause_after_ms: Option<u32>,
) -> Result<AirwayTrace, SimulationError> {
    use SimulationError::{InvalidProviderOutput as Invalid, UnexpectedProvider};
    let text = std::str::from_utf8(bytes)
        .ok()
        .and_then(|line| line.strip_suffix('\n'))
        .ok_or(Invalid)?;
    let mut rows = text.split('\n');
    let head: Vec<_> = rows.next().ok_or(Invalid)?.split('\t').collect();
    let [
        "simumonde-native-airway-transition-v1",
        "pulse-4.4.0",
        "4.4.0",
        got,
        event,
        onset,
        level,
        count,
        "boundary-observed-before-event",
    ] = head.as_slice()
    else {
        return Err(Invalid);
    };
    if *got != revision || !NativeAdapter::Pulse.accepts_revision(got) {
        return Err(UnexpectedProvider);
    }
    if *event != plan.event.id()
        || onset.parse::<u32>() != Ok(plan.onset_ms)
        || nonnegative(level)?.to_bits() != plan.level.to_bits()
        || count.parse::<usize>() != Ok(plan.grid.len())
    {
        return Err(Invalid);
    }
    let mut observations: Vec<AirwayObservation> = Vec::with_capacity(plan.grid.len());
    for &offset_ms in &plan.grid {
        let row: Vec<_> = rows.next().ok_or(Invalid)?.split('\t').collect();
        let [
            "observation",
            offset,
            clock,
            oxygen,
            heart,
            respirations,
            tidal,
        ] = row.as_slice()
        else {
            return Err(Invalid);
        };
        let native_clock_s = nonnegative(clock)?;
        let modeled_blood_oxygen_saturation = nonnegative(oxygen)?;
        let heart_rate_per_min = nonnegative(heart)?;
        let respiration_per_min = nonnegative(respirations)?;
        let tidal_volume_ml = nonnegative(tidal)?;
        let origin = observations
            .first()
            .map_or(native_clock_s, |v| v.native_clock_s);
        if offset.parse::<u32>() != Ok(offset_ms)
            || ((native_clock_s - origin) - f64::from(offset_ms) / 1000.0).abs() > 1e-8
            || observations
                .last()
                .is_some_and(|v| native_clock_s <= v.native_clock_s)
            || modeled_blood_oxygen_saturation > 1.0
            || heart_rate_per_min == 0.0
            || (modeled_pause_after_ms.is_none_or(|t| offset_ms <= t)
                && [respiration_per_min, tidal_volume_ml].contains(&0.0))
        {
            return Err(Invalid);
        }
        observations.push(AirwayObservation {
            offset_ms,
            native_clock_s,
            modeled_blood_oxygen_saturation,
            heart_rate_per_min,
            respiration_per_min,
            tidal_volume_ml,
        });
    }
    let receipt: Vec<_> = rows.next().ok_or(Invalid)?.split('\t').collect();
    let ["complete", end, kind] = receipt.as_slice() else {
        return Err(Invalid);
    };
    let event_accepted = plan.event == AirwayEvent::Obstruction;
    let expected_kind = if event_accepted {
        "event-accepted"
    } else {
        "no-event"
    };
    if end.parse::<u32>().ok() != plan.grid.last().copied()
        || *kind != expected_kind
        || rows.next().is_some()
    {
        return Err(Invalid);
    }
    Ok(AirwayTrace {
        revision: revision.to_owned(),
        event_accepted,
        observations,
    })
}

impl Pulse440 {
    /// Executes the verified explicit synthetic plan without accepting host
    /// configuration from the scenario bytes. Unconfirmed output is refused.
    pub fn run_airway_transition(&self, plan: &AirwayPlan) -> Result<AirwayTrace, SimulationError> {
        let info = self.inspect_native()?;
        let p = plan.profile;
        let sex = match p.sex_model {
            SexModel::Male => "male",
            SexModel::Female => "female",
        };
        let mut command = Command::new(&self.executable);
        command
            .current_dir(&self.data_root)
            .arg("--airway-transition")
            .arg(&self.data_root)
            .arg(sex)
            .arg(p.age_years.to_string())
            .arg(p.height_m.to_string())
            .arg(p.weight_kg.to_string())
            .arg(plan.event.id())
            .arg(plan.onset_ms.to_string())
            .arg(plan.level.to_string())
            .args(plan.grid.iter().map(u32::to_string))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .env("LC_ALL", "C");
        let raw = run_bounded_with_cap(command, RUN_TIMEOUT, 4096)?;
        decode(&raw, plan, &info.revision)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const REQUEST: &str = "simumonde-synthetic-airway-transition-v1\nprofile\tmale\t39\t1.76\t72\nevent\tpulse-airway-obstruction-v1\t1000\t0.35\nsample\t0\nsample\t1000\nsample\t2000\n";
    const RECEIPT: &str = "simumonde-native-airway-transition-v1\tpulse-4.4.0\t4.4.0\t5e29e5b\tpulse-airway-obstruction-v1\t1000\t0.35\t3\tboundary-observed-before-event\nobservation\t0\t5\t0.97\t70\t12\t493\nobservation\t1000\t6\t0.97\t70\t12\t493\nobservation\t2000\t7\t0.96\t70\t12\t492\ncomplete\t2000\tevent-accepted\n";

    #[test]
    fn caller_declares_a_supported_onset_and_grid_before_loading_any_model() {
        let plan = AirwayPlan::parse(REQUEST.as_bytes()).unwrap();
        assert_eq!(plan.event(), AirwayEvent::Obstruction);
        for bad in [
            REQUEST.replace(EVENT, "unsupported"),
            REQUEST.replace("1000\t0.35", "999\t0.35"),
            REQUEST.replace("1000\t0.35", "1000\tNaN"),
            REQUEST.replace("1000\t0.35", "1000\t-0"),
            REQUEST.replace("sample\t2000", "sample\t1000"),
            REQUEST.replace("sample\t1000", "sample\t1020"),
            REQUEST.replace("sample\t2000", "sample\t60020"),
            REQUEST.replace("sample\t2000", "path\t/etc/binary"),
        ] {
            assert!(AirwayPlan::parse(bad.as_bytes()).is_err());
        }
        let control = REQUEST.replace(&format!("{EVENT}\t1000\t0.35"), "none\t1000\t0");
        assert_eq!(
            AirwayPlan::parse(control.as_bytes()).unwrap().event(),
            AirwayEvent::None
        );
    }

    #[test]
    fn native_output_requires_the_exact_event_grid_revision_and_completion() {
        let plan = AirwayPlan::parse(REQUEST.as_bytes()).unwrap();
        let t = decode(RECEIPT.as_bytes(), &plan, "5e29e5b").unwrap();
        assert!(t.event_accepted);
        assert_eq!(t.observations.len(), 3);
        assert_eq!(t.observations[2].modeled_blood_oxygen_saturation, 0.96);
        assert!(decode(RECEIPT.as_bytes(), &plan, "0000000").is_err());
        for malformed in [
            RECEIPT.replace("0.35", "0.36"),
            RECEIPT.replace("boundary-observed-before-event", "unknown-order"),
            RECEIPT.replace("\t7\t0.96", "\t6\t0.96"),
            RECEIPT.replace("\t0.96\t", "\t1.1\t"),
            RECEIPT.replace("event-accepted", "no-event"),
            RECEIPT.replace("complete\t2000\tevent-accepted\n", ""),
        ] {
            assert!(decode(malformed.as_bytes(), &plan, "5e29e5b").is_err());
        }
    }
}
