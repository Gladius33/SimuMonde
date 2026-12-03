//! Indexed external payroll and purchases share one scheduled wallet column.

use super::{DecisionFrame, HouseholdMarketOutlet, MobilityTick, MobilityWorld, ScheduleError};
use crate::food_queue::{FoodAid, FoodReport};
use crate::wage::{
    Firm,
    claim_index::{ClaimIndex, PayrollSettlement},
};
use crate::work::WorkError;

#[path = "town_payroll_file.rs"]
mod file;
pub use file::HouseholdTownPayrollFileError;

#[path = "town_paid_work.rs"]
mod paid_work;
pub use paid_work::{HouseholdTownPaidWorkError, HouseholdTownPaidWorkTick};

/// The debt owner and two outlet owners for a household town tick. Outlet
/// employer accounts are not accepted as external debtors: their cash already
/// belongs to the corresponding FoodMarket, and this slice does not unify it.
pub struct HouseholdTownFunding<'a> {
    pub claims: &'a mut ClaimIndex,
    pub debtors: &'a mut [PayrollSettlement],
    pub outlets: [HouseholdMarketOutlet<'a>; 2],
    pub aid: &'a mut FoodAid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HouseholdTownPayrollError {
    OutletDebtor,
    Payroll(WorkError),
    Schedule(ScheduleError),
}

#[derive(Debug, PartialEq)]
pub struct HouseholdTownPayrollTick {
    pub schedule: MobilityTick,
    /// Transfers in the supplied debtor order.
    pub wages: Vec<u64>,
    pub markets: [FoodReport; 2],
}

impl MobilityWorld {
    /// Settle pre-existing indexed claims in supplied order, then run one
    /// workplace/market decision, travel and FIFO service tick using the same
    /// live resident wallets. Paused clocks do not settle payroll.
    ///
    /// Payroll is staged until the town step succeeds. Any town error is returned
    /// before movement/publication by the scheduled API and restores the wallet
    /// column from its live pre-call values; no older imported wallet is used.
    /// No new accrual, payroll persistence, outlet cash unification or journal.
    pub fn step_household_town_with_payroll(
        &mut self,
        real_seconds: f64,
        speed: f64,
        frames: &[DecisionFrame],
        workplaces: &[Option<usize>],
        funding: HouseholdTownFunding<'_>,
    ) -> Result<HouseholdTownPayrollTick, HouseholdTownPayrollError> {
        use HouseholdTownPayrollError::{OutletDebtor, Payroll, Schedule};
        let HouseholdTownFunding {
            claims,
            debtors,
            outlets,
            aid,
        } = funding;
        if debtors
            .iter()
            .any(|d| matches!(d.firm, Firm::Market | Firm::EastMarket))
        {
            return Err(OutletDebtor);
        }
        if debtors.len() > 2 {
            return Err(Payroll(WorkError));
        }
        if self.paused {
            let (schedule, markets) = self
                .step_household_town(real_seconds, speed, frames, workplaces, outlets, aid)
                .map_err(Schedule)?;
            return Ok(HouseholdTownPayrollTick {
                schedule,
                wages: vec![0; debtors.len()],
                markets,
            });
        }

        let mut staged_claims = claims.clone();
        let mut staged_debtors = debtors.to_vec();
        let wallet_before = self.mobility.population.wallet.clone();
        let wages = staged_claims
            .settle_batch(&mut staged_debtors, &mut self.mobility.population.wallet)
            .map_err(Payroll)?;
        match self.step_household_town(real_seconds, speed, frames, workplaces, outlets, aid) {
            Ok((schedule, markets)) => {
                *claims = staged_claims;
                debtors.copy_from_slice(&staged_debtors);
                Ok(HouseholdTownPayrollTick {
                    schedule,
                    wages,
                    markets,
                })
            }
            Err(error) => {
                self.mobility.population.wallet = wallet_before;
                Err(Schedule(error))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::LegacyPopulation;
    use crate::decision::Activity;
    use crate::decision_transaction::{DecisionPlaces, Place};
    use crate::food_queue::{FoodMarket, FoodQueue};
    use crate::mobility::Mobility;
    use crate::occupancy::Rectangle;
    use crate::road::RoadNetwork;
    use crate::wage::ArrearsAccount;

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
        claims: ClaimIndex,
        debtors: [PayrollSettlement; 2],
        central: FoodMarket,
        east: FoodMarket,
        q0: FoodQueue,
        q1: FoodQueue,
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
            let debtor = |firm, cash| PayrollSettlement {
                firm,
                account: ArrearsAccount {
                    cash,
                    wages_paid: 0,
                    ledger_seq: 0,
                    cursor: 0,
                },
                liquidating: false,
            };
            let mut claims = ClaimIndex::new(2).unwrap();
            claims.set(Firm::Farm, 1, 2).unwrap();
            claims.set(Firm::Clinic, 1, 1).unwrap();
            Self {
                claims,
                debtors: [debtor(Firm::Farm, 2), debtor(Firm::Clinic, 1)],
                central: market,
                east: market,
                q0: FoodQueue::default(),
                q1: FoodQueue::default(),
                aid: FoodAid {
                    treasury: 0,
                    spent: 0,
                    household_transfers: 0,
                },
            }
        }

        fn funding(&mut self) -> HouseholdTownFunding<'_> {
            HouseholdTownFunding {
                claims: &mut self.claims,
                debtors: &mut self.debtors,
                aid: &mut self.aid,
                outlets: [
                    HouseholdMarketOutlet {
                        building: 0,
                        market: &mut self.central,
                        queue: &mut self.q0,
                    },
                    HouseholdMarketOutlet {
                        building: 1,
                        market: &mut self.east,
                        queue: &mut self.q1,
                    },
                ],
            }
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
                "simumonde-town-payroll-{}-{time}",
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
    fn late_invalid_queue_rolls_back_payroll_then_real_partner_wage_funds_market_trip() {
        let buildings = [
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
        p.x.copy_from_slice(&[1790.0, 100.0]);
        p.y.copy_from_slice(&[840.0, 100.0]);
        p.goal_x.copy_from_slice(&[1790.0, 100.0]);
        p.goal_y.copy_from_slice(&[840.0, 100.0]);
        p.route_count.fill(0);
        p.route_cursor.fill(0);
        p.activity.fill(Activity::Rest as u8);
        p.jobs.copy_from_slice(&[1, 3]);
        p.employer.copy_from_slice(&[1, 5]);
        p.health.fill(100);
        p.energy.fill(60);
        p.social.fill(20);
        p.hunger.copy_from_slice(&[86, 0]);
        p.wallet.fill(0);
        p.next_decision.fill(29_800.0);
        let mut world = MobilityWorld::from_initial_mobility(
            Mobility::new(p, RoadNetwork::default(), &buildings).unwrap(),
        );
        world.set_observer([1790.0, 840.0]).unwrap();
        let mut a = Accounts::new();
        let before = (a.debtors, a.central, a.east, a.aid);
        let frames = [FRAME; 2];
        let mut workplaces = [None, Some(1)];

        a.q1.restore_waiting(2, 28_801.0, &[(0, 28_801.0)]).unwrap();
        assert_eq!(
            world.step_household_town_with_payroll(0.2, 1.0, &frames, &workplaces, a.funding()),
            Err(HouseholdTownPayrollError::Schedule(
                ScheduleError::FoodVisitInput
            ))
        );
        assert_eq!(world.mobility.population().wallet(), [0, 0]);
        assert_eq!(world.mobility.population().x()[0], 1790.0);
        assert_eq!((world.tick(), world.time()), (0, 28_800.0));
        assert_eq!((a.debtors, a.central, a.east, a.aid), before);
        assert_eq!(a.claims.claim(Firm::Farm, 1), Some(2));
        assert_eq!(a.claims.claim(Firm::Clinic, 1), Some(1));
        assert_eq!(a.q1.waiting().get(&0), Some(&28_801.0));
        a.q1.cancel(0);

        let funds = a.funding();
        world
            .step_household_town(0.0, 1.0, &frames, &workplaces, funds.outlets, funds.aid)
            .unwrap();
        assert_eq!(
            world.mobility.population().activity()[0],
            Activity::Rest as u8
        );
        world.set_paused(true);
        assert_eq!(
            world
                .step_household_town_with_payroll(0.2, 1.0, &frames, &workplaces, a.funding())
                .unwrap()
                .wages,
            [0, 0]
        );
        assert_eq!(a.debtors, before.0);
        world.set_paused(false);

        use simumonde_core::{command_checkpoint, command_receipts::CommandReceipts};
        let temp = TempDir::new();
        let path = temp.0.join("town-payroll.bin");
        let bad = temp.0.join("bad.bin");
        world
            .save_household_town_payroll_file(&path, &workplaces, &a.funding())
            .unwrap();
        let mut raw = command_checkpoint::load(&path).unwrap().state;
        let nested_len = u32::from_le_bytes(raw[8..12].try_into().unwrap()) as usize;
        assert_eq!(raw.len() - 17 - nested_len, 2 * 30 + 2 * 13);
        let mut resumed = MobilityWorld::new(2, 327, RoadNetwork::default(), &buildings).unwrap();
        let mut resumed_accounts = Accounts::new();
        resumed_accounts.claims.clear();
        resumed_accounts.debtors.swap(0, 1);
        let initial_wallet = resumed.mobility.population().wallet().to_vec();
        let initial_debtors = resumed_accounts.debtors;
        let len = raw.len();
        // Keep the framing and CRC valid, corrupt only the late debt amount.
        raw[len - 8..].copy_from_slice(&0_u64.to_le_bytes());
        command_checkpoint::save(&bad, &raw, &CommandReceipts::default()).unwrap();
        assert!(matches!(
            resumed.recover_household_town_payroll_file(&bad, resumed_accounts.funding()),
            Err(HouseholdTownPayrollFileError::Payroll)
        ));
        assert_eq!(resumed.tick(), 0);
        assert_eq!(resumed.mobility.population().wallet(), initial_wallet);
        assert_eq!(resumed_accounts.debtors, initial_debtors);
        assert!(resumed_accounts.claims.snapshot().next().is_none());
        assert_eq!(
            (
                resumed_accounts.central,
                resumed_accounts.east,
                resumed_accounts.aid
            ),
            (before.1, before.2, before.3)
        );

        use crate::mobility::{HouseholdEmploymentRow, HouseholdJobRelease, HouseholdTownError};
        let raw_v2 = command_checkpoint::load(&path).unwrap().state;
        let nested_end = 17 + nested_len;
        let original_employers = resumed.mobility.population().employer().to_vec();
        for corruption in 0..3 {
            let mut changed = raw_v2.clone();
            match corruption {
                0 => changed[nested_end - 13..nested_end - 9].copy_from_slice(&1_u32.to_le_bytes()),
                1 => changed[nested_end - 9] = 4,
                _ => {
                    changed[nested_end - 22..nested_end - 18].copy_from_slice(&0_u32.to_le_bytes())
                }
            }
            command_checkpoint::save(&bad, &changed, &CommandReceipts::default()).unwrap();
            assert!(matches!(
                resumed.recover_household_town_payroll_file(&bad, resumed_accounts.funding()),
                Err(HouseholdTownPayrollFileError::Town(
                    HouseholdTownError::Employment(1)
                ))
            ));
            assert_eq!(resumed.tick(), 0);
            assert_eq!(resumed.mobility.population().employer(), original_employers);
            assert_eq!(resumed_accounts.debtors, initial_debtors);
            assert!(resumed_accounts.claims.snapshot().next().is_none());
        }

        // Recreate V1: identical market and workplace payload, old version,
        // and no trailing identity records.
        let mut v1 = raw_v2.clone();
        v1.drain(nested_end - 18..nested_end);
        v1[8..12].copy_from_slice(&((nested_len - 18) as u32).to_le_bytes());
        v1[17..25].copy_from_slice(b"SMTOWN01");
        v1[25..27].copy_from_slice(&1_u16.to_le_bytes());
        let legacy = temp.0.join("legacy.bin");
        command_checkpoint::save(&legacy, &v1, &CommandReceipts::default()).unwrap();
        assert!(matches!(
            resumed.recover_household_town_payroll_file(&legacy, resumed_accounts.funding()),
            Err(HouseholdTownPayrollFileError::Town(
                HouseholdTownError::MissingEmployment
            ))
        ));
        assert_eq!(resumed.tick(), 0);
        assert!(resumed_accounts.claims.snapshot().next().is_none());
        let mut migrated = MobilityWorld::new(2, 332, RoadNetwork::default(), &buildings).unwrap();
        let mut migrated_accounts = Accounts::new();
        let migrated_workplaces = migrated
            .recover_legacy_household_town_payroll_file(
                &legacy,
                migrated_accounts.funding(),
                &[
                    HouseholdEmploymentRow { id: 1, employer: 1 },
                    HouseholdEmploymentRow { id: 2, employer: 5 },
                ],
            )
            .unwrap();
        assert_eq!(migrated_workplaces, workplaces);
        assert_eq!(migrated.mobility.population().employer(), [1, 5]);

        let mut bindings = resumed
            .recover_household_town_payroll_file(&path, resumed_accounts.funding())
            .unwrap();
        assert_eq!(bindings, workplaces);
        assert_eq!(resumed.mobility.population().employer(), [1, 5]);
        assert_eq!(resumed_accounts.debtors, a.debtors);
        assert_eq!(resumed_accounts.claims.claim(Firm::Farm, 1), Some(2));
        assert_eq!(resumed_accounts.claims.claim(Firm::Clinic, 1), Some(1));
        assert_eq!(resumed.mobility.population().wallet(), [0, 0]);

        for step in 1..=11 {
            let result = world
                .step_household_town_with_payroll(0.2, 1.0, &frames, &workplaces, a.funding())
                .unwrap();
            let resumed_result = resumed
                .step_household_town_with_payroll(
                    0.2,
                    1.0,
                    &frames,
                    &bindings,
                    resumed_accounts.funding(),
                )
                .unwrap();
            assert_eq!(resumed_result, result);
            let migrated_result = migrated
                .step_household_town_with_payroll(
                    0.2,
                    1.0,
                    &frames,
                    &migrated_workplaces,
                    migrated_accounts.funding(),
                )
                .unwrap();
            assert_eq!(migrated_result, result);

            assert_eq!(resumed_accounts.debtors, a.debtors);
            assert_eq!(
                (
                    resumed_accounts.central,
                    resumed_accounts.east,
                    resumed_accounts.aid
                ),
                (a.central, a.east, a.aid)
            );
            assert_eq!(
                resumed.mobility.population().wallet(),
                world.mobility.population().wallet()
            );
            assert_eq!(
                resumed.mobility.population().x(),
                world.mobility.population().x()
            );
            let p = world.mobility.population();
            if step == 1 {
                assert_eq!(result.wages, [2, 1]);
                assert_eq!(p.activity()[0], Activity::Food as u8);
                assert!(p.x()[0] > 1790.0 && p.goal_x()[0] > 1800.0);
                assert_eq!(p.wallet(), [0, 3]);
            } else {
                assert_eq!(result.wages, [0, 0]);
            }
            assert!(result.markets[0].served.is_empty());
            if step == 10 {
                assert_eq!(result.markets[1].served, [0]);
                assert_eq!(p.wallet(), [0, 0]);
                assert_eq!(p.household_bond(1), Some(62));
            } else {
                assert!(result.markets[1].served.is_empty());
            }
        }
        assert_eq!(a.debtors.map(|debtor| debtor.account.cash), [0, 0]);
        assert_eq!(a.debtors.map(|debtor| debtor.account.wages_paid), [2, 1]);
        assert_eq!(a.claims.claim(Firm::Farm, 1), None);
        assert_eq!(a.claims.claim(Firm::Clinic, 1), None);
        assert_eq!(a.central, before.1);
        assert_eq!(
            (
                a.east.stock,
                a.east.cash,
                a.east.sales,
                a.aid.household_transfers
            ),
            (0, 3, 1, 3)
        );
        assert_eq!(
            world.release_household_job(1, &mut workplaces),
            Ok(HouseholdJobRelease::Released)
        );
        assert_eq!(
            resumed.release_household_job(1, &mut bindings),
            Ok(HouseholdJobRelease::Released)
        );
        assert_eq!(
            world.mobility.population().employer(),
            resumed.mobility.population().employer()
        );
        assert_eq!(world.mobility.population().employer(), [1, 0]);
        assert_eq!(workplaces.as_slice(), bindings);
    }
}
