//! One scheduled owner for ordinary workplace and two-market household behavior.

use super::{
    DecisionFrame, HouseholdMarketCheckpointError, HouseholdMarketOutlet,
    HouseholdTwoMarketCheckpoint, MobilityTick, MobilityWorld, ScheduleError,
};
use crate::food_queue::{FoodAid, FoodReport};
use crate::occupancy::{CapacityChange, OccupancyError};
use std::collections::BTreeSet;

#[path = "town_household_file.rs"]
mod file;
pub use file::HouseholdTownFileError;

#[path = "town_payroll.rs"]
mod payroll;
pub use payroll::{
    HouseholdTownFunding, HouseholdTownPaidWorkError, HouseholdTownPaidWorkTick,
    HouseholdTownPayrollError, HouseholdTownPayrollFileError, HouseholdTownPayrollTick,
};

#[path = "town_home.rs"]
mod home;
pub use home::{
    HouseholdJobAssignment, HouseholdJobAssignmentEffect, HouseholdJobAssignmentError,
    HouseholdJobRelease, HouseholdJobReleaseError,
};

#[path = "town_work.rs"]
mod work;
pub(super) use work::{BeforeHouseholdWork, HouseholdWorkMode};
pub use work::{HouseholdTownWorkTick, HouseholdWorkPeriod};

pub const HOUSEHOLD_TOWN_CHECKPOINT_VERSION: u16 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HouseholdEmploymentRow {
    pub id: u32,
    pub employer: u8,
}

#[derive(Debug, Clone)]
pub struct HouseholdTownCheckpoint {
    pub version: u16,
    /// Owns the sole clock, population, jobs, routes, admission, cash and aid.
    pub markets: HouseholdTwoMarketCheckpoint,
    /// Ordered by the same validated resident IDs as the shared population.
    pub workplaces: Vec<Option<usize>>,
    /// V1 did not store employer identity. V2 requires one ordered row per resident.
    pub employment: Option<Vec<HouseholdEmploymentRow>>,
    /// V3 stores ordinary residual work seconds. Older versions never owned
    /// this column; their scheduled work starts at zero residual.
    pub work_residuals: Option<Vec<f32>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HouseholdTownError {
    Version,
    Workplaces,
    MissingEmployment,
    Employment(usize),
    WorkResidual(usize),
    Markets(HouseholdMarketCheckpointError),
}

/// Same-clock effects of an administrative limit batch.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct HouseholdTownCapacityReport {
    pub released_workers: Vec<usize>,
    /// Removed food requests, primary then alternate.
    pub cancelled_waiters: [usize; 2],
}

impl MobilityWorld {
    /// Atomically edit owned capacities and reconcile both the active worker
    /// and market-waiting policies at the current clock. Only transitions to
    /// closed release workers and clear that market's service queue. Existing
    /// occupants, other waiting timestamps, accounts and current routes remain
    /// unchanged; scheduled decisions and motion resume on the next step.
    pub fn edit_household_town_capacities(
        &mut self,
        workplaces: &[Option<usize>],
        outlets: [HouseholdMarketOutlet<'_>; 2],
        edits: &[CapacityChange],
    ) -> Result<HouseholdTownCapacityReport, ScheduleError> {
        use crate::decision::Activity;
        use crate::mobility::MobilityError;
        self.workplace_places(workplaces)?;
        let occupancy = &self.mobility.occupancy;
        if outlets[0].building == outlets[1].building
            || outlets
                .iter()
                .any(|outlet| occupancy.building_load(outlet.building).is_none())
        {
            return Err(ScheduleError::FoodVisitInput);
        }
        let mut closed = BTreeSet::new();
        for edit in edits {
            let (place, limit) = match *edit {
                CapacityChange::Set { place, limit } => (place, limit),
                CapacityChange::Reset { place } => {
                    let default = occupancy
                        .configured_places()
                        .nth(place)
                        .ok_or(ScheduleError::Mobility(MobilityError::Occupancy(
                            OccupancyError::Place,
                        )))?
                        .1;
                    (place, default)
                }
            };
            let current = occupancy
                .building_load(place)
                .ok_or(ScheduleError::Mobility(MobilityError::Occupancy(
                    OccupancyError::Place,
                )))?;
            if current.capacity > 0 && limit == 0 {
                closed.insert(place);
            }
        }
        // The sparse occupancy batch validates all duplicate/invalid edits
        // before any publication. The remaining operations are infallible.
        self.change_building_limits(edits)?;

        let mut report = HouseholdTownCapacityReport::default();
        for (index, outlet) in outlets.into_iter().enumerate() {
            if closed.contains(&outlet.building) {
                report.cancelled_waiters[index] = outlet.queue.waiting().len();
                *outlet.queue = crate::food_queue::FoodQueue::default();
            }
        }
        let m = &mut self.mobility;
        for (slot, &workplace) in workplaces.iter().enumerate() {
            if workplace.is_some_and(|place| closed.contains(&place))
                && m.population.jobs[slot] != 0
                && m.population.activity[slot] == Activity::Work as u8
            {
                m.population.activity[slot] = 0;
                m.population.next_decision[slot] = self.time;
                m.occupancy.cancel(slot as u32);
                report.released_workers.push(slot);
            }
        }
        Ok(report)
    }

    /// Resolve actual workplace availability and reachable food destinations,
    /// move each scheduled resident once, then serve both real market queues.
    /// Operator assignments and external non-work/non-food frame inputs must
    /// be supplied by the caller. No payroll or external journal is written.
    pub fn step_household_town(
        &mut self,
        real_seconds: f64,
        speed: f64,
        frames: &[DecisionFrame],
        workplaces: &[Option<usize>],
        outlets: [HouseholdMarketOutlet<'_>; 2],
        aid: &mut FoodAid,
    ) -> Result<(MobilityTick, [FoodReport; 2]), ScheduleError> {
        let derived = self.workplace_frames(frames, workplaces)?;
        self.step_with_household_markets(real_seconds, speed, &derived, outlets, aid)
    }

    /// Capture one compatible workplace and two-market continuation. No
    /// independently dated workplace or market snapshots are composed.
    pub fn household_town_checkpoint(
        &self,
        workplaces: &[Option<usize>],
        outlets: &[HouseholdMarketOutlet<'_>; 2],
        aid: &FoodAid,
    ) -> Result<HouseholdTownCheckpoint, HouseholdTownError> {
        self.workplace_places(workplaces)
            .map_err(|_| HouseholdTownError::Workplaces)?;
        let markets = self
            .household_two_market_checkpoint(outlets, aid)
            .map_err(HouseholdTownError::Markets)?;
        let p = self.mobility.population();
        let employment: Vec<_> = p
            .agent_ids()
            .iter()
            .zip(p.employer())
            .map(|(&id, &employer)| HouseholdEmploymentRow { id, employer })
            .collect();
        let saved = HouseholdTownCheckpoint {
            version: HOUSEHOLD_TOWN_CHECKPOINT_VERSION,
            markets,
            workplaces: workplaces.to_vec(),
            employment: Some(employment),
            work_residuals: Some(p.work_seconds().to_vec()),
        };
        saved.employers(None)?;
        saved.work_residuals()?;
        Ok(saved)
    }

    /// Restore the receiving town slice with exactly matching layout and market
    /// bindings, then return its original workplace assignments. Invalid
    /// operator data is rejected before the atomic shared owner restore.
    pub fn restore_household_town_checkpoint(
        &mut self,
        outlets: [HouseholdMarketOutlet<'_>; 2],
        aid: &mut FoodAid,
        saved: &HouseholdTownCheckpoint,
    ) -> Result<Vec<Option<usize>>, HouseholdTownError> {
        self.restore_household_town_with_employment(outlets, aid, saved, None)
    }

    /// Migrate a V1 town with verified employer IDs supplied in saved resident
    /// order. V1 with any employed residents never inherits receiver defaults.
    /// The external rows are used only for V1; patched V2 files validate their
    /// own rows without falling back to caller input.
    pub fn restore_legacy_household_town_employment(
        &mut self,
        outlets: [HouseholdMarketOutlet<'_>; 2],
        aid: &mut FoodAid,
        saved: &HouseholdTownCheckpoint,
        employment: &[HouseholdEmploymentRow],
    ) -> Result<Vec<Option<usize>>, HouseholdTownError> {
        self.restore_household_town_with_employment(outlets, aid, saved, Some(employment))
    }

    fn restore_household_town_with_employment(
        &mut self,
        outlets: [HouseholdMarketOutlet<'_>; 2],
        aid: &mut FoodAid,
        saved: &HouseholdTownCheckpoint,
        legacy: Option<&[HouseholdEmploymentRow]>,
    ) -> Result<Vec<Option<usize>>, HouseholdTownError> {
        self.workplace_places(&saved.workplaces)
            .map_err(|_| HouseholdTownError::Workplaces)?;
        let employers = saved.employers(legacy)?;
        let work = saved.work_residuals()?;
        self.restore_household_two_market_checkpoint(outlets, aid, &saved.markets)
            .map_err(HouseholdTownError::Markets)?;
        self.mobility
            .population
            .employer
            .copy_from_slice(&employers);
        self.mobility.population.work_seconds.copy_from_slice(&work);
        Ok(saved.workplaces.clone())
    }
}

impl HouseholdTownCheckpoint {
    fn work_residuals(&self) -> Result<Vec<f32>, HouseholdTownError> {
        use HouseholdTownError::{Version, WorkResidual};
        let count = self.markets.primary.residents.len();
        match (self.version, self.work_residuals.as_deref()) {
            (1 | 2, None) => Ok(vec![0.0; count]),
            (HOUSEHOLD_TOWN_CHECKPOINT_VERSION, Some(rows)) if rows.len() == count => {
                if let Some(slot) = rows
                    .iter()
                    .position(|seconds| !(0.0..1200.0).contains(seconds))
                {
                    return Err(WorkResidual(slot));
                }
                Ok(rows.to_vec())
            }
            (HOUSEHOLD_TOWN_CHECKPOINT_VERSION, _) => Err(WorkResidual(count)),
            _ => Err(Version),
        }
    }

    fn employers(
        &self,
        legacy: Option<&[HouseholdEmploymentRow]>,
    ) -> Result<Vec<u8>, HouseholdTownError> {
        use HouseholdTownError::{Employment, MissingEmployment, Version};
        let residents = &self.markets.primary.residents;
        let rows = match (self.version, self.employment.as_deref()) {
            (1, None) => legacy,
            (2 | HOUSEHOLD_TOWN_CHECKPOINT_VERSION, Some(rows)) => Some(rows),
            (2 | HOUSEHOLD_TOWN_CHECKPOINT_VERSION, None) => return Err(MissingEmployment),
            _ => return Err(Version),
        };
        let Some(rows) = rows else {
            if residents.iter().any(|row| row.job != 0) {
                return Err(MissingEmployment);
            }
            return Ok(vec![0; residents.len()]);
        };
        if rows.len() != residents.len() || rows.len() != self.workplaces.len() {
            return Err(MissingEmployment);
        }
        let mut employers = Vec::with_capacity(rows.len());
        for (slot, (row, resident)) in rows.iter().zip(residents).enumerate() {
            let workplace = self.workplaces[slot];
            let valid = valid_household_employment(
                resident.job,
                row.employer,
                workplace,
                [
                    self.markets.primary.building,
                    self.markets.alternate_building,
                ],
            );
            if row.id != resident.id || !valid {
                return Err(Employment(slot));
            }
            employers.push(row.employer);
        }
        Ok(employers)
    }
}

fn valid_household_employment(
    job: u8,
    employer: u8,
    workplace: Option<usize>,
    markets: [usize; 2],
) -> bool {
    match (job, employer) {
        (0, 0) | (1, 1) | (2, 2) | (4, 4) => true,
        (3, 3) => workplace == Some(markets[0]),
        (3, 5) => workplace == Some(markets[1]),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::LegacyPopulation;
    use crate::decision::Activity;
    use crate::decision_transaction::{DecisionPlaces, Place};
    use crate::food_queue::{FoodMarket, FoodQueue};
    use crate::mobility::Mobility;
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
    const ASSIGNMENTS: [Option<usize>; 2] = [Some(0), Some(1)];

    struct Accounts {
        primary: FoodMarket,
        alternate: FoodMarket,
        a: FoodQueue,
        b: FoodQueue,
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
                primary: market,
                alternate: market,
                a: FoodQueue::default(),
                b: FoodQueue::default(),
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
                        market: &mut self.primary,
                        queue: &mut self.a,
                    },
                    HouseholdMarketOutlet {
                        building: 2,
                        market: &mut self.alternate,
                        queue: &mut self.b,
                    },
                ],
                &mut self.aid,
            )
        }

        fn step(
            &mut self,
            world: &mut MobilityWorld,
            dt: f64,
            workplaces: &[Option<usize>],
        ) -> (MobilityTick, [FoodReport; 2]) {
            let (outlets, aid) = self.bind();
            world
                .step_household_town(dt, 1.0, &[FRAME; 2], workplaces, outlets, aid)
                .unwrap()
        }
    }

    fn observe(world: &MobilityWorld, a: &Accounts) -> [f64; 19] {
        let p = world.mobility.population();
        [
            world.tick() as f64,
            world.time(),
            f64::from(p.activity[0]),
            f64::from(p.goal_x[0]),
            f64::from(p.goal_y[0]),
            f64::from(p.x[0]),
            f64::from(p.y[0]),
            f64::from(p.hunger[0]),
            f64::from(p.hunger[1]),
            f64::from(p.wallet[0]),
            f64::from(p.wallet[1]),
            f64::from(p.household_bond(0).unwrap()),
            (a.primary.sales + a.alternate.sales) as f64,
            a.aid.household_transfers as f64,
            a.primary.stock as f64,
            a.primary.cash as f64,
            a.alternate.stock as f64,
            a.alternate.cash as f64,
            p.next_decision[0],
        ]
    }

    struct TempDir(std::path::PathBuf);

    impl TempDir {
        fn new() -> Self {
            let time = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let path = std::env::temp_dir().join(format!(
                "simumonde-household-town-{}-{time}",
                std::process::id()
            ));
            std::fs::create_dir(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn v04126_closed_workplace_and_live_fifo_reopen_in_one_town_owner() {
        check_town_continuation(false);
    }

    #[test]
    fn v04126_atomic_farm_and_market_closure_reopens_into_alternate_service() {
        check_town_continuation(true);
    }

    fn check_town_continuation(close_market: bool) {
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
        let mut p = LegacyPopulation::new(2, 1).unwrap();
        p.x.copy_from_slice(&[1790.0, 900.0]);
        p.y.copy_from_slice(&[840.0, 910.0]);
        p.goal_x.copy_from_slice(&[500.0, 900.0]);
        p.goal_y.copy_from_slice(&[400.0, 910.0]);
        p.route_count.fill(0);
        p.route_cursor.fill(0);
        p.activity
            .copy_from_slice(&[Activity::Work as u8, Activity::Food as u8]);
        p.jobs.copy_from_slice(&[1, 3]);
        p.employer.copy_from_slice(&[1, 3]);
        p.hunger.copy_from_slice(&[80, 52]);
        p.health.fill(100);
        p.energy.fill(60);
        p.social.fill(20);
        p.wallet.copy_from_slice(&[0, 8]);
        p.next_decision.fill(29_800.0);
        let mut live = MobilityWorld::from_initial_mobility(
            Mobility::new(p, RoadNetwork::default(), &buildings).unwrap(),
        );
        live.set_observer([1790.0, 840.0]).unwrap();
        let mut control = Accounts::new();
        let (_, reports) = control.step(&mut live, 0.0, &ASSIGNMENTS);
        assert!(reports.iter().all(|report| report.served.is_empty()));
        assert_eq!(control.a.waiting().get(&1), Some(&28_800.0));
        if close_market {
            let edits = [
                CapacityChange::Set { place: 0, limit: 0 },
                CapacityChange::Set { place: 1, limit: 0 },
            ];
            let state = observe(&live, &control);
            let invalid_edit = [edits[0], edits[1], CapacityChange::Reset { place: 3 }];
            let duplicate_edit = [edits[0], edits[1], CapacityChange::Reset { place: 0 }];
            for invalid in [invalid_edit, duplicate_edit] {
                let (outlets, _) = control.bind();
                assert!(
                    live.edit_household_town_capacities(&ASSIGNMENTS, outlets, &invalid)
                        .is_err()
                );
                assert_eq!(observe(&live, &control), state);
                assert_eq!(control.a.waiting().get(&1), Some(&28_800.0));
                assert_eq!(
                    live.mobility.occupancy().building_load(0).unwrap().capacity,
                    20
                );
                assert_eq!(
                    live.mobility.occupancy().building_load(1).unwrap().capacity,
                    20
                );
            }
            let (outlets, _) = control.bind();
            let report = live
                .edit_household_town_capacities(&ASSIGNMENTS, outlets, &edits)
                .unwrap();
            assert_eq!(report.released_workers, [0]);
            assert_eq!(report.cancelled_waiters, [1, 0]);
            let (outlets, _) = control.bind();
            assert_eq!(
                live.edit_household_town_capacities(&ASSIGNMENTS, outlets, &edits),
                Ok(HouseholdTownCapacityReport::default())
            );
        } else {
            assert_eq!(live.set_workplace_capacity(0, 0, &ASSIGNMENTS), Ok(1));
        }

        let (outlets, aid) = control.bind();
        let temp = TempDir::new();
        let path = temp.0.join("town.bin");
        let bad = temp.0.join("bad.bin");
        live.save_household_town_file(&path, &ASSIGNMENTS, &outlets, aid)
            .unwrap();
        let original_file = std::fs::read(&path).unwrap();
        assert!(matches!(
            live.save_household_town_file(&path, &[Some(0), Some(3)], &outlets, aid),
            Err(HouseholdTownFileError::Town(HouseholdTownError::Workplaces))
        ));
        assert_eq!(std::fs::read(&path).unwrap(), original_file);
        let mut receiving = MobilityWorld::new(2, 315, RoadNetwork::default(), &buildings).unwrap();
        let mut fresh = Accounts::new();
        let original = (fresh.primary, fresh.alternate, fresh.aid);
        let initial_wallet = receiving.mobility.population().wallet().to_vec();
        use simumonde_core::{command_checkpoint, command_receipts::CommandReceipts};
        let raw = command_checkpoint::load(&path).unwrap().state;
        for expected in [
            HouseholdTownError::Workplaces,
            HouseholdTownError::Markets(HouseholdMarketCheckpointError::Accounts),
        ] {
            let mut changed = raw.clone();
            let len = changed.len();
            if expected == HouseholdTownError::Workplaces {
                // Last resident's assignment comes after both market sections.
                changed[len - 22..len - 18].copy_from_slice(&3_u32.to_le_bytes());
            } else {
                // Alternate sales close the nested file, before both bindings.
                changed[len - 34..len - 26].copy_from_slice(&u64::MAX.to_le_bytes());
            }
            command_checkpoint::save(&bad, &changed, &CommandReceipts::default()).unwrap();
            let (outlets, aid) = fresh.bind();
            assert!(
                matches!(receiving.recover_household_town_file(&bad, outlets, aid),
                Err(HouseholdTownFileError::Town(reason)) if reason == expected)
            );
            assert_eq!(
                (
                    receiving.tick(),
                    receiving
                        .mobility
                        .occupancy()
                        .building_load(0)
                        .unwrap()
                        .capacity
                ),
                (0, 20)
            );
            assert_eq!(receiving.mobility.population().wallet(), initial_wallet);
            assert_eq!((fresh.primary, fresh.alternate, fresh.aid), original);
            assert!(fresh.a.waiting().is_empty() && fresh.b.waiting().is_empty());
        }

        let (outlets, aid) = fresh.bind();
        let assignments = receiving
            .recover_household_town_file(&path, outlets, aid)
            .unwrap();
        assert_eq!(assignments, ASSIGNMENTS);
        assert_eq!(
            receiving
                .mobility
                .occupancy()
                .building_load(0)
                .unwrap()
                .capacity,
            0
        );
        assert_eq!(fresh.a.waiting(), control.a.waiting());
        let fixture = if close_market {
            include_str!("../../../../fixtures/household-town-capacity-v0.4.126.tsv")
        } else {
            include_str!("../../../../fixtures/household-town-v0.4.126.tsv")
        };
        let archive = |phase: &str| {
            fixture
                .lines()
                .skip(1)
                .filter_map(|line| line.split_once('\t'))
                .find(|(name, _)| *name == phase)
                .unwrap()
                .1
                .split('\t')
                .map(|column| column.parse::<f64>().unwrap())
                .collect::<Vec<_>>()
        };
        assert_eq!(observe(&receiving, &fresh).as_slice(), archive("close"));
        for i in 1..=11 {
            let actual = fresh.step(&mut receiving, 0.2, &assignments);
            assert_eq!(actual, control.step(&mut live, 0.2, &ASSIGNMENTS));
            assert_eq!(fresh.a.waiting(), control.a.waiting());
            assert_eq!(fresh.b.waiting(), control.b.waiting());
            let record = observe(&receiving, &fresh);
            assert_eq!(record, observe(&live, &control));
            if [1, 10, 11].contains(&i) {
                assert_eq!(record.as_slice(), archive(&format!("step{i}")));
            }
            if i == 1 && !close_market {
                assert_eq!(actual.1[0].served, [1]);
            } else if i == 10 {
                assert_eq!(actual.1[1].served, [0]);
            } else {
                assert!(actual.1.iter().all(|report| report.served.is_empty()));
            }
        }
        assert_eq!(
            (fresh.primary.sales, fresh.alternate.sales),
            (u64::from(!close_market), 1)
        );
        assert_eq!(fresh.aid.household_transfers, 3);
        if close_market {
            let before = observe(&receiving, &fresh);
            let (outlets, _) = fresh.bind();
            assert_eq!(
                receiving.edit_household_town_capacities(
                    &assignments,
                    outlets,
                    &[
                        CapacityChange::Reset { place: 0 },
                        CapacityChange::Reset { place: 1 }
                    ],
                ),
                Ok(HouseholdTownCapacityReport::default())
            );
            assert_eq!(
                receiving
                    .mobility
                    .occupancy()
                    .building_load(0)
                    .unwrap()
                    .capacity,
                20
            );
            assert_eq!(
                receiving
                    .mobility
                    .occupancy()
                    .building_load(1)
                    .unwrap()
                    .capacity,
                20
            );
            assert_eq!(observe(&receiving, &fresh), before);
        }
    }
}
