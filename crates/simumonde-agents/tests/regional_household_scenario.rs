#![cfg(feature = "legacy-full")]

use simumonde_agents::food_queue::fiscal::RegionalEssentialAdvance;
use simumonde_agents::mobility::{
    MAX_REGIONAL_SCENARIO_RESIDENTS, RegionalHouseholdScenario, RegionalHouseholdScenarioError,
};
use std::path::PathBuf;

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        let t = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "simumonde-central-scale-{}-{t}",
            std::process::id()
        ));
        std::fs::create_dir(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn scaled_real_central_periods_and_sales_resume_identically() {
    let temp = TempDir::new();
    for count in [250, 1_000] {
        let mut live = RegionalHouseholdScenario::seed(count, 351).unwrap();
        let expected_ids: Vec<_> = (1..=count as u32).collect();
        assert_eq!(
            live.world().mobility().population().agent_ids(),
            expected_ids
        );
        let first = live.step(0.5, 1.0).unwrap();
        let RegionalEssentialAdvance::Committed(period) = first.tick.regional else {
            panic!("expected first due regional period at {count}");
        };
        assert_eq!(period.essential.wages[0], 4);
        assert!(
            period
                .regional
                .regional
                .period
                .market
                .cash
                .procurement
                .quantity
                > 0
        );
        assert!(!first.tick.service.served.is_empty());
        assert!(first.tick.schedule.simulated > 8);
        for _ in 1..16 {
            live.step(0.5, 1.0).unwrap();
        }
        let path = temp.0.join(format!("{count}.bin"));
        live.save(&path).unwrap();
        let mut resumed = RegionalHouseholdScenario::reopen(&path, count).unwrap();
        assert_eq!(
            resumed.world().mobility().population().agent_ids(),
            expected_ids
        );
        for _ in 16..60 {
            assert_eq!(
                resumed.step(0.5, 1.0).unwrap(),
                live.step(0.5, 1.0).unwrap()
            );
        }
        assert_eq!(live.link().economy(), resumed.link().economy());
        let uninterrupted = temp.0.join(format!("{count}-live.bin"));
        let restarted = temp.0.join(format!("{count}-reopened.bin"));
        live.save(&uninterrupted).unwrap();
        resumed.save(&restarted).unwrap();
        assert_eq!(
            std::fs::read(uninterrupted).unwrap(),
            std::fs::read(restarted).unwrap()
        );
    }
}

#[test]
fn construction_rejects_out_of_scope_population() {
    for count in [0, 1, MAX_REGIONAL_SCENARIO_RESIDENTS + 1, usize::MAX] {
        assert!(matches!(
            RegionalHouseholdScenario::seed(count, 351),
            Err(RegionalHouseholdScenarioError::Population)
        ));
    }
}
