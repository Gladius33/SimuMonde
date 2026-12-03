//! Ordinary employment exit for the scheduled town; no fiscal or journal effects.

use super::MobilityWorld;
use crate::decision::Activity;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HouseholdJobRelease {
    Released,
    AlreadyUnemployed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HouseholdJobReleaseError {
    Slot,
    Workplace,
    ActiveWork,
    AccruedWork,
}

impl MobilityWorld {
    /// Relinquish a resident's ordinary job without discarding unsettled work.
    /// This clears the workplace binding and obsolete admission requests, and
    /// makes the next scheduled decision due now while preserving position and
    /// route. At night the ordinary decision rule chooses the resident's home.
    ///
    /// The caller retains the assignment vector. No payment, wage debt,
    /// firm staffing policy, or journal is changed by this operation.
    pub fn release_household_job(
        &mut self,
        slot: usize,
        workplaces: &mut [Option<usize>],
    ) -> Result<HouseholdJobRelease, HouseholdJobReleaseError> {
        use HouseholdJobReleaseError::{AccruedWork, ActiveWork, Slot, Workplace};
        if slot >= self.mobility.population.count() {
            return Err(Slot);
        }
        self.workplace_places(workplaces).map_err(|_| Workplace)?;
        let p = &mut self.mobility.population;
        if p.jobs[slot] == 0 && p.employer[slot] == 0 {
            return Ok(HouseholdJobRelease::AlreadyUnemployed);
        }
        if p.activity[slot] == Activity::Work as u8 {
            return Err(ActiveWork);
        }
        if p.work_seconds[slot] > 0.0 {
            return Err(AccruedWork);
        }
        self.mobility.occupancy.cancel(slot as u32);
        p.jobs[slot] = 0;
        p.employer[slot] = 0;
        p.activity[slot] = 0;
        p.next_decision[slot] = self.time;
        workplaces[slot] = None;
        Ok(HouseholdJobRelease::Released)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::LegacyPopulation;
    use crate::decision_transaction::{DecisionPlaces, Place};
    use crate::food_queue::{FoodAid, FoodMarket, FoodQueue};
    use crate::mobility::{DecisionFrame, HouseholdMarketOutlet, Mobility};
    use crate::occupancy::Rectangle;
    use crate::road::RoadNetwork;

    const PARK: Place = Place {
        x: 950.0,
        y: 265.0,
        width: 205.0,
        height: 160.0,
    };
    const FRAME: DecisionFrame = DecisionFrame {
        places: DecisionPlaces {
            workplace: None,
            clinic: None,
            food: None,
            park: PARK,
            has_admission_request: false,
            alternative_market_exists: false,
            selected_market_changed: false,
        },
        current_market: PARK,
        market_open: false,
        market_has_stock: false,
        market_accessible: false,
        food_waiting: false,
    };

    struct Accounts {
        a: FoodMarket,
        b: FoodMarket,
        qa: FoodQueue,
        qb: FoodQueue,
        aid: FoodAid,
    }

    impl Accounts {
        fn new() -> Self {
            let market = FoodMarket {
                stock: 1,
                price: 3,
                cash: 0,
                sales: 0,
                ledger_seq: 0,
            };
            Self {
                a: market,
                b: market,
                qa: FoodQueue::default(),
                qb: FoodQueue::default(),
                aid: FoodAid {
                    treasury: 0,
                    spent: 0,
                    household_transfers: 0,
                },
            }
        }

        fn bind(&mut self) -> ([HouseholdMarketOutlet<'_>; 2], &mut FoodAid) {
            (
                [
                    HouseholdMarketOutlet {
                        building: 1,
                        queue: &mut self.qa,
                        market: &mut self.a,
                    },
                    HouseholdMarketOutlet {
                        building: 2,
                        queue: &mut self.qb,
                        market: &mut self.b,
                    },
                ],
                &mut self.aid,
            )
        }

        fn step(&mut self, world: &mut MobilityWorld, workplaces: &[Option<usize>]) {
            let (outlets, aid) = self.bind();
            let (_, reports) = world
                .step_household_town(0.1, 1.0, &[FRAME; 2], workplaces, outlets, aid)
                .unwrap();
            assert!(reports.iter().all(|report| report.served.is_empty()));
        }
    }

    struct TempDir(std::path::PathBuf);

    impl TempDir {
        fn new() -> Self {
            let t = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let dir =
                std::env::temp_dir().join(format!("simumonde-home-job-{}-{t}", std::process::id()));
            std::fs::create_dir(&dir).unwrap();
            Self(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn observe(world: &MobilityWorld, success: bool) -> [f64; 13] {
        let p = world.mobility.population();
        [
            f64::from(u8::from(success)),
            world.tick() as f64,
            world.time(),
            f64::from(p.jobs[0]),
            f64::from(p.employer[0]),
            f64::from(p.activity[0]),
            f64::from(p.goal_x[0]),
            f64::from(p.goal_y[0]),
            f64::from(p.x[0]),
            f64::from(p.y[0]),
            f64::from(p.route_count[0]),
            p.next_decision[0],
            f64::from(p.work_seconds[0]),
        ]
    }

    #[test]
    fn archived_ordinary_job_release_returns_home_after_town_reopen() {
        let buildings = [
            (
                Rectangle {
                    x: 420.0,
                    y: 340.0,
                    width: 200.0,
                    height: 130.0,
                },
                20,
            ),
            (
                Rectangle {
                    x: 830.0,
                    y: 850.0,
                    width: 190.0,
                    height: 120.0,
                },
                20,
            ),
            (
                Rectangle {
                    x: 1800.0,
                    y: 780.0,
                    width: 190.0,
                    height: 120.0,
                },
                20,
            ),
        ];
        let fixture = include_str!("../../../../fixtures/household-job-release-v0.4.126.tsv");
        for case in ["ordinary", "working", "accrued", "already-free"] {
            let mut p = LegacyPopulation::new(2, 1).unwrap();
            p.x.copy_from_slice(&[500.0, 100.0]);
            p.y.copy_from_slice(&[400.0, 100.0]);
            p.goal_x.copy_from_slice(&[600.0, 100.0]);
            p.goal_y.copy_from_slice(&[410.0, 100.0]);
            p.home_x[0] = 570.0;
            p.home_y[0] = 470.0;
            p.route_count.fill(0);
            p.route_cursor.fill(0);
            p.activity.copy_from_slice(&[
                if case == "working" {
                    Activity::Work
                } else {
                    Activity::Social
                } as u8,
                Activity::Rest as u8,
            ]);
            p.jobs
                .copy_from_slice(&[u8::from(case != "already-free"), 0]);
            p.employer.copy_from_slice(&p.jobs);
            p.health.fill(100);
            p.energy.fill(60);
            p.social.fill(35);
            p.hunger.fill(0);
            p.work_seconds[0] = if case == "accrued" { 0.25 } else { 0.0 };
            p.next_decision.fill(80_260.0);
            p.last_update.fill(79_260.0);
            let mut world = MobilityWorld::from_initial_mobility(
                Mobility::new(p, RoadNetwork::default(), &buildings).unwrap(),
            );
            world.set_observer([500.0, 400.0]).unwrap();
            world.time = 79_260.0;
            let mut workplaces = [(case != "already-free").then_some(0), None];
            let mut accounts = Accounts::new();
            let mut restarted =
                MobilityWorld::new(2, 330, RoadNetwork::default(), &buildings).unwrap();
            let mut resumed_accounts = Accounts::new();
            let mut restored = vec![];

            assert_eq!(
                world.release_household_job(0, &mut [Some(0), Some(4)]),
                Err(HouseholdJobReleaseError::Workplace)
            );
            for row in fixture.lines().filter(|row| row.starts_with(case)) {
                let (_, row) = row.split_once('\t').unwrap();
                let (phase, raw) = row.split_once('\t').unwrap();
                let expected: Vec<f64> = raw.split('\t').map(|col| col.parse().unwrap()).collect();
                let success = match phase {
                    "command" => {
                        let outcome = world.release_household_job(0, &mut workplaces);
                        assert_eq!(
                            outcome,
                            match case {
                                "working" => Err(HouseholdJobReleaseError::ActiveWork),
                                "accrued" => Err(HouseholdJobReleaseError::AccruedWork),
                                "already-free" => Ok(HouseholdJobRelease::AlreadyUnemployed),
                                _ => Ok(HouseholdJobRelease::Released),
                            }
                        );
                        outcome.is_ok()
                    }
                    "repeat" => {
                        assert_eq!(
                            world.release_household_job(0, &mut workplaces),
                            Ok(HouseholdJobRelease::AlreadyUnemployed)
                        );
                        assert_eq!(workplaces, [None; 2]);
                        let temp = TempDir::new();
                        let path = temp.0.join("town.bin");
                        let (outlets, aid) = accounts.bind();
                        world
                            .save_household_town_file(&path, &workplaces, &outlets, aid)
                            .unwrap();
                        let (outlets, aid) = resumed_accounts.bind();
                        restored = restarted
                            .recover_household_town_file(&path, outlets, aid)
                            .unwrap();
                        assert_eq!(restored, workplaces);
                        assert_eq!(observe(&restarted, true), observe(&world, true));
                        true
                    }
                    _ => {
                        accounts.step(&mut world, &workplaces);
                        resumed_accounts.step(&mut restarted, &restored);
                        assert_eq!(observe(&restarted, true), observe(&world, true));
                        true
                    }
                };
                assert_eq!(
                    observe(&world, success).as_slice(),
                    expected,
                    "{case} {phase}"
                );
            }
            assert_eq!((accounts.a.sales, accounts.b.sales), (0, 0));
        }
        assert_eq!(fixture.lines().count(), 9);
    }
}
