use super::{
    FoodMarket, MarketBranch, RegionalRestock, RegionalSupply, RegionalSupplyCheckpoint,
    RegionalSupplyError, WholesaleSupplier,
};
use crate::road::{ROAD_EDGES, RoadClosureCheckpoint};
use crate::wage::claim_index::PayrollReserves;
use simumonde_core::{command_checkpoint, command_receipts::CommandReceipts};
use std::path::Path;

const MAGIC: &[u8; 8] = b"SMRSUP01";
const FIXED: usize = MAGIC.len() + 1 + 1 + 8 + 7 * 8 + 2 + 2 + 1;

#[derive(Debug)]
pub enum RegionalSupplyFileError {
    State(RegionalSupplyError),
    Storage(command_checkpoint::CheckpointError),
    InvalidFrame,
    UnexpectedReceipts,
    StalePeriod,
}

impl From<RegionalSupplyError> for RegionalSupplyFileError {
    fn from(error: RegionalSupplyError) -> Self {
        Self::State(error)
    }
}

impl From<command_checkpoint::CheckpointError> for RegionalSupplyFileError {
    fn from(error: command_checkpoint::CheckpointError) -> Self {
        Self::Storage(error)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShipmentPeriod {
    Applied(RegionalRestock),
    AlreadyCommitted,
}

/// Native single-writer restart owner for one freight corridor. A caller
/// supplies monotonically increasing period identities, not wall-clock time.
/// This file does not describe the complete legacy world or its causal log.
pub struct RegionalSupplyFile {
    supply: RegionalSupply,
    last_period: Option<u64>,
}

impl RegionalSupplyFile {
    pub fn new(saved: RegionalSupplyCheckpoint) -> Result<Self, RegionalSupplyFileError> {
        Ok(Self {
            supply: RegionalSupply::from_checkpoint(saved)?,
            last_period: None,
        })
    }

    pub fn checkpoint(&self) -> RegionalSupplyCheckpoint {
        self.supply.checkpoint()
    }

    pub fn last_period(&self) -> Option<u64> {
        self.last_period
    }

    pub fn supply_route(&self) -> Result<Vec<u8>, RegionalSupplyFileError> {
        Ok(self.supply.supply_route()?)
    }

    pub fn save_file(&self, path: &Path) -> Result<(), RegionalSupplyFileError> {
        let state = self.supply.checkpoint();
        let data = encode(&state, self.last_period);
        command_checkpoint::save(path, &data, &CommandReceipts::default())?;
        Ok(())
    }

    pub fn open_file(path: &Path) -> Result<Self, RegionalSupplyFileError> {
        let container = command_checkpoint::load(path)?;
        if !container.receipts.is_empty() {
            return Err(RegionalSupplyFileError::UnexpectedReceipts);
        }
        let (saved, last_period) = decode(&container.state)?;
        Ok(Self {
            supply: RegionalSupply::from_checkpoint(saved)?,
            last_period,
        })
    }

    /// Edit a live closure durably without consuming a shipment period.
    pub fn set_closed_and_save(
        &mut self,
        path: &Path,
        a: u8,
        b: u8,
        closed: bool,
    ) -> Result<bool, RegionalSupplyFileError> {
        let mut next = Self {
            supply: RegionalSupply::from_checkpoint(self.supply.checkpoint())?,
            last_period: self.last_period,
        };
        let changed = next.supply.set_closed(a, b, closed)?;
        if changed {
            next.save_file(path)?;
            *self = next;
        }
        Ok(changed)
    }

    /// Commit real market/farm accounts, road state and one period marker.
    /// A blocked-but-observed attempt consumes that period as well; retries
    /// return AlreadyCommitted without changing cash, stock or shortages.
    /// Storage failure leaves the live state unchanged and permits retry.
    pub fn restock_and_save(
        &mut self,
        path: &Path,
        period: u64,
        farm_open: bool,
        market_open: bool,
        payroll: &PayrollReserves,
    ) -> Result<ShipmentPeriod, RegionalSupplyFileError> {
        if let Some(last) = self.last_period {
            if period == last {
                return Ok(ShipmentPeriod::AlreadyCommitted);
            }
            if period < last {
                return Err(RegionalSupplyFileError::StalePeriod);
            }
        }
        let mut next = Self {
            supply: RegionalSupply::from_checkpoint(self.supply.checkpoint())?,
            last_period: Some(period),
        };
        let result = next.supply.restock(farm_open, market_open, payroll)?;
        next.save_file(path)?;
        *self = next;
        Ok(ShipmentPeriod::Applied(result))
    }
}

pub(super) fn encode(saved: &RegionalSupplyCheckpoint, last_period: Option<u64>) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(FIXED + 2 * saved.closures.closed_edges.len());
    bytes.extend_from_slice(MAGIC);
    bytes.push(match saved.branch {
        MarketBranch::Central => 1,
        MarketBranch::East => 2,
    });
    bytes.push(u8::from(last_period.is_some()));
    for value in [
        last_period.unwrap_or(0),
        saved.farm.cash,
        saved.farm.stock,
        saved.market.cash,
        saved.market.stock,
        saved.market.ledger_seq,
        saved.market.sales,
        saved.blocked_periods,
    ] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes.extend_from_slice(&saved.market.price.to_le_bytes());
    bytes.extend_from_slice(&saved.closures.version.to_le_bytes());
    bytes.push(saved.closures.closed_edges.len() as u8);
    for &(a, b) in &saved.closures.closed_edges {
        bytes.extend_from_slice(&[a, b]);
    }
    bytes
}

pub(super) fn decode(
    data: &[u8],
) -> Result<(RegionalSupplyCheckpoint, Option<u64>), RegionalSupplyFileError> {
    use RegionalSupplyFileError::InvalidFrame;
    let mut bytes = data.strip_prefix(MAGIC).ok_or(InvalidFrame)?;
    let branch = match field::<1>(&mut bytes)?[0] {
        1 => MarketBranch::Central,
        2 => MarketBranch::East,
        _ => return Err(InvalidFrame),
    };
    let period_present = field::<1>(&mut bytes)?[0];
    let encoded_period = u64::from_le_bytes(field(&mut bytes)?);
    let last_period = match period_present {
        0 if encoded_period == 0 => None,
        1 => Some(encoded_period),
        _ => return Err(InvalidFrame),
    };
    let farm = WholesaleSupplier {
        cash: u64::from_le_bytes(field(&mut bytes)?),
        stock: u64::from_le_bytes(field(&mut bytes)?),
    };
    let cash = u64::from_le_bytes(field(&mut bytes)?);
    let stock = u64::from_le_bytes(field(&mut bytes)?);
    let ledger_seq = u64::from_le_bytes(field(&mut bytes)?);
    let sales = u64::from_le_bytes(field(&mut bytes)?);
    let blocked_periods = u64::from_le_bytes(field(&mut bytes)?);
    let price = u16::from_le_bytes(field(&mut bytes)?);
    let version = u16::from_le_bytes(field(&mut bytes)?);
    let n = usize::from(field::<1>(&mut bytes)?[0]);
    if n > ROAD_EDGES.len() || bytes.len() != 2 * n {
        return Err(InvalidFrame);
    }
    let closed_edges = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|p| (p[0], p[1]))
        .collect();
    Ok((
        RegionalSupplyCheckpoint {
            branch,
            farm,
            market: FoodMarket {
                cash,
                stock,
                price,
                ledger_seq,
                sales,
            },
            closures: RoadClosureCheckpoint {
                version,
                closed_edges,
            },
            blocked_periods,
        },
        last_period,
    ))
}

fn field<const N: usize>(data: &mut &[u8]) -> Result<[u8; N], RegionalSupplyFileError> {
    let (a, rest) = data
        .split_first_chunk()
        .ok_or(RegionalSupplyFileError::InvalidFrame)?;
    *data = rest;
    Ok(*a)
}
