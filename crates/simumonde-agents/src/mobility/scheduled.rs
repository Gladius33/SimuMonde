//! Clocked navigation stage of the reference world, without services or economy.

#[cfg(feature = "legacy-full")]
mod clinic;
#[cfg(feature = "legacy-full")]
pub use clinic::{
    ClinicPlannedOutcome, ClinicServiceCut, ClinicServiceCutError, ClinicServiceFileError,
    ClinicWorld,
};

#[path = "navigation_checkpoint.rs"]
mod navigation_checkpoint;
pub use navigation_checkpoint::{
    NAVIGATION_CHECKPOINT_VERSION, NavigationCheckpoint, NavigationCheckpointError,
    NavigationFileError, NavigationRow,
};

#[cfg(all(feature = "social", feature = "behavior"))]
#[path = "visit_checkpoint.rs"]
mod visit_checkpoint;
#[cfg(all(feature = "social", feature = "behavior"))]
pub use visit_checkpoint::{
    HOUSEHOLD_PLAYBACK_VERSION, HOUSEHOLD_VISIT_CHECKPOINT_VERSION, HouseholdVisitCheckpoint,
    HouseholdVisitError, HouseholdVisitFileError, HouseholdVisitRow, IndependentRestMeter,
    MAX_INDEPENDENT_HOUSEHOLD_RESIDENTS, REST_ENERGY_VERSION,
};

#[cfg(feature = "legacy-full")]
#[path = "market_visit_checkpoint.rs"]
mod market_visit_checkpoint;
#[cfg(feature = "legacy-full")]
pub use market_visit_checkpoint::{
    HOUSEHOLD_MARKET_CHECKPOINT_VERSION, HOUSEHOLD_TWO_MARKET_CHECKPOINT_VERSION,
    HouseholdMarketCheckpoint, HouseholdMarketCheckpointError, HouseholdMarketFileError,
    HouseholdMarketRow, HouseholdTwoMarketCheckpoint,
};

#[cfg(feature = "legacy-full")]
#[path = "workplace_file.rs"]
mod workplace_file;
#[cfg(feature = "legacy-full")]
pub use workplace_file::WorkplaceFileError;

#[cfg(feature = "legacy-full")]
#[path = "town_household.rs"]
mod town_household;
#[cfg(feature = "legacy-full")]
pub use town_household::{
    HOUSEHOLD_TOWN_CHECKPOINT_VERSION, HouseholdEmploymentRow, HouseholdJobAssignment,
    HouseholdJobAssignmentEffect, HouseholdJobAssignmentError, HouseholdJobRelease,
    HouseholdJobReleaseError, HouseholdTownCapacityReport, HouseholdTownCheckpoint,
    HouseholdTownError, HouseholdTownFileError, HouseholdTownFunding, HouseholdTownPaidWorkError,
    HouseholdTownPaidWorkTick, HouseholdTownPayrollError, HouseholdTownPayrollFileError,
    HouseholdTownPayrollTick, HouseholdTownWorkTick, HouseholdWorkPeriod,
};

#[cfg(feature = "legacy-full")]
#[path = "regional_economy.rs"]
mod regional_economy;
#[cfg(feature = "legacy-full")]
pub use regional_economy::{
    MAX_REGIONAL_SCENARIO_RESIDENTS, RegionalHouseholdError, RegionalHouseholdFileError,
    RegionalHouseholdLink, RegionalHouseholdScenario, RegionalHouseholdScenarioError,
    RegionalHouseholdTick, RegionalHouseholdWorkTick, RegionalTownComparison, RegionalTownRevision,
    RegionalTwoMarketRetail, RegionalTwoMarketRetailTick,
};

#[cfg(all(feature = "social", feature = "behavior"))]
#[path = "social_visit.rs"]
mod social_visit;
#[cfg(all(feature = "social", feature = "behavior"))]
pub use social_visit::{ScheduledHomeChangeError, ScheduledSocialVisit, ScheduledSocialVisitError};

use super::{Mobility, MobilityError, MobilityFrame, RoadChange, UnknownWeather, Weather};
use crate::LegacyPopulation;
use crate::movement::MovementError;
use crate::occupancy::{AdmissionCheckpoint, CapacityChange, Rectangle};
use crate::road::{RoadClosureCheckpoint, RoadClosureEdit, RoadNetwork};
use simumonde_core::lod::Lod;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScheduleError {
    Mobility(MobilityError),
    Time,
    Speed,
    Observer,
    TickOverflow,
    #[cfg(feature = "legacy-full")]
    DecisionInput,
    #[cfg(feature = "legacy-full")]
    FoodVisitInput,
    #[cfg(feature = "legacy-full")]
    WorkplaceInput,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct MobilityTick {
    pub tick: u64,
    pub time: f64,
    pub elapsed: f64,
    pub near: usize,
    pub medium: usize,
    pub distant: usize,
    pub simulated: usize,
    pub travelling: usize,
}

/// Externally resolved market eligibility and service status for one slot.
/// Building geometry and queue membership are checked by the owner.
#[cfg(feature = "legacy-full")]
#[derive(Debug, Clone, Copy)]
pub struct DecisionFrame {
    pub places: crate::decision_transaction::DecisionPlaces,
    pub current_market: crate::decision_transaction::Place,
    pub market_open: bool,
    pub market_has_stock: bool,
    pub market_accessible: bool,
    pub food_waiting: bool,
}

#[cfg(feature = "legacy-full")]
impl DecisionFrame {
    fn valid(self) -> bool {
        self.current_market.valid()
            && self.places.park.valid()
            && [self.places.workplace, self.places.clinic, self.places.food]
                .into_iter()
                .flatten()
                .all(crate::decision_transaction::Place::valid)
    }
}

/// A caller-selected market and single service candidate for this tick.
/// The caller binds the account to the configured building, and retains ownership
/// of FIFO selection, other markets and the journal.
#[cfg(feature = "legacy-full")]
pub struct HouseholdFoodVisit<'a> {
    pub slot: usize,
    pub building: usize,
    pub market: &'a mut crate::food_queue::FoodMarket,
    pub aid: &'a mut crate::food_queue::FoodAid,
}

/// Service state for one configured market. The caller must keep these accounts
/// and queue bound to the same building between ticks.
#[cfg(feature = "legacy-full")]
pub struct HouseholdFoodService<'a> {
    pub building: usize,
    pub queue: &'a mut crate::food_queue::FoodQueue,
    pub market: &'a mut crate::food_queue::FoodMarket,
    pub aid: &'a mut crate::food_queue::FoodAid,
}

/// Read-only inputs for the historical central/east market decision slice.
/// Supply the primary market first; exactly equal scores keep that market.
#[cfg(feature = "legacy-full")]
#[derive(Debug, Clone, Copy)]
pub struct HouseholdMarketOffer {
    pub building: usize,
    pub stock: u64,
    pub price: u16,
}

/// Accounts and FIFO service state for one configured market.
#[cfg(feature = "legacy-full")]
pub struct HouseholdMarketOutlet<'a> {
    pub building: usize,
    pub queue: &'a mut crate::food_queue::FoodQueue,
    pub market: &'a mut crate::food_queue::FoodMarket,
}

/// Owns the population, grid, admission queues and logical clock.
/// No services, autonomous decisions or needs are executed by this stage.
pub struct MobilityWorld {
    pub(super) mobility: Mobility,
    moving: Vec<bool>,
    time: f64,
    tick: u64,
    paused: bool,
    observer: [f64; 2],
    weather: Weather,
}

impl MobilityWorld {
    pub fn new(
        count: usize,
        seed: u32,
        road: RoadNetwork,
        places: &[(Rectangle, u32)],
    ) -> Result<Self, ScheduleError> {
        let p = LegacyPopulation::new(count, seed)
            .map_err(|_| ScheduleError::Mobility(MobilityError::Movement(MovementError::Agent)))?;
        let mobility = Mobility::new(p, road, places).map_err(ScheduleError::Mobility)?;
        Ok(Self::from_initial_mobility(mobility))
    }

    fn from_initial_mobility(mobility: Mobility) -> Self {
        let moving = vec![false; mobility.population.count()];
        Self {
            mobility,
            moving,
            time: 28_800.0,
            tick: 0,
            paused: false,
            observer: [1100.0, 740.0],
            weather: Weather::default(),
        }
    }

    pub fn mobility(&self) -> &Mobility {
        &self.mobility
    }

    /// Execute an externally authorized purchase against the owned population.
    /// This does not advance the clock or run autonomous services.
    #[cfg(all(feature = "social", feature = "economy", feature = "physiology"))]
    pub fn buy_food(
        &mut self,
        slot: usize,
        market: &mut crate::food_queue::FoodMarket,
        aid: &mut crate::food_queue::FoodAid,
        open: bool,
    ) -> bool {
        self.mobility.population.buy_food(slot, market, aid, open)
    }

    pub fn moving(&self) -> &[bool] {
        &self.moving
    }

    pub fn time(&self) -> f64 {
        self.time
    }

    pub fn tick(&self) -> u64 {
        self.tick
    }

    pub fn paused(&self) -> bool {
        self.paused
    }

    pub fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
    }

    /// Read-only scheduled metadata; the reference does not use this value
    /// in movement, rest or decision logic.
    pub fn weather(&self) -> Weather {
        self.weather
    }

    pub fn set_weather(&mut self, weather: Weather) {
        self.weather = weather;
    }

    /// Apply a historical command label, rejecting unknown labels without
    /// changing the current observation.
    pub fn set_weather_label(&mut self, label: &str) -> Result<(), UnknownWeather> {
        self.set_weather(label.parse()?);
        Ok(())
    }

    pub fn observer(&self) -> [f64; 2] {
        self.observer
    }

    pub fn set_observer(&mut self, observer: [f64; 2]) -> Result<(), ScheduleError> {
        if !observer.into_iter().all(f64::is_finite) {
            return Err(ScheduleError::Observer);
        }
        self.observer = [
            observer[0].clamp(0.0, 2400.0),
            observer[1].clamp(0.0, 1600.0),
        ];
        Ok(())
    }

    pub fn set_goal(&mut self, slot: usize, goal: [f32; 2]) -> Result<(), ScheduleError> {
        self.mobility
            .set_goal(slot, goal)
            .map_err(ScheduleError::Mobility)
    }

    /// Legacy-compatible goal and distance pair, explicitly separate from
    /// strict native goal edits. It does not advance the world clock.
    pub fn set_legacy_clamped_goal(
        &mut self,
        slot: usize,
        goal: [f64; 2],
    ) -> Result<f64, ScheduleError> {
        self.mobility
            .set_legacy_clamped_goal(slot, goal)
            .map_err(ScheduleError::Mobility)
    }

    /// Snapshot admission only; the world clock and population are not serialized.
    pub fn admission_checkpoint(&self) -> AdmissionCheckpoint {
        self.mobility.occupancy().admission_checkpoint()
    }

    /// Restore against the current scheduled world's positions and clock.
    pub fn restore_admission_checkpoint(
        &mut self,
        saved: &AdmissionCheckpoint,
    ) -> Result<(), ScheduleError> {
        let now = self.time();
        let population = &self.mobility.population;
        self.mobility
            .occupancy
            .restore_admission_checkpoint(saved, population.x(), population.y(), now)
            .map_err(|error| ScheduleError::Mobility(MobilityError::Occupancy(error)))
    }

    pub(crate) fn withdraw_exact_admission(&mut self, place: usize, slot: u32, first: f64) -> bool {
        self.mobility.occupancy.withdraw_exact(place, slot, first)
    }

    /// Observe admission waits at the authoritative simulation time.
    pub fn admission_diagnostics(
        &self,
        threshold: f64,
    ) -> Result<Vec<crate::occupancy::AdmissionDiagnostic>, ScheduleError> {
        self.mobility
            .occupancy()
            .waiting_report(self.time(), threshold)
            .map_err(|error| ScheduleError::Mobility(MobilityError::Occupancy(error)))
    }

    /// Apply a building capacity change before the next simulated movement.
    pub fn set_building_limit(&mut self, place: usize, limit: u32) -> Result<(), ScheduleError> {
        self.mobility
            .set_building_limit(place, limit)
            .map_err(ScheduleError::Mobility)
    }

    /// Restore the building limit configured when the world was created.
    pub fn reset_building_limit(&mut self, place: usize) -> Result<(), ScheduleError> {
        self.mobility
            .reset_building_limit(place)
            .map_err(ScheduleError::Mobility)
    }

    /// Apply a group of live capacity edits before the next simulated movement.
    /// Closing a building removes its own waiting queue, not its occupants or
    /// the memberships of the same entrants in other buildings' queues.
    pub fn change_building_limits(
        &mut self,
        changes: &[CapacityChange],
    ) -> Result<(), ScheduleError> {
        self.mobility
            .change_building_limits(changes)
            .map_err(ScheduleError::Mobility)
    }

    pub fn set_road_closed(
        &mut self,
        a: u8,
        b: u8,
        closed: bool,
    ) -> Result<RoadChange, ScheduleError> {
        self.mobility
            .set_road_closed(a, b, closed)
            .map_err(ScheduleError::Mobility)
    }

    /// Replan affected journeys together before the next simulated movement.
    /// This does not advance the clock or change admission requests.
    pub fn edit_road_closures(
        &mut self,
        edits: &[RoadClosureEdit],
    ) -> Result<RoadChange, ScheduleError> {
        self.mobility
            .edit_road_closures(edits)
            .map_err(ScheduleError::Mobility)
    }

    /// Save road closures only, not the clock, population or wait queues.
    pub fn road_closure_checkpoint(&self) -> RoadClosureCheckpoint {
        self.mobility.road.closure_checkpoint()
    }

    /// Restore road closures onto this running world, replanning against the
    /// restored topology. Errors leave the world and derived paths unchanged.
    pub fn restore_road_closures(
        &mut self,
        checkpoint: &RoadClosureCheckpoint,
    ) -> Result<RoadChange, ScheduleError> {
        let mut candidate = RoadNetwork::default();
        candidate
            .restore_closures(checkpoint)
            .map_err(|error| ScheduleError::Mobility(MobilityError::Road(error)))?;
        let current = self.road_closure_checkpoint();
        let restored = candidate.closure_checkpoint();
        let reopening = current
            .closed_edges
            .iter()
            .copied()
            .filter(|edge| restored.closed_edges.binary_search(edge).is_err())
            .map(|endpoints| RoadClosureEdit {
                endpoints,
                closed: false,
            });
        let closing = restored
            .closed_edges
            .iter()
            .copied()
            .filter(|edge| current.closed_edges.binary_search(edge).is_err())
            .map(|endpoints| RoadClosureEdit {
                endpoints,
                closed: true,
            });
        let edits: Vec<_> = reopening.chain(closing).collect();
        self.edit_road_closures(&edits)
    }

    /// Capture the current road closures and building admission state together.
    /// Geometry, simulated time and population positions are not serialized.
    pub fn infrastructure_checkpoint(&self) -> (RoadClosureCheckpoint, AdmissionCheckpoint) {
        (self.road_closure_checkpoint(), self.admission_checkpoint())
    }

    /// Restore road and building admission state in one operation. Admission
    /// is staged against the current positions and clock; route planning uses
    /// the restored topology. Nothing is published if either section is bad.
    pub fn restore_infrastructure_checkpoint(
        &mut self,
        checkpoint: &(RoadClosureCheckpoint, AdmissionCheckpoint),
    ) -> Result<RoadChange, ScheduleError> {
        let (roads, admission) = checkpoint;
        let population = &self.mobility.population;
        let staged_admission = self
            .mobility
            .occupancy
            .stage_admission_checkpoint(admission, population.x(), population.y(), self.time)
            .map_err(|error| ScheduleError::Mobility(MobilityError::Occupancy(error)))?;
        // Road restore validates and stages all affected routes before
        // mutation. Assigning the already validated admission state cannot
        // fail, so success commits both sections without rollback.
        let road_change = self.restore_road_closures(roads)?;
        self.mobility.occupancy = staged_admission;
        Ok(road_change)
    }

    /// Rebuild the reference indexes in ascending slot order at every tick,
    /// prune admission requests, then advance only agents due at their LOD.
    /// Elapsed time is measured since each agent's own last update.
    pub fn step(&mut self, real_seconds: f64, speed: f64) -> Result<MobilityTick, ScheduleError> {
        self.step_inner(
            real_seconds,
            speed,
            |_, _, _| {},
            |p, slot, time, _| {
                p.population.last_update[slot] = time;
            },
        )
    }

    /// Compose movement with the selected abstract needs, using the final
    /// arrival status. Autonomous decisions and service effects remain separate.
    #[cfg(all(feature = "behavior", any(feature = "physiology", feature = "social")))]
    pub fn step_with_needs(
        &mut self,
        real_seconds: f64,
        speed: f64,
    ) -> Result<MobilityTick, ScheduleError> {
        self.step_inner(real_seconds, speed, |_, _, _| {}, advance_scheduled_needs)
    }

    /// Update one assigned workplace's owned capacity. On the first closure,
    /// active workers assigned to that building leave Work immediately, cancel
    /// any admission request, and become due for the next scheduled decision.
    /// This does not move them, close accrued wages, or advance the clock.
    /// Reopening does not redirect their in-flight routes.
    #[cfg(feature = "legacy-full")]
    pub fn set_workplace_capacity(
        &mut self,
        building: usize,
        capacity: u32,
        assignments: &[Option<usize>],
    ) -> Result<usize, ScheduleError> {
        use crate::decision::Activity;
        self.workplace_places(assignments)?;
        let before = self
            .mobility
            .occupancy
            .building_load(building)
            .ok_or(ScheduleError::WorkplaceInput)?;
        self.set_building_limit(building, capacity)?;
        if capacity != 0 || before.capacity == 0 {
            return Ok(0);
        }
        let m = &mut self.mobility;
        let mut released = 0;
        for (slot, &assignment) in assignments.iter().enumerate() {
            if assignment == Some(building)
                && m.population.jobs[slot] != 0
                && m.population.activity[slot] == Activity::Work as u8
            {
                m.population.activity[slot] = 0;
                m.population.next_decision[slot] = self.time;
                m.occupancy.cancel(slot as u32);
                released += 1;
            }
        }
        Ok(released)
    }

    /// Run scheduled decisions with workplace geometry and open status taken
    /// from owned buildings. Other decision and service inputs remain external.
    #[cfg(feature = "legacy-full")]
    pub fn step_with_workplaces(
        &mut self,
        real_seconds: f64,
        speed: f64,
        frames: &[DecisionFrame],
        assignments: &[Option<usize>],
        cancelled_food: &mut Vec<usize>,
    ) -> Result<MobilityTick, ScheduleError> {
        let derived = self.workplace_frames(frames, assignments)?;
        self.step_with_decisions(real_seconds, speed, &derived, cancelled_food)
    }

    #[cfg(feature = "legacy-full")]
    fn workplace_frames(
        &self,
        frames: &[DecisionFrame],
        assignments: &[Option<usize>],
    ) -> Result<Vec<DecisionFrame>, ScheduleError> {
        if frames.len() != self.mobility.population.count() {
            return Err(ScheduleError::DecisionInput);
        }
        let work = self.workplace_places(assignments)?;
        let derived: Vec<_> = frames
            .iter()
            .zip(work)
            .map(|(&frame, workplace)| {
                let mut frame = frame;
                frame.places.workplace = workplace;
                frame
            })
            .collect();
        Ok(derived)
    }

    #[cfg(feature = "legacy-full")]
    fn workplace_places(
        &self,
        assignments: &[Option<usize>],
    ) -> Result<Vec<Option<crate::decision_transaction::Place>>, ScheduleError> {
        use crate::decision_transaction::Place;
        if assignments.len() != self.mobility.population.count() {
            return Err(ScheduleError::WorkplaceInput);
        }
        let occupancy = &self.mobility.occupancy;
        assignments
            .iter()
            .map(|&assignment| {
                let Some(building) = assignment else {
                    return Ok(None);
                };
                let (r, _) = occupancy
                    .configured_places()
                    .nth(building)
                    .ok_or(ScheduleError::WorkplaceInput)?;
                let place = Place {
                    x: r.x,
                    y: r.y,
                    width: r.width,
                    height: r.height,
                };
                if !place.valid() {
                    return Err(ScheduleError::WorkplaceInput);
                }
                Ok(occupancy
                    .building_load(building)
                    .filter(|load| load.capacity > 0)
                    .map(|_| place))
            })
            .collect()
    }

    /// Integrate autonomous decisions before movement and needs. The caller
    /// resolves economic eligibility; cancelled food requests are reported.
    #[cfg(feature = "legacy-full")]
    pub fn step_with_decisions(
        &mut self,
        real_seconds: f64,
        speed: f64,
        frames: &[DecisionFrame],
        cancelled_food: &mut Vec<usize>,
    ) -> Result<MobilityTick, ScheduleError> {
        self.step_with_decisions_collect_work(real_seconds, speed, frames, cancelled_food, None)
    }

    #[cfg(feature = "legacy-full")]
    fn step_with_decisions_collect_work(
        &mut self,
        real_seconds: f64,
        speed: f64,
        frames: &[DecisionFrame],
        cancelled_food: &mut Vec<usize>,
        mut work: Option<(
            town_household::HouseholdWorkMode,
            &mut Vec<HouseholdWorkPeriod>,
        )>,
    ) -> Result<MobilityTick, ScheduleError> {
        use std::cell::Cell;
        use town_household::BeforeHouseholdWork;
        if work.is_some()
            && self
                .mobility
                .population
                .work_seconds
                .iter()
                .any(|seconds| !(0.0..1200.0).contains(seconds))
        {
            return Err(ScheduleError::WorkplaceInput);
        }
        let mode = work.as_ref().map(|(mode, _)| *mode);
        let before_work = Cell::new(None);
        if frames.len() != self.mobility.population.count()
            || !frames.iter().copied().all(DecisionFrame::valid)
        {
            return Err(ScheduleError::DecisionInput);
        }
        let mut cancelled = Vec::new();
        let stats = self.step_inner(
            real_seconds,
            speed,
            |m, slot, now| {
                use crate::decision::{DecisionGateContext, JourneyStatus};
                use crate::decision_transaction::RouteProposal;
                if mode.is_some_and(|mode| mode.includes(m.population.employer[slot])) {
                    before_work.set(Some(BeforeHouseholdWork::capture(&m.population, slot, now)));
                }
                let input = frames[slot];
                let p = &mut m.population;
                let from = [f64::from(p.x[slot]), f64::from(p.y[slot])];
                let dx = from[0] - f64::from(p.goal_x[slot]);
                let dy = from[1] - f64::from(p.goal_y[slot]);
                let inside = |place: crate::decision_transaction::Place| {
                    (place.x..=place.x + place.width).contains(&from[0])
                        && (place.y..=place.y + place.height).contains(&from[1])
                };
                let gate = DecisionGateContext {
                    current_activity: p.activity[slot],
                    health: p.health[slot],
                    hunger: p.hunger[slot],
                    energy: p.energy[slot],
                    employed: p.jobs[slot] > 0,
                    workplace_open: input.places.workplace.is_some(),
                    clinic_open: input.places.clinic.is_some(),
                    market_open: input.market_open,
                    alternative_market: input.places.alternative_market_exists,
                    market_has_stock: input.market_has_stock,
                    market_accessible: input.market_accessible,
                    food_possible: input.places.food.is_some(),
                    inside_clinic: input.places.clinic.is_some_and(inside),
                    inside_market: inside(input.current_market),
                    food_waiting: input.food_waiting,
                    journey: JourneyStatus {
                        route_count: p.route_count[slot],
                        route_cursor: p.route_cursor[slot],
                        distance_squared: dx * dx + dy * dy,
                    },
                    deadline_reached: now >= p.next_decision[slot],
                };
                if !gate.should_redecide() {
                    return;
                }
                let mut places = input.places;
                places.has_admission_request = m.occupancy.has_waiting(slot as u32);
                let road = &m.road;
                let effect = p
                    .decide_agent(slot, now, places, |goal| {
                        road.plan(from, goal.map(f64::from))
                            .ok()
                            .map(|route| RouteProposal {
                                count: route.count,
                                nodes: route.nodes,
                                distance: route.distance,
                            })
                    })
                    .expect("validated owned decision geometry and clock");
                if effect.cancel_admission {
                    m.occupancy.cancel(slot as u32);
                }
                if effect.cancel_food_wait {
                    cancelled.push(slot);
                }
            },
            |m, slot, now, outcome| {
                if let (Some((_, periods)), Some(before)) = (work.as_mut(), before_work.take()) {
                    before.accrue(m, slot, frames[slot].places.workplace, outcome, periods);
                }
                let p = &mut m.population;
                let context = crate::needs::ActivityContext {
                    resting_at_destination: outcome.at_destination
                        && p.activity[slot] == crate::decision::Activity::Rest as u8,
                    socialising_at_destination: outcome.at_destination
                        && p.activity[slot] == crate::decision::Activity::Social as u8,
                };
                p.advance_needs(slot, now, context)
                    .expect("validated owned slot and monotonic clock");
            },
        )?;
        *cancelled_food = cancelled;
        Ok(stats)
    }

    /// Advance scheduled decisions and motion using two real market options.
    /// The offers bind prices and stock to owned building geometry/capacity.
    /// The live roads, household wallet/bond and aid balance determine which
    /// food goals are possible before the urgency and activity-selection gates.
    /// This step does not purchase and does not mutate aid or a food queue.
    #[cfg(feature = "legacy-full")]
    pub fn step_with_household_market_choices(
        &mut self,
        real_seconds: f64,
        speed: f64,
        frames: &[DecisionFrame],
        offers: [HouseholdMarketOffer; 2],
        aid: &crate::food_queue::FoodAid,
        cancelled_food: &mut Vec<usize>,
    ) -> Result<MobilityTick, ScheduleError> {
        let derived = self.household_market_frames(frames, offers, aid, None)?;
        self.step_with_decisions(real_seconds, speed, &derived, cancelled_food)
    }

    #[cfg(feature = "legacy-full")]
    fn household_market_frames(
        &self,
        frames: &[DecisionFrame],
        offers: [HouseholdMarketOffer; 2],
        aid: &crate::food_queue::FoodAid,
        queues: Option<[&crate::food_queue::FoodQueue; 2]>,
    ) -> Result<Vec<DecisionFrame>, ScheduleError> {
        use crate::decision_transaction::Place;
        if offers[0].building == offers[1].building
            || offers.iter().any(|offer| offer.price == 0)
            || aid.spent > 120
        {
            return Err(ScheduleError::FoodVisitInput);
        }
        let m = &self.mobility;
        if frames.len() != m.population.count() {
            return Err(ScheduleError::DecisionInput);
        }
        let market = |offer: HouseholdMarketOffer| {
            let (r, _) = m.occupancy.configured_places().nth(offer.building)?;
            let place = Place {
                x: r.x,
                y: r.y,
                width: r.width,
                height: r.height,
            };
            if !place.valid() {
                return None;
            }
            Some((
                r,
                place,
                m.occupancy.building_load(offer.building)?.capacity > 0,
            ))
        };
        let markets = [
            market(offers[0]).ok_or(ScheduleError::FoodVisitInput)?,
            market(offers[1]).ok_or(ScheduleError::FoodVisitInput)?,
        ];
        let p = &m.population;
        let mut derived = frames.to_vec();
        for (slot, f) in derived.iter_mut().enumerate() {
            let position = [f64::from(p.x[slot]), f64::from(p.y[slot])];
            let goal = [f64::from(p.goal_x[slot]), f64::from(p.goal_y[slot])];
            let current = usize::from(markets[1].0.contains(goal));
            let funding = |price, stocked_and_open| {
                household_food_access(p, slot, price, stocked_and_open, aid)
            };
            let score = |index: usize| {
                let (r, _, open) = markets[index];
                let offer = offers[index];
                if !open || offer.stock == 0 || !funding(offer.price, true) {
                    return None;
                }
                let center = [r.x + r.width / 2.0, r.y + r.height / 2.0];
                if m.road.any_closed()
                    && !m
                        .road
                        .plan_path(position, center)
                        .is_ok_and(|path| !path.is_empty())
                {
                    return None;
                }
                Some(
                    (position[0] - center[0]).hypot(position[1] - center[1])
                        + 50.0 * f64::from(offer.price),
                )
            };
            let selected = match (score(0), score(1)) {
                (Some(a), Some(b)) => Some(usize::from(b < a)),
                (Some(_), None) => Some(0),
                (None, Some(_)) => Some(1),
                (None, None) => None,
            };
            f.current_market = markets[current].1;
            f.market_open = markets[current].2;
            f.market_has_stock = offers[current].stock > 0;
            f.market_accessible =
                funding(offers[current].price, f.market_has_stock && f.market_open);
            if let Some(queues) = queues {
                f.food_waiting = queues[current].waiting().contains_key(&slot);
            }
            f.places.alternative_market_exists = true;
            f.places.selected_market_changed = selected.is_some_and(|index| index != current);
            f.places.food = selected.map(|index| markets[index].1);
        }
        Ok(derived)
    }

    /// Choose, move and serve two household market outlets in one simulation
    /// tick. Inputs and returned reports are primary then alternate. When both
    /// can serve, the alternate commits first, matching reference market order.
    /// The caller owns account/queue bindings and any external journal.
    #[cfg(feature = "legacy-full")]
    pub fn step_with_household_markets(
        &mut self,
        real_seconds: f64,
        speed: f64,
        frames: &[DecisionFrame],
        outlets: [HouseholdMarketOutlet<'_>; 2],
        aid: &mut crate::food_queue::FoodAid,
    ) -> Result<(MobilityTick, [crate::food_queue::FoodReport; 2]), ScheduleError> {
        self.step_with_household_markets_collect_work(
            real_seconds,
            speed,
            frames,
            outlets,
            aid,
            None,
        )
    }

    #[cfg(feature = "legacy-full")]
    fn step_with_household_markets_collect_work(
        &mut self,
        real_seconds: f64,
        speed: f64,
        frames: &[DecisionFrame],
        mut outlets: [HouseholdMarketOutlet<'_>; 2],
        aid: &mut crate::food_queue::FoodAid,
        work: Option<(
            town_household::HouseholdWorkMode,
            &mut Vec<HouseholdWorkPeriod>,
        )>,
    ) -> Result<(MobilityTick, [crate::food_queue::FoodReport; 2]), ScheduleError> {
        use crate::food_queue::{FoodFrame, FoodReport};
        if !real_seconds.is_finite() {
            return Err(ScheduleError::Time);
        }
        if !(0.25..=8.0).contains(&speed) {
            return Err(ScheduleError::Speed);
        }
        let count = self.mobility.population.count();
        let previous = self.time;
        let now = if self.paused {
            previous
        } else {
            previous + real_seconds.clamp(0.0, 0.5) * speed * 12.0
        };
        if !(0.0..=9_007_199_254_740_991.0 / 8.0).contains(&now)
            || outlets.iter().any(|outlet| {
                outlet
                    .queue
                    .waiting()
                    .iter()
                    .any(|(&slot, &at)| slot >= count || !(0.0..=previous).contains(&at))
            })
        {
            return Err(ScheduleError::FoodVisitInput);
        }
        let offers = [0, 1].map(|i| HouseholdMarketOffer {
            building: outlets[i].building,
            stock: outlets[i].market.stock,
            price: outlets[i].market.price,
        });
        let derived = self.household_market_frames(
            frames,
            offers,
            aid,
            Some([outlets[0].queue, outlets[1].queue]),
        )?;
        let geometry = offers.map(|offer| {
            let occ = &self.mobility.occupancy;
            let (rectangle, _) = occ
                .configured_places()
                .nth(offer.building)
                .expect("preflight building");
            let open = occ
                .building_load(offer.building)
                .expect("preflight building")
                .capacity
                > 0;
            (rectangle, open)
        });
        let mut cancelled = Vec::new();
        let tick = self.step_with_decisions_collect_work(
            real_seconds,
            speed,
            &derived,
            &mut cancelled,
            work,
        )?;
        let mut reports = [FoodReport::default(), FoodReport::default()];
        if self.paused {
            return Ok((tick, reports));
        }
        for slot in cancelled {
            for outlet in &mut outlets {
                outlet.queue.cancel(slot);
            }
        }
        let p = &mut self.mobility.population;
        for i in [1, 0] {
            let outlet = &mut outlets[i];
            let (rectangle, open) = geometry[i];
            let candidates: Vec<_> = (0..count)
                .filter(|&slot| {
                    let goal = [f64::from(p.goal_x[slot]), f64::from(p.goal_y[slot])];
                    open && (i == 1 || !geometry[1].0.contains(goal))
                        && p.hunger[slot] >= 50
                        && household_arrived_at_market(p, slot, rectangle)
                        && household_food_access(
                            p,
                            slot,
                            outlet.market.price,
                            outlet.market.stock > 0,
                            aid,
                        )
                })
                .collect();
            reports[i] = outlet
                .queue
                .serve(
                    FoodFrame {
                        now: tick.time,
                        previous,
                        tick: tick.tick,
                        population: count,
                    },
                    &candidates,
                    |slot| {
                        let served = p.serve_household_food(slot, outlet.market, aid);
                        if served {
                            p.next_decision[slot] = tick.time;
                        }
                        served
                    },
                )
                .expect("preflight queue and unique scheduled residents");
        }
        Ok((tick, reports))
    }

    /// Advance the normal decisions, travel and needs tick, then serve at most
    /// one nominated resident who has reached the open market. No credit is
    /// banked while idle or paused. Returns whether the purchase succeeded.
    #[cfg(feature = "legacy-full")]
    pub fn step_with_household_food(
        &mut self,
        real_seconds: f64,
        speed: f64,
        frames: &[DecisionFrame],
        cancelled_food: &mut Vec<usize>,
        visit: HouseholdFoodVisit<'_>,
    ) -> Result<(MobilityTick, bool), ScheduleError> {
        let slot = visit.slot;
        let occupancy = &self.mobility.occupancy;
        let (rectangle, _) = occupancy
            .configured_places()
            .nth(visit.building)
            .ok_or(ScheduleError::FoodVisitInput)?;
        if slot >= self.mobility.population.count() {
            return Err(ScheduleError::FoodVisitInput);
        }
        let open = occupancy
            .building_load(visit.building)
            .is_some_and(|load| load.capacity > 0);
        let previous = self.time;
        let tick = self.step_with_decisions(real_seconds, speed, frames, cancelled_food)?;
        // The archive uses absolute interval boundaries, not fractional credit
        // saved per resident or per market.
        let credits = |time: f64| (time * (20.0 / 3.0) + 1e-7_f64).floor();
        if !open || credits(tick.time) <= credits(previous) {
            return Ok((tick, false));
        }
        let p = &mut self.mobility.population;
        let served = household_arrived_at_market(p, slot, rectangle)
            && p.serve_household_food(slot, visit.market, visit.aid);
        if served {
            p.next_decision[slot] = tick.time;
        }
        Ok((tick, served))
    }

    /// Set a scheduled single market's building limit, or restore its configured
    /// limit with `None`. A closed market loses its food requests immediately
    /// (even while paused), before a save can preserve stale FIFO priority.
    /// The caller binds the queue to this building; inventory, cash, residents
    /// and clock are untouched. Returns the number of cancelled food requests.
    #[cfg(feature = "legacy-full")]
    pub fn edit_household_market_capacity(
        &mut self,
        building: usize,
        limit: Option<u32>,
        queue: &mut crate::food_queue::FoodQueue,
    ) -> Result<usize, ScheduleError> {
        let (_, configured) = self
            .mobility
            .occupancy
            .configured_places()
            .nth(building)
            .ok_or(ScheduleError::FoodVisitInput)?;
        let population = self.mobility.population.count();
        if queue
            .waiting()
            .iter()
            .any(|(&slot, &at)| slot >= population || !(0.0..=self.time).contains(&at))
        {
            return Err(ScheduleError::FoodVisitInput);
        }
        let edit = limit.map_or(CapacityChange::Reset { place: building }, |limit| {
            CapacityChange::Set {
                place: building,
                limit,
            }
        });
        self.change_building_limits(&[edit])?;
        if limit.unwrap_or(configured) == 0 {
            let removed = queue.waiting().len();
            *queue = crate::food_queue::FoodQueue::default();
            Ok(removed)
        } else {
            Ok(0)
        }
    }

    /// Advance the scheduled population, then select eligible arrivals at one
    /// configured market. The food queue preserves oldest waiting time first,
    /// breaking equal times by the reference's rotating slot rank. Failed
    /// transactions do not consume service capacity.
    ///
    /// The caller still supplies cross-market decision frames and can disallow
    /// market access. A positive hint never substitutes for live funding from
    /// the resident, eligible household partner or available food aid.
    /// This method owns no journal or multi-market ordering.
    #[cfg(feature = "legacy-full")]
    pub fn step_with_household_food_queue(
        &mut self,
        real_seconds: f64,
        speed: f64,
        frames: &[DecisionFrame],
        service: HouseholdFoodService<'_>,
    ) -> Result<(MobilityTick, crate::food_queue::FoodReport), ScheduleError> {
        self.step_with_household_food_queue_work(real_seconds, speed, frames, service, None)
    }

    #[cfg(feature = "legacy-full")]
    fn step_with_household_food_queue_work(
        &mut self,
        real_seconds: f64,
        speed: f64,
        frames: &[DecisionFrame],
        service: HouseholdFoodService<'_>,
        work: Option<(
            town_household::HouseholdWorkMode,
            &mut Vec<HouseholdWorkPeriod>,
        )>,
    ) -> Result<(MobilityTick, crate::food_queue::FoodReport), ScheduleError> {
        use crate::food_queue::FoodFrame;
        let occupancy = &self.mobility.occupancy;
        let (rectangle, _) = occupancy
            .configured_places()
            .nth(service.building)
            .ok_or(ScheduleError::FoodVisitInput)?;
        let open = occupancy
            .building_load(service.building)
            .is_some_and(|load| load.capacity > 0);
        let count = self.mobility.population.count();
        let previous = self.time;
        if !real_seconds.is_finite() {
            return Err(ScheduleError::Time);
        }
        if !(0.25..=8.0).contains(&speed) {
            return Err(ScheduleError::Speed);
        }
        let now = if self.paused {
            previous
        } else {
            previous + real_seconds.clamp(0.0, 0.5) * speed * 12.0
        };
        // Same absolute arithmetic bound used by FoodQueue::serve. Validate
        // before any motion so a queue from an incompatible timeline is atomic.
        if !(0.0..=9_007_199_254_740_991.0 / 8.0).contains(&now)
            || service.queue.waiting().iter().any(|(&slot, &at)| {
                slot >= count || !at.is_finite() || !(0.0..=previous).contains(&at)
            })
        {
            return Err(ScheduleError::FoodVisitInput);
        }
        let belongs = |p: crate::decision_transaction::Place| {
            (p.x, p.y, p.width, p.height)
                == (rectangle.x, rectangle.y, rectangle.width, rectangle.height)
        };
        if frames.len() != count {
            return Err(ScheduleError::DecisionInput);
        }
        let stock_available = service.market.stock > 0;
        let price = service.market.price;
        let mut decisions = frames.to_vec();
        for (slot, f) in decisions.iter_mut().enumerate() {
            let access = household_food_access(
                &self.mobility.population,
                slot,
                price,
                stock_available && open,
                service.aid,
            );
            if belongs(f.current_market) {
                f.market_open &= open;
                f.market_has_stock = stock_available;
                f.market_accessible &= access;
                f.food_waiting = service.queue.waiting().contains_key(&slot);
            }
            if f.places.food.is_some_and(belongs) && (!open || !stock_available || !access) {
                f.places.food = None;
            }
        }
        let mut cancelled = Vec::new();
        let tick = self.step_with_decisions_collect_work(
            real_seconds,
            speed,
            &decisions,
            &mut cancelled,
            work,
        )?;
        if self.paused {
            return Ok((tick, crate::food_queue::FoodReport::default()));
        }
        for slot in cancelled {
            service.queue.cancel(slot);
        }
        let p = &mut self.mobility.population;
        let mut candidates = Vec::new();
        if open {
            // The mobility tick keeps this index synchronized on each accepted
            // move. Query after movement so arrivals (including those crossing
            // into this exact rectangle) enter service immediately. FoodQueue
            // owns the wait/rotation ranking, never spatial iteration order.
            self.mobility
                .grid
                .rectangle_candidates_into(rectangle, p.x(), p.y(), &mut candidates)
                .expect("validated owned service rectangle and post-movement index");
            candidates.retain(|&slot| {
                belongs(frames[slot].current_market)
                    && frames[slot].market_accessible
                    && p.hunger[slot] >= 50
                    && household_arrived_at_market(p, slot, rectangle)
                    && household_food_access(p, slot, price, stock_available, service.aid)
            });
        }
        let report = service
            .queue
            .serve(
                FoodFrame {
                    now: tick.time,
                    previous,
                    tick: tick.tick,
                    population: count,
                },
                &candidates,
                |slot| {
                    let served = p.serve_household_food(slot, service.market, service.aid);
                    if served {
                        p.next_decision[slot] = tick.time;
                    }
                    served
                },
            )
            .expect("validated queue chronology, bounded clock, and unique owned slots");
        Ok((tick, report))
    }

    fn step_inner(
        &mut self,
        real_seconds: f64,
        speed: f64,
        mut before: impl FnMut(&mut Mobility, usize, f64),
        mut after: impl FnMut(&mut Mobility, usize, f64, crate::movement::MovementOutcome),
    ) -> Result<MobilityTick, ScheduleError> {
        if !real_seconds.is_finite() {
            return Err(ScheduleError::Time);
        }
        if !(0.25..=8.0).contains(&speed) {
            return Err(ScheduleError::Speed);
        }
        if self.paused {
            return Ok(MobilityTick {
                tick: self.tick,
                time: self.time,
                ..MobilityTick::default()
            });
        }
        let elapsed = real_seconds.clamp(0.0, 0.5) * speed * 12.0;
        let time = self.time + elapsed;
        if !time.is_finite() {
            return Err(ScheduleError::Time);
        }
        let tick = self
            .tick
            .checked_add(1)
            .ok_or(ScheduleError::TickOverflow)?;

        let m = &mut self.mobility;
        // The owner never exposes mutable positions or routes. All grid and
        // occupancy inputs below are derived from already validated state.
        m.grid
            .rebuild(m.population.x(), m.population.y())
            .expect("owned population and grid");
        m.occupancy
            .rebuild(&m.grid, m.population.x(), m.population.y())
            .expect("owned occupancy and grid");
        m.occupancy
            .prune(time, 3600.0)
            .expect("validated logical time");
        let mut stats = MobilityTick {
            tick,
            time,
            elapsed,
            ..MobilityTick::default()
        };
        for slot in 0..m.population.count() {
            let p = &m.population;
            let dx = f64::from(p.x[slot]) - self.observer[0];
            let dy = f64::from(p.y[slot]) - self.observer[1];
            let lod = Lod::from_distance_squared(dx * dx + dy * dy).expect("bounded geometry");
            match lod {
                Lod::Near => stats.near += 1,
                Lod::Medium => stats.medium += 1,
                Lod::Distant => stats.distant += 1,
            }
            if !lod.is_due(tick, slot as u64) {
                continue;
            }
            let frame = MobilityFrame {
                now: time,
                elapsed: (time - p.last_update[slot]).clamp(0.0, 86_400.0),
                tick,
                lod_stride: lod.period(),
                physical: lod == Lod::Near,
                was_moving: self.moving[slot],
                previous_final_leg: p.route_count[slot] != 255
                    && p.route_cursor[slot] >= p.route_count[slot],
                radius: 0.6,
                cell_limit: 32,
            };
            before(m, slot, time);
            let step = m
                .advance(slot, frame)
                .expect("validated owned movement frame");
            after(m, slot, time, step.outcome);
            self.moving[slot] = step.outcome.moving;
            #[cfg(feature = "behavior")]
            {
                m.population.state[slot] = u8::from(step.outcome.moving);
            }
            stats.simulated += 1;
            stats.travelling += usize::from(step.outcome.moving);
        }
        self.time = time;
        self.tick = tick;
        Ok(stats)
    }
}

#[cfg(all(feature = "behavior", any(feature = "physiology", feature = "social")))]
fn advance_scheduled_needs(
    m: &mut Mobility,
    slot: usize,
    time: f64,
    outcome: crate::movement::MovementOutcome,
) {
    let p = &mut m.population;
    let context = crate::needs::ActivityContext {
        resting_at_destination: outcome.at_destination
            && p.activity[slot] == crate::decision::Activity::Rest as u8,
        socialising_at_destination: outcome.at_destination
            && p.activity[slot] == crate::decision::Activity::Social as u8,
    };
    let delta = p
        .advance_needs(slot, time, context)
        .expect("validated owned slot and monotonic clock");
    #[cfg(all(feature = "social", not(feature = "physiology")))]
    if let Some(meters) = &mut m.rest_energy {
        let meter = &mut meters[slot];
        meter.update(delta.elapsed, context.resting_at_destination);
        if context.resting_at_destination && meter.energy > 90 {
            p.next_decision[slot] = time + 400.0;
        }
    }
    let _ = delta;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn historical_world_mobility_clock() {
        let mut p = LegacyPopulation::new(3, 1).unwrap();
        p.x.copy_from_slice(&[100.0, 500.0, 1000.0]);
        p.y.fill(100.0);
        let mut m = Mobility::new(p, RoadNetwork::default(), &[]).unwrap();
        for (slot, x) in [200.0, 600.0, 1100.0].into_iter().enumerate() {
            m.set_goal(slot, [x, 100.0]).unwrap();
        }
        let mut world = MobilityWorld::from_initial_mobility(m);
        world.set_observer([100.0, 100.0]).unwrap();
        let mut previous = 0;
        let mut cases = 0;
        for row in include_str!("../../../../fixtures/world-mobility-v0.4.126.tsv")
            .lines()
            .skip(1)
        {
            let v: Vec<f64> = row.split('\t').map(|s| s.parse().unwrap()).collect();
            assert_eq!(v.len(), 15);
            let tick = v[0] as u64;
            let mut stats = MobilityTick::default();
            for _ in previous..tick {
                stats = world.step(0.125, 1.0).unwrap();
            }
            previous = tick;
            assert_eq!(stats.tick, tick);
            assert_eq!(stats.time, v[1]);
            assert_eq!(stats.near, v[2] as usize);
            assert_eq!(stats.medium, v[3] as usize);
            assert_eq!(stats.distant, v[4] as usize);
            assert_eq!(stats.simulated, v[5] as usize);
            let p = world.mobility().population();
            for slot in 0..3 {
                assert_eq!(p.x()[slot].to_bits(), v[6 + slot] as u32, "tick {tick}");
                assert_eq!(p.y()[slot], 100.0);
                assert_eq!(p.last_update()[slot], v[9 + slot]);
                assert_eq!(world.moving()[slot], v[12 + slot] != 0.0);
            }
            assert_eq!(world.mobility().grid().density().total, 3);
            cases += 1;
        }
        assert_eq!(cases, 10);
        assert_eq!(world.tick(), 55);
    }

    #[test]
    fn paused_and_invalid_frames_preserve_clock_and_state() {
        let mut world = MobilityWorld::new(1, 1, RoadNetwork::default(), &[]).unwrap();
        let position = world.mobility().population().x()[0];
        let before = world.mobility().metrics();
        assert_eq!(world.step(f64::NAN, 1.0), Err(ScheduleError::Time));
        assert_eq!(world.step(0.1, 9.0), Err(ScheduleError::Speed));
        assert_eq!(
            world.set_observer([f64::NAN, 0.0]),
            Err(ScheduleError::Observer)
        );
        world.set_paused(true);
        assert_eq!(world.step(0.5, 1.0).unwrap().tick, 0);
        assert_eq!(world.time(), 28_800.0);
        assert_eq!(world.mobility().population().x()[0], position);
        assert_eq!(world.mobility().metrics(), before);
        world.set_paused(false);
        world.set_observer([1000.0, 1000.0]).unwrap();
        assert_eq!(world.step(0.0, 1.0).unwrap().tick, 1);
        assert_eq!(world.time(), 28_800.0);
    }

    #[cfg(feature = "legacy-full")]
    #[test]
    fn decisions_run_before_motion_only_for_due_slots() {
        use crate::decision_transaction::{DecisionPlaces, Place};
        let mut p = LegacyPopulation::new(2, 1).unwrap();
        p.x.copy_from_slice(&[100.0, 1000.0]);
        p.y.fill(100.0);
        p.health.fill(20);
        let m = Mobility::new(p, RoadNetwork::default(), &[]).unwrap();
        let mut world = MobilityWorld::from_initial_mobility(m);
        world.set_observer([100.0, 100.0]).unwrap();
        let place = Place {
            x: 120.0,
            y: 90.0,
            width: 40.0,
            height: 40.0,
        };
        let input = DecisionFrame {
            places: DecisionPlaces {
                workplace: None,
                clinic: Some(place),
                food: None,
                park: place,
                has_admission_request: false,
                alternative_market_exists: false,
                selected_market_changed: false,
            },
            current_market: place,
            market_open: false,
            market_has_stock: false,
            market_accessible: false,
            food_waiting: false,
        };
        let mut cancelled = Vec::new();
        assert_eq!(
            world.step_with_decisions(0.1, 1.0, &[input], &mut cancelled),
            Err(ScheduleError::DecisionInput)
        );
        assert_eq!(world.tick(), 0);
        world
            .step_with_decisions(0.1, 1.0, &[input; 2], &mut cancelled)
            .unwrap();
        let p = world.mobility().population();
        assert_eq!(p.activity(), &[5, 5]);
        assert!(p.x()[0] > 100.0);
        assert!(p.next_decision().iter().all(|&t| t > 28_801.2));
        assert_eq!(p.state()[0], 1);
    }

    #[cfg(feature = "legacy-full")]
    #[test]
    fn historical_world_mobility_and_needs_share_elapsed_time() {
        let mut p = LegacyPopulation::new(3, 1).unwrap();
        p.x.copy_from_slice(&[100.0, 500.0, 1000.0]);
        p.y.fill(100.0);
        p.health.fill(100);
        p.hunger.fill(20);
        p.energy.fill(60);
        p.social.fill(55);
        p.activity.copy_from_slice(&[3, 6, 3]);
        let mut m = Mobility::new(p, RoadNetwork::default(), &[]).unwrap();
        for (slot, x) in [200.0, 600.0, 1100.0].into_iter().enumerate() {
            m.set_goal(slot, [x, 100.0]).unwrap();
        }
        let mut world = MobilityWorld::from_initial_mobility(m);
        world.set_observer([100.0, 100.0]).unwrap();
        let mut previous = 0;
        let mut cases = 0;
        for row in include_str!("../../../../fixtures/world-mobility-needs-v0.4.126.tsv")
            .lines()
            .skip(1)
        {
            let v: Vec<u64> = row.split('\t').map(|s| s.parse().unwrap()).collect();
            assert_eq!(v.len(), 19);
            let tick = v[0];
            for _ in previous..tick {
                world.step_with_needs(0.5, 1.0).unwrap();
            }
            previous = tick;
            let p = world.mobility().population();
            for slot in 0..3 {
                assert_eq!(u64::from(p.hunger[slot]), v[1 + slot], "tick {tick}");
                assert_eq!(u64::from(p.energy[slot]), v[4 + slot], "tick {tick}");
                assert_eq!(u64::from(p.social[slot]), v[7 + slot], "tick {tick}");
                assert_eq!(
                    u64::from(p.hunger_acc[slot].to_bits()),
                    v[10 + slot],
                    "tick {tick}"
                );
                assert_eq!(
                    u64::from(p.energy_acc[slot].to_bits()),
                    v[13 + slot],
                    "tick {tick}"
                );
                assert_eq!(
                    u64::from(p.social_acc[slot].to_bits()),
                    v[16 + slot],
                    "tick {tick}"
                );
            }
            cases += 1;
        }
        assert_eq!(cases, 10);
        assert_eq!(world.tick(), 55);
    }
}

#[cfg(test)]
#[path = "world_road_batch_tests.rs"]
mod road_batch_tests;

#[cfg(test)]
#[path = "infrastructure_checkpoint_tests.rs"]
mod infrastructure_checkpoint_tests;

#[cfg(all(test, feature = "legacy-full"))]
#[path = "household_visit_tests.rs"]
mod household_visit_tests;

#[cfg(feature = "legacy-full")]
fn household_food_access(
    p: &LegacyPopulation,
    slot: usize,
    price: u16,
    stocked_and_open: bool,
    aid: &crate::food_queue::FoodAid,
) -> bool {
    let partner_wallet = p
        .household_partner(slot)
        .filter(|_| p.household_bond(slot).is_some_and(|bond| bond >= 30))
        .map_or(0, |partner| u64::from(p.wallet[partner]));
    let deficit = u64::from(price).saturating_sub(u64::from(p.wallet[slot]) + partner_wallet);
    deficit == 0
        || (stocked_and_open
            && p.hunger[slot] >= 90
            && deficit <= 120_u64.saturating_sub(aid.spent)
            && deficit <= aid.treasury.saturating_sub(120))
}

#[cfg(feature = "legacy-full")]
fn household_arrived_at_market(p: &LegacyPopulation, slot: usize, rectangle: Rectangle) -> bool {
    use crate::decision::{Activity, JourneyStatus};
    let position = [f64::from(p.x[slot]), f64::from(p.y[slot])];
    let goal = [f64::from(p.goal_x[slot]), f64::from(p.goal_y[slot])];
    let dx = position[0] - goal[0];
    let dy = position[1] - goal[1];
    let journey = JourneyStatus {
        route_count: p.route_count[slot],
        route_cursor: p.route_cursor[slot],
        distance_squared: dx * dx + dy * dy,
    };
    p.activity[slot] == Activity::Food as u8
        && journey.arrived()
        && rectangle.contains(position)
        && rectangle.contains(goal)
}

#[cfg(all(test, feature = "legacy-full"))]
mod household_food_visit_tests {
    use super::*;
    use crate::decision::Activity;
    use crate::decision_transaction::{DecisionPlaces, Place};
    use crate::food_queue::{FoodAid, FoodMarket};

    #[test]
    fn scheduled_household_service_observes_archive_arrival() {
        let place = Place {
            x: 830.0,
            y: 850.0,
            width: 190.0,
            height: 120.0,
        };
        let rectangle = Rectangle {
            x: place.x,
            y: place.y,
            width: place.width,
            height: place.height,
        };
        let frame = DecisionFrame {
            places: DecisionPlaces {
                workplace: None,
                clinic: None,
                food: Some(place),
                park: place,
                has_admission_request: false,
                alternative_market_exists: false,
                selected_market_changed: false,
            },
            current_market: place,
            market_open: true,
            market_has_stock: true,
            market_accessible: true,
            food_waiting: false,
        };
        let fixture = include_str!("../../../../fixtures/household-market-arrival-v0.4.126.tsv");
        for mode in ["open", "wrong", "zero-credit", "closed"] {
            let mut p = LegacyPopulation::new(2, 1).unwrap();
            p.x.copy_from_slice(&[
                if mode == "zero-credit" || mode == "closed" {
                    846.0
                } else {
                    822.0
                },
                900.0,
            ]);
            p.y.copy_from_slice(&[900.0, 960.0]);
            p.goal_x.copy_from_slice(&[846.0, 900.0]);
            p.goal_y.copy_from_slice(&[900.0, 960.0]);
            p.route_count.fill(0);
            p.route_cursor.fill(0);
            p.hunger.copy_from_slice(&[52, 0]);
            p.wallet.copy_from_slice(&[0, 5]);
            p.activity.copy_from_slice(&[
                if mode == "wrong" {
                    Activity::Rest as u8
                } else {
                    Activity::Food as u8
                },
                Activity::Rest as u8,
            ]);
            p.next_decision.fill(29_800.0);
            let mobility = Mobility::new(p, RoadNetwork::default(), &[(rectangle, 5)]).unwrap();
            let mut world = MobilityWorld::from_initial_mobility(mobility);
            world.set_observer([822.0, 900.0]).unwrap();
            if mode == "closed" {
                world.set_building_limit(0, 0).unwrap();
            }
            let mut market = FoodMarket {
                stock: 10,
                price: 3,
                cash: 0,
                sales: 0,
                ledger_seq: 0,
            };
            let mut aid = FoodAid {
                treasury: 0,
                spent: 0,
                household_transfers: 0,
            };
            let mut cancelled = vec![];
            // An invalid nominated resident must not advance any owner.
            assert_eq!(
                world.step_with_household_food(
                    0.2,
                    1.0,
                    &[frame; 2],
                    &mut cancelled,
                    HouseholdFoodVisit {
                        slot: 2,
                        building: 0,
                        market: &mut market,
                        aid: &mut aid
                    }
                ),
                Err(ScheduleError::FoodVisitInput)
            );
            assert_eq!(world.tick(), 0);

            for index in 1..=3 {
                let (tick, served) = world
                    .step_with_household_food(
                        if mode == "zero-credit" { 0.0 } else { 0.2 },
                        1.0,
                        &[frame; 2],
                        &mut cancelled,
                        HouseholdFoodVisit {
                            slot: 0,
                            building: 0,
                            market: &mut market,
                            aid: &mut aid,
                        },
                    )
                    .unwrap();
                assert_eq!(tick.tick, index);
                assert_eq!(served, mode == "open" && index == 2, "{mode}");
                let p = world.mobility.population();
                if mode == "closed" {
                    assert_eq!(
                        (p.hunger[0], p.wallet[1], p.household_bond(0), market.sales),
                        (52, 5, Some(60), 0)
                    );
                    continue;
                }
                let row = fixture
                    .lines()
                    .skip(1)
                    .filter(|row| row.starts_with(mode))
                    .nth(index as usize - 1)
                    .unwrap();
                let fields: Vec<_> = row.split('\t').collect();
                let number = |i: usize| fields[i].parse::<f64>().unwrap();
                assert_eq!(tick.tick as f64, number(1));
                if fields[2] != "-" {
                    assert_eq!(f64::from(p.x[0]), number(2));
                }
                assert_eq!(tick.time, number(3));
                assert_eq!(f64::from(p.hunger[0]), number(4));
                assert_eq!(f64::from(p.wallet[1]), number(5));
                assert_eq!(f64::from(p.household_bond(1).unwrap()), number(6));
                assert_eq!(market.stock as f64, number(7));
                assert_eq!(market.sales as f64, number(8));
                if fields[9] != "-" {
                    assert_eq!(p.next_decision[0], number(9));
                }
            }
        }
    }
}

#[cfg(all(test, feature = "legacy-full"))]
mod household_food_queue_tests {
    use super::*;
    use crate::decision::Activity;
    use crate::decision_transaction::{DecisionPlaces, Place};
    use crate::food_queue::{FoodAid, FoodMarket, FoodQueue};

    struct TempDir(std::path::PathBuf);

    impl TempDir {
        fn new(mode: &str) -> Self {
            let time = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let path = std::env::temp_dir().join(format!(
                "simumonde-market-{mode}-{}-{time}",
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
    fn v04126_single_market_admits_only_live_funding_and_keeps_real_stockout_age() {
        let place = Place {
            x: 830.0,
            y: 850.0,
            width: 190.0,
            height: 120.0,
        };
        let rectangle = Rectangle {
            x: place.x,
            y: place.y,
            width: place.width,
            height: place.height,
        };
        let frame = DecisionFrame {
            places: DecisionPlaces {
                workplace: None,
                clinic: None,
                food: Some(place),
                park: place,
                has_admission_request: false,
                alternative_market_exists: false,
                selected_market_changed: false,
            },
            current_market: place,
            market_open: true,
            // Deliberately stale: the real account has no initial stock and
            // the resident does not yet have funds. Neither hint creates access.
            market_has_stock: true,
            market_accessible: true,
            food_waiting: false,
        };
        let mut p = LegacyPopulation::new(1, 1).unwrap();
        p.x[0] = 850.0;
        p.y[0] = 870.0;
        p.goal_x[0] = 850.0;
        p.goal_y[0] = 870.0;
        p.route_count[0] = 0;
        p.route_cursor[0] = 0;
        p.hunger[0] = 90;
        p.wallet[0] = 0;
        p.activity[0] = Activity::Food as u8;
        p.next_decision[0] = 1e9;
        let mobility = Mobility::new(p, RoadNetwork::default(), &[(rectangle, 5)]).unwrap();
        let mut world = MobilityWorld::from_initial_mobility(mobility);
        let mut queue = FoodQueue::default();
        let mut market = FoodMarket {
            stock: 0,
            price: 2,
            cash: 0,
            sales: 0,
            ledger_seq: 0,
        };
        let mut aid = FoodAid {
            treasury: 0,
            spent: 0,
            household_transfers: 0,
        };
        let step = |world: &mut MobilityWorld,
                    dt,
                    queue: &mut FoodQueue,
                    market: &mut FoodMarket,
                    aid: &mut FoodAid| {
            world
                .step_with_household_food_queue(
                    dt,
                    1.0,
                    &[frame],
                    HouseholdFoodService {
                        building: 0,
                        queue,
                        market,
                        aid,
                    },
                )
                .unwrap()
                .1
        };
        let mut actual = Vec::new();
        for mode in ["insolvent", "stockout-solvent", "replenished"] {
            let report = match mode {
                "insolvent" => step(&mut world, 0.0, &mut queue, &mut market, &mut aid),
                "stockout-solvent" => {
                    step(&mut world, 0.5, &mut queue, &mut market, &mut aid);
                    assert!(queue.waiting().is_empty());
                    world.mobility.population.wallet[0] = 100;
                    step(&mut world, 4.0 / 12.0, &mut queue, &mut market, &mut aid)
                }
                _ => {
                    market.stock = 1;
                    step(&mut world, 0.25 / 12.0, &mut queue, &mut market, &mut aid)
                }
            };
            let population = world.mobility.population();
            let since = queue
                .waiting()
                .get(&0)
                .map_or_else(|| "-".to_owned(), ToString::to_string);
            actual.push(format!(
                "{mode}\t{}\t{}\t{}\t{}\t{}\t{since}",
                world.time(),
                population.wallet()[0],
                market.stock,
                market.sales,
                population.hunger()[0]
            ));
            assert_eq!(
                market.cash + u64::from(population.wallet()[0]),
                if mode == "insolvent" { 0 } else { 100 }
            );
            if mode == "replenished" {
                assert_eq!(report.served, [0]);
                assert_eq!(report.wait_seconds, 0.25);
            } else {
                assert!(report.served.is_empty());
            }
        }
        let observed = include_str!("../../../../fixtures/household-market-solvency-v0.4.126.tsv");
        assert_eq!(actual, observed.lines().skip(1).collect::<Vec<_>>());
    }

    #[test]
    fn v04126_market_closure_is_saved_before_next_service_and_reopening_resumes() {
        let place = Place {
            x: 830.0,
            y: 850.0,
            width: 190.0,
            height: 120.0,
        };
        let rectangle = Rectangle {
            x: place.x,
            y: place.y,
            width: place.width,
            height: place.height,
        };
        let frame = DecisionFrame {
            places: DecisionPlaces {
                workplace: None,
                clinic: None,
                food: Some(place),
                park: place,
                has_admission_request: false,
                alternative_market_exists: false,
                selected_market_changed: false,
            },
            current_market: place,
            market_open: true,
            market_has_stock: true,
            market_accessible: true,
            food_waiting: false,
        };
        let mut p = LegacyPopulation::new(3, 1).unwrap();
        p.x.fill(850.0);
        p.y.fill(870.0);
        p.goal_x.fill(850.0);
        p.goal_y.fill(870.0);
        p.route_count.fill(0);
        p.route_cursor.fill(0);
        p.hunger.fill(90);
        p.wallet.fill(100);
        p.activity.fill(Activity::Food as u8);
        p.next_decision.fill(1e9);
        let places = &[(rectangle, 5)];
        let mobility = Mobility::new(p, RoadNetwork::default(), places).unwrap();
        let mut world = MobilityWorld::from_initial_mobility(mobility);
        let mut queue = FoodQueue::default();
        let mut market = FoodMarket {
            stock: 120,
            price: 2,
            cash: 0,
            sales: 0,
            ledger_seq: 0,
        };
        let mut aid = FoodAid {
            treasury: 0,
            spent: 0,
            household_transfers: 0,
        };
        let step = |world: &mut MobilityWorld,
                    dt,
                    queue: &mut FoodQueue,
                    market: &mut FoodMarket,
                    aid: &mut FoodAid| {
            world
                .step_with_household_food_queue(
                    dt,
                    1.0,
                    &[frame; 3],
                    HouseholdFoodService {
                        building: 0,
                        queue,
                        market,
                        aid,
                    },
                )
                .unwrap()
                .1
        };
        let mut actual = Vec::new();
        let mut observe =
            |phase: &str, world: &MobilityWorld, queue: &FoodQueue, market: FoodMarket| {
                let population = world.mobility.population();
                let hunger = population
                    .hunger()
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(",");
                actual.push(format!(
                    "{phase}\t{}\t{}\t{}\t{hunger}",
                    queue.waiting().len(),
                    market.sales,
                    market.stock
                ));
                assert_eq!(
                    market.cash
                        + population
                            .wallet()
                            .iter()
                            .map(|&v| u64::from(v))
                            .sum::<u64>(),
                    300
                );
            };
        assert!(
            step(&mut world, 0.0, &mut queue, &mut market, &mut aid)
                .served
                .is_empty()
        );
        observe("queued", &world, &queue, market);

        // A bad building or foreign-time queue cannot change the valid market.
        let queued = queue.waiting().clone();
        let mut future = FoodQueue::default();
        future
            .restore_waiting(3, world.time() + 1.0, &[(0, world.time() + 1.0)])
            .unwrap();
        assert_eq!(
            world.edit_household_market_capacity(0, Some(0), &mut future),
            Err(ScheduleError::FoodVisitInput)
        );
        assert_eq!(
            world.edit_household_market_capacity(1, Some(0), &mut queue),
            Err(ScheduleError::FoodVisitInput)
        );
        assert_eq!(queue.waiting(), &queued);
        assert_eq!(
            world.mobility.occupancy.building_load(0).unwrap().capacity,
            5
        );

        world.set_paused(true);
        let before = (world.time(), world.tick(), market, aid);
        assert_eq!(
            world.edit_household_market_capacity(0, Some(0), &mut queue),
            Ok(3)
        );
        assert_eq!(
            world.edit_household_market_capacity(0, Some(0), &mut queue),
            Ok(0)
        );
        assert_eq!((world.time(), world.tick(), market, aid), before);
        assert!(queue.waiting().is_empty());

        let temp = TempDir::new("market-capacity");
        let path = temp.0.join("closed.bin");
        world
            .save_household_market_file(
                &path,
                &HouseholdFoodService {
                    building: 0,
                    queue: &mut queue,
                    market: &mut market,
                    aid: &mut aid,
                },
            )
            .unwrap();
        let mut reopened = MobilityWorld::new(3, 99, RoadNetwork::default(), places).unwrap();
        let recover = |world: &mut MobilityWorld,
                       queue: &mut FoodQueue,
                       market: &mut FoodMarket,
                       aid: &mut FoodAid| {
            world
                .recover_household_market_file(
                    &path,
                    HouseholdFoodService {
                        building: 0,
                        queue,
                        market,
                        aid,
                    },
                )
                .unwrap();
            assert_eq!(
                world.mobility.occupancy.building_load(0).unwrap().capacity,
                0
            );
            world.set_paused(false);
        };
        recover(&mut reopened, &mut queue, &mut market, &mut aid);
        assert!(
            step(&mut reopened, 0.1, &mut queue, &mut market, &mut aid)
                .served
                .is_empty()
        );
        observe("closed-restored", &reopened, &queue, market);

        // Independently fork reopening from the exact published closure.
        // The archived private service pass does not advance native decisions;
        // testing from the same boundary avoids assuming those are equivalent.
        recover(&mut reopened, &mut queue, &mut market, &mut aid);
        assert_eq!(
            reopened.edit_household_market_capacity(0, None, &mut queue),
            Ok(0)
        );
        assert_eq!(
            reopened
                .mobility
                .occupancy
                .building_load(0)
                .unwrap()
                .capacity,
            5
        );
        let report = step(&mut reopened, 0.1, &mut queue, &mut market, &mut aid);
        assert_eq!(report.served.len(), 3);
        assert_eq!(report.wait_seconds, 0.0);
        observe("reopened", &reopened, &queue, market);
        let observed =
            include_str!("../../../../fixtures/household-market-close-restore-v0.4.126.tsv");
        assert_eq!(actual, observed.lines().skip(1).collect::<Vec<_>>());
    }

    #[test]
    fn v04126_real_approaches_respect_fifo_and_rotating_tie() {
        let place = Place {
            x: 830.0,
            y: 850.0,
            width: 190.0,
            height: 120.0,
        };
        let rectangle = Rectangle {
            x: place.x,
            y: place.y,
            width: place.width,
            height: place.height,
        };
        let frame = DecisionFrame {
            places: DecisionPlaces {
                workplace: None,
                clinic: None,
                food: Some(place),
                park: place,
                has_admission_request: false,
                alternative_market_exists: false,
                selected_market_changed: false,
            },
            current_market: place,
            market_open: true,
            market_has_stock: true,
            market_accessible: true,
            food_waiting: false,
        };
        let fixture = include_str!("../../../../fixtures/household-market-head-v0.4.126.tsv");
        for (mode, deltas) in [("tie", &[0.02, 0.02][..]), ("fifo", &[0.01, 0.0, 0.01][..])] {
            let mut p = LegacyPopulation::new(2, 1).unwrap();
            p.x.copy_from_slice(&[829.9, if mode == "tie" { 829.9 } else { 829.65 }]);
            p.y.copy_from_slice(&[890.0, 910.0]);
            p.goal_x.fill(846.0);
            p.goal_y.copy_from_slice(&[890.0, 910.0]);
            p.route_count.fill(0);
            p.route_cursor.fill(0);
            p.hunger.fill(52);
            p.wallet
                .copy_from_slice(if mode == "tie" { &[5, 1] } else { &[1, 5] });
            p.activity.fill(Activity::Food as u8);
            p.next_decision.fill(29_800.0);
            let mobility = Mobility::new(p, RoadNetwork::default(), &[(rectangle, 5)]).unwrap();
            let mut world = MobilityWorld::from_initial_mobility(mobility);
            world.set_observer([822.0, 900.0]).unwrap();
            let mut queue = FoodQueue::default();
            let mut market = FoodMarket {
                stock: 1,
                price: 3,
                cash: 0,
                sales: 0,
                ledger_seq: 0,
            };
            let mut aid = FoodAid {
                treasury: 0,
                spent: 0,
                household_transfers: 0,
            };

            let mut resumed =
                MobilityWorld::new(2, 99, RoadNetwork::default(), &[(rectangle, 5)]).unwrap();
            let mut resumed_queue = FoodQueue::default();
            let mut resumed_market = market;
            let mut resumed_aid = aid;
            for (index, (&dt, row)) in deltas
                .iter()
                .zip(fixture.lines().filter(|row| row.starts_with(mode)))
                .enumerate()
            {
                let (tick, report) = world
                    .step_with_household_food_queue(
                        dt,
                        1.0,
                        &[frame; 2],
                        HouseholdFoodService {
                            building: 0,
                            queue: &mut queue,
                            market: &mut market,
                            aid: &mut aid,
                        },
                    )
                    .unwrap();
                let fields: Vec<_> = row.split('\t').collect();
                let number = |i: usize| fields[i].parse::<f64>().unwrap();
                let p = world.mobility.population();
                assert_eq!(tick.tick as f64, number(1));
                assert_eq!(tick.time, number(2));
                if fields[3] != "-" {
                    assert_eq!(
                        [f64::from(p.x[0]), f64::from(p.x[1])],
                        [number(3), number(4)]
                    );
                }
                assert_eq!(
                    [f64::from(p.hunger[0]), f64::from(p.hunger[1])],
                    [number(5), number(6)]
                );
                assert_eq!(
                    [f64::from(p.wallet[0]), f64::from(p.wallet[1])],
                    [number(7), number(8)]
                );
                assert_eq!(
                    [market.stock, market.cash, market.sales].map(|v| v as f64),
                    [number(9), number(10), number(11)]
                );
                assert_eq!(f64::from(p.household_bond(1).unwrap()), number(12));
                assert_eq!(aid.household_transfers as f64, number(13));
                assert_eq!(
                    queue.waiting().keys().copied().collect::<Vec<_>>(),
                    [number(14) as usize]
                );
                let served = match (mode, index) {
                    ("tie", 0) => vec![1],
                    ("fifo", 2) => vec![0],
                    _ => vec![],
                };
                assert_eq!(report.served, served);
                if index == 0 {
                    use simumonde_core::{command_checkpoint, command_receipts::CommandReceipts};
                    let temp = TempDir::new(mode);
                    let path = temp.0.join("market.bin");
                    let service = HouseholdFoodService {
                        building: 0,
                        queue: &mut queue,
                        market: &mut market,
                        aid: &mut aid,
                    };
                    world.save_household_market_file(&path, &service).unwrap();
                    let bytes = std::fs::read(&path).unwrap();
                    let original_price = service.market.price;
                    service.market.price = 0;
                    assert!(matches!(
                        world.save_household_market_file(&path, &service),
                        Err(HouseholdMarketFileError::Checkpoint(
                            HouseholdMarketCheckpointError::Accounts
                        ))
                    ));
                    service.market.price = original_price;
                    assert_eq!(bytes, std::fs::read(&path).unwrap());

                    let corrupt_path = temp.0.join("invalid.bin");
                    let mut raw = command_checkpoint::load(&path).unwrap().state;
                    let len = raw.len();
                    let before_wallet = resumed.mobility.population().wallet().to_vec();
                    let before_market = resumed_market;
                    let before_aid = resumed_aid;
                    for reason in [
                        HouseholdMarketCheckpointError::Waiting,
                        HouseholdMarketCheckpointError::Accounts,
                    ] {
                        let mut changed = raw.clone();
                        if reason == HouseholdMarketCheckpointError::Waiting {
                            // One known waiting row; replace its time immediately
                            // before the 58-byte account tail.
                            changed[len - 66..len - 58]
                                .copy_from_slice(&(world.time() + 1.0).to_le_bytes());
                        } else {
                            changed[len - 8..].copy_from_slice(&u64::MAX.to_le_bytes());
                        }
                        command_checkpoint::save(
                            &corrupt_path,
                            &changed,
                            &CommandReceipts::default(),
                        )
                        .unwrap();
                        assert!(
                            matches!(resumed.recover_household_market_file(&corrupt_path,
                            HouseholdFoodService { building: 0, queue: &mut resumed_queue,
                                market: &mut resumed_market, aid: &mut resumed_aid }),
                            Err(HouseholdMarketFileError::Checkpoint(found)) if found == reason)
                        );
                        assert_eq!(resumed.tick(), 0);
                        assert_eq!(resumed.mobility.population().wallet(), before_wallet);
                        assert_eq!((resumed_market, resumed_aid), (before_market, before_aid));
                        assert!(resumed_queue.waiting().is_empty());
                    }
                    raw.push(0);
                    command_checkpoint::save(&corrupt_path, &raw, &CommandReceipts::default())
                        .unwrap();
                    assert!(matches!(
                        resumed.recover_household_market_file(
                            &corrupt_path,
                            HouseholdFoodService {
                                building: 0,
                                queue: &mut resumed_queue,
                                market: &mut resumed_market,
                                aid: &mut resumed_aid
                            }
                        ),
                        Err(HouseholdMarketFileError::Format)
                    ));
                    resumed
                        .recover_household_market_file(
                            &path,
                            HouseholdFoodService {
                                building: 0,
                                queue: &mut resumed_queue,
                                market: &mut resumed_market,
                                aid: &mut resumed_aid,
                            },
                        )
                        .unwrap();
                    assert_eq!(resumed_queue.waiting(), queue.waiting());
                } else {
                    let (resumed_tick, resumed_report) = resumed
                        .step_with_household_food_queue(
                            dt,
                            1.0,
                            &[frame; 2],
                            HouseholdFoodService {
                                building: 0,
                                queue: &mut resumed_queue,
                                market: &mut resumed_market,
                                aid: &mut resumed_aid,
                            },
                        )
                        .unwrap();
                    assert_eq!(resumed_tick, tick);
                    assert_eq!(resumed_report, report);
                    assert_eq!(resumed_queue.waiting(), queue.waiting());
                    assert_eq!((resumed_market, resumed_aid), (market, aid));
                    let restored = resumed.mobility.population();
                    let original = world.mobility.population();
                    assert_eq!(restored.wallet(), original.wallet());
                    assert_eq!(restored.household_trust(), original.household_trust());
                    assert_eq!(restored.x(), original.x());
                    assert_eq!(restored.hunger(), original.hunger());
                }
            }
            market.stock = 1;
            let unchanged = (market, aid, world.tick());
            assert_eq!(
                world.step_with_household_food_queue(
                    0.5,
                    1.0,
                    &[frame; 2],
                    HouseholdFoodService {
                        building: 1,
                        queue: &mut queue,
                        market: &mut market,
                        aid: &mut aid
                    }
                ),
                Err(ScheduleError::FoodVisitInput)
            );
            assert_eq!((market, aid, world.tick()), unchanged);
            world.set_building_limit(0, 0).unwrap();
            let (_, result) = world
                .step_with_household_food_queue(
                    0.5,
                    1.0,
                    &[frame; 2],
                    HouseholdFoodService {
                        building: 0,
                        queue: &mut queue,
                        market: &mut market,
                        aid: &mut aid,
                    },
                )
                .unwrap();
            assert!(result.served.is_empty() && queue.waiting().is_empty());
            assert_eq!((market, aid), (unchanged.0, unchanged.1));
        }
    }
}

#[cfg(all(test, feature = "legacy-full"))]
mod household_market_choice_tests {
    use super::*;
    use crate::decision::Activity;
    use crate::decision_transaction::{DecisionPlaces, Place};
    use crate::food_queue::FoodAid;

    #[test]
    fn v04126_household_market_choice_changes_the_real_scheduled_route() {
        let central = Rectangle {
            x: 830.0,
            y: 850.0,
            width: 190.0,
            height: 120.0,
        };
        let east = Rectangle {
            x: 1800.0,
            y: 780.0,
            width: 190.0,
            height: 120.0,
        };
        let park = Place {
            x: 950.0,
            y: 265.0,
            width: 205.0,
            height: 160.0,
        };
        let frame = DecisionFrame {
            places: DecisionPlaces {
                workplace: None,
                clinic: None,
                food: None,
                park,
                has_admission_request: false,
                alternative_market_exists: false,
                selected_market_changed: false,
            },
            current_market: park,
            market_open: false,
            market_has_stock: false,
            market_accessible: false,
            food_waiting: false,
        };
        let fixture = include_str!("../../../../fixtures/household-market-choice-v0.4.126.tsv");
        for row in fixture.lines().skip(1) {
            let (case, expected) = row.split_once('\t').unwrap();
            let expected: Vec<f64> = expected
                .split('\t')
                .map(|col| col.parse().unwrap())
                .collect();
            let isolated = case == "isolated";
            let empty = case == "empty-central";
            let mut road = RoadNetwork::default();
            if isolated {
                road.set_closed(1, 10, true).unwrap();
            }
            let mut p = LegacyPopulation::new(2, 1).unwrap();
            let [x, y] = if isolated {
                [700.0, 0.0]
            } else {
                [1410.0, 875.0]
            };
            p.x.copy_from_slice(&[x, 100.0]);
            p.y.copy_from_slice(&[y, 100.0]);
            p.goal_x.copy_from_slice(&[x, 100.0]);
            p.goal_y.copy_from_slice(&[y, 100.0]);
            p.route_count.fill(0);
            p.route_cursor.fill(0);
            p.activity.fill(Activity::Rest as u8);
            if empty {
                p.activity[0] = Activity::Food as u8;
            }
            p.hunger[0] = match case {
                "not-urgent" => 85,
                "due-food" => 75,
                _ => 86,
            };
            p.hunger[1] = 0;
            p.jobs.fill(0);
            p.health.fill(100);
            p.energy.fill(60);
            p.social.fill(20);
            p.wallet.copy_from_slice(&[0, 5]);
            p.next_decision.fill(29_800.0);
            if matches!(case, "weak" | "isolated" | "due-food") {
                p.next_decision[0] = 28_800.0;
            }
            if case == "weak" {
                p.adjust_household_bond(0, -31);
            }
            let mobility = Mobility::new(p, road, &[(central, 20), (east, 20)]).unwrap();
            let mut world = MobilityWorld::from_initial_mobility(mobility);
            world.set_observer([f64::from(x), f64::from(y)]).unwrap();
            if case == "closed-east" {
                world.set_building_limit(1, 0).unwrap();
            }
            let offers = [
                HouseholdMarketOffer {
                    building: 0,
                    stock: if empty { 0 } else { 10 },
                    price: if matches!(case, "cheap-east" | "closed-east") {
                        4
                    } else {
                        3
                    },
                },
                HouseholdMarketOffer {
                    building: 1,
                    stock: 10,
                    price: 3,
                },
            ];
            let aid = FoodAid {
                treasury: 0,
                spent: 0,
                household_transfers: 0,
            };
            let mut cancelled = vec![99];
            assert_eq!(
                world.step_with_household_market_choices(
                    0.1,
                    1.0,
                    &[frame; 2],
                    [offers[0]; 2],
                    &aid,
                    &mut cancelled
                ),
                Err(ScheduleError::FoodVisitInput)
            );
            assert_eq!(world.tick(), 0);
            assert_eq!(cancelled, [99]);
            world
                .step_with_household_market_choices(
                    0.1,
                    1.0,
                    &[frame; 2],
                    offers,
                    &aid,
                    &mut cancelled,
                )
                .unwrap();
            let p = world.mobility.population();
            let observed = [
                f64::from(p.activity[0]),
                f64::from(p.goal_x[0]),
                f64::from(p.goal_y[0]),
                f64::from(p.x[0]),
                f64::from(p.y[0]),
                f64::from(p.route_count[0]),
                p.next_decision[0],
            ];
            assert_eq!(observed.as_slice(), expected, "{case}");
            assert_eq!(p.wallet(), [0, 5]);
            assert_eq!(cancelled, if empty { vec![0] } else { vec![] }, "{case}");
        }
        assert_eq!(fixture.lines().count(), 9);
    }
}

#[cfg(all(test, feature = "legacy-full"))]
mod household_market_cycle_tests {
    use super::*;
    use crate::decision::Activity;
    use crate::decision_transaction::{DecisionPlaces, Place};
    use crate::food_queue::{FoodAid, FoodMarket, FoodQueue};

    #[test]
    fn v04126_two_market_choices_continue_to_the_actual_household_purchase() {
        let central = Rectangle {
            x: 830.0,
            y: 850.0,
            width: 190.0,
            height: 120.0,
        };
        let east = Rectangle {
            x: 1800.0,
            y: 780.0,
            width: 190.0,
            height: 120.0,
        };
        let park = Place {
            x: 950.0,
            y: 265.0,
            width: 205.0,
            height: 160.0,
        };
        let frame = DecisionFrame {
            places: DecisionPlaces {
                workplace: None,
                clinic: None,
                food: None,
                park,
                has_admission_request: false,
                alternative_market_exists: false,
                selected_market_changed: false,
            },
            current_market: park,
            market_open: false,
            market_has_stock: false,
            market_accessible: false,
            food_waiting: false,
        };
        let fixture = include_str!("../../../../fixtures/household-market-cycle-v0.4.126.tsv");
        for (mode, x, y, selected) in [
            ("east", 1790.0, 840.0, 1_usize),
            ("central", 820.0, 910.0, 0),
        ] {
            let mut p = LegacyPopulation::new(2, 1).unwrap();
            p.x.copy_from_slice(&[x, 100.0]);
            p.y.copy_from_slice(&[y, 100.0]);
            p.goal_x.copy_from_slice(&[x, 100.0]);
            p.goal_y.copy_from_slice(&[y, 100.0]);
            p.route_count.fill(0);
            p.route_cursor.fill(0);
            p.activity.fill(Activity::Rest as u8);
            p.hunger.copy_from_slice(&[86, 0]);
            p.health.fill(100);
            p.energy.fill(60);
            p.social.fill(20);
            p.jobs.fill(0);
            p.wallet.copy_from_slice(&[0, 5]);
            p.next_decision.fill(29_800.0);
            let mobility =
                Mobility::new(p, RoadNetwork::default(), &[(central, 20), (east, 20)]).unwrap();
            let mut world = MobilityWorld::from_initial_mobility(mobility);
            world.set_observer([f64::from(x), f64::from(y)]).unwrap();
            let mut market_a = FoodMarket {
                stock: 1,
                price: 3,
                cash: 0,
                sales: 0,
                ledger_seq: 0,
            };
            let mut market_b = market_a;
            let mut queue_a = FoodQueue::default();
            let mut queue_b = FoodQueue::default();
            let mut aid = FoodAid {
                treasury: 0,
                spent: 0,
                household_transfers: 0,
            };
            queue_b
                .restore_waiting(2, 28_801.0, &[(0, 28_801.0)])
                .unwrap();
            assert_eq!(
                world.step_with_household_markets(
                    0.2,
                    1.0,
                    &[frame; 2],
                    [
                        HouseholdMarketOutlet {
                            building: 0,
                            market: &mut market_a,
                            queue: &mut queue_a
                        },
                        HouseholdMarketOutlet {
                            building: 1,
                            market: &mut market_b,
                            queue: &mut queue_b
                        }
                    ],
                    &mut aid,
                ),
                Err(ScheduleError::FoodVisitInput)
            );
            assert_eq!((world.tick(), world.mobility.population().x()[0]), (0, x));
            assert_eq!(
                (market_a.stock, market_b.stock, aid.household_transfers),
                (1, 1, 0)
            );
            assert_eq!(queue_b.waiting().get(&0), Some(&28_801.0));
            queue_b.cancel(0);

            for index in 1..=11 {
                let (tick, reports) = world
                    .step_with_household_markets(
                        0.2,
                        1.0,
                        &[frame; 2],
                        [
                            HouseholdMarketOutlet {
                                building: 0,
                                market: &mut market_a,
                                queue: &mut queue_a,
                            },
                            HouseholdMarketOutlet {
                                building: 1,
                                market: &mut market_b,
                                queue: &mut queue_b,
                            },
                        ],
                        &mut aid,
                    )
                    .unwrap();
                assert_eq!(tick.tick, index);
                assert!(reports[1 - selected].served.is_empty());
                let p = world.mobility.population();
                if index == 10 {
                    assert_eq!(reports[selected].served, [0]);
                } else {
                    assert!(reports[selected].served.is_empty());
                }
                if index == 1 || index == 10 {
                    let row = fixture
                        .lines()
                        .filter(|row| row.starts_with(mode))
                        .nth(usize::from(index == 10))
                        .unwrap();
                    let (_, numbers) = row.split_once('\t').unwrap();
                    let expected: Vec<f64> = numbers
                        .split('\t')
                        .map(|col| col.parse().unwrap())
                        .collect();
                    let actual = [
                        tick.tick as f64,
                        f64::from(p.goal_x[0]),
                        f64::from(p.goal_y[0]),
                        f64::from(p.x[0]),
                        f64::from(p.y[0]),
                        f64::from(p.activity[0]),
                        f64::from(p.hunger[0]),
                        f64::from(p.wallet[0]),
                        f64::from(p.wallet[1]),
                        f64::from(p.household_bond(1).unwrap()),
                        (market_a.sales + market_b.sales) as f64,
                        aid.household_transfers as f64,
                        market_a.stock as f64,
                        market_a.cash as f64,
                        market_b.stock as f64,
                        market_b.cash as f64,
                        p.next_decision[0],
                    ];
                    assert_eq!(actual.as_slice(), expected, "{mode}");
                }
                if index == 11 {
                    assert_eq!(
                        (market_a.sales + market_b.sales, aid.household_transfers),
                        (1, 3)
                    );
                    assert_eq!(p.wallet(), [0, 2]);
                }
            }
        }
        assert_eq!(fixture.lines().count(), 5);
    }
}

#[cfg(all(test, feature = "legacy-full"))]
mod workplace_closure_tests {
    use super::*;
    use crate::decision::Activity;
    use crate::decision_transaction::{DecisionPlaces, Place};

    #[test]
    fn v04126_closure_releases_workers_into_the_real_next_decision() {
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
        ];
        let park = Place {
            x: 950.0,
            y: 265.0,
            width: 205.0,
            height: 160.0,
        };
        let frame = DecisionFrame {
            places: DecisionPlaces {
                workplace: None,
                clinic: None,
                food: None,
                park,
                has_admission_request: false,
                alternative_market_exists: false,
                selected_market_changed: false,
            },
            current_market: park,
            market_open: false,
            market_has_stock: false,
            market_accessible: false,
            food_waiting: false,
        };
        let fixture = include_str!("../../../../fixtures/workplace-closure-v0.4.126.tsv");
        for mode in ["night", "day", "unreachable"] {
            let now = if mode == "day" { 32_400.0 } else { 79_260.0 };
            let mut p = LegacyPopulation::new(2, 1).unwrap();
            p.x.copy_from_slice(&[490.0, 900.0]);
            p.y.copy_from_slice(&[400.0, 910.0]);
            p.goal_x.copy_from_slice(&[490.0, 900.0]);
            p.goal_y.copy_from_slice(&[400.0, 910.0]);
            p.home_x.copy_from_slice(&[570.0, 650.0]);
            p.home_y.copy_from_slice(&[470.0, 450.0]);
            p.route_count
                .copy_from_slice(&[if mode == "unreachable" { 255 } else { 0 }, 0]);
            p.route_cursor.fill(0);
            p.activity.fill(Activity::Work as u8);
            p.jobs.copy_from_slice(&[1, 3]);
            p.health.fill(100);
            p.energy.fill(60);
            p.social.fill(if mode == "day" { 35 } else { 90 });
            p.hunger.fill(0);
            p.last_update.fill(now);
            p.next_decision.fill(now + 1000.0);
            p.work_seconds.copy_from_slice(&[400.0, 50.0]);
            let mobility = Mobility::new(p, RoadNetwork::default(), &buildings).unwrap();
            let mut world = MobilityWorld::from_initial_mobility(mobility);
            world.time = now;
            world.set_observer([490.0, 400.0]).unwrap();
            let assignments = [Some(0), Some(1)];
            let mut cancelled = vec![];
            assert_eq!(
                world.set_workplace_capacity(0, 0, &[Some(0), Some(9)]),
                Err(ScheduleError::WorkplaceInput)
            );
            assert_eq!(
                world
                    .mobility
                    .occupancy()
                    .building_load(0)
                    .unwrap()
                    .capacity,
                20
            );
            assert_eq!(world.mobility.population().activity(), [1, 1]);

            for row in fixture.lines().filter(|row| row.starts_with(mode)) {
                let (_, step) = row.split_once('\t').unwrap();
                let (phase, raw) = step.split_once('\t').unwrap();
                let expected: Vec<f64> = raw.split('\t').map(|col| col.parse().unwrap()).collect();
                match phase {
                    "close" => {
                        assert_eq!(world.set_workplace_capacity(0, 0, &assignments), Ok(1));
                        assert_eq!(world.set_workplace_capacity(0, 0, &assignments), Ok(0));
                        assert_eq!((world.tick(), world.time()), (0, now));
                    }
                    "step" => {
                        world
                            .step_with_workplaces(
                                0.1,
                                1.0,
                                &[frame; 2],
                                &assignments,
                                &mut cancelled,
                            )
                            .unwrap();
                    }
                    "reopen" => {
                        assert_eq!(world.set_workplace_capacity(0, 15, &assignments), Ok(0));
                        world
                            .step_with_workplaces(
                                0.1,
                                1.0,
                                &[frame; 2],
                                &assignments,
                                &mut cancelled,
                            )
                            .unwrap();
                    }
                    _ => unreachable!(),
                }
                let p = world.mobility.population();
                assert_eq!(
                    [
                        f64::from(p.activity[0]),
                        f64::from(p.activity[1]),
                        f64::from(p.goal_x[0]),
                        f64::from(p.goal_y[0]),
                        f64::from(p.x[0]),
                        f64::from(p.y[0]),
                        f64::from(p.route_count[0]),
                        p.next_decision[0],
                        p.next_decision[1],
                    ]
                    .as_slice(),
                    expected,
                    "{mode} {phase}"
                );
                // Payroll remains with the separate owning runtime.
                assert_eq!(p.work_seconds, [400.0, 50.0]);
            }
        }
        assert_eq!(fixture.lines().count(), 10);
    }
}

#[cfg(all(test, feature = "legacy-full"))]
#[path = "food_service_index_tests.rs"]
mod food_service_index_tests;
