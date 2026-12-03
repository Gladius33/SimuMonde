use super::{
    EssentialArrearsAccount, EssentialPayrollPeriod, FiscalCheckpoint, FiscalLedger, FoodError,
    MAX_ACCOUNT_VALUE, PERIOD_SECONDS, RegionalEssentialAccounts, RegionalEssentialAdvance,
    RegionalPayrollPolicy, RegionalSupply, TaxableFirm,
};
use crate::{
    food_queue::{
        MarketBranch, MarketPeriodCheckpoint, MarketPeriodRuntime,
        fiscal::{DailyLevy, EssentialAidBudget, EssentialFunding, FiscalFileError, LevyEntry},
        regional_supply::RegionalSupplyCheckpoint,
    },
    road::{ROAD_EDGES, RoadClosureCheckpoint},
    wage::{ArrearsAccount, Firm, claim_index::PayrollSettlement},
};
use simumonde_core::{command_checkpoint, command_receipts::CommandReceipts};
use std::path::Path;

const MAGIC: &[u8; 8] = b"SMRESF01";

/// Latest committed period with an essential funding debit or levy credit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegionalPublicPosting {
    pub period_end: u64,
    pub funding: Vec<EssentialFunding>,
    pub levy: Vec<LevyEntry>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RegionalEssentialCheckpoint {
    pub supply: RegionalSupplyCheckpoint,
    pub market: MarketPeriodCheckpoint,
    pub public: FiscalCheckpoint,
    pub essential: EssentialPayrollPeriod,
    pub farm: PayrollSettlement,
    pub clinic: PayrollSettlement,
    pub other_market: Option<TaxableFirm>,
    pub last_posting: Option<RegionalPublicPosting>,
}

/// Single-writer restart owner for one regional corridor and essential
/// payroll. No World, independent payroll file, or separate fiscal clock
/// participates; operating policy is supplied afresh each period.
pub struct RegionalEssentialFile {
    supply: RegionalSupply,
    market: MarketPeriodRuntime,
    public: FiscalLedger,
    essential: EssentialPayrollPeriod,
    farm: PayrollSettlement,
    clinic: PayrollSettlement,
    other_market: Option<TaxableFirm>,
    last_posting: Option<RegionalPublicPosting>,
}

impl RegionalEssentialFile {
    pub fn from_checkpoint(saved: RegionalEssentialCheckpoint) -> Result<Self, FoodError> {
        validate(&saved)?;
        let observed = saved.market.state.clock.phase().1;
        Ok(Self {
            supply: RegionalSupply::from_checkpoint(saved.supply).map_err(|_| FoodError)?,
            market: MarketPeriodRuntime::from_checkpoint(saved.market)?,
            public: FiscalLedger::from_checkpoint(saved.public, observed)?,
            essential: saved.essential,
            farm: saved.farm,
            clinic: saved.clinic,
            other_market: saved.other_market,
            last_posting: saved.last_posting,
        })
    }

    pub fn checkpoint(&self) -> RegionalEssentialCheckpoint {
        RegionalEssentialCheckpoint {
            supply: self.supply.checkpoint(),
            market: self.market.checkpoint(),
            public: self.public.checkpoint(),
            essential: self.essential,
            farm: self.farm,
            clinic: self.clinic,
            other_market: self.other_market,
            last_posting: self.last_posting.clone(),
        }
    }

    /// Save a single checksummed record using the ordinary atomic container.
    /// This does not claim power-loss guarantees or authenticate the save.
    pub fn save_file(&self, path: &Path) -> Result<(), FiscalFileError> {
        let frame = self.state_bytes()?;
        command_checkpoint::save(path, &frame, &CommandReceipts::default())?;
        Ok(())
    }

    pub(crate) fn state_bytes(&self) -> Result<Vec<u8>, FiscalFileError> {
        let saved = self.checkpoint();
        validate(&saved)?;
        let market = self.market.period_state_bytes()?;
        let market_len = u32::try_from(market.len()).map_err(|_| FoodError)?;
        let mut frame = Vec::with_capacity(MAGIC.len() + 4 + market.len() + 256);
        frame.extend_from_slice(MAGIC);
        frame.extend_from_slice(&market_len.to_le_bytes());
        frame.extend_from_slice(&market);
        put_tail(&mut frame, &saved);
        Ok(frame)
    }

    pub fn open_file(path: &Path) -> Result<Self, FiscalFileError> {
        let file = command_checkpoint::load(path)?;
        if !file.receipts.is_empty() {
            return Err(FiscalFileError::UnexpectedReceipts);
        }
        Self::from_state_bytes(&file.state)
    }

    pub(crate) fn from_state_bytes(data: &[u8]) -> Result<Self, FiscalFileError> {
        let mut bytes = data.strip_prefix(MAGIC).ok_or(FoodError)?;
        let size = usize::try_from(u32::from_le_bytes(take(&mut bytes)?)).map_err(|_| FoodError)?;
        let (market, tail) = bytes.split_at_checked(size).ok_or(FoodError)?;
        let market = MarketPeriodRuntime::from_period_state_bytes(market)?.checkpoint();
        Ok(Self::from_checkpoint(get_tail(tail, market)?)?)
    }

    /// Replace the live owner only after the whole frame validates against
    /// its existing market scope and population.
    pub fn restore_file(&mut self, path: &Path) -> Result<(), FiscalFileError> {
        let next = Self::open_file(path)?;
        let (now, incoming) = (
            self.market.checkpoint().state,
            next.market.checkpoint().state,
        );
        if now.branch != incoming.branch || now.wallets.len() != incoming.wallets.len() {
            return Err(FoodError.into());
        }
        *self = next;
        Ok(())
    }

    /// Advance the real linked cycle and publish only after file replacement.
    /// Subperiod time is persisted; equal observations never write or replay.
    pub fn advance_and_save(
        &mut self,
        path: &Path,
        seconds: u64,
        policy: RegionalPayrollPolicy,
        clinic_open: bool,
        closing_slots: &[usize],
    ) -> Result<RegionalEssentialAdvance, FiscalFileError> {
        let saved = self.checkpoint();
        let observed = saved.market.state.clock.phase().1;
        let mut next = Self::from_checkpoint(saved)?;
        let result = next.advance_live(seconds, policy, clinic_open, closing_slots)?;
        if matches!(result, RegionalEssentialAdvance::Deferred { .. }) || seconds == observed {
            return Ok(result);
        }
        next.save_file(path)?;
        *self = next;
        Ok(result)
    }

    pub(crate) fn advance_live(
        &mut self,
        seconds: u64,
        policy: RegionalPayrollPolicy,
        clinic_open: bool,
        closing_slots: &[usize],
    ) -> Result<RegionalEssentialAdvance, FoodError> {
        let result = self
            .supply
            .advance_linked_essential_fiscal(
                seconds,
                policy,
                closing_slots,
                RegionalEssentialAccounts {
                    market: &mut self.market,
                    public: &mut self.public,
                    essential: &mut self.essential,
                    farm: &mut self.farm,
                    clinic: EssentialArrearsAccount {
                        payroll: &mut self.clinic,
                        open: clinic_open,
                    },
                    other_market: self.other_market.as_mut(),
                },
            )
            .map_err(|_| FoodError)?;
        if let RegionalEssentialAdvance::Committed(report) = &result {
            let levy = match &report.regional.tax {
                DailyLevy::Collected { entries, .. } => entries.clone(),
                _ => Vec::new(),
            };
            if !report.essential.funding.is_empty() || !levy.is_empty() {
                self.last_posting = Some(RegionalPublicPosting {
                    period_end: report.regional.period_end,
                    funding: report.essential.funding.clone(),
                    levy,
                });
            }
        }
        Ok(result)
    }

    #[cfg(feature = "legacy-full")]
    pub(crate) fn observed_seconds(&self) -> u64 {
        self.market.checkpoint().state.clock.phase().1
    }

    // Only the joined household adapter may use this publication, after
    // preflighting all bound columns and ledger space and running the real
    // household transaction on the staged MarketPeriodRuntime account.
    #[cfg(feature = "legacy-full")]
    pub(crate) fn publish_household_sale(
        &mut self,
        market: crate::food_queue::FoodMarket,
        wallets: &[u16],
        treasury: u64,
        postings: u64,
    ) {
        self.market.sync_household_sale(market, wallets);
        self.supply.sync_household_market(market);
        self.public.0.treasury = treasury;
        self.public.0.ledger_seq += postings;
    }
}

fn validate(saved: &RegionalEssentialCheckpoint) -> Result<(), FoodError> {
    let market = &saved.market.state;
    let (frontier, observed) = market.clock.phase();
    let count = market.wallets.len();
    let (day, budget) = saved.essential.snapshot();
    EssentialPayrollPeriod::from_snapshot(day, budget, frontier)?;
    FiscalLedger::from_checkpoint(saved.public, frontier)?;
    if observed < frontier
        || saved.supply.branch != market.branch
        || saved.supply.market != market.market
        || saved.supply.farm != market.supplier
        || saved.farm.firm != Firm::Farm
        || saved.farm.liquidating
        || saved.farm.account.cash != market.supplier.cash
        || saved.clinic.firm != Firm::Clinic
        || [saved.farm.account, saved.clinic.account].iter().any(|a| {
            a.cursor >= count
                || [a.cash, a.ledger_seq, a.wages_paid]
                    .into_iter()
                    .any(|x| x > MAX_ACCOUNT_VALUE)
        })
        || [
            market.market.ledger_seq,
            saved.farm.account.ledger_seq,
            saved.clinic.account.ledger_seq,
        ]
        .into_iter()
        .map(u128::from)
        .sum::<u128>()
            > u128::from(saved.public.ledger_seq)
    {
        return Err(FoodError);
    }
    let other = match market.branch {
        MarketBranch::Central => Firm::EastMarket,
        MarketBranch::East => Firm::Market,
    };
    if saved
        .other_market
        .is_some_and(|a| a.firm != other || a.cash > MAX_ACCOUNT_VALUE)
    {
        return Err(FoodError);
    }
    if let Some(posting) = &saved.last_posting {
        if posting.period_end > frontier
            || (frontier - posting.period_end) % PERIOD_SECONDS != 0
            || posting.funding.len() > 2
            || posting.levy.len() > 4
            || (posting.funding.is_empty() && posting.levy.is_empty())
        {
            return Err(FoodError);
        }
        let mut sequence = 0;
        let mut previous = None;
        for receipt in &posting.funding {
            if !matches!(receipt.firm, Firm::Farm | Firm::Clinic)
                || !(1..=120).contains(&receipt.amount)
                || receipt.sequence <= sequence
                || receipt.sequence > saved.public.ledger_seq
                || previous.is_some_and(|p| p >= code(receipt.firm))
            {
                return Err(FoodError);
            }
            sequence = receipt.sequence;
            previous = Some(code(receipt.firm));
        }
        previous = None;
        let mut levy_total = 0u128;
        for receipt in &posting.levy {
            if receipt.amount == 0
                || receipt.amount > MAX_ACCOUNT_VALUE
                || receipt.sequence <= sequence
                || receipt.sequence > saved.public.ledger_seq
                || previous.is_some_and(|p| p >= code(receipt.firm))
                || (receipt.firm != Firm::Farm
                    && receipt.firm != Firm::Clinic
                    && receipt.firm != market.branch.firm()
                    && saved.other_market.is_none_or(|a| a.firm != receipt.firm))
            {
                return Err(FoodError);
            }
            sequence = receipt.sequence;
            previous = Some(code(receipt.firm));
            levy_total += u128::from(receipt.amount);
        }
        if levy_total > u128::from(saved.public.revenue) {
            return Err(FoodError);
        }
    }
    Ok(())
}

fn put_tail(out: &mut Vec<u8>, s: &RegionalEssentialCheckpoint) {
    let (day, budget) = s.essential.snapshot();
    let [farm_spent, clinic_spent] = budget.spent();
    for value in [
        s.public.assessed_day,
        s.public.treasury,
        s.public.revenue,
        s.public.ledger_seq,
        day,
        farm_spent,
        clinic_spent,
        s.supply.blocked_periods,
    ] {
        out.extend_from_slice(&value.to_le_bytes());
    }
    let road = &s.supply.closures;
    out.extend_from_slice(&road.version.to_le_bytes());
    out.push(road.closed_edges.len() as u8);
    for &(a, b) in &road.closed_edges {
        out.extend_from_slice(&[a, b]);
    }
    // Farm cash is written exactly once by the nested market record.
    put_payroll(out, s.farm.account);
    put_payroll(out, s.clinic.account);
    out.extend_from_slice(&s.clinic.account.cash.to_le_bytes());
    out.push(u8::from(s.clinic.liquidating));
    out.push(u8::from(s.other_market.is_some()));
    if let Some(a) = s.other_market {
        out.extend_from_slice(&[code(a.firm), u8::from(a.operating)]);
        out.extend_from_slice(&a.cash.to_le_bytes());
    }
    out.push(u8::from(s.last_posting.is_some()));
    if let Some(p) = &s.last_posting {
        out.extend_from_slice(&p.period_end.to_le_bytes());
        out.extend_from_slice(&[p.funding.len() as u8, p.levy.len() as u8]);
        for f in &p.funding {
            put_receipt(out, f.firm, f.amount, f.sequence);
        }
        for f in &p.levy {
            put_receipt(out, f.firm, f.amount, f.sequence);
        }
    }
}

fn get_tail(
    mut bytes: &[u8],
    market: MarketPeriodCheckpoint,
) -> Result<RegionalEssentialCheckpoint, FoodError> {
    let public = FiscalCheckpoint {
        assessed_day: u64_field(&mut bytes)?,
        treasury: u64_field(&mut bytes)?,
        revenue: u64_field(&mut bytes)?,
        ledger_seq: u64_field(&mut bytes)?,
    };
    let day = u64_field(&mut bytes)?;
    let budget = EssentialAidBudget::from_spent(u64_field(&mut bytes)?, u64_field(&mut bytes)?)?;
    let essential =
        EssentialPayrollPeriod::from_snapshot(day, budget, market.state.clock.last_period())?;
    let blocked_periods = u64_field(&mut bytes)?;
    let version = u16::from_le_bytes(take(&mut bytes)?);
    let count = usize::from(take::<1>(&mut bytes)?[0]);
    if count > ROAD_EDGES.len() {
        return Err(FoodError);
    }
    let mut closed_edges = Vec::with_capacity(count);
    for _ in 0..count {
        let [a, b] = take(&mut bytes)?;
        closed_edges.push((a, b));
    }
    let supply = RegionalSupplyCheckpoint {
        closures: RoadClosureCheckpoint {
            version,
            closed_edges,
        },
        branch: market.state.branch,
        market: market.state.market,
        farm: market.state.supplier,
        blocked_periods,
    };
    let farm = PayrollSettlement {
        firm: Firm::Farm,
        liquidating: false,
        account: get_payroll(&mut bytes, supply.farm.cash)?,
    };
    let mut clinic = PayrollSettlement {
        firm: Firm::Clinic,
        liquidating: false,
        account: get_payroll(&mut bytes, 0)?,
    };
    clinic.account.cash = u64_field(&mut bytes)?;
    clinic.liquidating = flag(&mut bytes)?;
    let other_market = if flag(&mut bytes)? {
        Some(TaxableFirm {
            firm: get_firm(&mut bytes)?,
            operating: flag(&mut bytes)?,
            cash: u64_field(&mut bytes)?,
        })
    } else {
        None
    };
    let last_posting = if flag(&mut bytes)? {
        let period_end = u64_field(&mut bytes)?;
        let [funding_len, levy_len] = take::<2>(&mut bytes)?;
        if funding_len > 2 || levy_len > 4 {
            return Err(FoodError);
        }
        let mut funding = Vec::new();
        let mut levy = Vec::new();
        for _ in 0..funding_len {
            let (firm, amount, sequence) = get_receipt(&mut bytes)?;
            funding.push(EssentialFunding {
                firm,
                amount,
                sequence,
            });
        }
        for _ in 0..levy_len {
            let (firm, amount, sequence) = get_receipt(&mut bytes)?;
            levy.push(LevyEntry {
                firm,
                amount,
                sequence,
            });
        }
        Some(RegionalPublicPosting {
            period_end,
            funding,
            levy,
        })
    } else {
        None
    };
    if !bytes.is_empty() {
        return Err(FoodError);
    }
    Ok(RegionalEssentialCheckpoint {
        supply,
        market,
        public,
        essential,
        farm,
        clinic,
        other_market,
        last_posting,
    })
}

fn put_payroll(out: &mut Vec<u8>, a: ArrearsAccount) {
    out.extend_from_slice(&a.wages_paid.to_le_bytes());
    out.extend_from_slice(&a.ledger_seq.to_le_bytes());
    out.extend_from_slice(&(a.cursor as u32).to_le_bytes());
}

fn get_payroll(bytes: &mut &[u8], cash: u64) -> Result<ArrearsAccount, FoodError> {
    Ok(ArrearsAccount {
        cash,
        wages_paid: u64_field(bytes)?,
        ledger_seq: u64_field(bytes)?,
        cursor: usize::try_from(u32::from_le_bytes(take(bytes)?)).map_err(|_| FoodError)?,
    })
}

fn put_receipt(out: &mut Vec<u8>, firm: Firm, amount: u64, sequence: u64) {
    out.push(code(firm));
    out.extend_from_slice(&amount.to_le_bytes());
    out.extend_from_slice(&sequence.to_le_bytes());
}

fn get_receipt(bytes: &mut &[u8]) -> Result<(Firm, u64, u64), FoodError> {
    Ok((get_firm(bytes)?, u64_field(bytes)?, u64_field(bytes)?))
}

fn code(firm: Firm) -> u8 {
    match firm {
        Firm::Farm => 0,
        Firm::Clinic => 1,
        Firm::Market => 2,
        Firm::EastMarket => 3,
    }
}

fn get_firm(bytes: &mut &[u8]) -> Result<Firm, FoodError> {
    [Firm::Farm, Firm::Clinic, Firm::Market, Firm::EastMarket]
        .get(usize::from(take::<1>(bytes)?[0]))
        .copied()
        .ok_or(FoodError)
}

fn flag(bytes: &mut &[u8]) -> Result<bool, FoodError> {
    match take::<1>(bytes)?[0] {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err(FoodError),
    }
}

fn u64_field(bytes: &mut &[u8]) -> Result<u64, FoodError> {
    Ok(u64::from_le_bytes(take(bytes)?))
}

fn take<const N: usize>(bytes: &mut &[u8]) -> Result<[u8; N], FoodError> {
    let (field, rest) = bytes.split_first_chunk().ok_or(FoodError)?;
    *bytes = rest;
    Ok(*field)
}
