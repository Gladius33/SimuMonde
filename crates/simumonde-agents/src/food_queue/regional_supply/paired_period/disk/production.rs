//! Versioned periodic crop posting with the single shared supplier stock.
use super::{InvalidFrame, PairedMarketFile, PairedMarketSnapshot, RegionalSupplyFileError, field};
use crate::{food_queue::MAX_ACCOUNT_VALUE, work::FarmProduction};

const MAGIC: &[u8; 8] = b"SMPAIR05";
const STOCK_LIMIT: u64 = 20_000;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PairedFarmProduction {
    pub total_produced: u64,
    pub yield_multiplier: f64,
}

impl PairedFarmProduction {
    fn valid(self, economy: &PairedMarketSnapshot) -> bool {
        (0.5..=2.0).contains(&self.yield_multiplier)
            && self.total_produced <= MAX_ACCOUNT_VALUE
            && economy.farm.stock <= STOCK_LIMIT
    }

    pub(super) fn stage_period(
        &mut self,
        economy: &mut PairedMarketSnapshot,
        now: u64,
    ) -> Result<(), RegionalSupplyFileError> {
        let period = super::super::PERIOD_SECONDS;
        let due = economy.phase.last_period.checked_add(period);
        if now < economy.phase.observed_through
            || due.is_none_or(|due| now < due || now - due >= period)
        {
            // The paired phase validator owns stale/multiple-period refusal.
            return Ok(());
        }
        let mut staged = FarmProduction {
            stock: economy.farm.stock,
            produced: self.total_produced,
        };
        let farmers = (economy.payroll.wallets.len() * 2 / 7) as u32;
        staged
            .periodic(farmers, self.yield_multiplier, economy.policy.farm_open)
            .map_err(|_| InvalidFrame)?;
        economy.farm.stock = staged.stock;
        self.total_produced = staged.produced;
        Ok(())
    }
}

impl PairedMarketFile {
    pub fn farm_production(&self) -> Option<PairedFarmProduction> {
        self.production
    }

    /// Bind the known bounded mod multiplier and already recorded total.
    /// The native FarmProduction rules stage periodic crops immediately
    /// before the paired posting, never when reopening or observing early.
    /// There is one farm stock column, used by both procurement branches.
    /// Weather is descriptive in the archived production formula. No worker
    /// accrual, automatic weather effect or new cash is created here.
    pub fn attach_farm_production(
        &mut self,
        production: PairedFarmProduction,
    ) -> Result<(), RegionalSupplyFileError> {
        if self.production.is_some() || !production.valid(&self.state) {
            return Err(InvalidFrame);
        }
        self.commit_production(self.state.clone(), self.customers.clone(), Some(production))
    }
}

pub(super) fn wrap_owner(
    base: Vec<u8>,
    snapshot: &PairedMarketSnapshot,
    production: Option<PairedFarmProduction>,
) -> Result<Vec<u8>, RegionalSupplyFileError> {
    let Some(production) = production else {
        return Ok(base);
    };
    if !production.valid(snapshot) {
        return Err(InvalidFrame);
    }
    let mut bytes = Vec::with_capacity(MAGIC.len() + 16 + base.len());
    bytes.extend_from_slice(MAGIC);
    bytes.extend_from_slice(&production.total_produced.to_le_bytes());
    bytes.extend_from_slice(&production.yield_multiplier.to_le_bytes());
    bytes.extend_from_slice(&base);
    Ok(bytes)
}

pub(super) fn unwrap_owner(
    body: &[u8],
) -> Result<(&[u8], Option<PairedFarmProduction>), RegionalSupplyFileError> {
    let Some(mut inside) = body.strip_prefix(MAGIC) else {
        return Ok((body, None));
    };
    let production = PairedFarmProduction {
        total_produced: u64::from_le_bytes(field(&mut inside)?),
        yield_multiplier: f64::from_le_bytes(field(&mut inside)?),
    };
    // decode_owner accepts only a base V1–V4, not a second V5 wrapper.
    Ok((inside, Some(production)))
}
