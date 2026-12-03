//! Coordinated edits against the bound town/region road graph.
use super::{
    MobilityWorld, RegionalEssentialFile, RegionalHouseholdError, RegionalHouseholdLink,
    ScheduleError,
};
use crate::{
    mobility::{MobilityError, RoadChange},
    road::{RoadClosureEdit, RoadError, RoadNetwork},
};

impl RegionalHouseholdLink {
    /// Apply one road batch to both scheduled journeys and the regional
    /// freight graph without advancing either clock or moving money. The
    /// bound town graph is the topology source; a mismatched live owner
    /// is refused rather than silently reconciled.
    ///
    /// The regional replacement is completely staged before the existing
    /// atomic mobility replanner runs. If an edge or any later journey is
    /// invalid, both owners retain their previous closures and routes.
    pub fn edit_bound_road_closures(
        &mut self,
        world: &mut MobilityWorld,
        edits: &[RoadClosureEdit],
    ) -> Result<RoadChange, RegionalHouseholdError> {
        self.validate(world)?;
        let mut graph = RoadNetwork::default();
        graph
            .restore_closures(&world.road_closure_checkpoint())
            .map_err(road_error)?;
        if !graph.edit_closures(edits).map_err(road_error)? {
            return Ok(RoadChange {
                changed: false,
                replanned: 0,
            });
        }
        let mut region = self.economy.checkpoint();
        region.supply.closures = graph.closure_checkpoint();
        let regional = RegionalEssentialFile::from_checkpoint(region)
            .map_err(|_| RegionalHouseholdError::Regional)?;
        let result = world
            .edit_road_closures(edits)
            .map_err(RegionalHouseholdError::Schedule)?;
        // Both deterministic edit paths started from the same road state.
        debug_assert_eq!(world.road_closure_checkpoint(), graph.closure_checkpoint());
        self.economy = regional;
        Ok(result)
    }
}

fn road_error(error: RoadError) -> RegionalHouseholdError {
    RegionalHouseholdError::Schedule(ScheduleError::Mobility(MobilityError::Road(error)))
}

#[cfg(test)]
mod tests {
    use super::super::tests::{FRAME, fixture_at};
    use super::*;
    use crate::{food_queue::fiscal::RegionalEssentialAdvance, movement::MovementError};

    const BLOCK: RoadClosureEdit = RoadClosureEdit {
        endpoints: (10, 1),
        closed: true,
    };
    const OPEN: RoadClosureEdit = RoadClosureEdit {
        endpoints: (1, 10),
        closed: false,
    };

    #[test]
    fn closing_then_reopening_one_road_gates_real_travel_supply_and_sale() {
        let (mut town, mut link) = fixture_at([700.0, 0.0]);
        town.set_goal(1, [700.0, 690.0]).unwrap();
        let count_before = town.mobility.population.route_count[1];
        assert_ne!(count_before, 255);
        let before = link.economy();
        let closed = link.edit_bound_road_closures(&mut town, &[BLOCK]).unwrap();
        assert_eq!(
            closed,
            RoadChange {
                changed: true,
                replanned: 1
            }
        );
        assert_eq!(town.mobility.population.route_count[1], 255);
        assert_eq!(town.road_closure_checkpoint().closed_edges, [(1, 10)]);
        assert_eq!(
            town.road_closure_checkpoint(),
            link.economy().supply.closures
        );
        assert_eq!((town.time(), town.tick()), (86_399.0, 0));
        assert_eq!(link.economy().market, before.market);
        assert_eq!(link.economy().public, before.public);
        assert!(
            !link
                .edit_bound_road_closures(&mut town, &[BLOCK])
                .unwrap()
                .changed
        );

        let cut = link
            .step(&mut town, 1.0 / 12.0, 1.0, &[FRAME; 2], true)
            .unwrap();
        let RegionalEssentialAdvance::Committed(report) = cut.regional else {
            panic!("expected due blocked period")
        };
        assert_eq!(cut.schedule.time, 86_400.0);
        assert!(report.regional.regional.route.is_empty());
        assert_eq!(
            report
                .regional
                .regional
                .period
                .market
                .cash
                .procurement
                .quantity,
            0
        );
        assert_eq!(link.economy().supply.blocked_periods, 1);
        assert_eq!(link.economy().supply.farm.stock, 10);
        assert_eq!(link.economy().supply.market.sales, 0);
        assert_eq!(town.mobility.population.y[1], 0.0);
        assert_eq!(town.mobility.population.wallet(), [4, 100]);

        let reopened = link.edit_bound_road_closures(&mut town, &[OPEN]).unwrap();
        assert_eq!(
            reopened,
            RoadChange {
                changed: true,
                replanned: 1
            }
        );
        assert_ne!(town.mobility.population.route_count[1], 255);
        assert!(link.economy().supply.closures.closed_edges.is_empty());
        assert_eq!((town.time(), town.tick()), (86_400.0, 1));
        town.set_observer([700.0, 0.0]).unwrap();
        for _ in 0..6 {
            assert_eq!(
                link.step(&mut town, 0.5, 8.0, &[FRAME; 2], true)
                    .unwrap()
                    .regional,
                RegionalEssentialAdvance::ObservedOnly
            );
        }
        assert!(town.mobility.population.y[1] > 0.0);
        town.set_observer([846.0, 900.0]).unwrap();
        let next = link.step(&mut town, 0.125, 8.0, &[FRAME; 2], true).unwrap();
        assert_eq!(next.schedule.time, 86_700.0);
        let RegionalEssentialAdvance::Committed(report) = next.regional else {
            panic!("expected next regional shipment")
        };
        assert!(!report.regional.regional.route.is_empty());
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
        let since_reopen = link.economy();
        assert_eq!(since_reopen.supply.blocked_periods, 1);
        assert_eq!(since_reopen.supply.farm.stock, 0);
        assert_eq!(since_reopen.supply.market.sales, 1);
        assert_eq!(since_reopen.supply.market.stock, 9);
        assert_eq!(town.mobility.population.wallet(), [0, 100]);
        assert_eq!(
            link.step(&mut town, 1.0 / 12.0, 1.0, &[FRAME; 2], true)
                .unwrap()
                .regional,
            RegionalEssentialAdvance::ObservedOnly
        );
        assert_eq!(link.economy().supply, since_reopen.supply);
        assert_eq!(link.economy().public, since_reopen.public);
    }

    #[test]
    fn late_invalid_edge_or_journey_leaves_both_owners_untouched() {
        let (mut town, mut link) = fixture_at([700.0, 0.0]);
        town.set_goal(1, [700.0, 690.0]).unwrap();
        let topology = town.road_closure_checkpoint();
        let before = link.economy();
        let counts = town.mobility.population.route_count.clone();
        let nodes = town.mobility.population.route_nodes.clone();
        let invalid = RoadClosureEdit {
            endpoints: (0, 9),
            closed: true,
        };
        assert!(
            link.edit_bound_road_closures(&mut town, &[BLOCK, invalid])
                .is_err()
        );
        assert_eq!(town.mobility.population.route_count, counts);
        assert_eq!(town.mobility.population.route_nodes, nodes);
        assert_eq!(town.road_closure_checkpoint(), topology);
        assert_eq!(link.economy(), before);

        // A genuine valid road edit stages the regional owner first. Then
        // the live mobility replanner discovers the invalid later route.
        town.mobility.population.route_cursor[1] = crate::ROUTE_CAP as u8 + 1;
        let cursors = town.mobility.population.route_cursor.clone();
        assert_eq!(
            link.edit_bound_road_closures(&mut town, &[BLOCK]),
            Err(RegionalHouseholdError::Schedule(ScheduleError::Mobility(
                MobilityError::Movement(MovementError::Route)
            ))),
        );
        assert_eq!(town.mobility.population.route_cursor, cursors);
        assert_eq!(town.mobility.population.route_count, counts);
        assert_eq!(town.mobility.population.route_nodes, nodes);
        assert_eq!(town.road_closure_checkpoint(), topology);
        assert_eq!(link.economy(), before);
        assert_eq!((town.time(), town.tick()), (86_399.0, 0));
        assert_eq!(town.mobility.population.wallet(), [0, 100]);
    }
}
