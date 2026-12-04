//! Native fixed-step expiry phase for one neutral map section.
//! The core never imports or activates this consumer itself.
use super::{AdmissionMap, storage};
use crate::admission::venue::{VenueError, storage::VenueFileError};
use simumonde_core::extension_checkpoint::{
    ExtensionCheckpointError, ExtensionDraft, ExtensionProcessor, ExtensionSchema,
    ExtensionSnapshot, ExtensionSpec, MAX_SECTION_BYTES,
};

const MAGIC: &[u8; 8] = b"SMADCT01";
const HEADER: usize = MAGIC.len() + 8 + 8 + 4;
pub const MAX_CLOCKED_TTL_SECONDS: u32 = 86_400;
const MAX_EXACT_SECOND: u64 = 9_007_199_254_740_991;

pub const CLOCKED_MAP_PHASE: u32 = 7411;
const SCHEMA: ExtensionSchema = ExtensionSchema {
    namespace: "neutral.admission-clock",
    version: 1,
};
const SPEC: [ExtensionSpec; 1] = [ExtensionSpec {
    schema: SCHEMA,
    max_payload: MAX_SECTION_BYTES,
    validate: validate,
}];
static PROCESSORS: [ExtensionProcessor<ClockedMapPhaseError>; 1] = [ExtensionProcessor {
    schema: SCHEMA,
    process: expiry_tick,
}];

#[derive(Debug)]
pub enum ClockedMapPhaseError {
    BadState,
    WrongStep,
    Payload(ExtensionCheckpointError),
    Venue(VenueError),
    Map(VenueFileError),
}

impl From<VenueError> for ClockedMapPhaseError {
    fn from(error: VenueError) -> Self {
        Self::Venue(error)
    }
}
impl From<VenueFileError> for ClockedMapPhaseError {
    fn from(error: VenueFileError) -> Self {
        Self::Map(error)
    }
}
impl From<ExtensionCheckpointError> for ClockedMapPhaseError {
    fn from(error: ExtensionCheckpointError) -> Self {
        Self::Payload(error)
    }
}

struct PhaseState {
    origin: u64,
    tick: u64,
    ttl: u32,
    map: AdmissionMap,
}

impl PhaseState {
    fn validate(&self) -> Result<(), ClockedMapPhaseError> {
        let expected = second(self.origin, self.tick)?;
        if self.ttl > MAX_CLOCKED_TTL_SECONDS || self.map.now != expected {
            return Err(ClockedMapPhaseError::BadState);
        }
        Ok(())
    }

    fn from_map(map: AdmissionMap, ttl: u32) -> Result<Self, ClockedMapPhaseError> {
        let initial = map.now;
        let origin = initial as u64;
        if origin as f64 != initial {
            return Err(ClockedMapPhaseError::BadState);
        }
        let state = Self {
            origin,
            tick: 0,
            ttl,
            map,
        };
        state.validate()?;
        Ok(state)
    }

    fn encode(&self) -> Result<Vec<u8>, ClockedMapPhaseError> {
        self.validate()?;
        let body = storage::encode(&self.map);
        if body.len() > MAX_SECTION_BYTES - HEADER {
            return Err(ClockedMapPhaseError::BadState);
        }
        let mut bytes = Vec::with_capacity(HEADER + body.len());
        bytes.extend_from_slice(MAGIC);
        bytes.extend_from_slice(&self.origin.to_le_bytes());
        bytes.extend_from_slice(&self.tick.to_le_bytes());
        bytes.extend_from_slice(&self.ttl.to_le_bytes());
        bytes.extend_from_slice(&body);
        Ok(bytes)
    }

    fn decode(bytes: &[u8]) -> Result<Self, ClockedMapPhaseError> {
        if !(HEADER..=MAX_SECTION_BYTES).contains(&bytes.len()) || !bytes.starts_with(MAGIC) {
            return Err(ClockedMapPhaseError::BadState);
        }
        let read_u64 = |part: &[u8]| u64::from_le_bytes(part.try_into().expect("fixed field"));
        let origin = read_u64(&bytes[8..16]);
        let tick = read_u64(&bytes[16..24]);
        let ttl = u32::from_le_bytes(bytes[24..28].try_into().expect("fixed field"));
        let map = storage::decode(&bytes[HEADER..])?;
        let state = Self {
            origin,
            tick,
            ttl,
            map,
        };
        state.validate()?;
        Ok(state)
    }

    fn next_tick(
        &mut self,
        step: simumonde_core::extension_checkpoint::ExtensionStep,
    ) -> Result<(), ClockedMapPhaseError> {
        if self.tick.checked_add(1) != Some(step.tick) || step.delta_seconds != 1.0 {
            return Err(ClockedMapPhaseError::WrongStep);
        }
        let time = second(self.origin, step.tick)?;
        self.map.expire_waits(time, f64::from(self.ttl))?;
        self.tick = step.tick;
        Ok(())
    }
}

fn second(origin: u64, ticks: u64) -> Result<f64, ClockedMapPhaseError> {
    let second = origin
        .checked_add(ticks)
        .filter(|&value| value <= MAX_EXACT_SECOND)
        .ok_or(ClockedMapPhaseError::BadState)?;
    Ok(second as f64)
}

fn validate(bytes: &[u8]) -> bool {
    PhaseState::decode(bytes).is_ok()
}

fn expiry_tick(
    view: ExtensionSnapshot<'_>,
    output: &mut ExtensionDraft,
) -> Result<(), ClockedMapPhaseError> {
    let mut state = PhaseState::decode(view.get(SCHEMA).ok_or(ClockedMapPhaseError::BadState)?)?;
    state.next_tick(view.step().ok_or(ClockedMapPhaseError::WrongStep)?)?;
    output.extend(&state.encode()?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::admission::venue::map::tests::initial;
    use simumonde_core::extension_checkpoint::ExtensionStep;

    #[test]
    fn clocked_admission_phase_checks_expiry_and_exact_frontier() {
        let mut map = AdmissionMap::from_snapshot(&initial()).unwrap();
        assert!(!map.attempt(1, [45.0, 15.0], 10.0).unwrap());
        let mut state = PhaseState::from_map(map, 1).unwrap();
        assert!(PROCESSORS[0].schema == SPEC[0].schema);
        assert!(CLOCKED_MAP_PHASE > 0);
        let invalid = ExtensionStep {
            tick: 2,
            delta_seconds: 1.0,
        };
        assert!(state.next_tick(invalid).is_err());
        let invalid = ExtensionStep {
            tick: 1,
            delta_seconds: 0.1,
        };
        assert!(state.next_tick(invalid).is_err());
        state
            .next_tick(ExtensionStep {
                tick: 1,
                delta_seconds: 1.0,
            })
            .unwrap();
        assert_eq!(state.map.waiting_places(1).collect::<Vec<_>>(), [0, 1]);
        let encoded = state.encode().unwrap();
        assert!(validate(&encoded));
        let mut faulty = encoded.clone();
        faulty[16..24].copy_from_slice(&2u64.to_le_bytes());
        assert!(!validate(&faulty));
        let mut reopened = PhaseState::decode(&encoded).unwrap();
        reopened
            .next_tick(ExtensionStep {
                tick: 2,
                delta_seconds: 1.0,
            })
            .unwrap();
        assert_eq!(reopened.map.waiting_places(1).count(), 0);
        assert_eq!(reopened.map.snapshot().positions[1], [0.0, 15.0]);
        assert_eq!(reopened.map.now, 12.0);
    }
}
