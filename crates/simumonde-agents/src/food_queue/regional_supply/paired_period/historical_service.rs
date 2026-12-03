//! Read a physically arrived population without replacing its money owner.
use super::{PairedCustomerFrame, PairedCustomerReport, PairedMarketFile, PairedMarketPolicy};
use crate::{
    decision::Activity,
    food_queue::{MarketBranch, regional_supply::RegionalSupplyFileError},
    mobility::{MobilityWorld, geography::HistoricalLayout},
    occupancy::Rectangle,
    wage::Firm,
};

const MAX_FOOD_GOAL_DISTANCE_SQUARED: f64 = 18.0 * 18.0;

#[derive(Debug)]
pub enum PairedHistoricalServiceError {
    Layout,
    Population,
    Roads,
    Availability,
    /// Closing a live employer requires an owner of accrued work and jobs.
    StaffedClosure,
    Service(RegionalSupplyFileError),
}

impl PairedMarketFile {
    /// Qualify actual arrivals against the live historical movement owner,
    /// then submit exactly one cash/FIFO frame at its logical time. Neither
    /// movement nor the optional wallet/hunger columns inside the navigation
    /// population are modified or used as accounting inputs.
    ///
    /// The caller composes matching simulations, with identical road
    /// closures and opening flags. The historical residents' stable IDs are
    /// canonically 1..n; packed wallets remain authoritative in this file.
    /// No autonomous destination selection or joined navigation snapshot.
    pub fn serve_historical_arrivals(
        &mut self,
        world: &MobilityWorld,
    ) -> Result<Option<PairedCustomerReport>, PairedHistoricalServiceError> {
        self.historical_market_frame(world, false)
    }

    /// Adopt the live navigation owner's verified road closures and
    /// unstaffed outlet closure/reopening with the same due retail posting.
    /// No intermediate publication can clear a transferred customer's age
    /// or allow sales to a reopened outlet while its FIFO is still stale.
    ///
    /// A staffed closure requires settlement of accrued work elsewhere;
    /// this scope refuses it. Existing booked creditor amounts are retained.
    /// A liquidating outlet cannot reopen. Paused and stale world frames
    /// do not publish edits independently. This is not a joined world save.
    pub fn synchronize_historical_market_frame(
        &mut self,
        world: &MobilityWorld,
    ) -> Result<Option<PairedCustomerReport>, PairedHistoricalServiceError> {
        self.historical_market_frame(world, true)
    }

    fn historical_market_frame(
        &mut self,
        world: &MobilityWorld,
        synchronize: bool,
    ) -> Result<Option<PairedCustomerReport>, PairedHistoricalServiceError> {
        use PairedHistoricalServiceError::{
            Availability, Layout, Population, Roads, Service, StaffedClosure,
        };
        let movement = world.mobility();
        let occupancy = movement.occupancy();
        let population = movement.population();
        let paired = self.snapshot();
        if paired.payroll.wallets.len() != population.count()
            || population
                .agent_ids()
                .iter()
                .copied()
                .enumerate()
                .any(|(i, id)| u32::try_from(i + 1) != Ok(id))
        {
            return Err(Population);
        }
        let layout = [HistoricalLayout::Base, HistoricalLayout::EastMarket]
            .into_iter()
            .find(|layout| {
                occupancy
                    .configured_places()
                    .map(|(r, capacity)| (rectangle_key(r), capacity))
                    .eq(layout.places().iter().filter_map(|place| {
                        Some((rectangle_key(place.rectangle), place.default_capacity?))
                    }))
            })
            .ok_or(Layout)?;
        let observed_roads = world.road_closure_checkpoint();
        if !synchronize && paired.closures != observed_roads {
            return Err(Roads);
        }

        // Base has no East outlet, payroll or estate. Positive assets or
        // creditor amounts may never disappear by switching the catalogue.
        if layout == HistoricalLayout::Base {
            let east = paired.markets[1];
            let debtor = paired.payroll.accounts[1];
            if paired.policy.east_open
                || debtor.liquidating
                || debtor.account.wages_paid != 0
                || [east.cash, east.stock, east.ledger_seq, east.sales] != [0; 4]
                || paired.assignments.contains(&Some(Firm::EastMarket))
                || paired
                    .payroll
                    .claims
                    .iter()
                    .any(|claim| claim.firm == Firm::EastMarket)
            {
                return Err(Availability);
            }
        }
        let mut outlets = [None; 2];
        let mut openings = [false; 2];
        for (i, (branch, id, published_open)) in [
            (MarketBranch::Central, "market", paired.policy.central_open),
            (MarketBranch::East, "market-east", paired.policy.east_open),
        ]
        .into_iter()
        .enumerate()
        {
            let (Some(place), Some(index)) = (
                layout.places().iter().find(|place| place.id == id),
                layout.admission_index(id),
            ) else {
                continue;
            };
            let physical_open = occupancy.building_load(index).ok_or(Layout)?.capacity > 0;
            if synchronize && physical_open && paired.payroll.accounts[i].liquidating {
                return Err(Availability);
            }
            if physical_open != published_open {
                if !synchronize {
                    return Err(Availability);
                }
                if !physical_open && paired.assignments.contains(&Some(branch.firm())) {
                    return Err(StaffedClosure);
                }
            }
            openings[i] = physical_open;
            if physical_open {
                outlets[i] = Some((branch, place.rectangle));
            }
        }
        if world.paused() {
            return Ok(None);
        }

        let mut arrivals = [Vec::new(), Vec::new()];
        for slot in 0..population.count() {
            let nodes = population.route_count()[slot];
            if population.activity()[slot] != Activity::Food as u8
                || nodes == u8::MAX
                || population.route_cursor()[slot] < nodes
            {
                continue;
            }
            let at = [
                f64::from(population.x()[slot]),
                f64::from(population.y()[slot]),
            ];
            let goal = [
                f64::from(population.goal_x()[slot]),
                f64::from(population.goal_y()[slot]),
            ];
            let dx = at[0] - goal[0];
            let dy = at[1] - goal[1];
            if dx * dx + dy * dy > MAX_FOOD_GOAL_DISTANCE_SQUARED {
                continue;
            }
            for (arrival, outlet) in arrivals.iter_mut().zip(outlets) {
                if let Some((branch, rectangle)) = outlet
                    && rectangle.contains(at)
                    // v0.4.126 requires an East goal inside the East lot.
                    && (branch == MarketBranch::Central || rectangle.contains(goal))
                {
                    arrival.push(slot);
                    break;
                }
            }
        }
        let frame = PairedCustomerFrame {
            tick: world.tick(),
            now: world.time(),
            central_arrivals: &arrivals[0],
            east_arrivals: &arrivals[1],
        };
        let travel = self.prepare_travel_frame(world, layout).map_err(Service)?;
        let mut next = paired.clone();
        if synchronize {
            next.policy = PairedMarketPolicy {
                central_open: openings[0],
                east_open: openings[1],
                ..paired.policy
            };
            next.closures = observed_roads;
        }
        let report = self.serve_customers_from(next, frame, travel);
        report.map(Some).map_err(Service)
    }
}

fn rectangle_key(r: Rectangle) -> [f64; 4] {
    [r.x, r.y, r.width, r.height]
}
