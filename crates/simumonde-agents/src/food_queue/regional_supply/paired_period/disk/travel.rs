//! Narrow composed travel authority over typed navigation bytes and paired books.
use super::{
    InvalidFrame, PairedCustomerState, PairedMarketSnapshot, RegionalSupplyFileError, field,
};
use crate::mobility::{MobilityWorld, geography::HistoricalLayout};

const MAGIC: &[u8; 8] = b"SMPAIR06";
const STAFFED_MAGIC: &[u8; 8] = b"SMPAIR09";
const MAX_TRAVELERS: usize = 256;
const MAX_NAVIGATION_BYTES: usize = 131_072;

#[derive(Clone, PartialEq, Eq)]
pub(in crate::food_queue::regional_supply::paired_period) struct TravelRecord {
    layout: HistoricalLayout,
    navigation: Vec<u8>,
    idle: Vec<u16>,
}

impl TravelRecord {
    pub(super) fn staffed(&self) -> bool {
        !self.idle.is_empty()
    }

    #[cfg(all(feature = "behavior", feature = "social"))]
    fn intent(&self, slot: usize) -> u8 {
        if self.idle.binary_search(&(slot as u16)).is_ok() {
            0
        } else {
            crate::decision::Activity::Food as u8
        }
    }

    fn verify(
        &self,
        economy: &PairedMarketSnapshot,
        customers: Option<&PairedCustomerState>,
    ) -> Result<MobilityWorld, RegionalSupplyFileError> {
        let customer = customers.ok_or(InvalidFrame)?;
        let population = economy.payroll.wallets.len();
        if population > MAX_TRAVELERS || self.navigation.len() > MAX_NAVIGATION_BYTES {
            return Err(InvalidFrame);
        }
        let mut world = self
            .layout
            .create_world(population, 1)
            .map_err(|_| InvalidFrame)?;
        world
            .restore_navigation_state_bytes(&self.navigation)
            .map_err(|_| InvalidFrame)?;
        if self.staffed() {
            use crate::wage::Firm;
            if self.layout != HistoricalLayout::EastMarket
                || !economy
                    .assignments
                    .iter()
                    .enumerate()
                    .filter(|&(_, assignment)| *assignment == Some(Firm::EastMarket))
                    .map(|(slot, _)| slot as u16)
                    .eq(self.idle.iter().copied())
                || world
                    .navigation_checkpoint()
                    .agents
                    .iter()
                    .enumerate()
                    .any(|(slot, row)| {
                        self.idle.binary_search(&(slot as u16)).is_ok()
                            && (row.moving
                                || row.position != row.goal
                                || row.route_count == u8::MAX
                                || row.route_cursor != row.route_count)
                    })
            {
                return Err(InvalidFrame);
            }
        }
        if world.tick() != customer.tick()
            || world.time().to_bits() != customer.observed_through().to_bits()
            || economy.phase.observed_through as f64 > world.time()
            || economy.closures != world.road_closure_checkpoint()
        {
            return Err(InvalidFrame);
        }
        if self.layout == HistoricalLayout::Base {
            use crate::wage::Firm;
            let east = economy.markets[1];
            let debtor = economy.payroll.accounts[1];
            if economy.policy.east_open
                || debtor.liquidating
                || debtor.account.wages_paid != 0
                || [east.cash, east.stock, east.ledger_seq, east.sales] != [0; 4]
                || economy.assignments.contains(&Some(Firm::EastMarket))
                || economy
                    .payroll
                    .claims
                    .iter()
                    .any(|claim| claim.firm == Firm::EastMarket)
            {
                return Err(InvalidFrame);
            }
        }
        for (slot, (id, open)) in [
            ("market", economy.policy.central_open),
            ("market-east", economy.policy.east_open),
        ]
        .into_iter()
        .enumerate()
        {
            let physical_open = self
                .layout
                .admission_index(id)
                .and_then(|index| world.mobility().occupancy().building_load(index))
                .is_some_and(|load| load.capacity > 0);
            if open != physical_open || (open && economy.payroll.accounts[slot].liquidating) {
                return Err(InvalidFrame);
            }
        }
        // There is no economic column in the native navigation frame. Verify
        // its canonical bytes before reconstructing the scoped Food intent.
        if world.navigation_state_bytes().map_err(|_| InvalidFrame)? != self.navigation {
            return Err(InvalidFrame);
        }
        Ok(world)
    }

    #[cfg(all(feature = "behavior", feature = "social"))]
    fn capture(
        world: &MobilityWorld,
        layout: HistoricalLayout,
    ) -> Result<Self, RegionalSupplyFileError> {
        Self::capture_profile(world, layout, Vec::new())
    }

    #[cfg(all(feature = "behavior", feature = "social"))]
    fn capture_profile(
        world: &MobilityWorld,
        layout: HistoricalLayout,
        idle: Vec<u16>,
    ) -> Result<Self, RegionalSupplyFileError> {
        let population = world.mobility().population();
        let navigation = world.navigation_state_bytes().map_err(|_| InvalidFrame)?;
        let record = Self {
            layout,
            navigation,
            idle,
        };
        if population.count() > MAX_TRAVELERS
            || population
                .activity()
                .iter()
                .enumerate()
                .any(|(slot, &activity)| activity != record.intent(slot))
        {
            return Err(InvalidFrame);
        }
        Ok(record)
    }
}

#[cfg(feature = "behavior")]
impl super::PairedMarketFile {
    pub(in crate::food_queue::regional_supply::paired_period) fn prepare_travel_frame(
        &self,
        world: &MobilityWorld,
        layout: HistoricalLayout,
    ) -> Result<Option<TravelRecord>, RegionalSupplyFileError> {
        let Some(record) = &self.travel else {
            return Ok(None);
        };
        if layout != record.layout {
            return Err(InvalidFrame);
        }
        #[cfg(feature = "social")]
        {
            Ok(Some(TravelRecord::capture_profile(
                world,
                layout,
                record.idle.clone(),
            )?))
        }
        #[cfg(not(feature = "social"))]
        {
            let _ = world;
            Err(InvalidFrame)
        }
    }
}

#[cfg(all(feature = "behavior", feature = "social"))]
impl super::PairedMarketFile {
    /// Publish one fresh joined Food-travel checkpoint from validated
    /// historical waiting slices, with no intermediate economy-only file.
    pub fn create_historical_travel_waiting(
        path: &std::path::Path,
        snapshot: PairedMarketSnapshot,
        world: &MobilityWorld,
        layout: HistoricalLayout,
        hunger: &[u8],
        observation: super::super::HistoricalFoodWaits<'_>,
    ) -> Result<Self, super::super::PairedHistoricalServiceError> {
        use super::super::PairedHistoricalServiceError::Service;
        use simumonde_core::command_checkpoint::CommandSession;
        let path = super::verified_path(path).map_err(Service)?;
        let state = snapshot.validated().map_err(Service)?;
        let mut staged = Self {
            path: None,
            state,
            customers: None,
            production: None,
            travel: None,
            east_work: None,
            published: Vec::new(),
        };
        staged.attach_historical_waiting(world, hunger, observation)?;
        staged
            .attach_historical_travel(world, layout)
            .map_err(Service)?;
        CommandSession::create(&path, staged.published.clone())
            .map_err(|error| Service(error.into()))?;
        staged.path = Some(path);
        Ok(staged)
    }

    /// Bind an aligned food-travel navigation frame to this same economic
    /// checkpoint. The frame carries routes, physical occupancy and movement
    /// clock, never a second set of wallets, hunger, household trust or tax.
    /// Supports at most 256 stable residents, all in Food activity; other
    /// behavior, decisions and pending work are deliberately outside scope.
    pub fn attach_historical_travel(
        &mut self,
        world: &MobilityWorld,
        layout: HistoricalLayout,
    ) -> Result<(), RegionalSupplyFileError> {
        if self.travel.is_some() {
            return Err(InvalidFrame);
        }
        let record = TravelRecord::capture(world, layout)?;
        let mut customers = self.customers.clone();
        if let Some(customers) = &mut customers {
            customers.clear_waiting_seal();
        }
        self.commit_travel(self.state.clone(), customers, self.production, Some(record))
    }

    /// Build a fresh scoped navigation owner from the same authoritative file.
    /// Restores the validated native navigation bytes plus the all-Food
    /// intent of this profile. Use navigation-only step, not needs or legacy
    /// economy calculations: the paired file alone owns those values.
    pub fn resume_historical_travel(
        &self,
        expected_layout: HistoricalLayout,
    ) -> Result<MobilityWorld, RegionalSupplyFileError> {
        let saved = self.travel.as_ref().ok_or(InvalidFrame)?;
        if saved.layout != expected_layout {
            return Err(InvalidFrame);
        }
        let mut world = saved.verify(&self.state, self.customers.as_ref())?;
        // Seed the behavior projection only. Other columns remain fresh
        // placeholders and are not an authority for the paired simulation.
        let mut seeded = world.household_visit_checkpoint();
        for (slot, row) in seeded.visits.iter_mut().enumerate() {
            row.activity = saved.intent(slot);
        }
        world
            .restore_household_visit_checkpoint(&seeded)
            .map_err(|_| InvalidFrame)?;
        Ok(world)
    }
}

pub(super) fn wrap_owner(
    economy: Vec<u8>,
    snapshot: &PairedMarketSnapshot,
    customers: Option<&PairedCustomerState>,
    travel: Option<&TravelRecord>,
) -> Result<Vec<u8>, RegionalSupplyFileError> {
    let Some(travel) = travel else {
        return Ok(economy);
    };
    travel.verify(snapshot, customers)?;
    let len = u32::try_from(travel.navigation.len()).map_err(|_| InvalidFrame)?;
    let mut bytes = Vec::with_capacity(MAGIC.len() + 5 + travel.navigation.len() + economy.len());
    bytes.extend_from_slice(if travel.staffed() {
        STAFFED_MAGIC
    } else {
        MAGIC
    });
    bytes.push(match travel.layout {
        HistoricalLayout::Base => 1,
        HistoricalLayout::EastMarket => 2,
    });
    if travel.staffed() {
        let count = u16::try_from(travel.idle.len()).map_err(|_| InvalidFrame)?;
        bytes.extend_from_slice(&count.to_le_bytes());
        for slot in &travel.idle {
            bytes.extend_from_slice(&slot.to_le_bytes());
        }
    }
    bytes.extend_from_slice(&len.to_le_bytes());
    bytes.extend_from_slice(&travel.navigation);
    bytes.extend_from_slice(&economy);
    Ok(bytes)
}

pub(super) fn unwrap_owner(
    body: &[u8],
) -> Result<(&[u8], Option<TravelRecord>), RegionalSupplyFileError> {
    let (mut data, staffed) = if let Some(data) = body.strip_prefix(MAGIC) {
        (data, false)
    } else if let Some(data) = body.strip_prefix(STAFFED_MAGIC) {
        (data, true)
    } else {
        return Ok((body, None));
    };
    if !cfg!(all(feature = "behavior", feature = "social")) {
        return Err(InvalidFrame);
    }
    let layout = match field::<1>(&mut data)?[0] {
        1 => HistoricalLayout::Base,
        2 => HistoricalLayout::EastMarket,
        _ => return Err(InvalidFrame),
    };
    let mut idle = Vec::new();
    if staffed {
        let count = usize::from(u16::from_le_bytes(field(&mut data)?));
        if !(1..=MAX_TRAVELERS).contains(&count) {
            return Err(InvalidFrame);
        }
        for _ in 0..count {
            idle.push(u16::from_le_bytes(field(&mut data)?));
        }
    }
    let len = usize::try_from(u32::from_le_bytes(field(&mut data)?)).map_err(|_| InvalidFrame)?;
    if len > MAX_NAVIGATION_BYTES {
        return Err(InvalidFrame);
    }
    let (navigation, economy) = data.split_at_checked(len).ok_or(InvalidFrame)?;
    Ok((
        economy,
        Some(TravelRecord {
            layout,
            navigation: navigation.to_vec(),
            idle,
        }),
    ))
}

#[cfg(all(feature = "behavior", feature = "social"))]
fn revision(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325_u64, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

/// Expected frontiers for two explicitly supplied, independently saved sources.
/// Revisions detect stale edits, not tampering or authentication.
#[cfg(all(feature = "behavior", feature = "social"))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WaitingTravelFrontier {
    pub tick: u64,
    pub economy_revision: u64,
    pub navigation_revision: u64,
}

#[cfg(all(feature = "behavior", feature = "social"))]
impl super::PairedMarketFile {
    fn verify_waiting_navigation(
        &self,
        navigation: Vec<u8>,
        layout: HistoricalLayout,
        staffing_transfer: bool,
    ) -> Result<TravelRecord, RegionalSupplyFileError> {
        let customers = self.customers.as_ref().ok_or(InvalidFrame)?;
        let seal = customers.waiting_seal().ok_or(InvalidFrame)?;
        let record = TravelRecord {
            layout,
            navigation,
            idle: Vec::new(),
        };
        if self.travel.is_some()
            || self.east_work.is_some() != staffing_transfer
            || seal.layout
                != if layout == HistoricalLayout::Base {
                    1
                } else {
                    2
                }
            || !seal.rows.values().any(|&(branch, _)| branch == 0)
            || !seal.rows.values().any(|&(branch, _)| branch == 1)
        {
            return Err(InvalidFrame);
        }
        let world = record.verify(&self.state, self.customers.as_ref())?;
        if world.paused()
            || (!staffing_transfer && !has_active_route(&world))
            || (world.time().floor() as u64).saturating_sub(self.state.phase.last_period)
                >= super::super::PERIOD_SECONDS
        {
            return Err(InvalidFrame);
        }

        let open = [self.state.policy.central_open, self.state.policy.east_open];
        let outlets = ["market", "market-east"].map(|id| {
            layout
                .places()
                .iter()
                .find(|place| place.id == id)
                .map(|p| p.rectangle)
        });
        for (slot, row) in world.navigation_checkpoint().agents.into_iter().enumerate() {
            if let Some(&(branch, expected)) = seal.rows.get(&slot) {
                let branch = usize::from(branch);
                let actual =
                    [row.position[0], row.position[1], row.goal[0], row.goal[1]].map(f32::to_bits);
                let position = row.position.map(f64::from);
                let goal = row.goal.map(f64::from);
                let distance = (position[0] - goal[0]).powi(2) + (position[1] - goal[1]).powi(2);
                if actual != expected
                    || row.moving
                    || row.route_count == u8::MAX
                    || row.route_cursor != row.route_count
                    || distance > 324.0
                    || !open[branch]
                    || !outlets[branch]
                        .is_some_and(|r| r.contains(position) && (branch == 0 || r.contains(goal)))
                    || customers.hunger()[slot] < 50
                    || self.state.payroll.wallets[slot] < self.state.markets[branch].price
                {
                    return Err(InvalidFrame);
                }
            } else if row.moving || row.route_cursor < row.route_count {
                // Receiving navigation may add an already-dispatched Food
                // trip, but not a trip to a different kind of building.
                if row.route_count == u8::MAX
                    || !outlets.iter().zip(open).any(|(r, enabled)| {
                        enabled && r.is_some_and(|p| p.contains(row.goal.map(f64::from)))
                    })
                {
                    return Err(InvalidFrame);
                }
                let cursor = usize::from(row.route_cursor).saturating_sub(1);
                let remaining = &row.route_nodes[cursor..usize::from(row.route_count)];
                if remaining.windows(2).any(|pair| {
                    let edge = (pair[0].min(pair[1]), pair[0].max(pair[1]));
                    !crate::road::ROAD_EDGES
                        .iter()
                        .any(|&(a, b)| (a.min(b), a.max(b)) == edge)
                        || self.state.closures.closed_edges.contains(&edge)
                }) {
                    return Err(InvalidFrame);
                }
            }
        }
        Ok(record)
    }

    /// One-way handoff of the live navigation projection into the existing
    /// paired work owner. The caller must retire the old movement controller
    /// after a successful publication. Only already-arrived East Work, at
    /// the identical witnessed dual-FIFO frontier, can be closed here.
    pub fn close_east_work_with_joined_navigation(
        &mut self,
        world: &MobilityWorld,
        expected: super::super::PairedMarketPhase,
    ) -> Result<Vec<crate::wage::ClosedWorkAccrual>, RegionalSupplyFileError> {
        use crate::{decision::Activity, wage::Firm};
        let layout = HistoricalLayout::EastMarket;
        if !self.state.policy.east_open || self.travel.is_some() {
            return Err(InvalidFrame);
        }
        let source = world.navigation_state_bytes().map_err(|_| InvalidFrame)?;
        let record = self.verify_waiting_navigation(source, layout, true)?;
        let (credits, _) = self.east_work_columns().ok_or(InvalidFrame)?;
        let east = layout
            .places()
            .iter()
            .find(|p| p.id == "market-east")
            .ok_or(InvalidFrame)?;
        let mut idle = Vec::new();
        let waits = self.customers.as_ref().ok_or(InvalidFrame)?.waiting();
        let activity = world.mobility().population().activity();
        for (slot, row) in world.navigation_checkpoint().agents.iter().enumerate() {
            if self.state.assignments[slot] == Some(Firm::EastMarket) {
                if activity[slot] != Activity::Work as u8
                    || credits[slot] <= 0.0
                    || waits.contains_key(&slot)
                    || row.moving
                    || row.position != row.goal
                    || row.route_count == u8::MAX
                    || row.route_cursor != row.route_count
                    || !east.rectangle.contains(row.position.map(f64::from))
                {
                    return Err(InvalidFrame);
                }
                idle.push(slot as u16);
            } else if activity[slot] != Activity::Food as u8 {
                return Err(InvalidFrame);
            }
        }
        if idle.is_empty() {
            return Err(InvalidFrame);
        }
        let mut staged = Self {
            path: None,
            state: self.state.clone(),
            customers: self.customers.clone(),
            production: self.production,
            travel: None,
            east_work: self.east_work.clone(),
            published: self.published.clone(),
        };
        let report = staged.close_east_work(expected)?;
        let mut nav = record.verify(&self.state, self.customers.as_ref())?;
        let index = layout.admission_index("market-east").ok_or(InvalidFrame)?;
        nav.set_building_limit(index, 0).map_err(|_| InvalidFrame)?;
        let mut intents = nav.household_visit_checkpoint();
        for (slot, row) in intents.visits.iter_mut().enumerate() {
            row.activity = if idle.binary_search(&(slot as u16)).is_ok() {
                0
            } else {
                Activity::Food as u8
            };
        }
        nav.restore_household_visit_checkpoint(&intents)
            .map_err(|_| InvalidFrame)?;
        let joined = TravelRecord::capture_profile(&nav, layout, idle)?;
        let mut customers = staged.customers;
        if let Some(customers) = &mut customers {
            customers.clear_waiting_seal();
        }
        self.commit_east_work(
            staged.state,
            customers,
            staged.production,
            Some(joined),
            staged.east_work,
        )?;
        Ok(report)
    }

    /// Reopen the physical East shop in the same joined checkpoint.
    /// Previously closed workers remain idle; does not resume their work.
    pub fn reopen_staffed_east_retail(
        &mut self,
        expected: JointTravelFrontier,
    ) -> Result<(), RegionalSupplyFileError> {
        if self.historical_travel_frontier()? != expected {
            return Err(super::StalePeriod);
        }
        let record = self.travel.as_ref().ok_or(InvalidFrame)?;
        if !record.staffed()
            || self.state.policy.east_open
            || expected.paused
            || self.state.payroll.accounts[1].liquidating
        {
            return Err(InvalidFrame);
        }
        let layout = record.layout;
        let mut world = self.resume_historical_travel(layout)?;
        let index = layout.admission_index("market-east").ok_or(InvalidFrame)?;
        world
            .reset_building_limit(index)
            .map_err(|_| InvalidFrame)?;
        let updated = TravelRecord::capture_profile(&world, layout, record.idle.clone())?;
        let mut next = self.state.clone();
        next.policy.east_open = true;
        self.commit_travel(next, self.customers.clone(), self.production, Some(updated))
    }

    /// Audit a sealed, economy-only paired drop and explicit native
    /// navigation source for the bounded all-Food profile.
    pub fn waiting_travel_frontier(
        &self,
        navigation: &std::path::Path,
        layout: HistoricalLayout,
    ) -> Result<WaitingTravelFrontier, RegionalSupplyFileError> {
        let source = self.path.as_deref().ok_or(InvalidFrame)?;
        let nav_path = super::verified_path(navigation)?;
        if super::load(source)? != self.published {
            return Err(super::StalePeriod);
        }
        let nav = super::load(&nav_path)?;
        let navigation_revision = revision(&nav);
        self.verify_waiting_navigation(nav, layout, false)?;
        Ok(WaitingTravelFrontier {
            tick: self.customers.as_ref().ok_or(InvalidFrame)?.tick(),
            economy_revision: revision(&self.published),
            navigation_revision,
        })
    }

    /// Publish once to a fresh destination. Original wait ages and authoritative
    /// money are not recreated, consigned to navigation, or written back.
    pub fn fork_waiting_historical_travel(
        &self,
        navigation: &std::path::Path,
        layout: HistoricalLayout,
        expected: WaitingTravelFrontier,
        destination: &std::path::Path,
    ) -> Result<Self, RegionalSupplyFileError> {
        use simumonde_core::command_checkpoint::CommandSession;
        let source = self.path.as_deref().ok_or(InvalidFrame)?;
        let nav_path = super::verified_path(navigation)?;
        let destination = super::verified_path(destination)?;
        let nav = super::load(&nav_path)?;
        if expected.tick != self.customers.as_ref().ok_or(InvalidFrame)?.tick()
            || expected.economy_revision != revision(&self.published)
            || expected.navigation_revision != revision(&nav)
            || super::load(source)? != self.published
        {
            return Err(super::StalePeriod);
        }
        let record = self.verify_waiting_navigation(nav, layout, false)?;
        let mut staged = Self {
            path: None,
            state: self.state.clone(),
            customers: self.customers.clone(),
            production: self.production,
            travel: None,
            east_work: None,
            published: self.published.clone(),
        };
        let mut customers = staged.customers.clone().ok_or(InvalidFrame)?;
        customers.clear_waiting_seal();
        staged.commit_travel(
            staged.state.clone(),
            Some(customers),
            staged.production,
            Some(record.clone()),
        )?;
        if super::load(source)? != self.published || super::load(&nav_path)? != record.navigation {
            return Err(super::StalePeriod);
        }
        CommandSession::create(&destination, staged.published.clone())?;
        staged.path = Some(destination);
        Ok(staged)
    }
}

/// Bounded operator guard for the scoped in-flight file. The revision is a
/// deterministic edit detector, not authentication or a replacement for
/// the exact in-process comparison of the source's earlier bytes.
#[cfg(all(feature = "behavior", feature = "social"))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JointTravelFrontier {
    pub layout: HistoricalLayout,
    pub tick: u64,
    pub revision: u64,
    pub paused: bool,
}

#[cfg(all(feature = "behavior", feature = "social"))]
impl super::PairedMarketFile {
    pub fn historical_travel_frontier(
        &self,
    ) -> Result<JointTravelFrontier, RegionalSupplyFileError> {
        let travel = self.travel.as_ref().ok_or(InvalidFrame)?;
        let world = travel.verify(&self.state, self.customers.as_ref())?;
        let revision = revision(&self.published);
        Ok(JointTravelFrontier {
            layout: travel.layout,
            tick: world.tick(),
            revision,
            paused: world.paused(),
        })
    }

    /// Pause a currently aligned, externally authorized in-flight owner at
    /// its existing tick. A typed navigation frame is written only if the
    /// paired file still has the guarded bytes.
    pub fn pause_historical_travel(
        &mut self,
        expected: JointTravelFrontier,
    ) -> Result<(), RegionalSupplyFileError> {
        let current = self.historical_travel_frontier()?;
        if expected != current || current.paused {
            return Err(super::StalePeriod);
        }
        let layout = self.travel.as_ref().ok_or(InvalidFrame)?.layout;
        let mut world = self.resume_historical_travel(layout)?;
        if !has_active_route(&world) {
            return Err(InvalidFrame);
        }
        world.set_paused(true);
        let idle = self.travel.as_ref().ok_or(InvalidFrame)?.idle.clone();
        let travel = TravelRecord::capture_profile(&world, layout, idle)?;
        self.commit_travel(
            self.state.clone(),
            self.customers.clone(),
            self.production,
            Some(travel),
        )
    }

    /// Re-evaluate one hungry resident's existing Food intent against
    /// authoritative paired cash access, stock, price and the live roads.
    /// No venue is supplied. This is the Food branch of the historical
    /// decision, not a medical/behavior clock or random destination sampler.
    pub fn dispatch_joined_food_choice(
        &mut self,
        resident_id: u32,
        expected: JointTravelFrontier,
    ) -> Result<Option<crate::food_queue::MarketBranch>, RegionalSupplyFileError> {
        use crate::{decision::Activity, food_queue::MarketBranch};
        if self.historical_travel_frontier()? != expected
            || super::load(self.path.as_deref().ok_or(InvalidFrame)?)? != self.published
        {
            return Err(super::StalePeriod);
        }
        let record = self.travel.as_ref().ok_or(InvalidFrame)?;
        if expected.paused || expected.layout != HistoricalLayout::EastMarket {
            return Err(InvalidFrame);
        }
        let mut world = self.resume_historical_travel(expected.layout)?;
        let slot = resident_id.checked_sub(1).ok_or(InvalidFrame)? as usize;
        let populace = world.mobility().population();
        if populace.agent_ids().get(slot) != Some(&resident_id)
            || populace.activity()[slot] != Activity::Food as u8
        {
            return Err(InvalidFrame);
        }
        let mut customers = self.customers.clone().ok_or(InvalidFrame)?;
        if customers.hunger()[slot] <= 74 {
            return Ok(None);
        }
        let at = [f64::from(populace.x()[slot]), f64::from(populace.y()[slot])];
        let goal = [
            f64::from(populace.goal_x()[slot]),
            f64::from(populace.goal_y()[slot]),
        ];
        let roads = super::roads(&self.state.closures)?;
        let ids = [
            (MarketBranch::Central, "market"),
            (MarketBranch::East, "market-east"),
        ];
        let openings = [self.state.policy.central_open, self.state.policy.east_open];
        let mut selected: Option<(usize, f64)> = None;
        let mut current = None;
        for (index, (_, id)) in ids.into_iter().enumerate() {
            let rect = expected
                .layout
                .places()
                .iter()
                .find(|p| p.id == id)
                .ok_or(InvalidFrame)?
                .rectangle;
            if rect.contains(goal) {
                current = Some(index);
            }
            let market = self.state.markets[index];
            if !openings[index]
                || market.stock == 0
                || self.state.payroll.accounts[index].liquidating
                || !customers.can_access(market, slot, &self.state.payroll.wallets)
            {
                continue;
            }
            let center = [rect.x + rect.width / 2.0, rect.y + rect.height / 2.0];
            if roads.plan(at, center).map_err(|_| InvalidFrame)?.count == u8::MAX {
                continue;
            }
            let score =
                (at[0] - center[0]).hypot(at[1] - center[1]) + 50.0 * f64::from(market.price);
            if selected.is_none_or(|(_, prior)| score < prior) {
                selected = Some((index, score));
            }
        }
        let Some((index, _)) = selected else {
            return Ok(None);
        };
        let (branch, id) = ids[index];
        // An existing queued, qualified customer does not lose its age or
        // get a fresh route simply because the same outlet still wins.
        if current == Some(index)
            && (customers.waiting().contains_key(&slot)
                || (at != goal && populace.route_count()[slot] != u8::MAX))
        {
            return Ok(Some(branch));
        }
        expected
            .layout
            .dispatch_to_place(&mut world, resident_id, id)
            .map_err(|_| InvalidFrame)?;
        if current != Some(index) {
            customers.abandon_wait_if_redirected(slot);
        }
        let travel = TravelRecord::capture_profile(&world, expected.layout, record.idle.clone())?;
        self.commit_travel(
            self.state.clone(),
            Some(customers),
            self.production,
            Some(travel),
        )?;
        Ok(Some(branch))
    }

    /// Edit the physical East shop and the paired posting policy together
    /// for the unstaffed joined profile. Staffed closure is a distinct
    /// transaction that owns credit and former Work intents.
    pub fn set_unstaffed_joined_east_open(
        &mut self,
        expected: JointTravelFrontier,
        open: bool,
    ) -> Result<(), RegionalSupplyFileError> {
        use crate::wage::Firm;
        if self.historical_travel_frontier()? != expected
            || super::load(self.path.as_deref().ok_or(InvalidFrame)?)? != self.published
        {
            return Err(super::StalePeriod);
        }
        let record = self.travel.as_ref().ok_or(InvalidFrame)?;
        if expected.paused
            || expected.layout != HistoricalLayout::EastMarket
            || record.staffed()
            || self.east_work.is_some()
            || self.state.payroll.accounts[1].liquidating
            || self.state.assignments.contains(&Some(Firm::EastMarket))
        {
            return Err(InvalidFrame);
        }
        if self.state.policy.east_open == open {
            return Ok(());
        }
        let mut world = self.resume_historical_travel(expected.layout)?;
        let index = expected
            .layout
            .admission_index("market-east")
            .ok_or(InvalidFrame)?;
        if open {
            world.reset_building_limit(index)
        } else {
            world.set_building_limit(index, 0)
        }
        .map_err(|_| InvalidFrame)?;
        let travel = TravelRecord::capture(&world, expected.layout)?;
        let mut next = self.state.clone();
        next.policy.east_open = open;
        self.commit_travel(next, self.customers.clone(), self.production, Some(travel))
    }

    /// Make a continuation at a fresh explicit destination. Both the source
    /// bytes and tick/revision are checked, and the source is never advanced.
    /// No intermediate retail, tax-aid or freight phase is published. The
    /// destination must not exist, even if it is corrupt. An explicit new
    /// destination is a simulation fork, never a new financial authority.
    pub fn fork_historical_travel(
        &self,
        expected_tick: u64,
        expected_revision: u64,
        steps: u32,
        unpause: bool,
        destination: &std::path::Path,
    ) -> Result<Self, RegionalSupplyFileError> {
        use simumonde_core::command_checkpoint::{CheckpointError, CommandSession};
        let source = self.path.as_deref().ok_or(InvalidFrame)?;
        let observed = self.historical_travel_frontier()?;
        if observed.tick != expected_tick
            || observed.revision != expected_revision
            || super::load(source)? != self.published
        {
            return Err(super::StalePeriod);
        }
        if !(1..=256).contains(&steps) || observed.paused != unpause {
            return Err(InvalidFrame);
        }
        let destination = super::verified_path(destination)?;
        match std::fs::symlink_metadata(&destination) {
            Ok(_) => {
                return Err(CheckpointError::Io(std::io::ErrorKind::AlreadyExists.into()).into());
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(CheckpointError::Io(error).into()),
        }
        let layout = self.travel.as_ref().ok_or(InvalidFrame)?.layout;
        let mut world = self.resume_historical_travel(layout)?;
        // This profile resumes actual Food journeys, not an arbitrary clock
        // jump, previously diverged economic history or terminal scene.
        let now = world.time().floor() as u64;
        if (!has_active_route(&world)
            && !has_active_direct_food(&world, self.customers.as_ref().ok_or(InvalidFrame)?)
            && !self.travel.as_ref().ok_or(InvalidFrame)?.staffed())
            || now
                .checked_sub(self.state.phase.last_period)
                .is_none_or(|lag| lag >= super::super::PERIOD_SECONDS)
        {
            return Err(InvalidFrame);
        }
        if unpause {
            world.set_paused(false);
        }

        let mut staged = Self {
            path: None,
            state: self.state.clone(),
            customers: self.customers.clone(),
            production: self.production,
            travel: self.travel.clone(),
            east_work: self.east_work.clone(),
            published: self.published.clone(),
        };
        for _ in 0..steps {
            // Fixed whitelisted native tick: 0.5 real seconds at speed 8.
            world.step(0.5, 8.0).map_err(|_| InvalidFrame)?;
            staged
                .synchronize_historical_market_frame(&world)
                .map_err(|error| {
                    use crate::food_queue::regional_supply::PairedHistoricalServiceError;
                    if let PairedHistoricalServiceError::Service(error) = error {
                        error
                    } else {
                        InvalidFrame
                    }
                })?
                .ok_or(InvalidFrame)?;
            staged.advance(world.time().floor() as u64)?;
        }

        if super::load(source)? != self.published {
            return Err(super::StalePeriod);
        }
        CommandSession::create(&destination, staged.published.clone())?;
        staged.path = Some(destination);
        Ok(staged)
    }
}

#[cfg(all(feature = "behavior", feature = "social"))]
fn has_active_route(world: &MobilityWorld) -> bool {
    let people = world.mobility().population();
    people
        .route_cursor()
        .iter()
        .zip(people.route_count())
        .any(|(&cursor, &count)| count != u8::MAX && cursor < count)
}

#[cfg(all(feature = "behavior", feature = "social"))]
fn has_active_direct_food(world: &MobilityWorld, customers: &PairedCustomerState) -> bool {
    use crate::decision::Activity;
    let population = world.mobility().population();
    world
        .navigation_checkpoint()
        .agents
        .iter()
        .enumerate()
        .any(|(slot, row)| {
            population.activity()[slot] == Activity::Food as u8
                && customers.hunger()[slot] >= 50
                && row.route_count == 0
                && row.position != row.goal
        })
}
