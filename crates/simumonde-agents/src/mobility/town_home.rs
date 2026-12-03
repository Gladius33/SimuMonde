//! Ordinary employment transitions for the scheduled town; no fiscal or journal effects.

use super::{MobilityWorld, valid_household_employment};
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

/// A staffed role with an explicit configured building.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HouseholdJobAssignment {
    pub job: u8,
    pub employer: u8,
    pub building: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HouseholdJobAssignmentEffect {
    Assigned,
    Unchanged,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HouseholdJobAssignmentError {
    Slot,
    Workplace,
    Identity,
    ActiveWork,
    AccruedWork,
}

impl MobilityWorld {
    /// Hire or reassign an ordinary resident into a configured role. The
    /// caller declares market buildings in primary/east order and is responsible
    /// for the employer's hiring authority. This does not open a business or
    /// move, pay or accrue work for the resident. Their normal decision becomes
    /// due at the current clock; a closed workplace still cannot be chosen.
    pub fn assign_household_job(
        &mut self,
        slot: usize,
        role: HouseholdJobAssignment,
        workplaces: &mut [Option<usize>],
        markets: [usize; 2],
    ) -> Result<HouseholdJobAssignmentEffect, HouseholdJobAssignmentError> {
        use HouseholdJobAssignmentEffect::{Assigned, Unchanged};
        use HouseholdJobAssignmentError::{AccruedWork, ActiveWork, Identity, Slot, Workplace};
        let m = &self.mobility;
        if slot >= m.population.count() {
            return Err(Slot);
        }
        self.workplace_places(workplaces).map_err(|_| Workplace)?;
        if markets[0] == markets[1]
            || markets
                .into_iter()
                .any(|building| m.occupancy.building_load(building).is_none())
            || m.occupancy
                .configured_places()
                .nth(role.building)
                .is_none_or(|(r, _)| {
                    !crate::decision_transaction::Place {
                        x: r.x,
                        y: r.y,
                        width: r.width,
                        height: r.height,
                    }
                    .valid()
                })
        {
            return Err(Workplace);
        }
        if role.job == 0
            || !valid_household_employment(role.job, role.employer, Some(role.building), markets)
            || (role.job != 3 && markets.contains(&role.building))
        {
            return Err(Identity);
        }
        let p = &m.population;
        if p.jobs[slot] == role.job && p.employer[slot] == role.employer {
            // Moving an unchanged employer's workplace is a different
            // operation: it must not masquerade as an idempotent hire.
            return if workplaces[slot] == Some(role.building) {
                Ok(Unchanged)
            } else {
                Err(Identity)
            };
        }
        if p.activity[slot] == Activity::Work as u8 {
            return Err(ActiveWork);
        }
        if p.work_seconds[slot] > 0.0 {
            return Err(AccruedWork);
        }
        self.publish_household_job(slot, role.job, role.employer);
        workplaces[slot] = Some(role.building);
        Ok(Assigned)
    }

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
        self.publish_household_job(slot, 0, 0);
        workplaces[slot] = None;
        Ok(HouseholdJobRelease::Released)
    }

    fn publish_household_job(&mut self, slot: usize, job: u8, employer: u8) {
        self.mobility.occupancy.cancel(slot as u32);
        let p = &mut self.mobility.population;
        p.jobs[slot] = job;
        p.employer[slot] = employer;
        p.activity[slot] = 0;
        p.next_decision[slot] = self.time;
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
            use std::sync::atomic::{AtomicU64, Ordering};
            static NEXT: AtomicU64 = AtomicU64::new(0);
            for _ in 0..128 {
                let serial = NEXT.fetch_add(1, Ordering::Relaxed);
                let dir = std::env::temp_dir().join(format!(
                    "simumonde-home-job-{}-{t}-{serial}",
                    std::process::id()
                ));
                match std::fs::create_dir(&dir) {
                    Ok(()) => return Self(dir),
                    Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {}
                    Err(err) => panic!("cannot create test directory: {err}"),
                }
            }
            panic!("could not allocate a unique test directory")
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn concurrent_home_tests_reserve_distinct_directories() {
        let start = std::sync::Arc::new(std::sync::Barrier::new(8));
        let children: Vec<_> = (0..8)
            .map(|_| {
                let start = start.clone();
                std::thread::spawn(move || {
                    start.wait();
                    TempDir::new()
                })
            })
            .collect();
        let dirs: Vec<_> = children.into_iter().map(|t| t.join().unwrap()).collect();
        let paths: std::collections::BTreeSet<_> = dirs.iter().map(|dir| &dir.0).collect();
        assert_eq!(paths.len(), dirs.len());
        assert!(paths.iter().all(|path| path.is_dir()));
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
    #[test]
    fn archived_hire_and_reassignment_move_from_home_after_town_reopen() {
        use HouseholdJobAssignmentEffect::{Assigned, Unchanged};
        use HouseholdJobAssignmentError::{AccruedWork, ActiveWork, Identity, Workplace};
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
        let fixture = include_str!("../../../../fixtures/household-job-assignment-v0.4.126.tsv");
        for case in ["farm", "east", "working", "accrued", "wrong"] {
            let [x, y] = if case == "east" {
                [1790.0, 840.0]
            } else {
                [580.0, 480.0]
            };
            let mut p = LegacyPopulation::new(2, 1).unwrap();
            p.x.copy_from_slice(&[x, 100.0]);
            p.y.copy_from_slice(&[y, 100.0]);
            p.goal_x.copy_from_slice(&[x, 100.0]);
            p.goal_y.copy_from_slice(&[y, 100.0]);
            p.home_x[0] = x;
            p.home_y[0] = y;
            p.route_count.fill(0);
            p.route_cursor.fill(0);
            p.activity.fill(Activity::Rest as u8);
            if case == "working" {
                p.activity[0] = Activity::Work as u8;
            }
            let employed = matches!(case, "east" | "working" | "accrued");
            p.jobs.copy_from_slice(&[u8::from(employed), 0]);
            p.employer.copy_from_slice(&p.jobs);
            p.health.fill(100);
            p.energy.fill(60);
            p.social.fill(35);
            p.hunger.fill(0);
            p.work_seconds[0] = if case == "accrued" { 0.25 } else { 0.0 };
            p.next_decision.fill(29_800.0);
            let mut world = MobilityWorld::from_initial_mobility(
                Mobility::new(p, RoadNetwork::default(), &buildings).unwrap(),
            );
            world.set_observer([f64::from(x), f64::from(y)]).unwrap();
            let mut workplaces = [employed.then_some(0), None];
            let mut control = Accounts::new();
            let mut restarted =
                MobilityWorld::new(2, 336, RoadNetwork::default(), &buildings).unwrap();
            let mut resumed_accounts = Accounts::new();
            let mut restored = vec![];
            let (job, employer, building) = match case {
                "farm" => (1, 1, 0),
                "east" => (3, 5, 2),
                "wrong" => (3, 4, 1),
                _ => (3, 3, 1),
            };
            let role = HouseholdJobAssignment {
                job,
                employer,
                building,
            };
            let before = observe(&world, true);
            assert_eq!(
                world.assign_household_job(
                    0,
                    HouseholdJobAssignment {
                        building: 9,
                        ..role
                    },
                    &mut workplaces,
                    [1, 2]
                ),
                Err(Workplace)
            );
            assert_eq!(
                world.assign_household_job(
                    0,
                    HouseholdJobAssignment {
                        job: 3,
                        employer: 5,
                        building: 1
                    },
                    &mut workplaces,
                    [1, 2]
                ),
                Err(Identity)
            );
            assert_eq!(observe(&world, true), before);
            assert_eq!(workplaces, [employed.then_some(0), None]);

            for line in fixture.lines().filter(|row| row.starts_with(case)) {
                let (_, row) = line.split_once('\t').unwrap();
                let (phase, raw) = row.split_once('\t').unwrap();
                let expected: Vec<f64> = raw.split('\t').map(|col| col.parse().unwrap()).collect();
                let success = match phase {
                    "command" => {
                        let outcome = world.assign_household_job(0, role, &mut workplaces, [1, 2]);
                        assert_eq!(
                            outcome,
                            match case {
                                "working" => Err(ActiveWork),
                                "accrued" => Err(AccruedWork),
                                "wrong" => Err(Identity),
                                _ => Ok(Assigned),
                            }
                        );
                        outcome.is_ok()
                    }
                    "repeat" => {
                        assert_eq!(
                            world.assign_household_job(0, role, &mut workplaces, [1, 2]),
                            Ok(Unchanged)
                        );
                        assert_eq!(workplaces, [Some(building), None]);
                        let temp = TempDir::new();
                        let path = temp.0.join("hire.bin");
                        let (outlets, aid) = control.bind();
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
                        control.step(&mut world, &workplaces);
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
            assert_eq!((control.a.sales, control.b.sales), (0, 0));
        }
        assert_eq!(fixture.lines().count(), 14);
    }
}
