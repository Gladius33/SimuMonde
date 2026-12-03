//! Operator commands only for the already transferred standalone East owner.
use simumonde_agents::food_queue::regional_supply::PairedMarketFile;
use std::{ffi::OsStr, path::Path};

#[derive(PartialEq, Eq)]
struct Frontier {
    period: u64,
    observed: u64,
    revision: u64,
}

fn inspect(path: &Path) -> Result<(PairedMarketFile, Frontier), String> {
    use simumonde_core::command_checkpoint;
    let owner = PairedMarketFile::open(path)
        .map_err(|error| format!("cannot open published paired work owner: {error:?}"))?;
    owner
        .east_work_columns()
        .ok_or("no transferred East work authority in this file")?;
    let state = command_checkpoint::load(path)
        .map_err(|error| format!("cannot read paired work frontier: {error:?}"))?;
    let revision = state
        .state
        .iter()
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, &byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
        });
    let phase = owner.snapshot().phase;
    Ok((
        owner,
        Frontier {
            period: phase.last_period,
            observed: phase.observed_through,
            revision,
        },
    ))
}

fn row(owner: &PairedMarketFile, frontier: Frontier) {
    println!(
        "east-work\t{}\t{}\t{}\t{:016x}",
        if owner.snapshot().policy.east_open {
            "open"
        } else {
            "closed"
        },
        frontier.period,
        frontier.observed,
        frontier.revision
    );
}

pub(super) fn status(path: &Path) -> Result<(), String> {
    let (owner, frontier) = inspect(path)?;
    row(&owner, frontier);
    Ok(())
}

pub(super) fn act(
    path: &Path,
    period: &OsStr,
    observed: &OsStr,
    revision: &OsStr,
    close: bool,
) -> Result<(), String> {
    let decimal = |text: &OsStr| text.to_str().and_then(|value| value.parse::<u64>().ok());
    let expected = Frontier {
        period: decimal(period).ok_or("expected decimal last-period frontier")?,
        observed: decimal(observed).ok_or("expected decimal observed-through frontier")?,
        revision: revision
            .to_str()
            .filter(|value| value.len() == 16)
            .and_then(|value| u64::from_str_radix(value, 16).ok())
            .ok_or("expected 16-digit revision from east-work-status")?,
    };
    let (mut owner, actual) = inspect(path)?;
    if expected != actual {
        return Err("stale East work frontier; inspect the published owner again".into());
    }
    let phase = owner.snapshot().phase;
    if close {
        if !owner.snapshot().policy.east_open {
            return Err("East work is already closed".into());
        }
        let accruals = owner
            .close_east_work(phase)
            .map_err(|error| format!("East work not closed: {error:?}"))?;
        let booked: u64 = accruals.iter().map(|row| row.accrued).sum();
        println!("closed-east-work\t{}\t{booked}", accruals.len());
    } else {
        if owner.snapshot().policy.east_open {
            return Err("East work must be closed before this payroll continuation".into());
        }
        let next = phase
            .last_period
            .checked_add(300)
            .ok_or("next due period overflow")?;
        let posted = owner
            .advance(next)
            .map_err(|error| format!("closed East period not posted: {error:?}"))?
            .ok_or("closed East period did not advance")?;
        println!(
            "closed-east-period\t{}\t{}\t{}",
            posted.period_end, posted.wages[1], posted.procurement[1].quantity
        );
    }
    Ok(())
}
