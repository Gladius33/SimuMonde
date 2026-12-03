//! Single-writer restart of a scoped farm liquidation, not World persistence.
use super::{
    FarmLiquidation, FarmLiquidationAccounts, RegionalSupply, RegionalSupplyCheckpoint,
    RegionalSupplyFileError, disk,
};
use crate::{
    food_queue::fiscal::{FiscalLedger, PublicLiquidationCheckpoint},
    wage::{
        Firm,
        claim_index::{ClaimIndex, ClosedPayrollWork, PayrollSettlement},
        payroll_checkpoint::{PayrollCheckpoint, PayrollWorkCheckpoint, PayrollWorkColumns},
    },
};
use simumonde_core::{command_checkpoint, command_receipts::CommandReceipts};
use std::path::Path;

const LIQUIDATING: &[u8; 8] = b"SMRLIQ01";
const DISSOLVED: &[u8; 8] = b"SMRLIQ02";
use RegionalSupplyFileError::{InvalidFrame, StalePeriod};

pub struct FarmLiquidationSnapshot<'a> {
    pub accounts: &'a [PayrollSettlement],
    pub claims: &'a ClaimIndex,
    pub credits: &'a [f32],
    pub farm_remainders: &'a [f64],
    pub wallets: &'a [u16],
}

/// A unique increasing operation key. Equal keys are always duplicates,
/// even if supplied with different live policy; use a new key to progress.
pub struct FarmLiquidationAttempt<'a> {
    pub id: u64,
    pub world_seconds: u64,
    pub seller_closed: bool,
    pub buyer_open: bool,
    pub limit: u64,
    pub assignments: &'a [Option<Firm>],
}

#[derive(Debug, Clone, PartialEq)]
pub enum FarmLiquidationWrite {
    AlreadyCommitted,
    Applied(FarmLiquidation),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FarmDissolutionBlocker {
    Employees,
    Stock,
    Cash,
    Arrears,
    AccruedSeconds,
    RemainderSeconds,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FarmDissolution {
    Blocked(Vec<FarmDissolutionBlocker>),
    AlreadyDissolved,
    Dissolved,
}

/// One scoped, single-writer farm estate. A dissolved frame retains the
/// original accounts and payload as its terminal record. Other resource
/// owners must still enforce their own administrative employment lock.
pub struct FarmLiquidationFile {
    supply: RegionalSupply,
    liquidation: PublicLiquidationCheckpoint,
    last_attempt: Option<u64>,
    dissolved: bool,
}

impl FarmLiquidationFile {
    pub fn new(
        supply: RegionalSupplyCheckpoint,
        fiscal: &FiscalLedger,
        world_seconds: u64,
        payroll: FarmLiquidationSnapshot<'_>,
    ) -> Result<Self, RegionalSupplyFileError> {
        Self::from_records(
            supply,
            Self::capture(fiscal, world_seconds, payroll)?,
            None,
            false,
        )
    }

    fn capture(
        fiscal: &FiscalLedger,
        world_seconds: u64,
        snapshot: FarmLiquidationSnapshot<'_>,
    ) -> Result<PublicLiquidationCheckpoint, RegionalSupplyFileError> {
        let public = fiscal.checkpoint();
        FiscalLedger::from_checkpoint(public, world_seconds).map_err(|_| InvalidFrame)?;
        let payroll =
            PayrollCheckpoint::capture(snapshot.claims, snapshot.accounts, snapshot.wallets)
                .map_err(|_| InvalidFrame)?;
        if snapshot.credits.len() != payroll.wallets.len()
            || snapshot.farm_remainders.len() != payroll.wallets.len()
        {
            return Err(InvalidFrame);
        }
        let payroll = PayrollWorkCheckpoint::capture(
            payroll,
            Firm::Farm,
            snapshot.credits.to_vec(),
            snapshot.farm_remainders.to_vec(),
        )
        .map_err(|_| InvalidFrame)?;
        Ok(PublicLiquidationCheckpoint {
            public,
            world_seconds,
            payroll,
        })
    }

    fn from_records(
        supply: RegionalSupplyCheckpoint,
        liquidation: PublicLiquidationCheckpoint,
        last_attempt: Option<u64>,
        dissolved: bool,
    ) -> Result<Self, RegionalSupplyFileError> {
        let accounts = &liquidation.payroll.payroll.accounts;
        if liquidation.payroll.firm != Firm::Farm
            || !accounts.iter().any(|a| {
                a.firm == Firm::Farm && a.liquidating && a.account.cash == supply.farm.cash
            })
            || !accounts
                .iter()
                .any(|a| a.firm == supply.branch.firm() && a.account.cash == supply.market.cash)
        {
            return Err(InvalidFrame);
        }
        // The frame holds the captured estate, not a population roster.
        // For a terminal record verify all persisted debtor-owned blockers.
        // Current job assignments are validated at the transition.
        if dissolved && !dissolution_blockers(&supply, &liquidation, None).is_empty() {
            return Err(InvalidFrame);
        }
        Ok(Self {
            supply: RegionalSupply::from_checkpoint(supply)?,
            liquidation,
            last_attempt,
            dissolved,
        })
    }

    pub fn supply(&self) -> RegionalSupplyCheckpoint {
        self.supply.checkpoint()
    }

    pub fn liquidation(&self) -> &PublicLiquidationCheckpoint {
        &self.liquidation
    }

    pub fn last_attempt(&self) -> Option<u64> {
        self.last_attempt
    }

    pub fn is_dissolved(&self) -> bool {
        self.dissolved
    }

    /// Retire an administratively closed and already liquidating farm only
    /// after every estate asset/obligation is clear. The caller supplies the
    /// same authoritative live assignments used for final payroll. No
    /// money, work, payroll record or stock is adjusted by this transition.
    /// Terminal state is published only after the replacement succeeds.
    pub fn dissolve_and_save(
        &mut self,
        path: &Path,
        seller_closed: bool,
        assignments: &[Option<Firm>],
    ) -> Result<FarmDissolution, RegionalSupplyFileError> {
        if !seller_closed || assignments.len() != self.liquidation.payroll.payroll.wallets.len() {
            return Err(InvalidFrame);
        }
        let supply = self.supply();
        let blockers = dissolution_blockers(&supply, &self.liquidation, Some(assignments));
        if !blockers.is_empty() {
            return Ok(FarmDissolution::Blocked(blockers));
        }
        if self.dissolved {
            return Ok(FarmDissolution::AlreadyDissolved);
        }
        Self::save_records(path, &supply, &self.liquidation, self.last_attempt, true)?;
        self.dissolved = true;
        Ok(FarmDissolution::Dissolved)
    }

    /// The existing staged container gives single-writer ordinary atomic
    /// replacement, not a power-loss journal or authenticated snapshot.
    pub fn save_file(&self, path: &Path) -> Result<(), RegionalSupplyFileError> {
        Self::save_records(
            path,
            &self.supply(),
            &self.liquidation,
            self.last_attempt,
            self.dissolved,
        )
    }

    /// Edit a real freight closure without consuming any liquidation attempt.
    pub fn set_closed_and_save(
        &mut self,
        path: &Path,
        a: u8,
        b: u8,
        closed: bool,
    ) -> Result<bool, RegionalSupplyFileError> {
        let mut next = RegionalSupply::from_checkpoint(self.supply())?;
        let changed = next.set_closed(a, b, closed)?;
        if changed {
            Self::save_records(
                path,
                &next.checkpoint(),
                &self.liquidation,
                self.last_attempt,
                self.dissolved,
            )?;
            self.supply = next;
        }
        Ok(changed)
    }

    fn save_records(
        path: &Path,
        supply: &RegionalSupplyCheckpoint,
        liquidation: &PublicLiquidationCheckpoint,
        marker: Option<u64>,
        dissolved: bool,
    ) -> Result<(), RegionalSupplyFileError> {
        let region = disk::encode(supply, marker);
        let liquidation = liquidation.encode().map_err(|_| InvalidFrame)?;
        let region_len = u16::try_from(region.len()).map_err(|_| InvalidFrame)?;
        let magic = if dissolved { DISSOLVED } else { LIQUIDATING };
        let mut state = Vec::with_capacity(magic.len() + 2 + region.len() + liquidation.len());
        state.extend_from_slice(magic);
        state.extend_from_slice(&region_len.to_le_bytes());
        state.extend_from_slice(&region);
        state.extend_from_slice(&liquidation);
        command_checkpoint::save(path, &state, &CommandReceipts::default())?;
        Ok(())
    }

    pub fn open_file(path: &Path) -> Result<Self, RegionalSupplyFileError> {
        let file = command_checkpoint::load(path)?;
        if !file.receipts.is_empty() {
            return Err(RegionalSupplyFileError::UnexpectedReceipts);
        }
        let (records, dissolved) = if let Some(records) = file.state.strip_prefix(LIQUIDATING) {
            (records, false)
        } else {
            (
                file.state.strip_prefix(DISSOLVED).ok_or(InvalidFrame)?,
                true,
            )
        };
        let (size, records) = records.split_first_chunk().ok_or(InvalidFrame)?;
        let (regional, liquidation) = records
            .split_at_checked(usize::from(u16::from_le_bytes(*size)))
            .ok_or(InvalidFrame)?;
        let (supply, marker) = disk::decode(regional)?;
        let liquidation =
            PublicLiquidationCheckpoint::decode(liquidation).map_err(|_| InvalidFrame)?;
        Self::from_records(supply, liquidation, marker, dissolved)
    }

    /// Advance sale, final payroll and any surplus on one staged owner.
    /// Assignments and physical operating status are required freshly
    /// from the caller. A terminal estate cannot run another liquidation pass.
    pub fn advance_and_save(
        &mut self,
        path: &Path,
        attempt: FarmLiquidationAttempt<'_>,
    ) -> Result<FarmLiquidationWrite, RegionalSupplyFileError> {
        if let Some(last) = self.last_attempt {
            if attempt.id == last {
                return Ok(FarmLiquidationWrite::AlreadyCommitted);
            }
            if attempt.id < last {
                return Err(StalePeriod);
            }
        }
        if self.dissolved {
            return Err(InvalidFrame);
        }
        if attempt.world_seconds < self.liquidation.world_seconds {
            return Err(StalePeriod);
        }

        let saved = &self.liquidation.payroll.payroll;
        let mut accounts = saved.accounts.clone();
        let count = saved.wallets.len();
        let mut wallets = vec![0; count];
        let mut credits = vec![0.0; count];
        let mut farm_remainders = vec![0.0; count];
        let mut claims = ClaimIndex::new(count).map_err(|_| InvalidFrame)?;
        let mut fiscal =
            FiscalLedger::from_checkpoint(self.liquidation.public, self.liquidation.world_seconds)
                .map_err(|_| InvalidFrame)?;
        self.liquidation
            .restore(
                &mut fiscal,
                &mut claims,
                &mut accounts,
                &mut wallets,
                PayrollWorkColumns {
                    firm: Firm::Farm,
                    credits: &mut credits,
                    remainders: &mut farm_remainders,
                },
            )
            .map_err(|_| InvalidFrame)?;

        let (seller, buyer) = find_parties(&mut accounts, self.supply.branch.firm())?;
        let mut supply = RegionalSupply::from_checkpoint(self.supply())?;
        let report = supply.advance_farm_liquidation(
            attempt.seller_closed,
            attempt.buyer_open,
            attempt.limit,
            FarmLiquidationAccounts {
                seller,
                buyer,
                claims: &mut claims,
                fiscal: &mut fiscal,
                work: ClosedPayrollWork {
                    assignments: attempt.assignments,
                    credits: &mut credits,
                    debtor_remainders: &mut farm_remainders,
                    wallets: &mut wallets,
                },
            },
        )?;
        let mut next = Self::new(
            supply.checkpoint(),
            &fiscal,
            attempt.world_seconds,
            FarmLiquidationSnapshot {
                accounts: &accounts,
                claims: &claims,
                credits: &credits,
                farm_remainders: &farm_remainders,
                wallets: &wallets,
            },
        )?;
        next.last_attempt = Some(attempt.id);
        next.save_file(path)?;
        *self = next;
        Ok(FarmLiquidationWrite::Applied(report))
    }
}

fn dissolution_blockers(
    supply: &RegionalSupplyCheckpoint,
    estate: &PublicLiquidationCheckpoint,
    assignments: Option<&[Option<Firm>]>,
) -> Vec<FarmDissolutionBlocker> {
    use FarmDissolutionBlocker::*;
    let (credits, remainders) = estate.payroll.work_seconds();
    let assigned = |firm| firm == Some(Firm::Farm);
    [
        (
            Employees,
            assignments.is_some_and(|jobs| jobs.iter().copied().any(assigned)),
        ),
        (Stock, supply.farm.stock != 0),
        (Cash, supply.farm.cash != 0),
        (
            Arrears,
            estate
                .payroll
                .payroll
                .claims
                .iter()
                .any(|row| row.firm == Firm::Farm),
        ),
        (
            AccruedSeconds,
            assignments.is_some_and(|jobs| {
                jobs.iter()
                    .copied()
                    .zip(credits)
                    .any(|(firm, &seconds)| assigned(firm) && seconds != 0.0)
            }),
        ),
        (
            RemainderSeconds,
            remainders.iter().any(|&seconds| seconds != 0.0),
        ),
    ]
    .into_iter()
    .filter_map(|(blocker, present)| present.then_some(blocker))
    .collect()
}

fn find_parties(
    accounts: &mut [PayrollSettlement],
    buyer: Firm,
) -> Result<(&mut PayrollSettlement, &mut PayrollSettlement), RegionalSupplyFileError> {
    let a = accounts
        .iter()
        .position(|row| row.firm == Firm::Farm)
        .ok_or(InvalidFrame)?;
    let b = accounts
        .iter()
        .position(|row| row.firm == buyer)
        .ok_or(InvalidFrame)?;
    if a < b {
        let (low, high) = accounts.split_at_mut(b);
        Ok((&mut low[a], &mut high[0]))
    } else if b < a {
        let (low, high) = accounts.split_at_mut(a);
        Ok((&mut high[0], &mut low[b]))
    } else {
        Err(InvalidFrame)
    }
}
