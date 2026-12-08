//! Reviewed operator edits bind to the exact published neutral map bytes.
use super::{AdmissionMap, MAX_ADMISSION_PLACES, storage};
use crate::{admission::venue::storage::VenueFileError, occupancy::CapacityChange};
use simumonde_core::command_checkpoint::{
    self, CheckpointChange, CheckpointError, CheckpointUpdateError, CheckpointWriter,
};
use std::{fs, path::Path};

impl AdmissionMap {
    /// Stage a bounded atomic capacity plan on a saved map, without publishing.
    pub fn preview_reviewed_limits(
        reference: &Path,
        changes: &[CapacityChange],
    ) -> Result<Self, VenueFileError> {
        Ok(reviewed(reference, changes)?.1)
    }

    /// Apply only when the current published bytes exactly match the separate
    /// caller-supplied reference. No overwrite occurs on stale input.
    pub fn apply_reviewed_limits(
        live: &Path,
        reference: &Path,
        changes: &[CapacityChange],
    ) -> Result<Self, VenueFileError> {
        let path_error = |error| VenueFileError::from(CheckpointError::from(error));
        if fs::canonicalize(live).map_err(path_error)?
            == fs::canonicalize(reference).map_err(path_error)?
        {
            return Err(CheckpointError::InvalidPath.into());
        }
        let (expected, candidate) = reviewed(reference, changes)?;
        let mut writer = CheckpointWriter::acquire(live)?;
        writer
            .update_if_bytes_match(&expected, |record| {
                let state = storage::encode(&candidate);
                if state == record.state {
                    Ok::<_, std::convert::Infallible>(CheckpointChange::Keep(candidate))
                } else {
                    record.state = state;
                    Ok(CheckpointChange::Replace(candidate))
                }
            })
            .map_err(|error| match error {
                CheckpointUpdateError::Checkpoint(error) => VenueFileError::from(error),
                CheckpointUpdateError::Apply(error) => match error {},
            })
    }
}

fn reviewed(
    reference: &Path,
    changes: &[CapacityChange],
) -> Result<(Vec<u8>, AdmissionMap), VenueFileError> {
    if !(1..=MAX_ADMISSION_PLACES).contains(&changes.len()) {
        return Err(VenueFileError::Wire);
    }
    let (source, record) = command_checkpoint::read_published_v2(reference)?;
    if !record.receipts.is_empty() {
        return Err(VenueFileError::ForeignReceipts);
    }
    let mut candidate = storage::decode(&record.state)?;
    candidate.change_limits(changes)?;
    Ok((source, candidate))
}
