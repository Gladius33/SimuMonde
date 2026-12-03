use super::{
    MAX_ACCOUNT_VALUE, RegionalPayrollPolicy, RegionalPayrollStep, RegionalSupply,
    RegionalSupplyError,
};
use crate::food_queue::{
    FoodError, MarketAvailability, MarketBranch, MarketPeriodRuntime,
    fiscal::{DailyLevy, FiscalCheckpoint, FiscalLedger, TaxableFirm},
};
use crate::wage::{Firm, claim_index::ClaimIndex};

#[derive(Debug, Clone, PartialEq)]
pub struct RegionalFiscalStep {
    pub period_end: u64,
    pub regional: RegionalPayrollStep,
    pub tax: DailyLevy,
}

#[derive(Debug, Clone, PartialEq)]
pub enum RegionalFiscalAdvance {
    ObservedOnly,
    Deferred { period_end: u64 },
    Committed(RegionalFiscalStep),
}

impl RegionalSupply {
    /// Stage a single regional period and assess a daily levy on the balances
    /// after actual wages and shipment. The same claims/assignments that the
    /// market committed determine its protected reserve. Fiscal sequence
    /// numbers are global; the market's local sequence counts its own
    /// payroll and procurement only.
    ///
    /// The caller supplies authoritative cash for the clinic and, if present,
    /// the other market (cash only; their operational stages are not run).
    /// The farm and current market are taken from the linked owners.
    pub fn advance_linked_fiscal(
        &mut self,
        runtime: &mut MarketPeriodRuntime,
        public: &mut FiscalLedger,
        other_firms: &mut [TaxableFirm],
        now_seconds: u64,
        policy: RegionalPayrollPolicy,
        closing_slots: &[usize],
    ) -> Result<RegionalFiscalAdvance, RegionalSupplyError> {
        validate_scope(self.branch, policy, other_firms)?;
        let mut next_supply = Self::from_checkpoint(self.checkpoint())?;
        let original = runtime.checkpoint();
        let initial_sequence = original.state.market.ledger_seq;
        let mut next_market =
            MarketPeriodRuntime::from_checkpoint(original).map_err(account_error)?;
        let Some(regional) = next_supply.advance_linked_payroll(
            &mut next_market,
            now_seconds,
            policy,
            closing_slots,
        )?
        else {
            *runtime = next_market;
            return Ok(RegionalFiscalAdvance::ObservedOnly);
        };

        let mut snapshot = next_market.checkpoint();
        let period_end = snapshot.state.clock.last_period();
        let local_delta = snapshot
            .state
            .market
            .ledger_seq
            .checked_sub(initial_sequence)
            .ok_or_else(|| account_error(FoodError))?;
        let public_state = public.checkpoint();
        if public_state.ledger_seq < initial_sequence {
            return Err(account_error(FoodError));
        }
        let Some(ledger_seq) = public_state
            .ledger_seq
            .checked_add(local_delta)
            .filter(|&v| v <= MAX_ACCOUNT_VALUE)
        else {
            return Ok(RegionalFiscalAdvance::Deferred { period_end });
        };
        let mut next_public = FiscalLedger::from_checkpoint(
            FiscalCheckpoint {
                ledger_seq,
                ..public_state
            },
            now_seconds,
        )
        .map_err(account_error)?;
        let mut firms = vec![
            TaxableFirm {
                firm: Firm::Farm,
                cash: snapshot.state.supplier.cash,
                operating: true,
            },
            TaxableFirm {
                firm: self.branch.firm(),
                cash: snapshot.state.market.cash,
                operating: policy.market_open && !snapshot.state.debtor.liquidating,
            },
        ];
        firms.extend_from_slice(other_firms);
        let mut claims = ClaimIndex::new(snapshot.state.assignments.len())
            .map_err(|_| account_error(FoodError))?;
        claims
            .restore(&snapshot.claims)
            .map_err(|_| account_error(FoodError))?;
        let reserves = claims
            .reserves(&snapshot.state.assignments)
            .map_err(|_| account_error(FoodError))?;
        let tax = next_public
            .assess(period_end, now_seconds, &mut firms, &reserves)
            .map_err(account_error)?;
        if tax == DailyLevy::Deferred {
            return Ok(RegionalFiscalAdvance::Deferred { period_end });
        }

        snapshot.state.supplier.cash = firms[0].cash;
        snapshot.state.market.cash = firms[1].cash;
        snapshot.state.debtor.account.cash = firms[1].cash;
        let next_market = MarketPeriodRuntime::from_checkpoint(snapshot).map_err(account_error)?;
        next_supply.farm.cash = firms[0].cash;
        next_supply.market.cash = firms[1].cash;
        *self = next_supply;
        *runtime = next_market;
        *public = next_public;
        other_firms.copy_from_slice(&firms[2..]);
        Ok(RegionalFiscalAdvance::Committed(RegionalFiscalStep {
            period_end,
            regional,
            tax,
        }))
    }
}

fn validate_scope(
    branch: MarketBranch,
    policy: RegionalPayrollPolicy,
    other_firms: &[TaxableFirm],
) -> Result<(), RegionalSupplyError> {
    let (other, availability) = match branch {
        MarketBranch::Central => (Firm::EastMarket, policy.staffing.east),
        MarketBranch::East => (Firm::Market, policy.staffing.central),
    };
    let mut clinic = false;
    let mut other_market = false;
    for firm in other_firms {
        if firm.cash > MAX_ACCOUNT_VALUE {
            return Err(account_error(FoodError));
        }
        match firm.firm {
            Firm::Clinic if !clinic => clinic = true,
            id if id == other
                && !other_market
                && availability != MarketAvailability::Absent
                && firm.operating == (availability == MarketAvailability::Open) =>
            {
                other_market = true;
            }
            _ => return Err(account_error(FoodError)),
        }
    }
    if !clinic || other_market != (availability != MarketAvailability::Absent) {
        return Err(account_error(FoodError));
    }
    Ok(())
}

fn account_error(error: FoodError) -> RegionalSupplyError {
    RegionalSupplyError::Account(error)
}
