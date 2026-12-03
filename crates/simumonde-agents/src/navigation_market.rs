//! Native in-memory navigation and a single market, aligned to one time.
//! No other World state, services, or cross-domain feedback.
mod disk;
mod session;
use crate::food_queue::{
    FoodError, MarketAvailability, MarketBranch, MarketCashCycle, MarketOperatingState,
    MarketPeriodCheckpoint, MarketPeriodPolicy, MarketPeriodReport, MarketPeriodRuntime,
};
use crate::mobility::{
    MobilityTick, MobilityWorld, NavigationCheckpoint, NavigationCheckpointError, ScheduleError,
};
use crate::navigation_session::NavigationSetup;
use crate::road::RoadNetwork;
pub use disk::NavigationMarketFileError;
pub use session::{
    MarketAdvance, NavigationMarketPauseReceipt, NavigationMarketReceipt, NavigationMarketSession,
    NavigationMarketSessionError,
};

const MAX_AGENTS: u16 = 1024;
const MAX_PLACES: usize = 1024;
const WORLD_STEP: f64 = 1.0 / 12.0;
const MAX_TIME: u64 = u32::MAX as u64;

#[derive(Debug, Clone)]
pub struct NavigationMarketCheckpoint {
    pub navigation: NavigationCheckpoint,
    pub market: MarketPeriodCheckpoint,
}

#[derive(Debug, PartialEq)]
pub struct NavigationMarketStep {
    pub navigation: MobilityTick,
    pub market: Option<MarketPeriodReport>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum NavigationMarketError {
    Configuration,
    Time,
    Phase,
    Navigation(ScheduleError),
    RestoreNavigation(NavigationCheckpointError),
    Market(FoodError),
}

pub struct NavigationMarket {
    setup: NavigationSetup,
    world: MobilityWorld,
    market: MarketPeriodRuntime,
    now_seconds: u64,
}

impl NavigationMarket {
    /// Restore a navigation and market pair whose observed clocks agree.
    /// The caller supplies the same immutable navigation setup on reopen.
    pub fn from_checkpoint(
        setup: NavigationSetup,
        saved: NavigationMarketCheckpoint,
    ) -> Result<Self, NavigationMarketError> {
        let world = restore_world(&setup, &saved.navigation)?;
        let market = MarketPeriodRuntime::from_checkpoint(saved.market)
            .map_err(NavigationMarketError::Market)?;
        Self::from_subsystems(setup, world, market)
    }

    fn from_subsystems(
        setup: NavigationSetup,
        world: MobilityWorld,
        mut market: MarketPeriodRuntime,
    ) -> Result<Self, NavigationMarketError> {
        let checkpoint = market.checkpoint();
        if checkpoint.state.wallets.len() != usize::from(setup.population) {
            return Err(NavigationMarketError::Configuration);
        }
        let now_seconds = time_seconds(world.time())?;
        if world.navigation_checkpoint().paused {
            return Err(NavigationMarketError::Phase);
        }
        let branch = checkpoint.state.branch;
        let phase = checkpoint.state.clock;
        // A no-op observation probes the public market phase without
        // exporting its internals. If it consumes a period, rejects a rewind,
        // or moves the observed-through time, the pair was not aligned.
        let (east, central) = match branch {
            MarketBranch::Central => (MarketAvailability::Absent, MarketAvailability::Open),
            MarketBranch::East => (MarketAvailability::Open, MarketAvailability::Absent),
        };
        let report = market
            .advance(
                now_seconds,
                MarketPeriodPolicy {
                    cash: MarketCashCycle {
                        branch,
                        open: true,
                        connected: false,
                    },
                    staffing: MarketOperatingState { east, central },
                },
                &[],
            )
            .map_err(|_| NavigationMarketError::Phase)?;
        if report.is_some() || market.checkpoint().state.clock != phase {
            return Err(NavigationMarketError::Phase);
        }
        Ok(Self {
            setup,
            world,
            market,
            now_seconds,
        })
    }

    pub fn checkpoint(&self) -> NavigationMarketCheckpoint {
        NavigationMarketCheckpoint {
            navigation: self.world.navigation_checkpoint(),
            market: self.market.checkpoint(),
        }
    }

    pub fn time(&self) -> u64 {
        self.now_seconds
    }

    /// Drive one second of actual navigation, then run the market observation
    /// at precisely the resulting timestamp. A repeated timestamp is a no-op;
    /// arbitrary jumps and changes to an already observed policy are not
    /// applied. Any failed second leaves both live owners intact.
    pub fn advance_to(
        &mut self,
        now_seconds: u64,
        policy: MarketPeriodPolicy,
        closing_slots: &[usize],
    ) -> Result<Option<NavigationMarketStep>, NavigationMarketError> {
        if now_seconds == self.now_seconds {
            return Ok(None);
        }
        if now_seconds > MAX_TIME || now_seconds != self.now_seconds + 1 {
            return Err(NavigationMarketError::Time);
        }
        if closing_slots.len() > usize::from(self.setup.population) {
            return Err(NavigationMarketError::Configuration);
        }
        let mut candidate = restore_world(&self.setup, &self.world.navigation_checkpoint())?;
        let navigation = candidate
            .step(WORLD_STEP, 1.0)
            .map_err(NavigationMarketError::Navigation)?;
        if time_seconds(navigation.time)? != now_seconds {
            return Err(NavigationMarketError::Time);
        }
        let mut market = MarketPeriodRuntime::from_checkpoint(self.market.checkpoint())
            .map_err(NavigationMarketError::Market)?;
        let report = market
            .advance(now_seconds, policy, closing_slots)
            .map_err(NavigationMarketError::Market)?;
        self.world = candidate;
        self.market = market;
        self.now_seconds = now_seconds;
        Ok(Some(NavigationMarketStep {
            navigation,
            market: report,
        }))
    }
}

fn time_seconds(time: f64) -> Result<u64, NavigationMarketError> {
    if !(0.0..=MAX_TIME as f64).contains(&time) || time.fract() != 0.0 {
        return Err(NavigationMarketError::Time);
    }
    Ok(time as u64)
}

fn restore_world(
    setup: &NavigationSetup,
    saved: &NavigationCheckpoint,
) -> Result<MobilityWorld, NavigationMarketError> {
    if saved.paused {
        return Err(NavigationMarketError::Phase);
    }
    let mut world = fresh_world(setup)?;
    world
        .restore_navigation_checkpoint(saved)
        .map_err(NavigationMarketError::RestoreNavigation)?;
    Ok(world)
}

fn fresh_world(setup: &NavigationSetup) -> Result<MobilityWorld, NavigationMarketError> {
    if !(1..=MAX_AGENTS).contains(&setup.population) || setup.places.len() > MAX_PLACES {
        return Err(NavigationMarketError::Configuration);
    }
    MobilityWorld::new(
        usize::from(setup.population),
        setup.seed,
        RoadNetwork::default(),
        &setup.places,
    )
    .map_err(NavigationMarketError::Navigation)
}
