//! Ordinary scheduled work evidence; payroll and production remain external.
use super::{DecisionFrame, HouseholdMarketOutlet, MobilityTick, MobilityWorld, ScheduleError};
use crate::LegacyPopulation;
use crate::decision::{Activity, JourneyStatus};
use crate::decision_transaction::Place;
use crate::food_queue::{FoodAid, FoodReport};
use crate::mobility::Mobility;
use crate::movement::MovementOutcome;
use crate::work::{WorkFrame, accrue_work};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HouseholdWorkPeriod {
    pub slot: usize,
    pub resident_id: u32,
    pub employer: u8,
    pub periods: u32,
}

#[derive(Debug, PartialEq)]
pub struct HouseholdTownWorkTick {
    pub schedule: MobilityTick,
    pub markets: [FoodReport; 2],
    /// In scheduled slot order. Deliver the completed periods to the economy
    /// owner; town checkpoints store residual seconds, not unconsumed reports.
    pub completed_work: Vec<HouseholdWorkPeriod>,
}

#[derive(Clone, Copy)]
pub(in crate::mobility) enum HouseholdWorkMode {
    All,
    ExternalPayroll,
    FarmOnly,
}

impl HouseholdWorkMode {
    pub(in crate::mobility) fn includes(self, employer: u8) -> bool {
        match self {
            Self::All => true,
            Self::ExternalPayroll => matches!(employer, 1 | 2 | 4),
            Self::FarmOnly => matches!(employer, 1 | 4),
        }
    }
}

impl MobilityWorld {
    /// Resolve one actual town tick including conservative work accrual.
    /// No wages, work-claim creation or goods are credited here.
    pub fn step_household_town_with_work(
        &mut self,
        real_seconds: f64,
        speed: f64,
        frames: &[DecisionFrame],
        workplaces: &[Option<usize>],
        outlets: [HouseholdMarketOutlet<'_>; 2],
        aid: &mut FoodAid,
    ) -> Result<HouseholdTownWorkTick, ScheduleError> {
        self.step_household_town_work_mode(
            real_seconds,
            speed,
            frames,
            workplaces,
            (outlets, aid),
            HouseholdWorkMode::All,
        )
    }

    pub(super) fn step_household_town_work_mode(
        &mut self,
        real_seconds: f64,
        speed: f64,
        frames: &[DecisionFrame],
        workplaces: &[Option<usize>],
        (outlets, aid): ([HouseholdMarketOutlet<'_>; 2], &mut FoodAid),
        mode: HouseholdWorkMode,
    ) -> Result<HouseholdTownWorkTick, ScheduleError> {
        let derived = self.workplace_frames(frames, workplaces)?;
        let p = self.mobility.population();
        let markets = [outlets[0].building, outlets[1].building];
        if workplaces.iter().enumerate().any(|(slot, &building)| {
            building.is_some()
                && !super::valid_household_employment(
                    p.jobs[slot],
                    p.employer[slot],
                    building,
                    markets,
                )
        }) {
            return Err(ScheduleError::WorkplaceInput);
        }
        let mut completed_work = Vec::new();
        let (schedule, markets) = self.step_with_household_markets_collect_work(
            real_seconds,
            speed,
            &derived,
            outlets,
            aid,
            Some((mode, &mut completed_work)),
        )?;
        Ok(HouseholdTownWorkTick {
            schedule,
            markets,
            completed_work,
        })
    }
}

pub(in crate::mobility) struct BeforeHouseholdWork {
    position: [f32; 2],
    goal: [f32; 2],
    working: bool,
    arrived: bool,
    elapsed: f64,
}

impl BeforeHouseholdWork {
    pub(in crate::mobility) fn capture(p: &LegacyPopulation, slot: usize, now: f64) -> Self {
        let before = [p.x[slot], p.y[slot]];
        let goal = [p.goal_x[slot], p.goal_y[slot]];
        let dx = f64::from(before[0]) - f64::from(goal[0]);
        let dy = f64::from(before[1]) - f64::from(goal[1]);
        let journey = JourneyStatus {
            route_count: p.route_count[slot],
            route_cursor: p.route_cursor[slot],
            distance_squared: dx * dx + dy * dy,
        };
        Self {
            position: before,
            goal,
            working: p.activity[slot] == Activity::Work as u8,
            arrived: journey.arrived(),
            elapsed: (now - p.last_update[slot]).clamp(0.0, 86_400.0),
        }
    }

    pub(in crate::mobility) fn accrue(
        self,
        m: &mut Mobility,
        slot: usize,
        workplace: Option<Place>,
        outcome: MovementOutcome,
        periods: &mut Vec<HouseholdWorkPeriod>,
    ) {
        let Some(place) = workplace else { return };
        if m.occupancy.has_waiting(slot as u32) {
            return;
        }
        let p = &mut m.population;
        let inside = |point: [f32; 2]| {
            let [x, y] = point.map(f64::from);
            (place.x..=place.x + place.width).contains(&x)
                && (place.y..=place.y + place.height).contains(&y)
        };
        let goal = [p.goal_x[slot], p.goal_y[slot]];
        let frame = WorkFrame {
            at_destination: outcome.at_destination,
            working: p.activity[slot] == Activity::Work as u8,
            employed: p.jobs[slot] > 0,
            workplace_open: true,
            previous_working: self.working,
            unchanged_goal: self.goal == goal,
            inside_workplace: inside([p.x[slot], p.y[slot]]),
            goal_inside_workplace: inside(goal),
            previous_arrived: self.arrived,
            previous_inside_workplace: inside(self.position),
            elapsed: self.elapsed,
            direct_arrival_seconds: outcome.direct_arrival_seconds,
        };
        let accrued = accrue_work(p.work_seconds[slot], frame)
            .expect("prevalidated work credits and movement clock");
        p.work_seconds[slot] = accrued.remaining;
        if accrued.periods > 0 {
            periods.push(HouseholdWorkPeriod {
                slot,
                resident_id: p.agent_ids()[slot],
                employer: p.employer[slot],
                periods: accrued.periods,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decision_transaction::DecisionPlaces;
    use crate::food_queue::{FoodMarket, FoodQueue};
    use crate::mobility::{
        HouseholdJobAssignment, HouseholdJobAssignmentEffect, HouseholdTownError,
        HouseholdTownFileError,
    };
    use crate::occupancy::Rectangle;
    use crate::road::RoadNetwork;
    use simumonde_core::{command_checkpoint, command_receipts::CommandReceipts};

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

        fn step(
            &mut self,
            world: &mut MobilityWorld,
            workplaces: &[Option<usize>],
        ) -> HouseholdTownWorkTick {
            let (outlets, aid) = self.bind();
            world
                .step_household_town_with_work(0.5, 1.0, &[FRAME; 2], workplaces, outlets, aid)
                .unwrap()
        }
    }

    struct TempDir(std::path::PathBuf);

    impl TempDir {
        fn new() -> Self {
            let time = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let dir = std::env::temp_dir()
                .join(format!("simumonde-town-work-{}-{time}", std::process::id()));
            std::fs::create_dir(&dir).unwrap();
            Self(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn observe(world: &MobilityWorld) -> [f64; 9] {
        let p = world.mobility.population();
        [
            world.tick() as f64,
            world.time(),
            f64::from(p.activity[0]),
            f64::from(p.x[0]),
            f64::from(p.y[0]),
            f64::from(p.goal_x[0]),
            f64::from(p.goal_y[0]),
            f64::from(p.work_seconds[0]),
            f64::from(u8::from(world.mobility.occupancy().has_waiting(0))),
        ]
    }

    #[test]
    fn v04126_actual_admission_and_work_continue_across_a_residual_reopen() {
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
        p.x.copy_from_slice(&[620.5, 500.0]);
        p.y.copy_from_slice(&[450.0, 420.0]);
        p.goal_x.copy_from_slice(&p.x);
        p.goal_y.copy_from_slice(&p.y);
        p.home_x[0] = 620.5;
        p.home_y[0] = 450.0;
        p.route_count.fill(0);
        p.route_cursor.fill(0);
        p.activity.fill(Activity::Rest as u8);
        p.jobs.fill(0);
        p.employer.fill(0);
        p.health.fill(100);
        p.energy.fill(60);
        p.social.fill(35);
        p.hunger.fill(0);
        p.next_decision.fill(29_800.0);
        let mut live = MobilityWorld::from_initial_mobility(
            Mobility::new(p, RoadNetwork::default(), &buildings).unwrap(),
        );
        live.set_observer([620.5, 450.0]).unwrap();
        let mut workplaces = [None; 2];
        live.set_building_limit(0, 1).unwrap();
        assert_eq!(
            live.assign_household_job(
                0,
                HouseholdJobAssignment {
                    job: 1,
                    employer: 1,
                    building: 0
                },
                &mut workplaces,
                [1, 2]
            ),
            Ok(HouseholdJobAssignmentEffect::Assigned)
        );
        let fixture = include_str!("../../../../fixtures/household-town-work-v0.4.126.tsv");
        let mut rows = fixture
            .lines()
            .skip(1)
            .map(|row| {
                row.split('\t')
                    .map(|col| col.parse::<f64>().unwrap())
                    .collect::<Vec<_>>()
            })
            .peekable();
        let mut live_accounts = Accounts::new();
        let mut restored_accounts = Accounts::new();
        let mut restored = MobilityWorld::new(2, 339, RoadNetwork::default(), &buildings).unwrap();
        let mut bindings = vec![];
        for tick in 1..=230 {
            if tick == 4 {
                live.set_building_limit(0, 2).unwrap();
            }
            let step = live_accounts.step(&mut live, &workplaces);
            if let Some(row) = rows.next_if(|row| row[0] == f64::from(tick)) {
                assert_eq!(observe(&live).as_slice(), row, "tick {tick}");
            }
            if tick == 225 {
                assert_eq!(
                    step.completed_work,
                    [HouseholdWorkPeriod {
                        slot: 0,
                        resident_id: 1,
                        employer: 1,
                        periods: 1
                    }]
                );
            } else {
                assert!(step.completed_work.is_empty(), "tick {tick}");
            }
            if tick == 40 {
                let temp = TempDir::new();
                let path = temp.0.join("work.bin");
                let (outlets, aid) = live_accounts.bind();
                live.save_household_town_file(&path, &workplaces, &outlets, aid)
                    .unwrap();
                let mut raw = command_checkpoint::load(&path).unwrap().state;
                let len = raw.len();
                let bad = temp.0.join("bad.bin");
                raw[len - 4..].copy_from_slice(&f32::NAN.to_le_bytes());
                command_checkpoint::save(&bad, &raw, &CommandReceipts::default()).unwrap();
                let (outlets, aid) = restored_accounts.bind();
                assert!(matches!(
                    restored.recover_household_town_file(&bad, outlets, aid),
                    Err(HouseholdTownFileError::Town(
                        HouseholdTownError::WorkResidual(1)
                    ))
                ));
                assert_eq!(restored.tick(), 0);
                assert_eq!(restored.mobility.population().work_seconds(), [0.0; 2]);
                let legacy_path = temp.0.join("v2.bin");
                let mut legacy = command_checkpoint::load(&path).unwrap().state;
                legacy.truncate(legacy.len() - 8);
                legacy[..8].copy_from_slice(b"SMTOWN02");
                legacy[8..10].copy_from_slice(&2_u16.to_le_bytes());
                command_checkpoint::save(&legacy_path, &legacy, &CommandReceipts::default())
                    .unwrap();
                let (outlets, aid) = restored_accounts.bind();
                assert_eq!(
                    restored
                        .recover_household_town_file(&legacy_path, outlets, aid)
                        .unwrap(),
                    workplaces
                );
                assert_eq!(restored.mobility.population().work_seconds(), [0.0; 2]);
                assert_eq!(restored.tick(), 40);
                let (outlets, aid) = restored_accounts.bind();
                bindings = restored
                    .recover_household_town_file(&path, outlets, aid)
                    .unwrap();
                assert_eq!(bindings, workplaces);
                assert_eq!(observe(&restored), observe(&live));
            } else if tick > 40 {
                assert_eq!(restored_accounts.step(&mut restored, &bindings), step);
                assert_eq!(observe(&restored), observe(&live));
            }
        }
        assert!(rows.next().is_none());
        let credit = live.mobility.population().work_seconds()[0];
        assert_eq!(live.set_workplace_capacity(0, 0, &workplaces), Ok(1));
        assert!(
            live_accounts
                .step(&mut live, &workplaces)
                .completed_work
                .is_empty()
        );
        assert_eq!(live.mobility.population().work_seconds()[0], credit);
        assert!(live.release_household_job(0, &mut workplaces).is_err());
    }
}
