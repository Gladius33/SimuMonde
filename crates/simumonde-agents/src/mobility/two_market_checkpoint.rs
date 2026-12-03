//! Typed checkpoint for the two ordered outlets of one scheduled market tick.

use super::{HouseholdMarketCheckpoint, HouseholdMarketCheckpointError, stage_market_queue};
use crate::food_queue::{FoodAid, FoodMarket, FoodQueue};
use crate::mobility::{HouseholdFoodService, HouseholdMarketOutlet, MobilityWorld};

#[path = "two_market_file.rs"]
pub(in crate::mobility) mod file;

pub const HOUSEHOLD_TWO_MARKET_CHECKPOINT_VERSION: u16 = 1;

#[derive(Debug, Clone)]
pub struct HouseholdTwoMarketCheckpoint {
    pub version: u16,
    /// Also contains the shared clock, population, bonds and aid account.
    pub primary: HouseholdMarketCheckpoint,
    pub alternate_building: usize,
    pub alternate_waiting: Vec<(usize, f64)>,
    pub alternate_market: FoodMarket,
}

impl MobilityWorld {
    /// Capture after one successful two-outlet tick. The outlet order and
    /// configured layout must remain unchanged on restore. External journals
    /// and future decision inputs do not belong to this typed checkpoint.
    pub fn household_two_market_checkpoint(
        &self,
        outlets: &[HouseholdMarketOutlet<'_>; 2],
        aid: &FoodAid,
    ) -> Result<HouseholdTwoMarketCheckpoint, HouseholdMarketCheckpointError> {
        let [primary, alternate] = outlets;
        validate_bindings(self, primary.building, alternate.building)?;
        let saved = HouseholdTwoMarketCheckpoint {
            version: HOUSEHOLD_TWO_MARKET_CHECKPOINT_VERSION,
            primary: self.capture_market(primary.building, primary.queue, primary.market, aid)?,
            alternate_building: alternate.building,
            alternate_waiting: alternate
                .queue
                .waiting()
                .iter()
                .map(|(&slot, &at)| (slot, at))
                .collect(),
            alternate_market: *alternate.market,
        };
        saved.stage_alternate(alternate.building)?;
        Ok(saved)
    }

    /// Validate both queues and ordered receiving bindings before any change.
    /// The common visit restore also checks the exact receiving building layout
    /// and stable resident IDs; its atomic publication is the last fallible step.
    pub fn restore_household_two_market_checkpoint(
        &mut self,
        outlets: [HouseholdMarketOutlet<'_>; 2],
        aid: &mut FoodAid,
        saved: &HouseholdTwoMarketCheckpoint,
    ) -> Result<(), HouseholdMarketCheckpointError> {
        if saved.version != HOUSEHOLD_TWO_MARKET_CHECKPOINT_VERSION {
            return Err(HouseholdMarketCheckpointError::Version);
        }
        let [primary, alternate] = outlets;
        validate_bindings(self, primary.building, alternate.building)?;
        let primary_queue = saved.primary.stage(self, primary.building)?;
        let alternate_queue = saved.stage_alternate(alternate.building)?;
        self.apply_market(
            HouseholdFoodService {
                building: primary.building,
                queue: primary.queue,
                market: primary.market,
                aid,
            },
            &saved.primary,
            primary_queue,
        )?;
        *alternate.queue = alternate_queue;
        *alternate.market = saved.alternate_market;
        Ok(())
    }
}

impl HouseholdTwoMarketCheckpoint {
    fn stage_alternate(
        &self,
        building: usize,
    ) -> Result<FoodQueue, HouseholdMarketCheckpointError> {
        use HouseholdMarketCheckpointError::{Building, Waiting};
        if building != self.alternate_building {
            return Err(Building);
        }
        let queue = stage_market_queue(
            self.alternate_market,
            self.primary.aid,
            self.primary.residents.len(),
            self.primary.visits.captured_time,
            &self.alternate_waiting,
        )?;
        // A live dual-outlet step assigns each goal to only one outlet.
        if self
            .primary
            .waiting
            .iter()
            .any(|(slot, _)| queue.waiting().contains_key(slot))
        {
            return Err(Waiting);
        }
        Ok(queue)
    }
}

fn validate_bindings(
    world: &MobilityWorld,
    primary: usize,
    alternate: usize,
) -> Result<(), HouseholdMarketCheckpointError> {
    if primary == alternate
        || [primary, alternate]
            .into_iter()
            .any(|building| world.mobility.occupancy.building_load(building).is_none())
    {
        return Err(HouseholdMarketCheckpointError::Building);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::LegacyPopulation;
    use crate::decision::Activity;
    use crate::decision_transaction::{DecisionPlaces, Place};
    use crate::food_queue::FoodReport;
    use crate::mobility::{DecisionFrame, Mobility, MobilityTick, ScheduleError};
    use crate::occupancy::Rectangle;
    use crate::road::RoadNetwork;

    const CENTRAL: Rectangle = Rectangle {
        x: 830.0,
        y: 850.0,
        width: 190.0,
        height: 120.0,
    };
    const EAST: Rectangle = Rectangle {
        x: 1800.0,
        y: 780.0,
        width: 190.0,
        height: 120.0,
    };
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

        fn outlets(&mut self) -> ([HouseholdMarketOutlet<'_>; 2], &mut FoodAid) {
            (
                [
                    HouseholdMarketOutlet {
                        building: 0,
                        market: &mut self.a,
                        queue: &mut self.qa,
                    },
                    HouseholdMarketOutlet {
                        building: 1,
                        market: &mut self.b,
                        queue: &mut self.qb,
                    },
                ],
                &mut self.aid,
            )
        }

        fn step(
            &mut self,
            world: &mut MobilityWorld,
            dt: f64,
        ) -> Result<(MobilityTick, [FoodReport; 2]), ScheduleError> {
            let (outlets, aid) = self.outlets();
            world.step_with_household_markets(dt, 1.0, &[FRAME; 4], outlets, aid)
        }

        fn restore(
            &mut self,
            world: &mut MobilityWorld,
            saved: &HouseholdTwoMarketCheckpoint,
        ) -> Result<(), HouseholdMarketCheckpointError> {
            let (outlets, aid) = self.outlets();
            world.restore_household_two_market_checkpoint(outlets, aid, saved)
        }
    }

    struct TempDir(std::path::PathBuf);

    impl TempDir {
        fn new() -> Self {
            let time = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let path = std::env::temp_dir().join(format!(
                "simumonde-two-market-{}-{time}",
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
    fn reopened_owner_finishes_both_real_market_approaches_once() {
        let buildings = [(CENTRAL, 20), (EAST, 20)];
        let mut p = LegacyPopulation::new(4, 1).unwrap();
        p.x.copy_from_slice(&[829.95, 100.0, 1799.95, 200.0]);
        p.y.copy_from_slice(&[910.0, 100.0, 840.0, 100.0]);
        p.goal_x.copy_from_slice(&[846.0, 100.0, 1816.0, 200.0]);
        p.goal_y.copy_from_slice(&[910.0, 100.0, 840.0, 100.0]);
        p.route_count.fill(0);
        p.route_cursor.fill(0);
        p.activity.copy_from_slice(&[
            Activity::Food as u8,
            Activity::Rest as u8,
            Activity::Food as u8,
            Activity::Rest as u8,
        ]);
        p.hunger.copy_from_slice(&[52, 0, 52, 0]);
        p.wallet.copy_from_slice(&[0, 5, 0, 5]);
        p.next_decision.fill(29_800.0);
        let m = Mobility::new(p, RoadNetwork::default(), &buildings).unwrap();
        let mut live = MobilityWorld::from_initial_mobility(m);
        live.set_observer([1320.0, 875.0]).unwrap();
        let mut control = Accounts::new();
        // Alternate resident enters on medium-LOD phase 2, primary on phase 0;
        // the accumulated clock is still below the first service credit.
        for dt in [0.0, 0.005, 0.0, 0.0, 0.005] {
            let (_, reports) = control.step(&mut live, dt).unwrap();
            assert!(reports.iter().all(|report| report.served.is_empty()));
        }
        let (outlets, aid) = control.outlets();
        let temp = TempDir::new();
        let path = temp.0.join("markets.bin");
        live.save_household_two_market_file(&path, &outlets, aid)
            .unwrap();
        let saved = live.household_two_market_checkpoint(&outlets, aid).unwrap();
        assert_eq!(saved.primary.waiting, [(0, 28_800.0 + 0.06 + 0.06)]);
        assert_eq!(saved.alternate_waiting, [(2, 28_800.0 + 0.06)]);
        assert_eq!(
            saved
                .primary
                .residents
                .iter()
                .map(|row| row.wallet)
                .collect::<Vec<_>>(),
            [0, 5, 0, 5]
        );

        let mut recovered = MobilityWorld::new(4, 99, RoadNetwork::default(), &buildings).unwrap();
        let mut accounts = Accounts::new();
        let original = (accounts.a, accounts.b, accounts.aid);
        let wallet_before = recovered.mobility.population().wallet().to_vec();
        let mut invalid = saved.clone();
        invalid.alternate_waiting[0].0 = 0;
        assert_eq!(
            accounts.restore(&mut recovered, &invalid),
            Err(HouseholdMarketCheckpointError::Waiting)
        );
        assert_eq!(recovered.tick(), 0);
        assert_eq!(recovered.mobility.population().wallet(), wallet_before);
        assert_eq!((accounts.a, accounts.b, accounts.aid), original);
        assert!(accounts.qa.waiting().is_empty() && accounts.qb.waiting().is_empty());

        let mut mismatched =
            MobilityWorld::new(4, 99, RoadNetwork::default(), &[(CENTRAL, 20), (EAST, 21)])
                .unwrap();
        assert!(matches!(
            accounts.restore(&mut mismatched, &saved),
            Err(HouseholdMarketCheckpointError::Visit(_))
        ));
        assert_eq!(mismatched.tick(), 0);
        assert_eq!((accounts.a, accounts.b, accounts.aid), original);

        use crate::mobility::HouseholdMarketFileError;
        use simumonde_core::{command_checkpoint, command_receipts::CommandReceipts};
        let raw = command_checkpoint::load(&path).unwrap().state;
        let malformed = temp.0.join("malformed.bin");
        for expected in [
            HouseholdMarketCheckpointError::Version,
            HouseholdMarketCheckpointError::Accounts,
            HouseholdMarketCheckpointError::Waiting,
        ] {
            let mut changed = raw.clone();
            let len = changed.len();
            match expected {
                HouseholdMarketCheckpointError::Version => {
                    changed[8..10].copy_from_slice(&u16::MAX.to_le_bytes())
                }
                HouseholdMarketCheckpointError::Accounts => {
                    changed[len - 8..].copy_from_slice(&u64::MAX.to_le_bytes())
                }
                HouseholdMarketCheckpointError::Waiting => {
                    // Timestamp in the sole alternate wait row, before its market account.
                    let end = len - super::super::file::MARKET;
                    changed[end - 8..end].copy_from_slice(&(live.time() + 1.0).to_le_bytes());
                }
                _ => unreachable!(),
            }
            command_checkpoint::save(&malformed, &changed, &CommandReceipts::default()).unwrap();
            let (outlets, aid) = accounts.outlets();
            assert!(
                matches!(recovered.recover_household_two_market_file(&malformed, outlets, aid),
                Err(HouseholdMarketFileError::Checkpoint(found)) if found == expected)
            );
            assert_eq!(recovered.tick(), 0);
            assert_eq!(recovered.mobility.population().wallet(), wallet_before);
            assert_eq!((accounts.a, accounts.b, accounts.aid), original);
            assert!(accounts.qa.waiting().is_empty() && accounts.qb.waiting().is_empty());
        }
        let mut changed = raw.clone();
        changed[18..22].copy_from_slice(&u32::MAX.to_le_bytes()); // alternate wait count
        command_checkpoint::save(&malformed, &changed, &CommandReceipts::default()).unwrap();
        let (outlets, aid) = accounts.outlets();
        assert!(matches!(
            recovered.recover_household_two_market_file(&malformed, outlets, aid),
            Err(HouseholdMarketFileError::Format)
        ));
        let (outlets, aid) = accounts.outlets();
        recovered
            .recover_household_two_market_file(&path, outlets, aid)
            .unwrap();
        assert_eq!(accounts.qa.waiting(), control.qa.waiting());
        assert_eq!(accounts.qb.waiting(), control.qb.waiting());
        for (index, dt) in [0.005, 0.1].into_iter().enumerate() {
            let actual = accounts.step(&mut recovered, dt).unwrap();
            assert_eq!(actual, control.step(&mut live, dt).unwrap());
            if index == 0 {
                assert_eq!(actual.1.map(|report| report.served), [vec![0], vec![2]]);
            } else {
                assert!(actual.1.iter().all(|report| report.served.is_empty()));
            }
            assert_eq!(
                (accounts.a, accounts.b, accounts.aid),
                (control.a, control.b, control.aid)
            );
            let p = recovered.mobility.population();
            assert_eq!(p.x(), live.mobility.population().x());
            assert_eq!(p.wallet(), [0, 2, 0, 2]);
            assert_eq!(p.household_trust(), [62, 62]);
            assert_eq!(accounts.aid.household_transfers, 6);
            assert_eq!((accounts.a.sales, accounts.b.sales), (1, 1));
        }
    }
}
