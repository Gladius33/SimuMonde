//! Atomic publication of native command state and receipts. No storage format
//! or transport is implied; the caller owns the durable commit.
use crate::command_receipts::{CommandDigest, CommandReceipts, ReceiptError};

#[derive(Debug, PartialEq, Eq)]
pub enum CommandOutcome<R> {
    Applied(R),
    Replayed(R),
}

#[derive(Debug, PartialEq, Eq)]
pub enum CommandError<ApplyError, PersistError> {
    Receipt(ReceiptError),
    Apply(ApplyError),
    Persist(PersistError),
}

/// Runs a command against an isolated copy, then publishes state and its
/// receipt together only once persistence succeeds. Replay bypasses both
/// callbacks, including after restoration of the receipts.
///
/// `S::clone` must produce independent mutable command state. Both callbacks
/// must avoid side effects outside that state, except for the single durable
/// commit in `persist`. If persistence reports an error, it must not have
/// published either candidate. An ambiguous durability failure requires
/// recovery at the storage layer before accepting further commands.
pub fn execute<S, R, A, P>(
    state: &mut S,
    receipts: &mut CommandReceipts<R>,
    key: &str,
    digest: CommandDigest,
    apply: impl FnOnce(&mut S) -> Result<R, A>,
    persist: impl FnOnce(&S, &CommandReceipts<R>) -> Result<(), P>,
) -> Result<CommandOutcome<R>, CommandError<A, P>>
where
    S: Clone,
    R: Clone,
{
    if let Some(result) = receipts
        .lookup(key, digest)
        .map_err(CommandError::Receipt)?
    {
        return Ok(CommandOutcome::Replayed(result.clone()));
    }

    let mut candidate = state.clone();
    let result = apply(&mut candidate).map_err(CommandError::Apply)?;
    let mut candidate_receipts = receipts.clone();
    candidate_receipts
        .record_success(key, digest, result.clone())
        .map_err(CommandError::Receipt)?;
    persist(&candidate, &candidate_receipts).map_err(CommandError::Persist)?;
    *state = candidate;
    *receipts = candidate_receipts;
    Ok(CommandOutcome::Applied(result))
}
