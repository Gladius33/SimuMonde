//! Geometry observed when an unbound FIFO was attached, never authentication.
use super::{InvalidFrame, RegionalSupplyFileError, field};
use std::collections::BTreeMap;

const MAGIC: &[u8; 8] = b"SMPAIR07";
type Positions = [u32; 4];
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::food_queue::regional_supply::paired_period) struct WaitingSeal {
    pub layout: u8,
    pub rows: BTreeMap<usize, (u8, Positions)>,
}

impl WaitingSeal {
    pub(super) fn valid(&self, waiting: &BTreeMap<usize, f64>) -> bool {
        matches!(self.layout, 1 | 2)
            && !self.rows.is_empty()
            && self.rows.len() <= 256
            && self.rows.keys().eq(waiting.keys())
            && self.rows.values().all(|(branch, p)| {
                *branch < self.layout
                    && p.iter().enumerate().all(|(index, &bits)| {
                        let ceiling = if index % 2 == 0 { 2400.0 } else { 1600.0 };
                        (0.0..=ceiling).contains(&f32::from_bits(bits))
                    })
            })
    }
}

pub(super) fn wrap(
    mut payload: Vec<u8>,
    seal: Option<&WaitingSeal>,
) -> Result<Vec<u8>, RegionalSupplyFileError> {
    let Some(seal) = seal else {
        return Ok(payload);
    };
    let mut bytes = Vec::new();
    bytes.extend_from_slice(MAGIC);
    bytes.push(seal.layout);
    let count = u16::try_from(seal.rows.len()).map_err(|_| InvalidFrame)?;
    bytes.extend_from_slice(&count.to_le_bytes());
    for (&slot, &(branch, positions)) in &seal.rows {
        bytes.extend_from_slice(&u16::try_from(slot).map_err(|_| InvalidFrame)?.to_le_bytes());
        bytes.push(branch);
        for p in positions {
            bytes.extend_from_slice(&p.to_le_bytes());
        }
    }
    bytes.append(&mut payload);
    Ok(bytes)
}

pub(super) fn unwrap(raw: &[u8]) -> Result<(&[u8], Option<WaitingSeal>), RegionalSupplyFileError> {
    let Some(mut raw) = raw.strip_prefix(MAGIC) else {
        return Ok((raw, None));
    };
    let layout = field::<1>(&mut raw)?[0];
    let count = u16::from_le_bytes(field(&mut raw)?);
    if !(1..=256).contains(&count) {
        return Err(InvalidFrame);
    }
    let mut rows = BTreeMap::new();
    for _ in 0..count {
        let slot = usize::from(u16::from_le_bytes(field(&mut raw)?));
        let branch = field::<1>(&mut raw)?[0];
        let mut positions = [0; 4];
        for p in &mut positions {
            *p = u32::from_le_bytes(field(&mut raw)?);
        }
        if rows.insert(slot, (branch, positions)).is_some() {
            return Err(InvalidFrame);
        }
    }
    Ok((raw, Some(WaitingSeal { layout, rows })))
}
