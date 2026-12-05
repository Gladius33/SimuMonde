//! Noninfectious native shunt experiment. The coefficient is not a measured
//! fraction, a treatment, or a clinical estimate.
use std::process::Command;

use crate::{
    Pulse440, RUN_TIMEOUT, SimulationError, asthma_grid, run_bounded_with_cap,
    scenario::ScenarioError,
};

pub const SCHEMA: &str = "simumonde-synthetic-shunt-course-v1";
const NATIVE_SCHEMA: &str = "simumonde-native-shunt-course-v1";

pub struct Plan(asthma_grid::Plan);

impl Plan {
    pub fn parse(bytes: &[u8]) -> Result<Self, ScenarioError> {
        asthma_grid::Plan::parse_named(bytes, SCHEMA, "shunt-window").map(Self)
    }

    pub const fn window(&self) -> (u32, u32, f64) {
        self.0.window()
    }
}

pub type Trace = asthma_grid::Trace<5>;

impl Pulse440 {
    pub fn run_shunt_course(&self, plan: &Plan) -> Result<Trace, SimulationError> {
        let inventory = self.inspect_study_drivers()?;
        if !inventory.advertises("shunt-course") {
            return Err(SimulationError::UnsupportedAction);
        }
        asthma_grid::run_named(&plan.0, NATIVE_SCHEMA, inventory.identity, |applies| {
            let mut probe = Command::new(&self.executable);
            probe
                .current_dir(&self.data_root)
                .arg("--shunt-course")
                .arg(&self.data_root);
            plan.0.args(&mut probe, applies);
            run_bounded_with_cap(probe, RUN_TIMEOUT, 8192)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::NativeProbeInfo;
    const DOC: &str = "simumonde-synthetic-shunt-course-v1\nprofile\tfemale\t43\t1.68\t65\nshunt-window\t1000\t2000\t0.3\nsample\t0\nsample\t1000\nsample\t2000\nsample\t3000\n";
    const NATIVE: &str = "simumonde-native-shunt-course-v1\tpulse-4.4.0\t4.4.0\t5e29e5b\t1000\t2000\t0.3\t20\t4\tsample-before-action\nobservation\t0\t0\t0.98\t95\t44\t42\t5.1\nobservation\t1000\t1\t0.98\t95\t44\t42\t5.1\naction\t1000\t0.3\tapplied\nobservation\t2000\t2\t0.95\t90\t42\t40\t5.2\naction\t2000\t0\twithdrawn\nobservation\t3000\t3\t0.96\t91\t43\t40\t5.2\ncomplete\t3000\tsample-before-action\n";

    #[test]
    fn shunt_course_requires_real_distinct_gas_channels_and_binds_provider() {
        let plan = Plan::parse(DOC.as_bytes()).unwrap();
        let identity = NativeProbeInfo {
            provider: "pulse-4.4.0",
            version: "4.4.0",
            revision: "5e29e5b".into(),
            operations: &[],
            checked_local_layout: "test",
        };
        let decode = |s: &str| {
            asthma_grid::decode_named::<5>(s.as_bytes(), &plan.0, true, &identity, NATIVE_SCHEMA)
        };
        let (_, readings) = decode(NATIVE).unwrap();
        assert_eq!(readings[3].signals, [0.96, 91.0, 43.0, 40.0, 5.2]);
        for bad in [
            NATIVE.replace("\t43\t40\t", "\t40\t"),
            NATIVE.replace("\t43\t40\t", "\tNaN\t40\t"),
            NATIVE.replace("\t0.96\t", "\t1.03\t"),
            NATIVE.replace("withdrawn", "applied"),
            NATIVE.replace("native-shunt-course", "native-asthma-grid"),
        ] {
            assert!(decode(&bad).is_err());
        }
        assert!(Plan::parse(DOC.replace("shunt-window", "asthma-window").as_bytes()).is_err());
    }
}
