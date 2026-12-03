//! Native consistency boundary for a farm modifier and production counters.

use super::{FarmModError, FarmModManifest, FarmModState, FieldValue, normalize};
use crate::work::{FarmProduction, WorkError};
use simumonde_core::{command_checkpoint, command_receipts::CommandReceipts};
use std::path::Path;

const MAGIC: &[u8; 8] = b"SMFARM01";
const MAX_BYTES: usize = 4 * 1024;

#[derive(Debug)]
pub enum FarmModFileError {
    Storage(command_checkpoint::CheckpointError),
    Format,
    UnexpectedReceipts,
    Manifest(FarmModError),
    Production(WorkError),
    Effect,
    ActiveConflict,
}

impl FarmModState {
    /// Save a single bounded native file containing both farm counters and
    /// the active declarative modifier. Publication reuses the core's atomic,
    /// checksummed container (not a power-loss recovery protocol).
    pub fn save_farm_continuation(
        &self,
        farm: &FarmProduction,
        path: &Path,
    ) -> Result<(), FarmModFileError> {
        validate_farm(*farm)?;
        let mut bytes = Vec::new();
        bytes.extend_from_slice(MAGIC);
        bytes.extend_from_slice(&farm.stock.to_le_bytes());
        bytes.extend_from_slice(&farm.produced.to_le_bytes());
        let multiplier = self
            .active
            .as_ref()
            .map_or(1.0, |manifest| manifest.yield_multiplier);
        bytes.extend_from_slice(&multiplier.to_le_bytes());
        bytes.push(u8::from(self.active.is_some()));
        if let Some(manifest) = &self.active {
            bytes.extend_from_slice(&manifest.yield_multiplier.to_le_bytes());
            for value in [
                &manifest.id,
                &manifest.version,
                &manifest.name,
                &manifest.description,
            ] {
                bytes.extend_from_slice(&(value.len() as u16).to_le_bytes());
                bytes.extend_from_slice(value.as_bytes());
            }
        }
        command_checkpoint::save(path, &bytes, &CommandReceipts::default())
            .map_err(FarmModFileError::Storage)
    }

    /// Restore into an empty or identically configured consumer. Never swap
    /// or deactivate a live modifier through file recovery; use a fresh
    /// consumer to intentionally open a different run. Any failure leaves
    /// both live modifier and farm counters unchanged.
    pub fn recover_farm_continuation(
        &mut self,
        farm: &mut FarmProduction,
        path: &Path,
    ) -> Result<(), FarmModFileError> {
        let checkpoint = command_checkpoint::load(path).map_err(FarmModFileError::Storage)?;
        if !checkpoint.receipts.is_empty() {
            return Err(FarmModFileError::UnexpectedReceipts);
        }
        let (staged_farm, staged_active) = decode(&checkpoint.state)?;
        if self.active.is_some() && self.active != staged_active {
            return Err(FarmModFileError::ActiveConflict);
        }
        *farm = staged_farm;
        self.active = staged_active;
        Ok(())
    }
}

fn validate_farm(mut farm: FarmProduction) -> Result<(), FarmModFileError> {
    // Reuse the production owner's bounds without touching the actual farm.
    farm.produce(0.0, false)
        .map(|_| ())
        .map_err(FarmModFileError::Production)
}

// V1 stores stock, produced and effective multiplier (8 bytes each), a
// one-byte presence flag, then if present the manifest's multiplier and
// four u16-prefixed UTF-8 strings. The redundant effect must match the
// validated declaration; an absent manifest always implies a yield of 1.
fn decode(data: &[u8]) -> Result<(FarmProduction, Option<FarmModManifest>), FarmModFileError> {
    use FarmModFileError::{Effect, Format, Manifest};
    if data.len() > MAX_BYTES {
        return Err(Format);
    }
    let mut reader = Reader(data.strip_prefix(MAGIC).ok_or(Format)?);
    let farm = FarmProduction {
        stock: u64::from_le_bytes(reader.read()?),
        produced: u64::from_le_bytes(reader.read()?),
    };
    let effective = f64::from_le_bytes(reader.read()?);
    let present = reader.read::<1>()?[0];
    let active = match present {
        0 => None,
        1 => {
            let multiplier = f64::from_le_bytes(reader.read()?);
            let id = reader.text(96)?;
            let version = reader.text(32)?;
            let name = reader.text(64 * 3)?;
            let description = reader.text(512 * 3)?;
            let economy = [("farm_yield_multiplier", FieldValue::Number(multiplier))];
            Some(
                normalize(&[
                    ("api", FieldValue::Number(1.0)),
                    ("id", FieldValue::Text(id)),
                    ("version", FieldValue::Text(version)),
                    ("name", FieldValue::Text(name)),
                    ("description", FieldValue::Text(description)),
                    ("economy", FieldValue::Fields(&economy)),
                ])
                .map_err(Manifest)?,
            )
        }
        _ => return Err(Format),
    };
    if !reader.0.is_empty() {
        return Err(Format);
    }
    if effective
        != active
            .as_ref()
            .map_or(1.0, |manifest| manifest.yield_multiplier)
    {
        return Err(Effect);
    }
    validate_farm(farm)?;
    Ok((farm, active))
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn read<const N: usize>(&mut self) -> Result<[u8; N], FarmModFileError> {
        let (prefix, rest) = self.0.split_first_chunk().ok_or(FarmModFileError::Format)?;
        self.0 = rest;
        Ok(*prefix)
    }

    fn text(&mut self, max: usize) -> Result<&'a str, FarmModFileError> {
        let count = usize::from(u16::from_le_bytes(self.read()?));
        if count > max {
            return Err(FarmModFileError::Format);
        }
        let (bytes, rest) = self
            .0
            .split_at_checked(count)
            .ok_or(FarmModFileError::Format)?;
        self.0 = rest;
        std::str::from_utf8(bytes).map_err(|_| FarmModFileError::Format)
    }
}
