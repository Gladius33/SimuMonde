use super::{
    FoodContinuity, FoodContinuityPolicy, FoodContinuityState, FoodRescueCustomer,
    FoodRescuePurchase,
};
use crate::food_queue::{
    FoodAid, FoodBuyer, FoodError, FoodHousehold, FoodMarket, MAX_ACCOUNT_VALUE, WholesaleSupplier,
};
use crate::wage::claim_index::PayrollReserves;
use simumonde_core::{command_checkpoint, command_receipts::CommandReceipts};
use std::path::Path;

const MAGIC: &[u8; 8] = b"SMRSCU01";
const FIXED: usize = MAGIC.len() + 3 + 8 * 7 + 2 + 1;
const MARKET: usize = 8 * 4 + 2;
const HOUSEHOLD: usize = 2 + 1;

#[derive(Debug)]
pub enum FoodRescueFileError {
    State(FoodError),
    Storage(command_checkpoint::CheckpointError),
    UnexpectedReceipts,
}

impl From<FoodError> for FoodRescueFileError {
    fn from(error: FoodError) -> Self {
        Self::State(error)
    }
}

impl From<command_checkpoint::CheckpointError> for FoodRescueFileError {
    fn from(error: command_checkpoint::CheckpointError) -> Self {
        Self::Storage(error)
    }
}

/// Entire native rescue action's financial slice. Payroll provision and
/// administrative authorization are external inputs, not stored decisions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FoodRescueCheckpoint {
    pub continuity: FoodContinuityState,
    pub supplier: WholesaleSupplier,
    pub buyer: FoodBuyer,
    pub household: Option<FoodHousehold>,
    pub aid: FoodAid,
}

impl FoodRescueCheckpoint {
    fn validate(&self) -> Result<(), FoodError> {
        FoodContinuity::from_checkpoint(self.continuity)?;
        if self.aid.treasury != self.continuity.treasury
            || self.aid.spent > 120
            || self.aid.household_transfers > MAX_ACCOUNT_VALUE
            || self.supplier.cash > MAX_ACCOUNT_VALUE
            || self.supplier.stock > MAX_ACCOUNT_VALUE
            || self.buyer.hunger > 100
            || self
                .household
                .is_some_and(|household| household.trust > 100)
        {
            return Err(FoodError);
        }
        Ok(())
    }

    /// Save this validated native slice, without changing any live account.
    /// Use a private local directory and serialize writers. This does not
    /// claim abrupt power-loss recovery or whole-World compatibility.
    pub fn save_file(&self, path: &Path) -> Result<(), FoodRescueFileError> {
        self.validate()?;
        command_checkpoint::save(path, &self.encode(), &CommandReceipts::default())?;
        Ok(())
    }

    pub fn load_file(path: &Path) -> Result<Self, FoodRescueFileError> {
        let file = command_checkpoint::load(path)?;
        if !file.receipts.is_empty() {
            return Err(FoodRescueFileError::UnexpectedReceipts);
        }
        Ok(Self::decode(&file.state)?)
    }

    /// Commit rescue, procurement and the first sale as one checkpoint.
    /// The caller owns a single writer and the in-memory state supplied here.
    /// If business rules refuse the action, no file is written; if writing
    /// fails, none of the staged account changes is published to the caller.
    pub fn commit_rescue(
        &mut self,
        path: &Path,
        policy: FoodContinuityPolicy,
        reserves: &PayrollReserves,
    ) -> Result<Option<FoodRescuePurchase>, FoodRescueFileError> {
        self.validate()?;
        let mut candidate = *self;
        let mut owner = FoodContinuity::from_checkpoint(candidate.continuity)?;
        let result = owner.rescue_and_sell_east(
            policy,
            &mut candidate.supplier,
            reserves,
            FoodRescueCustomer {
                buyer: &mut candidate.buyer,
                household: candidate.household.as_mut(),
                aid: &mut candidate.aid,
            },
        )?;
        if result.is_some() {
            candidate.continuity = owner.checkpoint();
            candidate.save_file(path)?;
            *self = candidate;
        }
        Ok(result)
    }

    fn encode(&self) -> Vec<u8> {
        let c = self.continuity;
        let mut data = Vec::with_capacity(FIXED + MARKET + HOUSEHOLD);
        data.extend_from_slice(MAGIC);
        data.extend_from_slice(&[
            u8::from(c.east.is_some()),
            u8::from(c.east_suspended),
            u8::from(self.household.is_some()),
        ]);
        for value in [
            c.treasury,
            c.rescue_spent,
            c.public_ledger_seq,
            self.supplier.stock,
            self.supplier.cash,
            self.aid.spent,
            self.aid.household_transfers,
        ] {
            data.extend_from_slice(&value.to_le_bytes());
        }
        data.extend_from_slice(&self.buyer.wallet.to_le_bytes());
        data.push(self.buyer.hunger);
        if let Some(east) = c.east {
            for value in [east.cash, east.stock, east.ledger_seq, east.sales] {
                data.extend_from_slice(&value.to_le_bytes());
            }
            data.extend_from_slice(&east.price.to_le_bytes());
        }
        if let Some(household) = self.household {
            data.extend_from_slice(&household.partner_wallet.to_le_bytes());
            data.push(household.trust);
        }
        data
    }

    fn decode(data: &[u8]) -> Result<Self, FoodError> {
        let mut body = data.strip_prefix(MAGIC).ok_or(FoodError)?;
        let east_present = flag(&mut body)?;
        let east_suspended = flag(&mut body)?;
        let household_present = flag(&mut body)?;
        if data.len()
            != FIXED
                + usize::from(east_present) * MARKET
                + usize::from(household_present) * HOUSEHOLD
        {
            return Err(FoodError);
        }

        let treasury = u64::from_le_bytes(field(&mut body)?);
        let rescue_spent = u64::from_le_bytes(field(&mut body)?);
        let public_ledger_seq = u64::from_le_bytes(field(&mut body)?);
        let supplier = WholesaleSupplier {
            stock: u64::from_le_bytes(field(&mut body)?),
            cash: u64::from_le_bytes(field(&mut body)?),
        };
        let aid = FoodAid {
            treasury,
            spent: u64::from_le_bytes(field(&mut body)?),
            household_transfers: u64::from_le_bytes(field(&mut body)?),
        };
        let buyer = FoodBuyer {
            wallet: u16::from_le_bytes(field(&mut body)?),
            hunger: field::<1>(&mut body)?[0],
        };
        let east = if east_present {
            Some(FoodMarket {
                cash: u64::from_le_bytes(field(&mut body)?),
                stock: u64::from_le_bytes(field(&mut body)?),
                ledger_seq: u64::from_le_bytes(field(&mut body)?),
                sales: u64::from_le_bytes(field(&mut body)?),
                price: u16::from_le_bytes(field(&mut body)?),
            })
        } else {
            None
        };
        let household = if household_present {
            Some(FoodHousehold {
                partner_wallet: u16::from_le_bytes(field(&mut body)?),
                trust: field::<1>(&mut body)?[0],
            })
        } else {
            None
        };
        let checkpoint = Self {
            continuity: FoodContinuityState {
                treasury,
                rescue_spent,
                public_ledger_seq,
                east,
                east_suspended,
            },
            supplier,
            buyer,
            household,
            aid,
        };
        checkpoint.validate()?;
        Ok(checkpoint)
    }
}

fn field<const N: usize>(body: &mut &[u8]) -> Result<[u8; N], FoodError> {
    let (a, rest) = body.split_first_chunk().ok_or(FoodError)?;
    *body = rest;
    Ok(*a)
}

fn flag(body: &mut &[u8]) -> Result<bool, FoodError> {
    match field::<1>(body)?[0] {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err(FoodError),
    }
}
