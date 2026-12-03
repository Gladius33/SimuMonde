use super::{MarketPeriodCheckpoint, MarketPeriodRuntime, MarketPeriodState};
use crate::MAX_AGENTS;
use crate::food_queue::{
    EastMarketStaffCycle, FoodError, FoodMarket, MarketBranch, WholesaleSupplier,
};
use crate::wage::{
    ArrearsAccount, Firm,
    claim_index::{IndexedClaim, PayrollSettlement},
};
use simumonde_core::command_checkpoint::{self, CheckpointError};
use simumonde_core::command_receipts::CommandReceipts;
use std::path::Path;

const MAGIC: &[u8; 8] = b"SMMKTP01";
const FIXED: usize = MAGIC.len() + 1 + 4 + 4 + 8 + 8 + 8 * 4 + 2 + 8 * 2 + 8 + 4 + 1;
const AGENT_ROW: usize = 2 + 1 + 4 + 1 + 4 + 8;
const CLAIM_ROW: usize = 1 + 4 + 8;

#[derive(Debug)]
pub enum MarketCheckpointFileError {
    Market(FoodError),
    Storage(CheckpointError),
    UnexpectedReceipts,
}

impl From<FoodError> for MarketCheckpointFileError {
    fn from(error: FoodError) -> Self {
        Self::Market(error)
    }
}

impl From<CheckpointError> for MarketCheckpointFileError {
    fn from(error: CheckpointError) -> Self {
        Self::Storage(error)
    }
}

impl MarketPeriodRuntime {
    /// Save this native market slice using the shared checksummed container
    /// and synchronized temporary-file replacement. No legacy World data,
    /// multi-writer arbitration or power-loss recovery is promised.
    pub fn save_file(&self, path: &Path) -> Result<(), MarketCheckpointFileError> {
        let data = self.period_state_bytes()?;
        command_checkpoint::save(path, &data, &CommandReceipts::default())?;
        Ok(())
    }

    /// Build a fresh runtime from a versioned, bounded native checkpoint.
    pub fn open_file(path: &Path) -> Result<Self, MarketCheckpointFileError> {
        let container = command_checkpoint::load(path)?;
        if !container.receipts.is_empty() {
            return Err(MarketCheckpointFileError::UnexpectedReceipts);
        }
        Ok(Self::from_period_state_bytes(&container.state)?)
    }

    pub(crate) fn period_state_bytes(&self) -> Result<Vec<u8>, FoodError> {
        encode(&self.checkpoint())
    }

    pub(crate) fn from_period_state_bytes(data: &[u8]) -> Result<Self, FoodError> {
        Self::from_checkpoint(decode(data)?)
    }

    /// Replace the running state only after the complete file validates
    /// against this runtime's market and population scope.
    pub fn restore_file(&mut self, path: &Path) -> Result<(), MarketCheckpointFileError> {
        let candidate = Self::open_file(path)?;
        if candidate.state.branch != self.state.branch
            || candidate.state.wallets.len() != self.state.wallets.len()
        {
            return Err(FoodError.into());
        }
        *self = candidate;
        Ok(())
    }
}

fn encode(checkpoint: &MarketPeriodCheckpoint) -> Result<Vec<u8>, FoodError> {
    let state = &checkpoint.state;
    let population = state.wallets.len();
    let mut out = Vec::with_capacity(encoded_size(population, checkpoint.claims.len())?);
    out.extend_from_slice(MAGIC);
    out.push(match state.branch {
        MarketBranch::Central => 1,
        MarketBranch::East => 2,
    });
    out.extend_from_slice(&(population as u32).to_le_bytes());
    out.extend_from_slice(&(checkpoint.claims.len() as u32).to_le_bytes());
    let (last, observed) = state.clock.phase();
    for value in [
        last,
        observed,
        state.market.cash,
        state.market.stock,
        state.market.ledger_seq,
        state.market.sales,
    ] {
        out.extend_from_slice(&value.to_le_bytes());
    }
    out.extend_from_slice(&state.market.price.to_le_bytes());
    for value in [
        state.supplier.stock,
        state.supplier.cash,
        state.debtor.account.wages_paid,
    ] {
        out.extend_from_slice(&value.to_le_bytes());
    }
    out.extend_from_slice(&(state.debtor.account.cursor as u32).to_le_bytes());
    out.push(u8::from(state.debtor.liquidating));
    for slot in 0..population {
        out.extend_from_slice(&state.wallets[slot].to_le_bytes());
        out.push(firm_code(state.assignments[slot]));
        out.extend_from_slice(&state.east_work_seconds[slot].to_le_bytes());
        out.push(u8::from(state.east_working[slot]));
        out.extend_from_slice(&state.credits[slot].to_le_bytes());
        out.extend_from_slice(&state.remainders[slot].to_le_bytes());
    }
    for claim in &checkpoint.claims {
        out.push(firm_code(Some(claim.firm)));
        out.extend_from_slice(&(claim.slot as u32).to_le_bytes());
        out.extend_from_slice(&claim.due.to_le_bytes());
    }
    Ok(out)
}

fn decode(data: &[u8]) -> Result<MarketPeriodCheckpoint, FoodError> {
    let mut bytes = data.strip_prefix(MAGIC).ok_or(FoodError)?;
    let branch = match field::<1>(&mut bytes)?[0] {
        1 => MarketBranch::Central,
        2 => MarketBranch::East,
        _ => return Err(FoodError),
    };
    let population = read_size(&mut bytes)?;
    let claim_count = read_size(&mut bytes)?;
    if data.len() != encoded_size(population, claim_count)? {
        return Err(FoodError);
    }
    let clock = EastMarketStaffCycle::from_phase(
        u64::from_le_bytes(field(&mut bytes)?),
        u64::from_le_bytes(field(&mut bytes)?),
    )?;
    let market = FoodMarket {
        cash: u64::from_le_bytes(field(&mut bytes)?),
        stock: u64::from_le_bytes(field(&mut bytes)?),
        ledger_seq: u64::from_le_bytes(field(&mut bytes)?),
        sales: u64::from_le_bytes(field(&mut bytes)?),
        price: u16::from_le_bytes(field(&mut bytes)?),
    };
    let supplier = WholesaleSupplier {
        stock: u64::from_le_bytes(field(&mut bytes)?),
        cash: u64::from_le_bytes(field(&mut bytes)?),
    };
    let debtor = PayrollSettlement {
        firm: branch.firm(),
        account: ArrearsAccount {
            cash: market.cash,
            wages_paid: u64::from_le_bytes(field(&mut bytes)?),
            ledger_seq: market.ledger_seq,
            cursor: read_size(&mut bytes)?,
        },
        liquidating: read_flag(&mut bytes)?,
    };
    let mut state = MarketPeriodState {
        branch,
        clock,
        market,
        supplier,
        debtor,
        wallets: Vec::with_capacity(population),
        assignments: Vec::with_capacity(population),
        east_work_seconds: Vec::with_capacity(population),
        east_working: Vec::with_capacity(population),
        credits: Vec::with_capacity(population),
        remainders: Vec::with_capacity(population),
    };
    for _ in 0..population {
        state.wallets.push(u16::from_le_bytes(field(&mut bytes)?));
        state.assignments.push(read_firm(&mut bytes)?);
        state
            .east_work_seconds
            .push(f32::from_le_bytes(field(&mut bytes)?));
        state.east_working.push(read_flag(&mut bytes)?);
        state.credits.push(f32::from_le_bytes(field(&mut bytes)?));
        state
            .remainders
            .push(f64::from_le_bytes(field(&mut bytes)?));
    }
    let mut claims = Vec::with_capacity(claim_count);
    for _ in 0..claim_count {
        claims.push(IndexedClaim {
            firm: read_firm(&mut bytes)?.ok_or(FoodError)?,
            slot: read_size(&mut bytes)?,
            due: u64::from_le_bytes(field(&mut bytes)?),
        });
    }
    Ok(MarketPeriodCheckpoint { state, claims })
}

fn encoded_size(population: usize, claims: usize) -> Result<usize, FoodError> {
    if !(1..=MAX_AGENTS).contains(&population) || claims > population * 4 {
        return Err(FoodError);
    }
    FIXED
        .checked_add(population.checked_mul(AGENT_ROW).ok_or(FoodError)?)
        .and_then(|n| n.checked_add(claims.checked_mul(CLAIM_ROW)?))
        .ok_or(FoodError)
}

fn field<const N: usize>(bytes: &mut &[u8]) -> Result<[u8; N], FoodError> {
    let (field, rest) = bytes.split_first_chunk().ok_or(FoodError)?;
    *bytes = rest;
    Ok(*field)
}

fn read_size(bytes: &mut &[u8]) -> Result<usize, FoodError> {
    usize::try_from(u32::from_le_bytes(field(bytes)?)).map_err(|_| FoodError)
}

fn read_flag(bytes: &mut &[u8]) -> Result<bool, FoodError> {
    match field::<1>(bytes)?[0] {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err(FoodError),
    }
}

fn firm_code(firm: Option<Firm>) -> u8 {
    match firm {
        None => 0,
        Some(Firm::Farm) => 1,
        Some(Firm::Clinic) => 2,
        Some(Firm::Market) => 3,
        Some(Firm::EastMarket) => 5,
    }
}

fn read_firm(bytes: &mut &[u8]) -> Result<Option<Firm>, FoodError> {
    match field::<1>(bytes)?[0] {
        0 => Ok(None),
        1 => Ok(Some(Firm::Farm)),
        2 => Ok(Some(Firm::Clinic)),
        3 => Ok(Some(Firm::Market)),
        5 => Ok(Some(Firm::EastMarket)),
        _ => Err(FoodError),
    }
}
