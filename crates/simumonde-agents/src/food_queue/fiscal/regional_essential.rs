//! Shared essential wages, regional procurement and public fiscal posting.
mod checkpoint;
use super::{
    EssentialArrearsAccount, EssentialPayrollPeriod, EssentialPayrollReport, FiscalCheckpoint,
    FiscalLedger, FoodError, MAX_ACCOUNT_VALUE, TaxableFirm,
};
use crate::{
    food_queue::{
        MarketPeriodRuntime,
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
        let (mut next_farm, mut next_clinic) = (*farm, *clinic.payroll);
        let operating_clinic = clinic.open && !next_clinic.liquidating;
        let essential_report = if elapsed >= PERIOD_SECONDS {
            let period_end = last + PERIOD_SECONDS;
            let mut claims =
                ClaimIndex::new(snapshot.state.wallets.len()).map_err(|_| bad_account())?;
            claims
                .restore(&snapshot.claims)
                .map_err(|_| bad_account())?;
            let report = next_essential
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
