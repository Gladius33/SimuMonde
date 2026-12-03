//! Bounded deterministic joined Central demonstration, not a World importer.

use super::{
    DecisionFrame, Firm, MarketAvailability, MarketBranch, MarketOperatingState, MobilityWorld,
    RegionalEssentialCheckpoint, RegionalEssentialFile, RegionalHouseholdError,
    RegionalHouseholdFileError, RegionalHouseholdLink, RegionalHouseholdWorkTick,
    RegionalPayrollPolicy, ScheduleError,
};
use crate::{
    LegacyPopulation,
    decision::Activity,
    decision_transaction::{DecisionPlaces, Place},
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
use std::path::Path;

pub const MAX_REGIONAL_SCENARIO_RESIDENTS: usize = 1_000;
const CENTRAL: Rectangle = Rectangle {
    x: 830.0,
    y: 850.0,
    width: 190.0,
    height: 120.0,
};
const FARM: Rectangle = Rectangle {
    x: 420.0,
    y: 340.0,
    width: 200.0,
    height: 130.0,
};
const PARK: Place = Place {
    x: 950.0,
    y: 265.0,
    width: 205.0,
    height: 160.0,
};
const BUILDINGS: [(Rectangle, u32); 2] = [(CENTRAL, 50), (FARM, 50)];
const START: u64 = 86_399;
const FRONTIER: u64 = 86_100;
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

#[derive(Debug)]
pub enum RegionalHouseholdScenarioError {
    Population,
    Schedule(ScheduleError),
    Regional,
    Link(RegionalHouseholdError),
    File(RegionalHouseholdFileError),
}

/// Fixed two-building demonstration with a bounded synthetic roster, seeded
/// shopper cohort and a real due regional payroll/procurement boundary.
/// Other residents use native motion/decision LOD from their seeded homes.
/// There is no alternate market, clinical service or external population import.
pub struct RegionalHouseholdScenario {
    world: MobilityWorld,
    link: RegionalHouseholdLink,
    frames: Vec<DecisionFrame>,
}

impl RegionalHouseholdScenario {
    /// Seed stable slot IDs and one due wage of four units for the first
    /// resident. The buyer and their selected peers make real FIFO purchases.
    pub fn seed(residents: usize, seed: u32) -> Result<Self, RegionalHouseholdScenarioError> {
        use RegionalHouseholdScenarioError::{Link, Population, Regional, Schedule};
        check_population(residents)?;
        let road = RoadNetwork::default();
        let mut p = LegacyPopulation::new(residents, seed).map_err(|_| Population)?;
        p.last_update.fill(START as f64);
        p.next_decision.fill(START as f64);
        // Keep a small spaced cohort near Central, including one real
        // approach from just outside its western admission boundary.
        for slot in 0..residents.min(8) {
            let y = 865.0 + 12.0 * slot as f32;
            p.x[slot] = if slot == 0 { 829.5 } else { 846.0 };
            p.y[slot] = y;
            p.goal_x[slot] = 846.0;
            p.goal_y[slot] = y;
            p.activity[slot] = Activity::Food as u8;
            p.hunger[slot] = 55;
            p.wallet[slot] = if slot == 0 { 0 } else { 100 };
            p.next_decision[slot] = 90_000.0;
        }
        let assignments = p
            .jobs()
            .iter()
            .map(|job| match job {
                1 | 4 => Some(Firm::Farm),
                2 => Some(Firm::Clinic),
                3 => Some(Firm::Market),
                _ => None,
            })
            .collect();
        let market = FoodMarket {
            stock: 0,
            cash: 200 + 2 * residents as u64,
            price: 4,
            sales: 0,
            ledger_seq: 0,
        };
        let farm = WholesaleSupplier {
            stock: residents.clamp(10, 64) as u64,
            cash: 0,
        };
        let debtor = |firm, cash| PayrollSettlement {
            firm,
            liquidating: false,
            account: ArrearsAccount {
                cash,
                wages_paid: 0,
                ledger_seq: 0,
                cursor: 0,
            },
        };
        let snapshot = RegionalEssentialCheckpoint {
            supply: RegionalSupplyCheckpoint {
                branch: MarketBranch::Central,
                closures: road.closure_checkpoint(),
                market,
                farm,
                blocked_periods: 0,
            },
            market: MarketPeriodCheckpoint {
                state: MarketPeriodState {
                    branch: MarketBranch::Central,
                    clock: EastMarketStaffCycle::new(FRONTIER),
                    market,
                    supplier: farm,
                    debtor: debtor(Firm::Market, market.cash),
                    wallets: p.wallet().to_vec(),
                    assignments,
                    east_work_seconds: vec![0.0; residents],
                    east_working: vec![false; residents],
                    credits: vec![0.0; residents],
                    remainders: vec![0.0; residents],
                },
                claims: vec![IndexedClaim {
                    firm: Firm::Farm,
                    slot: 0,
                    due: 4,
                }],
            },
            essential: EssentialPayrollPeriod::from_snapshot(
                0,
                EssentialAidBudget::from_spent(120, 120).map_err(|_| Regional)?,
                FRONTIER,
            )
            .map_err(|_| Regional)?,
            public: FiscalLedger::from_legacy_without_tax(124, 0, FRONTIER)
                .map_err(|_| Regional)?
                .checkpoint(),
            farm: debtor(Firm::Farm, 0),
            clinic: debtor(Firm::Clinic, 0),
            other_market: None,
            last_posting: None,
        };
        let mut economy = RegionalEssentialFile::from_checkpoint(snapshot).map_err(|_| Regional)?;
        economy
            .advance_live(
                START,
                RegionalPayrollPolicy {
                    market_open: true,
                    staffing: MarketOperatingState {
                        central: MarketAvailability::Open,
                        east: MarketAvailability::Absent,
                    },
                },
                false,
                &[],
            )
            .map_err(|_| Regional)?;
        let mobility = Mobility::new(p, road, &BUILDINGS)
            .map_err(|error| Schedule(ScheduleError::Mobility(error)))?;
        let mut world = MobilityWorld::from_initial_mobility(mobility);
        world.time = START as f64;
        world.set_observer([846.0, 900.0]).map_err(Schedule)?;
        let ids = world.mobility.population().agent_ids().to_vec();
        let link = RegionalHouseholdLink::bind(&world, economy, &ids, 0, 0, 0).map_err(Link)?;
        Ok(Self {
            world,
            link,
            frames: vec![FRAME; residents],
        })
    }

    /// Reopen a matching synthetic scenario. The receiving seed is fixed;
    /// route, resident state and randomness come from the file, not that seed.
    pub fn reopen(path: &Path, residents: usize) -> Result<Self, RegionalHouseholdScenarioError> {
        use RegionalHouseholdScenarioError::{File, Schedule};
        check_population(residents)?;
        let mut world = MobilityWorld::new(residents, 1, RoadNetwork::default(), &BUILDINGS)
            .map_err(Schedule)?;
        let link = RegionalHouseholdLink::open_file(&mut world, path, 0).map_err(File)?;
        Ok(Self {
            world,
            link,
            frames: vec![FRAME; residents],
        })
    }

    pub fn world(&self) -> &MobilityWorld {
        &self.world
    }

    pub fn link(&self) -> &RegionalHouseholdLink {
        &self.link
    }

    pub fn step(
        &mut self,
        real_seconds: f64,
        speed: f64,
    ) -> Result<RegionalHouseholdWorkTick, RegionalHouseholdScenarioError> {
        self.link
            .step_with_farm_work(&mut self.world, real_seconds, speed, &self.frames, false, 1)
            .map_err(RegionalHouseholdScenarioError::Link)
    }

    pub fn save(&self, path: &Path) -> Result<(), RegionalHouseholdScenarioError> {
        self.link
            .save_file(&self.world, path)
            .map_err(RegionalHouseholdScenarioError::File)
    }
}

fn check_population(residents: usize) -> Result<(), RegionalHouseholdScenarioError> {
    if (2..=MAX_REGIONAL_SCENARIO_RESIDENTS).contains(&residents) {
        Ok(())
    } else {
        Err(RegionalHouseholdScenarioError::Population)
    }
}
