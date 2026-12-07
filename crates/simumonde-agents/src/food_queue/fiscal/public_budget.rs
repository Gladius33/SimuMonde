//! Coordinate the four historical public appropriations at one day boundary.
//! These are spending ceilings, not money or a replacement for service owners.
use super::{DAY_SECONDS, EssentialAidBudget, EssentialPayrollPeriod, FiscalLedger, FoodError};
use crate::food_queue::{FoodAid, MAX_ACCOUNT_VALUE, continuity::FoodContinuity};

const CEILING: u64 = 120;
const MAGIC: &[u8; 8] = b"SMPBUD01";

pub struct PublicBudgetAccounts<'a> {
    /// Service treasury mirrors must already agree with the fiscal owner.
    pub fiscal: &'a FiscalLedger,
    pub food: &'a mut FoodAid,
    pub rescue: &'a mut FoodContinuity,
    pub essential: &'a mut EssentialPayrollPeriod,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PublicBudgetSnapshot {
    day: u64,
    /// Stable Food, Rescue, Farm, Clinic ordering.
    spent: [u64; 4],
}

impl PublicBudgetSnapshot {
    /// Import integer tokens already validated by the caller's JSON parser.
    /// An absent epoch means the save's current day, not the beginning of
    /// history. Absence of an allowance defaults to zero independently.
    /// JSON null and noninteger values must be rejected before this call.
    pub fn from_legacy(
        world_seconds: u64,
        day: Option<u64>,
        food: Option<u64>,
        rescue: Option<u64>,
        essential: Option<[u64; 2]>,
    ) -> Result<Self, FoodError> {
        let [farm, clinic] = essential.unwrap_or_default();
        Self::checked(
            world_seconds,
            day.unwrap_or(world_seconds / DAY_SECONDS),
            [
                food.unwrap_or_default(),
                rescue.unwrap_or_default(),
                farm,
                clinic,
            ],
        )
    }

    fn checked(world_seconds: u64, day: u64, spent: [u64; 4]) -> Result<Self, FoodError> {
        if day > world_seconds / DAY_SECONDS || spent.into_iter().any(|value| value > CEILING) {
            return Err(FoodError);
        }
        Ok(Self { day, spent })
    }

    pub fn day(self) -> u64 {
        self.day
    }

    pub fn spent(self) -> [u64; 4] {
        self.spent
    }

    /// Fixed-size little-endian component record. No fiscal cash, service
    /// accounts, authority metadata or corruption checksum resides here.
    pub fn encode(self) -> [u8; 48] {
        let mut bytes = [0; 48];
        bytes[..MAGIC.len()].copy_from_slice(MAGIC);
        for (field, value) in bytes[MAGIC.len()..]
            .as_chunks_mut::<8>()
            .0
            .iter_mut()
            .zip(std::iter::once(self.day).chain(self.spent))
        {
            field.copy_from_slice(&value.to_le_bytes());
        }
        bytes
    }

    pub fn decode(bytes: &[u8], world_seconds: u64) -> Result<Self, FoodError> {
        let bytes = bytes.strip_prefix(MAGIC).ok_or(FoodError)?;
        let fields: [u8; 40] = bytes.try_into().map_err(|_| FoodError)?;
        let [day, food, rescue, farm, clinic] = std::array::from_fn(|i| {
            u64::from_le_bytes(fields[8 * i..8 * (i + 1)].try_into().unwrap())
        });
        Self::checked(world_seconds, day, [food, rescue, farm, clinic])
    }
}

/// Budget state is read from existing service owners; only the common day is
/// kept here. A composed operator calls renewal before running any budgeted
/// service for that economic boundary, rather than renewing a single one.
pub struct PublicBudgetEpoch(u64);

impl PublicBudgetAccounts<'_> {
    fn verify_treasury(&self) -> Result<(), FoodError> {
        let treasury = self.fiscal.checkpoint().treasury;
        if self.food.treasury != treasury
            || self.rescue.checkpoint().treasury != treasury
            || self.food.household_transfers > MAX_ACCOUNT_VALUE
        {
            return Err(FoodError);
        }
        Ok(())
    }
}

impl PublicBudgetEpoch {
    #[cfg(feature = "navigation")]
    pub(super) fn stage(&self) -> Self {
        Self(self.0)
    }

    pub fn restore(
        now: u64,
        saved: PublicBudgetSnapshot,
        accounts: PublicBudgetAccounts<'_>,
    ) -> Result<Self, FoodError> {
        accounts.verify_treasury()?;
        let [food, rescue, farm, clinic] = saved.spent;
        let essential = EssentialPayrollPeriod::from_snapshot(
            saved.day,
            EssentialAidBudget::from_spent(farm, clinic)?,
            now,
        )?;
        let mut rescue_state = accounts.rescue.checkpoint();
        rescue_state.rescue_spent = rescue;
        let continuity = FoodContinuity::from_checkpoint(rescue_state)?;

        accounts.food.spent = food;
        *accounts.rescue = continuity;
        *accounts.essential = essential;
        Ok(Self(saved.day))
    }

    /// Capture all allowances from the current service owners, rejecting
    /// mismatched mirrors or a service independently advanced to another day.
    pub fn checkpoint(
        &self,
        world_seconds: u64,
        accounts: &PublicBudgetAccounts<'_>,
    ) -> Result<PublicBudgetSnapshot, FoodError> {
        accounts.verify_treasury()?;
        let (day, essential) = accounts.essential.snapshot();
        if self.0 != day {
            return Err(FoodError);
        }
        let [farm, clinic] = essential.spent();
        PublicBudgetSnapshot::checked(
            world_seconds,
            day,
            [
                accounts.food.spent,
                accounts.rescue.checkpoint().rescue_spent,
                farm,
                clinic,
            ],
        )
    }

    /// Renew without moving any assets or applying missed days repeatedly.
    /// The caller orders this before service processing, taxes or payroll.
    pub fn renew(
        &mut self,
        world_seconds: u64,
        accounts: PublicBudgetAccounts<'_>,
    ) -> Result<bool, FoodError> {
        let day = world_seconds / DAY_SECONDS;
        // A historical same- or past-day renewal is a no-op. Still validate
        // the active owners against the active epoch, not the stale request.
        self.checkpoint(world_seconds.max(self.0 * DAY_SECONDS), &accounts)?;
        if day <= self.0 {
            return Ok(false);
        }
        let next = PublicBudgetSnapshot::checked(world_seconds, day, [0; 4])?;
        *self = Self::restore(world_seconds, next, accounts)?;
        Ok(true)
    }
}
