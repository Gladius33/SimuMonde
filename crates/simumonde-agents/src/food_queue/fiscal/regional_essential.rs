//! Shared essential wages, regional procurement and public fiscal posting.
mod checkpoint;
use super::{
    EssentialArrearsAccount, EssentialPayrollPeriod, EssentialPayrollReport, FiscalCheckpoint,
    FiscalLedger, FoodError, MAX_ACCOUNT_VALUE, PublicBudgetAccounts, PublicBudgetEpoch,
    TaxableFirm,
};
use crate::{
    food_queue::{
        FoodAid, FoodContinuity, MarketAvailability, MarketBranch, MarketPeriodRuntime,
        regional_supply::{
            RegionalFiscalAdvance, RegionalFiscalStep, RegionalPayrollPolicy, RegionalSupply,
            RegionalSupplyError,
        },
    },
    wage::{
        Firm,
        claim_index::{ClaimIndex, PayrollSettlement},
    },
};
pub use checkpoint::{RegionalEssentialCheckpoint, RegionalEssentialFile, RegionalPublicPosting};

const PERIOD_SECONDS: u64 = 300;

/// Farm is the operating regional supplier. Its payroll cash must mirror
/// that supplier; Clinic's payroll is authoritative for its own tax cash.
/// The other market, if supplied, remains a tax-only participant.
pub struct RegionalEssentialAccounts<'a> {
    pub market: &'a mut MarketPeriodRuntime,
    pub public: &'a mut FiscalLedger,
    pub essential: &'a mut EssentialPayrollPeriod,
    pub farm: &'a mut PayrollSettlement,
    pub clinic: EssentialArrearsAccount<'a>,
    pub other_market: Option<&'a mut TaxableFirm>,
}

/// Real service owners of the daily household and rescue allowances. The
/// treasury and public posting sequence are mirrors of the canonical fiscal ledger.
pub struct RegionalPublicBudgets<'a> {
    pub epoch: &'a mut PublicBudgetEpoch,
    pub food: &'a mut FoodAid,
    pub rescue: &'a mut FoodContinuity,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RegionalEssentialStep {
    pub essential: EssentialPayrollReport,
    pub regional: RegionalFiscalStep,
}

#[derive(Debug, Clone, PartialEq)]
pub enum RegionalEssentialAdvance {
    ObservedOnly,
    Deferred { period_end: u64 },
    Committed(Box<RegionalEssentialStep>),
}

impl RegionalSupply {
    /// Apply one due native period in this order: renew/fund/pay essentials,
    /// regional market payroll and shipment, then levy. The market owns
    /// the only published population wallets and debt index, including
    /// Farm/Clinic liabilities. Cash mirrors, public accounting and the
    /// region's phase publish together, or not at all.
    ///
    /// The farm must be operating and non-liquidating in this linked
    /// supplier model. This neither reproduces the full historical tick
    /// ordering nor persists a compound checkpoint.
    pub fn advance_linked_essential_fiscal(
        &mut self,
        now_seconds: u64,
        policy: RegionalPayrollPolicy,
        closing_slots: &[usize],
        accounts: RegionalEssentialAccounts<'_>,
    ) -> Result<RegionalEssentialAdvance, RegionalSupplyError> {
        self.advance_essential_period(now_seconds, policy, closing_slots, accounts, None)
    }

    /// The Central-only owner resets the four public spending ceilings at the
    /// due economic frontier, before actual essential funding. No day or aid
    /// change is published if payroll, shipment or the subsequent tax fails.
    /// This does not run separate household/rescue purchases or add an East
    /// ledger: a separate East cash owner must not be silently duplicated.
    pub fn advance_linked_budgeted_fiscal(
        &mut self,
        now_seconds: u64,
        policy: RegionalPayrollPolicy,
        closing_slots: &[usize],
        accounts: RegionalEssentialAccounts<'_>,
        budgets: RegionalPublicBudgets<'_>,
    ) -> Result<RegionalEssentialAdvance, RegionalSupplyError> {
        let rescue = budgets.rescue.checkpoint();
        if self.checkpoint().branch != MarketBranch::Central
            || policy.staffing.east != MarketAvailability::Absent
            || accounts.other_market.is_some()
            || rescue.east.is_some()
            || rescue.public_ledger_seq != accounts.public.checkpoint().ledger_seq
        {
            return Err(bad_account());
        }
        self.advance_essential_period(now_seconds, policy, closing_slots, accounts, Some(budgets))
    }

    fn advance_essential_period(
        &mut self,
        now_seconds: u64,
        policy: RegionalPayrollPolicy,
        closing_slots: &[usize],
        accounts: RegionalEssentialAccounts<'_>,
        mut budgets: Option<RegionalPublicBudgets<'_>>,
    ) -> Result<RegionalEssentialAdvance, RegionalSupplyError> {
        let RegionalEssentialAccounts {
            market,
            public,
            essential,
            farm,
            clinic,
            other_market,
        } = accounts;
        let mut region = self.checkpoint();
        let mut snapshot = market.checkpoint();
        if farm.firm != Firm::Farm
            || farm.liquidating
            || clinic.payroll.firm != Firm::Clinic
            || farm.account.cash != region.farm.cash
            || snapshot.state.supplier != region.farm
            || snapshot.state.market != region.market
            || snapshot.state.branch != region.branch
            || u128::from(public.checkpoint().ledger_seq)
                < [
                    farm.account.ledger_seq,
                    clinic.payroll.account.ledger_seq,
                    region.market.ledger_seq,
                ]
                .into_iter()
                .map(u128::from)
                .sum()
        {
            return Err(bad_account());
        }

        let last = snapshot.state.clock.last_period();
        let elapsed = now_seconds.checked_sub(last).ok_or_else(bad_account)?;
        if elapsed >= 2 * PERIOD_SECONDS {
            return Err(bad_account());
        }
        let mut next_essential = *essential;
        let mut next_public = FiscalLedger::from_checkpoint(public.checkpoint(), now_seconds)
            .map_err(|_| bad_account())?;
        let mut next_budgets = if let Some(budget) = budgets.as_mut() {
            budget
                .epoch
                .checkpoint(
                    last,
                    &PublicBudgetAccounts {
                        fiscal: public,
                        food: budget.food,
                        rescue: budget.rescue,
                        essential,
                    },
                )
                .map_err(|_| bad_account())?;
            Some((
                budget.epoch.stage(),
                *budget.food,
                FoodContinuity::from_checkpoint(budget.rescue.checkpoint())
                    .map_err(|_| bad_account())?,
            ))
        } else {
            None
        };
        let (mut next_farm, mut next_clinic) = (*farm, *clinic.payroll);
        let operating_clinic = clinic.open && !next_clinic.liquidating;
        let essential_report = if elapsed >= PERIOD_SECONDS {
            let period_end = last + PERIOD_SECONDS;
            let mut claims =
                ClaimIndex::new(snapshot.state.wallets.len()).map_err(|_| bad_account())?;
            claims
                .restore(&snapshot.claims)
                .map_err(|_| bad_account())?;
            let renewed_all = if let Some((epoch, food, rescue)) = next_budgets.as_mut() {
                Some(
                    epoch
                        .renew(
                            period_end,
                            PublicBudgetAccounts {
                                fiscal: &next_public,
                                food,
                                rescue,
                                essential: &mut next_essential,
                            },
                        )
                        .map_err(|_| bad_account())?,
                )
            } else {
                None
            };
            let mut report = next_essential
                .advance(
                    period_end,
                    &mut next_public,
                    EssentialArrearsAccount {
                        payroll: &mut next_farm,
                        open: true,
                    },
                    EssentialArrearsAccount {
                        payroll: &mut next_clinic,
                        open: clinic.open,
                    },
                    &mut claims,
                    &mut snapshot.state.wallets,
                )
                .map_err(|_| bad_account())?;

            if let Some(renewed) = renewed_all {
                report.renewed = renewed;
            }

            let after_funding = next_public.checkpoint();
            let wage_postings = (next_farm.account.ledger_seq - farm.account.ledger_seq)
                + (next_clinic.account.ledger_seq - clinic.payroll.account.ledger_seq);
            let final_seq = after_funding.ledger_seq + wage_postings;
            if final_seq > MAX_ACCOUNT_VALUE {
                return Ok(RegionalEssentialAdvance::Deferred { period_end });
            }
            next_public = FiscalLedger::from_checkpoint(
                FiscalCheckpoint {
                    ledger_seq: final_seq,
                    ..after_funding
                },
                now_seconds,
            )
            .map_err(|_| bad_account())?;
            snapshot.claims = claims.snapshot().collect();
            snapshot.state.supplier.cash = next_farm.account.cash;
            region.farm.cash = next_farm.account.cash;
            Some(report)
        } else {
            None
        };
        let mut firms = vec![TaxableFirm {
            firm: Firm::Clinic,
            cash: next_clinic.account.cash,
            operating: operating_clinic,
        }];
        firms.extend(other_market.as_deref().copied());
        let mut next_supply = Self::from_checkpoint(region)?;
        let mut next_market =
            MarketPeriodRuntime::from_checkpoint(snapshot).map_err(|_| bad_account())?;

        match next_supply.advance_linked_fiscal(
            &mut next_market,
            &mut next_public,
            &mut firms,
            now_seconds,
            policy,
            closing_slots,
        )? {
            RegionalFiscalAdvance::ObservedOnly => {
                *market = next_market;
                Ok(RegionalEssentialAdvance::ObservedOnly)
            }
            RegionalFiscalAdvance::Deferred { period_end } => {
                Ok(RegionalEssentialAdvance::Deferred { period_end })
            }
            RegionalFiscalAdvance::Committed(regional) => {
                let report = essential_report.ok_or_else(bad_account)?;
                if let (Some((epoch, mut food, rescue)), Some(budget)) = (next_budgets, budgets) {
                    let public_state = next_public.checkpoint();
                    food.treasury = public_state.treasury;
                    let mut rescue_state = rescue.checkpoint();
                    rescue_state.treasury = public_state.treasury;
                    rescue_state.public_ledger_seq = public_state.ledger_seq;
                    let rescue =
                        FoodContinuity::from_checkpoint(rescue_state).map_err(|_| bad_account())?;
                    *budget.epoch = epoch;
                    *budget.food = food;
                    *budget.rescue = rescue;
                }
                next_farm.account.cash = next_supply.checkpoint().farm.cash;
                next_clinic.account.cash = firms[0].cash;
                *self = next_supply;
                *market = next_market;
                *public = next_public;
                *essential = next_essential;
                *farm = next_farm;
                *clinic.payroll = next_clinic;
                if let Some(other) = other_market {
                    *other = firms[1];
                }
                Ok(RegionalEssentialAdvance::Committed(Box::new(
                    RegionalEssentialStep {
                        essential: report,
                        regional,
                    },
                )))
            }
        }
    }
}

fn bad_account() -> RegionalSupplyError {
    RegionalSupplyError::Account(FoodError)
}
