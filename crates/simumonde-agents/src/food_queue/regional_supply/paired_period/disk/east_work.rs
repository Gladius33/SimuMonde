//! Administrative closure of an explicitly transferred native East work owner.
use super::{InvalidFrame, PairedMarketFile, PairedMarketSnapshot, RegionalSupplyFileError, field};
use crate::wage::{
    ClosedWorkAccrual, Firm,
    payroll_checkpoint::{PayrollCheckpoint, PayrollWorkCheckpoint},
};
use simumonde_core::command_checkpoint::CommandSession;
use std::path::Path;

const MAGIC: &[u8; 8] = b"SMPAIR08";
const ROW_BYTES: usize = 12;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct EastWork {
    credits: Vec<f32>,
    remainders: Vec<f64>,
}

impl EastWork {
    fn valid(&self, snapshot: &PairedMarketSnapshot) -> bool {
        self.credits.len() == snapshot.assignments.len()
            && self.remainders.len() == snapshot.assignments.len()
            && !snapshot.payroll.accounts[1].liquidating
            && self
                .credits
                .iter()
                .zip(&snapshot.assignments)
                .all(|(&c, &job)| {
                    (0.0..=87_600.0).contains(&c)
                        && (c == 0.0
                            || (snapshot.policy.east_open && job == Some(Firm::EastMarket)))
                })
            && self.remainders.iter().all(|r| (0.0..400.0).contains(r))
    }
}

impl PairedMarketFile {
    /// Move the quiescent East work authority into a fresh paired file.
    /// The caller must retire the previous work controller and any live
    /// checkpoint backing it before using the paired authority. Consuming
    /// the Rust value does not remove a separate file. Its payroll snapshot
    /// must exactly match the supplied pair; a second payroll is not stored.
    pub fn create_with_east_work(
        path: &Path,
        snapshot: PairedMarketSnapshot,
        transferred: PayrollWorkCheckpoint,
    ) -> Result<Self, RegionalSupplyFileError> {
        let path = super::verified_path(path)?;
        let state = snapshot.validated()?;
        if transferred.firm != Firm::EastMarket
            || transferred.payroll != state.payroll
            || !state.policy.east_open
            || !state.assignments.contains(&Some(Firm::EastMarket))
        {
            return Err(InvalidFrame);
        }
        let (credits, remainders) = transferred.work_seconds();
        let east_work = EastWork {
            credits: credits.to_vec(),
            remainders: remainders.to_vec(),
        };
        let published = wrap(super::encode(&state)?, &state, Some(&east_work))?;
        CommandSession::create(&path, published.clone())?;
        Ok(Self {
            path: Some(path),
            state,
            customers: None,
            production: None,
            travel: None,
            east_work: Some(east_work),
            published,
        })
    }

    /// East administrative closure at the current, explicitly guarded
    /// paired phase. The original debtor receives accrued wages and keeps
    /// sub-unit time. This does not pay money or change jobs or other
    /// movement/activity owners. A repeated close cannot book work again.
    pub fn close_east_work(
        &mut self,
        expected: super::super::PairedMarketPhase,
    ) -> Result<Vec<ClosedWorkAccrual>, RegionalSupplyFileError> {
        if self.state.phase != expected {
            return Err(super::StalePeriod);
        }
        if self.travel.is_some() || !self.state.policy.east_open {
            return Err(InvalidFrame);
        }
        let mut work = self.east_work.clone().ok_or(InvalidFrame)?;
        let mut next = self.state.clone();
        let (mut claims, debtors, wallets) = next.payroll_owners()?;
        let slots: Vec<_> = work
            .credits
            .iter()
            .enumerate()
            .filter_map(|(slot, &seconds)| (seconds > 0.0).then_some(slot))
            .collect();
        let report = claims
            .close_work(
                Firm::EastMarket,
                &mut work.credits,
                &mut work.remainders,
                &slots,
            )
            .map_err(|_| InvalidFrame)?;
        next.payroll =
            PayrollCheckpoint::capture(&claims, &debtors, &wallets).map_err(|_| InvalidFrame)?;
        next.policy.east_open = false;
        self.commit_east_work(
            next,
            self.customers.clone(),
            self.production,
            None,
            Some(work),
        )?;
        Ok(report)
    }

    /// Read only the work projection, not a second payroll or wallet column.
    pub fn east_work_columns(&self) -> Option<(&[f32], &[f64])> {
        self.east_work
            .as_ref()
            .map(|w| (w.credits.as_slice(), w.remainders.as_slice()))
    }
}

pub(super) fn wrap(
    base: Vec<u8>,
    snapshot: &PairedMarketSnapshot,
    work: Option<&EastWork>,
) -> Result<Vec<u8>, RegionalSupplyFileError> {
    let Some(work) = work else {
        return Ok(base);
    };
    if !work.valid(snapshot) {
        return Err(InvalidFrame);
    }
    let len = u32::try_from(work.credits.len()).map_err(|_| InvalidFrame)?;
    let mut bytes =
        Vec::with_capacity(MAGIC.len() + 4 + ROW_BYTES * work.credits.len() + base.len());
    bytes.extend_from_slice(MAGIC);
    bytes.extend_from_slice(&len.to_le_bytes());
    for (&credit, &remainder) in work.credits.iter().zip(&work.remainders) {
        bytes.extend_from_slice(&credit.to_le_bytes());
        bytes.extend_from_slice(&remainder.to_le_bytes());
    }
    bytes.extend_from_slice(&base);
    Ok(bytes)
}

pub(super) fn unwrap(raw: &[u8]) -> Result<(&[u8], Option<EastWork>), RegionalSupplyFileError> {
    let Some(mut raw) = raw.strip_prefix(MAGIC) else {
        return Ok((raw, None));
    };
    let count = u32::from_le_bytes(field(&mut raw)?) as usize;
    if count > crate::MAX_AGENTS {
        return Err(InvalidFrame);
    }
    let (mut rows, base) = raw
        .split_at_checked(count * ROW_BYTES)
        .ok_or(InvalidFrame)?;
    let mut work = EastWork {
        credits: Vec::with_capacity(count),
        remainders: Vec::with_capacity(count),
    };
    for _ in 0..count {
        work.credits.push(f32::from_le_bytes(field(&mut rows)?));
        work.remainders.push(f64::from_le_bytes(field(&mut rows)?));
    }
    Ok((base, Some(work)))
}
