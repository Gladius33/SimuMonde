//! One bound market branch across actual regional and household ticks.
#[cfg(test)]
#[path = "regional_economy/east_tests.rs"]
mod east_tests;
#[path = "regional_economy/road_edits.rs"]
mod road_edits;
#[path = "regional_economy/two_market_retail.rs"]
mod two_market_retail;
use super::{
    DecisionFrame, HouseholdFoodService, MobilityTick, MobilityWorld, ScheduleError,
    household_food_access,
};
use crate::{
    decision_transaction::Place,
    food_queue::{
        FoodAid, FoodQueue, FoodReport, MarketAvailability, MarketBranch, MarketOperatingState,
        fiscal::{RegionalEssentialAdvance, RegionalEssentialCheckpoint, RegionalEssentialFile},
        regional_supply::RegionalPayrollPolicy,
    },
    wage::Firm,
};
pub use two_market_retail::{RegionalTwoMarketRetail, RegionalTwoMarketRetailTick};

#[path = "regional_household_file.rs"]
mod file;
pub use file::{RegionalHouseholdFileError, RegionalTownComparison, RegionalTownRevision};

#[path = "regional_household_work.rs"]
mod farm_work;
pub use farm_work::RegionalHouseholdWorkTick;

#[path = "regional_household_scenario.rs"]
mod scenario;
pub use scenario::{
    MAX_REGIONAL_SCENARIO_RESIDENTS, RegionalHouseholdScenario, RegionalHouseholdScenarioError,
};

const MAX_SAFE: u64 = 9_007_199_254_740_991;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegionalHouseholdError {
    Alignment,
    Schedule(ScheduleError),
    Regional,
    Deferred { period_end: u64 },
    PublicSequence,
}

#[derive(Debug, PartialEq)]
pub struct RegionalHouseholdTick {
    pub schedule: MobilityTick,
    pub regional: RegionalEssentialAdvance,
    pub service: FoodReport,
}

/// One operating market and its FIFO service queue. There is no independently
/// supplied household FoodMarket or treasury. Resident wallets are the live
/// scheduled wallet column while serving, mirrored into the regional owner
/// on publication. Construct with the explicitly ordered resident IDs that
/// the supplied regional payroll slots represent.
pub struct RegionalHouseholdLink {
    economy: RegionalEssentialFile,
    residents: Vec<u32>,
    building: usize,
    farm_building: Option<usize>,
    queue: FoodQueue,
    food_spent: u64,
    household_transfers: u64,
    playback_rate: f64,
}

impl RegionalHouseholdLink {
    /// Bind one operating Central site and its same-world road/clock/
    /// residents. Essential budget renewal is handled by the regional cycle.
    /// This adapter does not renew or import other public envelopes, migrate
    /// households, or persist the joined MobilityWorld.
    pub fn bind(
        world: &MobilityWorld,
        economy: RegionalEssentialFile,
        residents: &[u32],
        building: usize,
        food_spent: u64,
        household_transfers: u64,
    ) -> Result<Self, RegionalHouseholdError> {
        Self::bind_for_branch(
            world,
            economy,
            MarketBranch::Central,
            residents,
            building,
            food_spent,
            household_transfers,
        )
    }

    /// Explicitly bind one Central or one East outlet. No other active market
    /// cash/stock is accepted; outstanding claims against a different
    /// market retain their original debtor and remain unpaid by this link.
    pub fn bind_for_branch(
        world: &MobilityWorld,
        economy: RegionalEssentialFile,
        branch: MarketBranch,
        residents: &[u32],
        building: usize,
        food_spent: u64,
        household_transfers: u64,
    ) -> Result<Self, RegionalHouseholdError> {
        if economy.checkpoint().supply.branch != branch {
            return Err(RegionalHouseholdError::Alignment);
        }
        if food_spent > 120
            || household_transfers > MAX_SAFE
            || residents != world.mobility.population().agent_ids()
        {
            return Err(RegionalHouseholdError::Alignment);
        }
        let link = Self {
            economy,
            residents: residents.to_vec(),
            building,
            farm_building: None,
            queue: FoodQueue::default(),
            food_spent,
            household_transfers,
            playback_rate: 1.0,
        };
        link.validate(world)?;
        Ok(link)
    }

    /// Persisted operator playback setting. Library callers can still pass a
    /// rate explicitly when composing their own time driver.
    pub fn playback_rate(&self) -> f64 {
        self.playback_rate
    }

    /// Set only the operator playback rate, without advancing simulation time.
    pub fn set_playback_rate(&mut self, rate: f64) -> Result<(), RegionalHouseholdError> {
        if !(0.25..=8.0).contains(&rate) {
            return Err(RegionalHouseholdError::Schedule(ScheduleError::Speed));
        }
        self.playback_rate = rate;
        Ok(())
    }

    pub fn economy(&self) -> RegionalEssentialCheckpoint {
        self.economy.checkpoint()
    }

    pub fn food_budget(&self) -> (u64, u64) {
        (self.food_spent, self.household_transfers)
    }

    /// Attach already-established historical Central food waits without
    /// performing a sale or changing wallets, cash or the clock. Input
    /// keys are validated resident slots, not generic historical service IDs.
    /// Each request must still be a verifiable Central arrival; eligibility
    /// follows the actual household funding and arrival rules.
    pub fn restore_historical_central_food_wait(
        &mut self,
        world: &MobilityWorld,
        entries: &[(usize, f64)],
    ) -> Result<(), RegionalHouseholdError> {
        use RegionalHouseholdError::Alignment;
        self.validate(world)?;
        let state = self.economy();
        if state.supply.branch != MarketBranch::Central
            || entries.len() > self.residents.len()
            || (!entries.is_empty() && !self.market_open(world)?)
        {
            return Err(Alignment);
        }
        let p = world.mobility.population();
        let (rectangle, _) = world
            .mobility
            .occupancy
            .configured_places()
            .nth(self.building)
            .ok_or(Alignment)?;
        let aid = FoodAid {
            treasury: state.public.treasury,
            spent: self.food_spent,
            household_transfers: self.household_transfers,
        };
        let market = state.market.state.market;
        for &(slot, _) in entries {
            if slot >= p.count()
                || p.hunger[slot] < 50
                || !super::household_arrived_at_market(p, slot, rectangle)
                || !household_food_access(p, slot, market.price, market.stock > 0, &aid)
            {
                return Err(Alignment);
            }
        }
        // Native FIFO ranks by exact time, then rotating slot rank, as in
        // the historical Central loop. Serialized map order is not priority.
        self.queue
            .restore_waiting(p.count(), world.time(), entries)
            .map_err(|_| Alignment)
    }

    fn market_open(&self, world: &MobilityWorld) -> Result<bool, RegionalHouseholdError> {
        world
            .mobility
            .occupancy
            .building_load(self.building)
            .map(|load| load.capacity > 0)
            .ok_or(RegionalHouseholdError::Alignment)
    }

    fn validate(&self, world: &MobilityWorld) -> Result<(), RegionalHouseholdError> {
        let p = world.mobility.population();
        let regional = self.economy.checkpoint();
        let branch = regional.supply.branch;
        if regional.other_market.is_some()
            || regional.market.state.debtor.liquidating
            || self.residents != p.agent_ids()
            || regional.market.state.wallets != p.wallet()
            || regional.supply.closures != world.road_closure_checkpoint()
            || self.economy.observed_seconds() != integer_time(world.time)?
            || (!self.market_open(world)?
                && (branch != MarketBranch::Central
                    || !self.queue.waiting().is_empty()
                    || regional
                        .market
                        .state
                        .credits
                        .iter()
                        .any(|&credit| credit != 0.0)
                    || regional
                        .market
                        .state
                        .east_work_seconds
                        .iter()
                        .any(|&work| work != 0.0)))
        {
            return Err(RegionalHouseholdError::Alignment);
        }
        for ((&job, &employer), &assignment) in p
            .jobs()
            .iter()
            .zip(p.employer())
            .zip(&regional.market.state.assignments)
        {
            if linked_employer(branch, job) != Some(employer)
                || assignment != linked_firm(branch, job)
            {
                return Err(RegionalHouseholdError::Alignment);
            }
        }
        Ok(())
    }

    /// Run due regional wages/procurement/levy before one household tick;
    /// route choices and FIFO checkout see that very same stock and wallets.
    /// The caller still supplies non-food decision frames. This does not
    /// run town paid-work accrual or support an alternate market.
    pub fn step(
        &mut self,
        world: &mut MobilityWorld,
        real_seconds: f64,
        speed: f64,
        frames: &[DecisionFrame],
        clinic_open: bool,
    ) -> Result<RegionalHouseholdTick, RegionalHouseholdError> {
        self.step_inner(world, real_seconds, speed, frames, clinic_open, None)
            .map(|report| report.tick)
    }

    fn step_inner(
        &mut self,
        world: &mut MobilityWorld,
        real_seconds: f64,
        speed: f64,
        frames: &[DecisionFrame],
        clinic_open: bool,
        farm: Option<usize>,
    ) -> Result<RegionalHouseholdWorkTick, RegionalHouseholdError> {
        use RegionalHouseholdError::{Alignment, Deferred, PublicSequence, Regional, Schedule};
        self.validate(world)?;
        if !real_seconds.is_finite() {
            return Err(Schedule(ScheduleError::Time));
        }
        if !(0.25..=8.0).contains(&speed) {
            return Err(Schedule(ScheduleError::Speed));
        }
        if frames.len() != self.residents.len() {
            return Err(Schedule(ScheduleError::DecisionInput));
        }
        let next_time = if world.paused {
            world.time
        } else {
            world.time + real_seconds.clamp(0.0, 0.5) * speed * 12.0
        };
        let saved = self.economy.checkpoint();
        let market_open = self.market_open(world)?;
        let regional_policy = RegionalPayrollPolicy {
            market_open,
            staffing: match saved.supply.branch {
                MarketBranch::Central => MarketOperatingState {
                    central: if market_open {
                        MarketAvailability::Open
                    } else {
                        MarketAvailability::Closed
                    },
                    east: MarketAvailability::Absent,
                },
                MarketBranch::East => MarketOperatingState {
                    central: MarketAvailability::Absent,
                    east: MarketAvailability::Open,
                },
            },
        };
        let mut next = RegionalEssentialFile::from_checkpoint(saved).map_err(|_| Regional)?;
        let regional = next
            .advance_live(integer_time(next_time)?, regional_policy, clinic_open, &[])
            .map_err(|_| Regional)?;
        if let RegionalEssentialAdvance::Deferred { period_end } = regional {
            return Err(Deferred { period_end });
        }
        let s = next.checkpoint();
        let mut market = s.market.state.market;
        let local_sequence = market.ledger_seq;
        // A scheduled slot can buy at most once and produce at most three
        // ledger postings. Reserve those numbers before changing mobility.
        let max_postings = if market_open {
            3 * market.stock.min(self.residents.len() as u64)
        } else {
            0
        };
        if s.public.ledger_seq > MAX_SAFE - max_postings {
            return Err(PublicSequence);
        }
        let mut aid = FoodAid {
            treasury: s.public.treasury,
            spent: self.food_spent,
            household_transfers: self.household_transfers,
        };
        let (rectangle, _) = world
            .mobility
            .occupancy
            .configured_places()
            .nth(self.building)
            .ok_or(Alignment)?;
        let place = Place {
            x: rectangle.x,
            y: rectangle.y,
            width: rectangle.width,
            height: rectangle.height,
        };

        // This is the one live resident wallet column used by the real
        // scheduled needs/service APIs. They reject invalid frames/queues
        // before movement or checkout, so only this staged exchange needs
        // rollback if the schedule errors.
        let mut frames = frames.to_vec();
        let mut completed = Vec::new();
        if let Some(farm_building) = farm {
            farm_work::prepare_farm_work(self, world, farm_building, next_time, &s, &mut frames)?;
        }
        let prior = std::mem::replace(
            &mut world.mobility.population.wallet,
            s.market.state.wallets,
        );
        for (slot, f) in frames.iter_mut().enumerate() {
            let has_stock = market_open && market.stock > 0;
            let accessible = household_food_access(
                world.mobility.population(),
                slot,
                market.price,
                has_stock,
                &aid,
            );
            f.current_market = place;
            f.market_open = market_open;
            f.market_has_stock = has_stock;
            f.market_accessible = accessible;
            f.places.food = (has_stock && accessible).then_some(place);
            f.places.alternative_market_exists = false;
            f.places.selected_market_changed = false;
        }
        let result = world.step_with_household_food_queue_work(
            real_seconds,
            speed,
            &frames,
            HouseholdFoodService {
                building: self.building,
                queue: &mut self.queue,
                market: &mut market,
                aid: &mut aid,
            },
            farm.map(|_| {
                (
                    super::town_household::HouseholdWorkMode::FarmOnly,
                    &mut completed,
                )
            }),
        );
        let (schedule, service) = match result {
            Ok(outcome) => outcome,
            Err(error) => {
                world.mobility.population.wallet = prior;
                return Err(Schedule(error));
            }
        };
        next.publish_household_sale(
            market,
            world.mobility.population.wallet(),
            aid.treasury,
            market.ledger_seq - local_sequence,
        );
        if !completed.is_empty() {
            next = farm_work::post_farm_work(next, &completed);
        }
        if let Some(building) = farm {
            self.farm_building = Some(building);
        }
        self.economy = next;
        self.food_spent = aid.spent;
        self.household_transfers = aid.household_transfers;
        Ok(RegionalHouseholdWorkTick {
            tick: RegionalHouseholdTick {
                schedule,
                regional,
                service,
            },
            posted_farm_work: completed,
        })
    }
}

fn linked_employer(branch: MarketBranch, job: u8) -> Option<u8> {
    match job {
        3 if branch == MarketBranch::East => Some(5),
        0..=4 => Some(job),
        _ => None,
    }
}

fn linked_firm(branch: MarketBranch, job: u8) -> Option<Firm> {
    match job {
        1 | 4 => Some(Firm::Farm),
        2 => Some(Firm::Clinic),
        3 if branch == MarketBranch::East => Some(Firm::EastMarket),
        3 => Some(Firm::Market),
        _ => None,
    }
}

fn integer_time(time: f64) -> Result<u64, RegionalHouseholdError> {
    if !(0.0..=MAX_SAFE as f64 / 8.0).contains(&time) {
        return Err(RegionalHouseholdError::Alignment);
    }
    Ok(time.floor() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        LegacyPopulation,
        decision::Activity,
        decision_transaction::DecisionPlaces,
        food_queue::{
            EastMarketStaffCycle, FoodMarket, MarketPeriodCheckpoint, MarketPeriodState,
            WholesaleSupplier,
            fiscal::{EssentialAidBudget, EssentialPayrollPeriod, FiscalLedger},
            regional_supply::RegionalSupplyCheckpoint,
        },
        mobility::Mobility,
        occupancy::Rectangle,
        road::RoadNetwork,
        wage::{
            ArrearsAccount,
            claim_index::{IndexedClaim, PayrollSettlement},
        },
    };

    const CENTRAL: Place = Place {
        x: 830.0,
        y: 850.0,
        width: 190.0,
        height: 120.0,
    };
    pub(super) const FRAME: DecisionFrame = DecisionFrame {
        places: DecisionPlaces {
            workplace: None,
            clinic: None,
            food: None,
            park: CENTRAL,
            has_admission_request: false,
            alternative_market_exists: false,
            selected_market_changed: false,
        },
        current_market: CENTRAL,
        market_open: false,
        market_has_stock: false,
        market_accessible: false,
        food_waiting: false,
    };
    const OPEN: RegionalPayrollPolicy = RegionalPayrollPolicy {
        market_open: true,
        staffing: MarketOperatingState {
            central: MarketAvailability::Open,
            east: MarketAvailability::Absent,
        },
    };

    fn actor(firm: Firm, cash: u64) -> PayrollSettlement {
        PayrollSettlement {
            firm,
            liquidating: false,
            account: ArrearsAccount {
                cash,
                wages_paid: 0,
                ledger_seq: 0,
                cursor: 0,
            },
        }
    }

    pub(super) fn fixture() -> (MobilityWorld, RegionalHouseholdLink) {
        fixture_at([900.0, 960.0])
    }

    pub(super) fn fixture_at(other: [f32; 2]) -> (MobilityWorld, RegionalHouseholdLink) {
        let map = RoadNetwork::default();
        let geometry = Rectangle {
            x: CENTRAL.x,
            y: CENTRAL.y,
            width: CENTRAL.width,
            height: CENTRAL.height,
        };
        let mut p = LegacyPopulation::new(2, 1).unwrap();
        p.x.copy_from_slice(&[846.0, other[0]]);
        p.y.copy_from_slice(&[900.0, other[1]]);
        p.goal_x.copy_from_slice(&p.x);
        p.goal_y.copy_from_slice(&p.y);
        p.route_count.fill(0);
        p.route_cursor.fill(0);
        p.jobs.fill(0);
        p.employer.fill(0);
        p.hunger.copy_from_slice(&[52, 0]);
        p.wallet.copy_from_slice(&[0, 100]);
        p.activity
            .copy_from_slice(&[Activity::Food as u8, Activity::Rest as u8]);
        p.next_decision.fill(90_000.0);
        p.last_update.fill(86_399.0);
        let mobility = Mobility::new(p, RoadNetwork::default(), &[(geometry, 5)]).unwrap();
        let mut world = MobilityWorld::from_initial_mobility(mobility);
        world.time = 86_399.0;
        world.set_observer([846.0, 900.0]).unwrap();

        let market = FoodMarket {
            stock: 0,
            cash: 200,
            price: 4,
            sales: 0,
            ledger_seq: 0,
        };
        let farm = WholesaleSupplier { stock: 10, cash: 0 };
        let mut economy = RegionalEssentialFile::from_checkpoint(RegionalEssentialCheckpoint {
            supply: RegionalSupplyCheckpoint {
                branch: MarketBranch::Central,
                closures: map.closure_checkpoint(),
                market,
                farm,
                blocked_periods: 0,
            },
            market: MarketPeriodCheckpoint {
                state: MarketPeriodState {
                    branch: MarketBranch::Central,
                    clock: EastMarketStaffCycle::new(86_100),
                    market,
                    supplier: farm,
                    debtor: actor(Firm::Market, 200),
                    wallets: vec![0, 100],
                    assignments: vec![None; 2],
                    east_work_seconds: vec![0.0; 2],
                    east_working: vec![false; 2],
                    credits: vec![0.0; 2],
                    remainders: vec![0.0; 2],
                },
                claims: vec![IndexedClaim {
                    firm: Firm::Farm,
                    slot: 0,
                    due: 4,
                }],
            },
            essential: EssentialPayrollPeriod::from_snapshot(
                0,
                EssentialAidBudget::from_spent(120, 120).unwrap(),
                86_100,
            )
            .unwrap(),
            public: FiscalLedger::from_legacy_without_tax(124, 0, 86_100)
                .unwrap()
                .checkpoint(),
            farm: actor(Firm::Farm, 0),
            clinic: actor(Firm::Clinic, 0),
            other_market: None,
            last_posting: None,
        })
        .unwrap();
        assert_eq!(
            economy.advance_live(86_399, OPEN, true, &[]).unwrap(),
            RegionalEssentialAdvance::ObservedOnly
        );
        let ids = world.mobility.population().agent_ids().to_vec();
        let link = RegionalHouseholdLink::bind(&world, economy, &ids, 0, 0, 0).unwrap();
        (world, link)
    }

    #[test]
    fn regional_stock_and_paid_wallet_fund_same_scheduled_central_sale() {
        let (mut town, mut link) = fixture();
        let result = link
            .step(&mut town, 1.0 / 12.0, 1.0, &[FRAME; 2], true)
            .unwrap();
        assert_eq!(result.schedule.time, 86_400.0);
        let RegionalEssentialAdvance::Committed(report) = result.regional else {
            panic!("expected due regional period")
        };
        assert_eq!(report.essential.wages, [4, 0]);
        assert_eq!(
            report
                .regional
                .regional
                .period
                .market
                .cash
                .procurement
                .quantity,
            10
        );
        let s = link.economy();
        assert_eq!(s.market.state.market.stock, 9);
        assert_eq!(s.market.state.market.sales, 1);
        assert_eq!(s.market.state.market.cash, 191);
        assert_eq!(s.market.state.debtor.account.cash, 191);
        assert_eq!(s.market.state.market, s.supply.market);
        assert_eq!(s.market.state.wallets, [0, 100]);
        assert_eq!(s.market.state.wallets, town.mobility.population().wallet());
        assert_eq!(town.mobility.population().hunger()[0], 15);
        assert_eq!(s.public.treasury, 123);
        assert_eq!(s.public.ledger_seq, 5);
        assert!(s.market.claims.is_empty());
        assert_eq!(link.food_budget(), (0, 0));
        assert_eq!(
            s.farm.account.cash
                + s.market.state.market.cash
                + s.public.treasury
                + s.market
                    .state
                    .wallets
                    .iter()
                    .map(|&x| u64::from(x))
                    .sum::<u64>(),
            424
        );
        // The next household tick sees the post-sale owner. The day cannot
        // fund, restock, tax or sell a second time to this now-sated resident.
        let next = link
            .step(&mut town, 1.0 / 12.0, 1.0, &[FRAME; 2], true)
            .unwrap();
        assert_eq!(next.regional, RegionalEssentialAdvance::ObservedOnly);
        assert_eq!(link.economy().supply.market, s.supply.market);
    }

    #[test]
    fn arrival_aid_debits_the_same_public_treasury_that_received_levy() {
        let (mut town, mut link) = fixture();
        let mut initial = link.economy();
        initial.market.claims.clear();
        initial.market.state.wallets[1] = 0;
        town.mobility.population.wallet[1] = 0;
        link.economy = RegionalEssentialFile::from_checkpoint(initial).unwrap();
        town.mobility.population.hunger[0] = 96;
        let result = link
            .step(&mut town, 1.0 / 12.0, 1.0, &[FRAME; 2], true)
            .unwrap();
        let RegionalEssentialAdvance::Committed(report) = result.regional else {
            panic!("expected regional period")
        };
        assert_eq!(report.essential.wages, [0; 2]);
        let s = link.economy();
        assert_eq!(s.public.revenue, 3);
        assert_eq!(s.public.treasury, 124 + 3 - 4);
        assert_eq!(s.public.ledger_seq, 4);
        assert_eq!(s.supply.market.sales, 1);
        assert_eq!(s.supply.market.stock, 9);
        assert_eq!(link.food_budget(), (4, 0));
        assert_eq!(town.mobility.population().wallet(), [0, 0]);
    }

    #[test]
    fn invalid_late_decision_leaves_regional_wallet_and_clocks_unpublished() {
        let (mut town, mut link) = fixture();
        let economic = link.economy();
        let mut bad = [FRAME; 2];
        bad[1].places.park.width = -1.0;
        let result = link.step(&mut town, 1.0 / 12.0, 1.0, &bad, true);
        assert!(matches!(
            result,
            Err(RegionalHouseholdError::Schedule(
                ScheduleError::DecisionInput
            ))
        ));
        assert_eq!(link.economy(), economic);
        assert_eq!(town.mobility.population().wallet(), [0, 100]);
        assert_eq!(town.mobility.population().hunger(), [52, 0]);
        assert_eq!((town.time(), town.tick()), (86_399.0, 0));
        assert!(link.queue.waiting().is_empty());
        assert!(
            link.step(&mut town, 1.0 / 12.0, 1.0, &[FRAME; 2], true)
                .is_ok()
        );
    }
}
