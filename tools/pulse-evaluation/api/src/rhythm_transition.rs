//! Paired native observations after a fixed fictional sinus rhythm transition.
//! Separate engine command receipt from the engine's readback classification.
use std::process::Command;

use crate::{
    Pulse440, RUN_TIMEOUT, SimulationError, asthma_grid, run_bounded_with_cap,
    scenario::{MAX_SCENARIO_BYTES, ScenarioError},
};

pub const SCHEMA: &str = "simumonde-synthetic-sinus-rhythm-transition-v1";
pub const DRIVER: &str = "sinus-rhythm-transition";
const NATIVE: &str = "simumonde-native-sinus-rhythm-transition-v1";
const HORIZON_MS: u32 = 420000;
pub const SIGNALS: [(&str, &str); 7] = [
    ("oxygen-saturation", "fraction"),
    ("heart-rate", "1/min"),
    ("mean-arterial-pressure", "mmHg"),
    ("cardiac-output", "L/min"),
    ("central-venous-pressure", "mmHg"),
    ("stroke-volume", "mL"),
    ("reported-rhythm", "model-category"),
];

pub fn rhythm_label(code: f64) -> Result<&'static str, SimulationError> {
    match code.to_bits() {
        x if x == 0.0_f64.to_bits() => Ok("normal-sinus"),
        x if x == 1.0_f64.to_bits() => Ok("sinus-bradycardia"),
        x if x == 2.0_f64.to_bits() => Ok("sinus-tachycardia"),
        x if x == 3.0_f64.to_bits() => Ok("other-model-category"),
        _ => Err(SimulationError::InvalidProviderOutput),
    }
}

pub struct Plan(asthma_grid::Plan);

impl Plan {
    pub fn parse(bytes: &[u8]) -> Result<Self, ScenarioError> {
        use ScenarioError::{BadSchema, TooLarge};
        if bytes.len() > MAX_SCENARIO_BYTES {
            return Err(TooLarge);
        }
        let raw = std::str::from_utf8(bytes).map_err(|_| BadSchema)?;
        let mut lines = raw.splitn(4, '\n');
        if lines.next() != Some(SCHEMA) {
            return Err(BadSchema);
        }
        let profile = lines.next().ok_or(BadSchema)?;
        let window = lines.next().ok_or(BadSchema)?;
        let parts = window.split('\t').collect::<Vec<_>>();
        let ["rhythm-window", _, _] = parts.as_slice() else {
            return Err(BadSchema);
        };
        let samples = lines.next().ok_or(BadSchema)?;
        // Arm selector is private on the shared native causal wire.
        let lowered = format!("{SCHEMA}\n{profile}\n{window}\t0.5\n{samples}");
        asthma_grid::Plan::parse_named_with_horizon(
            lowered.as_bytes(),
            SCHEMA,
            "rhythm-window",
            HORIZON_MS,
        )
        .map(Self)
    }

    pub fn window(&self) -> (u32, u32) {
        let (onset, reset, _) = self.0.window();
        (onset, reset)
    }
}

pub type Trace = asthma_grid::Trace<7>;

impl Pulse440 {
    pub fn run_rhythm_transition(&self, plan: &Plan) -> Result<Trace, SimulationError> {
        let inventory = self.inspect_study_drivers()?;
        if !inventory.advertises(DRIVER) {
            return Err(SimulationError::UnsupportedAction);
        }
        let measured = asthma_grid::run_named(&plan.0, NATIVE, inventory.identity, |applies| {
            let mut probe = Command::new(&self.executable);
            probe
                .current_dir(&self.data_root)
                .arg("--sinus-rhythm-transition")
                .arg(&self.data_root);
            plan.0.args(&mut probe, applies);
            run_bounded_with_cap(probe, RUN_TIMEOUT, 8192)
        })?;
        for row in measured.reference.iter().chain(&measured.asthma) {
            rhythm_label(row.signals[6])?;
        }
        Ok(measured)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const DOC: &str = "simumonde-synthetic-sinus-rhythm-transition-v1\nprofile\tfemale\t43\t1.68\t65\nrhythm-window\t30000\t150000\nsample\t0\nsample\t30000\nsample\t150000\nsample\t390000\n";

    #[test]
    fn rhythm_window_checks_sampled_commands_and_reads_native_category_separately() {
        assert_eq!(
            Plan::parse(DOC.as_bytes()).unwrap().window(),
            (30000, 150000)
        );
        for change in [
            DOC.replace("390000", "421000"),
            DOC.replace("sample\t150000\n", ""),
            DOC.replace("150000\nsample", "150000\t0.5\nsample"),
            DOC.replace("sample\t390000", "sample\t200000\nsample\t199900"),
        ] {
            assert!(Plan::parse(change.as_bytes()).is_err());
        }
        assert_eq!(rhythm_label(2.0).unwrap(), "sinus-tachycardia");
        assert_eq!(rhythm_label(3.0).unwrap(), "other-model-category");
        assert!(rhythm_label(3.5).is_err());
        assert!(rhythm_label(f64::NAN).is_err());
        assert!(rhythm_label(-0.0).is_err());
    }
}
