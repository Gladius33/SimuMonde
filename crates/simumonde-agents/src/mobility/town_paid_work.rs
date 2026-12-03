//! Post real scheduled-work periods to the original non-outlet debtor.

use super::super::{HouseholdWorkMode, HouseholdWorkPeriod};
use super::{
    ClaimIndex, DecisionFrame, Firm, HouseholdTownFunding, HouseholdTownPayrollError,
    HouseholdTownPayrollTick, MobilityWorld, ScheduleError,
};
use crate::decision::Activity;

const MAX_CLAIM: u64 = 9_007_199_254_740_991;
const PAY_PER_PERIOD: u64 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HouseholdTownPaidWorkError {
    Payroll(HouseholdTownPayrollError),
    Schedule(ScheduleError),
    MissingDebtor { slot: usize },
    ClaimOverflow { slot: usize },
}

#[derive(Debug, PartialEq)]
pub struct HouseholdTownPaidWorkTick {
    pub payroll: HouseholdTownPayrollTick,
    /// Informational only: these periods are already posted to the claims
    /// owner, so consumers must not settle or post the report a second time.
    pub posted_work: Vec<HouseholdWorkPeriod>,
}

impl MobilityWorld {
    /// Settle pre-existing arrears, resolve one scheduled town tick, then
    /// record actual completed work as the original external firm's debt.
    /// Fresh claims become payable on subsequent ticks. Market employees
    /// move and shop as usual but this path does not consume their work credit.
    ///
    /// Payroll is staged against the current wallet. Before scheduled movement,
    /// bound the possible new claim using the maximum elapsed work this tick.
    /// This makes publication after a successful scheduled step infallible
    /// without replacing the live navigation owner or losing its metrics.
    pub fn step_household_town_with_paid_work(
        &mut self,
        real_seconds: f64,
        speed: f64,
        frames: &[DecisionFrame],
        workplaces: &[Option<usize>],
        funding: HouseholdTownFunding<'_>,
    ) -> Result<HouseholdTownPaidWorkTick, HouseholdTownPaidWorkError> {
        use HouseholdTownPaidWorkError::{ClaimOverflow, MissingDebtor, Payroll, Schedule};
        if self.paused {
            let payroll = self
                .step_household_town_with_payroll(real_seconds, speed, frames, workplaces, funding)
                .map_err(Payroll)?;
            return Ok(HouseholdTownPaidWorkTick {
                payroll,
                posted_work: vec![],
            });
        }
        let HouseholdTownFunding {
            claims,
            debtors,
            outlets,
            aid,
        } = funding;
        if debtors.len() > 2
            || debtors
                .iter()
                .any(|d| !matches!(d.firm, Firm::Farm | Firm::Clinic))
        {
            return Err(Payroll(HouseholdTownPayrollError::OutletDebtor));
        }
        if !real_seconds.is_finite() {
            return Err(Schedule(ScheduleError::Time));
        }
        if !(0.25..=8.0).contains(&speed) {
            return Err(Schedule(ScheduleError::Speed));
        }
        let open = self.workplace_places(workplaces).map_err(Schedule)?;
        let p = self.mobility.population();
        let now = self.time + real_seconds.clamp(0.0, 0.5) * speed * 12.0;
        let mut index: ClaimIndex = claims.clone();
        let mut staged_debtors = debtors.to_vec();
        let mut staged_wallets = p.wallet().to_vec();
        let wages = index
            .settle_batch(&mut staged_debtors, &mut staged_wallets)
            .map_err(|error| Payroll(HouseholdTownPayrollError::Payroll(error)))?;

        for (slot, (place, &employer)) in open.iter().zip(p.employer()).enumerate() {
            let Some(firm) = external_firm(employer) else {
                continue;
            };
            if place.is_none() || p.jobs[slot] == 0 {
                continue;
            }
            if !staged_debtors
                .iter()
                .any(|debtor| debtor.firm == firm && !debtor.liquidating)
            {
                return Err(MissingDebtor { slot });
            }
            let residual = p.work_seconds[slot];
            if !(0.0..1200.0).contains(&residual) {
                return Err(Schedule(ScheduleError::WorkplaceInput));
            }
            if p.activity[slot] != Activity::Work as u8 {
                continue;
            }
            // Same f32 rounding as accrue_work; actual direct or settled
            // credited time cannot exceed this slot's elapsed interval.
            let elapsed = (now - p.last_update[slot]).clamp(0.0, 86_400.0);
            let upper = (f64::from(residual) + elapsed) as f32;
            let ceiling = (f64::from(upper) / 1200.0).floor() as u64 * PAY_PER_PERIOD;
            if index.claim(firm, slot).unwrap_or(0) > MAX_CLAIM - ceiling {
                return Err(ClaimOverflow { slot });
            }
        }

        let old_wallet = std::mem::replace(&mut self.mobility.population.wallet, staged_wallets);
        let work = match self.step_household_town_work_mode(
            real_seconds,
            speed,
            frames,
            workplaces,
            (outlets, aid),
            HouseholdWorkMode::ExternalPayroll,
        ) {
            Ok(work) => work,
            Err(error) => {
                self.mobility.population.wallet = old_wallet;
                return Err(Schedule(error));
            }
        };
        for period in &work.completed_work {
            let firm = external_firm(period.employer).expect("filtered non-outlet employer");
            let due = index.claim(firm, period.slot).unwrap_or(0);
            index
                .set(
                    firm,
                    period.slot,
                    due + u64::from(period.periods) * PAY_PER_PERIOD,
                )
                .expect("preflight bounded each slot's maximum possible posting");
        }
        *claims = index;
        debtors.copy_from_slice(&staged_debtors);
        Ok(HouseholdTownPaidWorkTick {
            payroll: HouseholdTownPayrollTick {
                schedule: work.schedule,
                wages,
                markets: work.markets,
            },
            posted_work: work.completed_work,
        })
    }
}

fn external_firm(employer: u8) -> Option<Firm> {
    match employer {
        1 | 4 => Some(Firm::Farm),
        2 => Some(Firm::Clinic),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::LegacyPopulation;
    use crate::decision_transaction::{DecisionPlaces, Place};
    use crate::food_queue::{FoodAid, FoodMarket, FoodQueue};
    use crate::mobility::{
        HouseholdJobAssignment, HouseholdJobAssignmentEffect, HouseholdMarketOutlet, Mobility,
    };
    use crate::occupancy::Rectangle;
    use crate::road::RoadNetwork;
    use crate::wage::{ArrearsAccount, claim_index::PayrollSettlement};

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
            let debtor = |firm| PayrollSettlement {
                firm,
                account: ArrearsAccount {
                    cash: 0,
                    wages_paid: 0,
                    ledger_seq: 0,
                    cursor: 0,
                },
                liquidating: false,
            };
            Self {
                claims: ClaimIndex::new(2).unwrap(),
                debtors: [debtor(Firm::Farm), debtor(Firm::Clinic)],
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

        fn funding(&mut self) -> HouseholdTownFunding<'_> {
            HouseholdTownFunding {
                claims: &mut self.claims,
                debtors: &mut self.debtors,
                aid: &mut self.aid,
                outlets: [
                    HouseholdMarketOutlet {
                        building: 1,
                        queue: &mut self.qa,
                        market: &mut self.a,
                    },
                    HouseholdMarketOutlet {
                        building: 2,
                        queue: &mut self.qb,
                        market: &mut self.b,
                    },
                ],
            }
        }

        fn step(
            &mut self,
            world: &mut MobilityWorld,
            workplaces: &[Option<usize>],
        ) -> Result<HouseholdTownPaidWorkTick, HouseholdTownPaidWorkError> {
            world.step_household_town_with_paid_work(
                0.5,
                1.0,
                &[FRAME; 2],
                workplaces,
                self.funding(),
            )
        }
    }

    struct TempDir(std::path::PathBuf);

    impl TempDir {
        fn new() -> Self {
            let time = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let dir = std::env::temp_dir().join(format!(
                "simumonde-town-paid-work-{}-{time}",
                std::process::id()
            ));
            std::fs::create_dir(&dir).unwrap();
            Self(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn actual_work_posts_once_then_reopens_and_settles_original_employer() {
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
        p.x.copy_from_slice(&[620.5, 500.0]);
        p.y.copy_from_slice(&[450.0, 420.0]);
        p.goal_x.copy_from_slice(&p.x);
        p.goal_y.copy_from_slice(&p.y);
        p.home_x[0] = 620.5;
        p.home_y[0] = 450.0;
        p.route_count.fill(0);
        p.route_cursor.fill(0);
        p.activity.fill(Activity::Rest as u8);
        p.jobs.fill(0);
        p.employer.fill(0);
        p.health.fill(100);
        p.energy.fill(60);
        p.social.fill(35);
        p.hunger.fill(0);
        p.wallet.fill(0);
        p.next_decision.fill(29_800.0);
        let mut town = MobilityWorld::from_initial_mobility(
            Mobility::new(p, RoadNetwork::default(), &buildings).unwrap(),
        );
        town.set_observer([620.5, 450.0]).unwrap();
        let mut workplaces = [None; 2];
        town.set_building_limit(0, 1).unwrap();
        assert_eq!(
            town.assign_household_job(
                0,
                HouseholdJobAssignment {
                    job: 1,
                    employer: 1,
                    building: 0
                },
                &mut workplaces,
                [1, 2]
            ),
            Ok(HouseholdJobAssignmentEffect::Assigned)
        );
        let mut accounts = Accounts::new();
        let mut broken = accounts.funding();
        broken.debtors = &mut broken.debtors[1..];
        assert_eq!(
            town.step_household_town_with_paid_work(0.5, 1.0, &[FRAME; 2], &workplaces, broken),
            Err(HouseholdTownPaidWorkError::MissingDebtor { slot: 0 })
        );
        assert_eq!(town.tick(), 0);

        for tick in 1..=224 {
            if tick == 4 {
                town.set_building_limit(0, 2).unwrap();
            }
            let step = accounts.step(&mut town, &workplaces).unwrap();
            assert!(step.posted_work.is_empty());
            assert_eq!(accounts.claims.claim(Firm::Farm, 0), None);
            if tick <= 3 {
                assert!(town.mobility.occupancy().has_waiting(0));
                assert_eq!(town.mobility.population().work_seconds()[0], 0.0);
            }
        }
        let p = town.mobility.population();
        let before = (
            town.tick(),
            town.time(),
            p.x().to_vec(),
            p.work_seconds().to_vec(),
        );
        accounts.claims.set(Firm::Farm, 0, MAX_CLAIM - 1).unwrap();
        // Another valid payer stages a real transfer before the later new-claim
        // overflow is detected; none of those staged updates may leak.
        accounts.debtors[1].account.cash = 1;
        accounts.claims.set(Firm::Clinic, 1, 1).unwrap();
        let balances = accounts.debtors;
        assert_eq!(
            accounts.step(&mut town, &workplaces),
            Err(HouseholdTownPaidWorkError::ClaimOverflow { slot: 0 })
        );
        let p = town.mobility.population();
        assert_eq!(
            (
                town.tick(),
                town.time(),
                p.x().to_vec(),
                p.work_seconds().to_vec()
            ),
            before
        );
        assert_eq!(p.wallet(), [0, 0]);
        assert_eq!(accounts.debtors, balances);
        assert_eq!(accounts.claims.claim(Firm::Farm, 0), Some(MAX_CLAIM - 1));
        assert_eq!(accounts.claims.claim(Firm::Clinic, 1), Some(1));
        assert_eq!((accounts.a.sales, accounts.b.sales), (0, 0));
        accounts.claims.set(Firm::Farm, 0, 0).unwrap();
        accounts.claims.set(Firm::Clinic, 1, 0).unwrap();
        accounts.debtors[1].account.cash = 0;

        let completion = accounts.step(&mut town, &workplaces).unwrap();
        assert_eq!(completion.payroll.schedule.tick, 225);
        assert_eq!(completion.payroll.wages, [0, 0]);
        assert_eq!(
            completion.posted_work,
            [HouseholdWorkPeriod {
                slot: 0,
                resident_id: 1,
                employer: 1,
                periods: 1
            }]
        );
        assert_eq!(accounts.claims.claim(Firm::Farm, 0), Some(3));
        assert_eq!(accounts.claims.claim(Firm::Clinic, 0), None);
        let original_credit = town.mobility.population().work_seconds()[0];

        let temp = TempDir::new();
        let path = temp.0.join("earned.bin");
        town.save_household_town_payroll_file(&path, &workplaces, &accounts.funding())
            .unwrap();
        let mut resumed = MobilityWorld::new(2, 342, RoadNetwork::default(), &buildings).unwrap();
        let mut restored = Accounts::new();
        let bindings = resumed
            .recover_household_town_payroll_file(&path, restored.funding())
            .unwrap();
        assert_eq!(bindings, workplaces);
        assert_eq!(restored.claims.claim(Firm::Farm, 0), Some(3));
        assert_eq!(
            resumed.mobility.population().work_seconds()[0],
            original_credit
        );

        for cash in [0, 3, 0] {
            accounts.debtors[0].account.cash = cash;
            restored.debtors[0].account.cash = cash;
            let tick = accounts.step(&mut town, &workplaces).unwrap();
            let resumed_tick = restored.step(&mut resumed, &bindings).unwrap();
            assert_eq!(resumed_tick, tick);
            assert!(resumed_tick.posted_work.is_empty());
            assert_eq!(resumed_tick.payroll.wages, [cash, 0]);
            assert_eq!(
                resumed.mobility.population().wallet(),
                town.mobility.population().wallet()
            );
            assert_eq!(
                resumed.mobility.population().work_seconds(),
                town.mobility.population().work_seconds()
            );
        }
        assert_eq!(restored.claims.claim(Firm::Farm, 0), None);
        assert_eq!(resumed.mobility.population().wallet(), [3, 0]);
        assert_eq!(restored.debtors[0].account.wages_paid, 3);
    }
}
