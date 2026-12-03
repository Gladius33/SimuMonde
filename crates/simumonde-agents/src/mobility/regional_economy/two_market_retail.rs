//! Two live retail queues, one settlement and public aid owner.
use super::{
    DecisionFrame, FoodAid, FoodQueue, FoodReport, MAX_SAFE, MarketAvailability, MarketBranch,
    MarketOperatingState, MobilityTick, MobilityWorld, RegionalEssentialAdvance,
    RegionalEssentialCheckpoint, RegionalEssentialFile, RegionalHouseholdError,
    RegionalHouseholdLink, RegionalPayrollPolicy, ScheduleError, integer_time,
};
use crate::{
    food_queue::FoodMarket,
    mobility::{HouseholdMarketOutlet, RoadChange},
    road::RoadClosureEdit,
};

#[derive(Debug, PartialEq)]
pub struct RegionalTwoMarketRetailTick {
    pub schedule: MobilityTick,
    pub regional: RegionalEssentialAdvance,
    /// Real service results in Central, East order.
    pub service: [FoodReport; 2],
}

/// One scheduled town with Central's real supply/payroll/levy and a distinct
/// East retail-only outlet. East sells its own supplied stock; there is no
/// East wholesale, payroll, levy, or second public treasury in this owner.
/// This in-memory authority has no joined two-outlet file yet.
pub struct RegionalTwoMarketRetail {
    central: RegionalHouseholdLink,
    east_building: usize,
    east_market: FoodMarket,
    east_queue: FoodQueue,
}

impl RegionalTwoMarketRetail {
    /// Bind an explicit independent East stock/cash account, but share one
    /// wallet column, one aid envelope and one global accounting sequence.
    pub fn bind(
        world: &MobilityWorld,
        central: RegionalHouseholdLink,
        east_building: usize,
        east_market: FoodMarket,
    ) -> Result<Self, RegionalHouseholdError> {
        let next = Self {
            central,
            east_building,
            east_market,
            east_queue: FoodQueue::default(),
        };
        next.validate(world)?;
        Ok(next)
    }

    pub fn regional_economy(&self) -> RegionalEssentialCheckpoint {
        self.central.economy()
    }

    pub fn east_market(&self) -> FoodMarket {
        self.east_market
    }

    pub fn food_budget(&self) -> (u64, u64) {
        self.central.food_budget()
    }

    /// The two retail journeys and the actual Central freight corridor use
    /// the same bound topology. This never changes cash or clocks.
    pub fn edit_bound_road_closures(
        &mut self,
        world: &mut MobilityWorld,
        edits: &[RoadClosureEdit],
    ) -> Result<RoadChange, RegionalHouseholdError> {
        self.validate(world)?;
        self.central.edit_bound_road_closures(world, edits)
    }

    fn validate(&self, world: &MobilityWorld) -> Result<(), RegionalHouseholdError> {
        use RegionalHouseholdError::Alignment;
        self.central.validate(world)?;
        let s = self.central.economy();
        let east = self.east_market;
        if s.supply.branch != MarketBranch::Central
            || !(2..=4).contains(&east.price)
            || [east.stock, east.cash, east.ledger_seq]
                .into_iter()
                .any(|v| v > MAX_SAFE)
            || east.sales > east.ledger_seq
            || [
                s.supply.market.ledger_seq,
                s.farm.account.ledger_seq,
                s.clinic.account.ledger_seq,
                east.ledger_seq,
            ]
            .into_iter()
            .sum::<u64>()
                > s.public.ledger_seq
        {
            return Err(Alignment);
        }
        let places = &world.mobility.occupancy;
        let (a, _) = places
            .configured_places()
            .nth(self.central.building)
            .ok_or(Alignment)?;
        let (b, _) = places
            .configured_places()
            .nth(self.east_building)
            .ok_or(Alignment)?;
        if self.east_building == self.central.building
            || (a.x <= b.x + b.width
                && b.x <= a.x + a.width
                && a.y <= b.y + b.height
                && b.y <= a.y + a.height)
        {
            return Err(Alignment);
        }
        Ok(())
    }

    /// Run one scheduled town tick. Both service queues consume the very
    /// same post-payroll wallet column and aid balance. If the scheduler
    /// rejects a later queue or frame, neither market nor payroll publishes.
    /// No ordinary workplace accrual is collected by this entry point.
    pub fn step(
        &mut self,
        world: &mut MobilityWorld,
        real_seconds: f64,
        speed: f64,
        frames: &[DecisionFrame],
        clinic_open: bool,
    ) -> Result<RegionalTwoMarketRetailTick, RegionalHouseholdError> {
        use RegionalHouseholdError::{Deferred, PublicSequence, Regional, Schedule};
        self.validate(world)?;
        if !real_seconds.is_finite() {
            return Err(Schedule(ScheduleError::Time));
        }
        if !(0.25..=8.0).contains(&speed) {
            return Err(Schedule(ScheduleError::Speed));
        }
        if frames.len() != self.central.residents.len() {
            return Err(Schedule(ScheduleError::DecisionInput));
        }
        let time = if world.paused {
            world.time
        } else {
            world.time + real_seconds.clamp(0.0, 0.5) * speed * 12.0
        };
        let mut next =
            RegionalEssentialFile::from_checkpoint(self.central.economy()).map_err(|_| Regional)?;
        let regional = next
            .advance_live(
                integer_time(time)?,
                RegionalPayrollPolicy {
                    market_open: true,
                    staffing: MarketOperatingState {
                        central: MarketAvailability::Open,
                        // The East retail-only cashier is not a regional firm.
                        east: MarketAvailability::Absent,
                    },
                },
                clinic_open,
                &[],
            )
            .map_err(|_| Regional)?;
        if let RegionalEssentialAdvance::Deferred { period_end } = regional {
            return Err(Deferred { period_end });
        }
        let s = next.checkpoint();
        let mut central = s.market.state.market;
        let mut east = self.east_market;
        let before = [central.ledger_seq, east.ledger_seq];
        // Nonoverlapping buildings and the chooser enforce at most one
        // checkout per slot. Each checkout can post at most three entries.
        let max_postings =
            3 * (central.stock + east.stock).min(self.central.residents.len() as u64);
        if s.public.ledger_seq > MAX_SAFE - max_postings {
            return Err(PublicSequence);
        }
        let mut aid = FoodAid {
            treasury: s.public.treasury,
            spent: self.central.food_spent,
            household_transfers: self.central.household_transfers,
        };
        let prior = std::mem::replace(
            &mut world.mobility.population.wallet,
            s.market.state.wallets,
        );
        let result = world.step_with_household_markets(
            real_seconds,
            speed,
            frames,
            [
                HouseholdMarketOutlet {
                    building: self.central.building,
                    queue: &mut self.central.queue,
                    market: &mut central,
                },
                HouseholdMarketOutlet {
                    building: self.east_building,
                    queue: &mut self.east_queue,
                    market: &mut east,
                },
            ],
            &mut aid,
        );
        let (schedule, service) = match result {
            Ok(outcome) => outcome,
            Err(error) => {
                world.mobility.population.wallet = prior;
                return Err(Schedule(error));
            }
        };
        let entries = (central.ledger_seq - before[0]) + (east.ledger_seq - before[1]);
        next.publish_household_sale(
            central,
            world.mobility.population.wallet(),
            aid.treasury,
            entries,
        );
        self.central.economy = next;
        self.central.food_spent = aid.spent;
        self.central.household_transfers = aid.household_transfers;
        self.east_market = east;
        Ok(RegionalTwoMarketRetailTick {
            schedule,
            regional,
            service,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{FRAME, fixture};
    use super::*;
    use crate::{decision::Activity, mobility::Mobility, occupancy::Rectangle, road::RoadNetwork};

    const EAST: Rectangle = Rectangle {
        x: 1800.0,
        y: 780.0,
        width: 190.0,
        height: 120.0,
    };

    fn retail(fallback: bool) -> (MobilityWorld, RegionalTwoMarketRetail) {
        let (old, link) = fixture();
        let geometry = old.mobility.occupancy.configured_places().next().unwrap();
        let mut p = old.mobility.population;
        p.x[1] = 1895.0;
        p.y[1] = 840.0;
        [p.goal_x[1], p.goal_y[1]] = if fallback {
            [925.0, 910.0]
        } else {
            [1895.0, 840.0]
        };
        p.activity[1] = Activity::Food as u8;
        p.hunger[1] = 96;
        p.wallet[1] = 0;
        p.household_trust.fill(0);
        let mut town = MobilityWorld::from_initial_mobility(
            Mobility::new(p, RoadNetwork::default(), &[geometry, (EAST, 5)]).unwrap(),
        );
        town.time = 86_399.0;
        town.set_observer([1895.0, 840.0]).unwrap();

        let mut seeded = link.economy();
        seeded.market.state.wallets[1] = 0;
        if fallback {
            seeded.supply.farm.stock = 0;
            seeded.market.state.supplier.stock = 0;
        }
        let central = RegionalHouseholdLink::bind(
            &town,
            RegionalEssentialFile::from_checkpoint(seeded).unwrap(),
            town.mobility.population().agent_ids(),
            0,
            0,
            0,
        )
        .unwrap();
        let joined = RegionalTwoMarketRetail::bind(
            &town,
            central,
            1,
            FoodMarket {
                stock: 4,
                cash: 7,
                price: 3,
                sales: 0,
                ledger_seq: 0,
            },
        )
        .unwrap();
        (town, joined)
    }

    #[test]
    fn both_live_queues_consume_one_shared_wallet_and_public_aid_in_one_tick() {
        let (mut town, mut link) = retail(false);
        let report = link
            .step(&mut town, 1.0 / 12.0, 1.0, &[FRAME; 2], true)
            .unwrap();
        let RegionalEssentialAdvance::Committed(ref regional) = report.regional else {
            panic!("expected due Central period")
        };
        assert_eq!(regional.essential.wages, [4, 0]);
        assert_eq!(
            regional
                .regional
                .regional
                .period
                .market
                .cash
                .procurement
                .quantity,
            10
        );
        assert_eq!(report.service[0].served, [0]);
        assert_eq!(report.service[1].served, [1]);
        let central = link.regional_economy();
        let east = link.east_market();
        assert_eq!(
            (
                central.supply.market.stock,
                central.supply.market.cash,
                central.supply.market.sales
            ),
            (9, 191, 1)
        );
        assert_eq!(
            (east.stock, east.cash, east.sales, east.ledger_seq),
            (3, 10, 1, 2)
        );
        assert_eq!(town.mobility.population().wallet(), [0, 0]);
        assert_eq!(central.market.state.wallets, [0, 0]);
        assert_eq!(link.food_budget(), (3, 0));
        assert_eq!(central.public.treasury, 120);
        assert_eq!(central.public.ledger_seq, 7);
        assert_eq!(
            central.public.treasury
                + central.supply.market.cash
                + central.supply.farm.cash
                + east.cash,
            331
        );
        let next = link
            .step(&mut town, 1.0 / 12.0, 1.0, &[FRAME; 2], true)
            .unwrap();
        assert_eq!(next.regional, RegionalEssentialAdvance::ObservedOnly);
        assert!(next.service.iter().all(|result| result.served.is_empty()));
        assert_eq!(link.food_budget(), (3, 0));
        assert_eq!(link.east_market(), east);
        assert_eq!(link.regional_economy().supply.market, central.supply.market);
    }

    #[test]
    fn unstocked_central_redirects_live_household_to_east_fifo() {
        let (mut town, mut link) = retail(true);
        assert_eq!(town.mobility.population.goal_x[1], 925.0);
        let report = link
            .step(&mut town, 1.0 / 12.0, 1.0, &[FRAME; 2], true)
            .unwrap();
        assert!(report.service[0].served.is_empty());
        assert!(report.service[1].served.is_empty());
        assert!(town.mobility.population.goal_x[1] >= 1800.0);
        // The native chooser picks a real point inside the building, not
        // its geometric center. Follow that scheduled trip through checkout.
        let mut served = Vec::new();
        for _ in 0..12 {
            let next = link.step(&mut town, 0.5, 2.0, &[FRAME; 2], true).unwrap();
            assert!(next.service[0].served.is_empty());
            served.extend_from_slice(&next.service[1].served);
        }
        assert_eq!(served, [1]);
        assert_eq!(link.east_market().stock, 3);
        assert_eq!(link.regional_economy().supply.market.stock, 0);
        assert_eq!(link.food_budget(), (3, 0));
    }

    #[test]
    fn late_invalid_east_queue_rolls_back_both_accounts_and_shared_state() {
        let (mut town, mut link) = retail(false);
        link.east_queue
            .restore_waiting(2, 86_400.0, &[(1, 86_400.0)])
            .unwrap();
        let before = link.regional_economy();
        let east = link.east_market();
        let outcome = link.step(&mut town, 1.0 / 12.0, 1.0, &[FRAME; 2], true);
        assert_eq!(
            outcome,
            Err(RegionalHouseholdError::Schedule(
                ScheduleError::FoodVisitInput
            ))
        );
        assert_eq!(link.regional_economy(), before);
        assert_eq!(link.east_market(), east);
        assert_eq!(link.food_budget(), (0, 0));
        assert_eq!(town.mobility.population().wallet(), [0, 0]);
        assert_eq!((town.time(), town.tick()), (86_399.0, 0));
        assert!(link.central.queue.waiting().is_empty());
        assert_eq!(link.east_queue.waiting().get(&1), Some(&86_400.0));
    }
}
