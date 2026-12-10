//! Inspect an authored, bounded sequence of elapsed-time inputs on an
//! in-memory fork of a checked navigation checkpoint.

use super::{
    MAX_ELAPSED_MS, NavigationSession, NavigationSessionError, NavigationSetup, NavigationSpeed,
    decode, encode, restored_scheduler,
};
use crate::mobility::{MobilityWorld, NavigationCheckpoint, NavigationRow, Weather};
use simumonde_core::scheduler::{Config, Counters};

pub const MAX_TRAVEL_PREVIEW_INPUTS: usize = 64;
const MAX_TOTAL_ELAPSED: u32 = 16_000;

#[derive(Debug)]
pub struct NavigationTravelPoint {
    pub tick: u64,
    pub time: f64,
    pub debt_ms: f64,
    pub resident: NavigationRow,
}

#[derive(Debug)]
pub struct NavigationTravelPreview {
    pub paused: bool,
    pub points: Vec<NavigationTravelPoint>,
    pub(super) final_state: Vec<u8>,
}

impl NavigationSession {
    /// Hypothetical route samples at the source and after each bounded elapsed
    /// input under the stored controls. Does not publish state, write a receipt,
    /// observe or modify the original session, or predict external commands.
    pub fn preview_travel(
        &self,
        resident_id: u32,
        elapsed_inputs: &[u16],
    ) -> Result<NavigationTravelPreview, NavigationSessionError> {
        Self::preview_encoded(
            &self.setup,
            self.session.state(),
            resident_id,
            elapsed_inputs,
        )
    }

    /// Preview a typed projected cut before any checkpoint or receipt exists.
    pub fn preview_projected_cut(
        setup: &NavigationSetup,
        cut: NavigationCheckpoint,
        speed: NavigationSpeed,
        weather: Weather,
        resident_id: u32,
        elapsed_inputs: &[u16],
    ) -> Result<NavigationTravelPreview, NavigationSessionError> {
        let state = Self::prepare_projected_cut(setup, cut, speed, weather)?;
        Self::preview_encoded(setup, &state, resident_id, elapsed_inputs)
    }

    fn preview_encoded(
        setup: &NavigationSetup,
        source: &[u8],
        resident_id: u32,
        elapsed_inputs: &[u16],
    ) -> Result<NavigationTravelPreview, NavigationSessionError> {
        if elapsed_inputs.is_empty()
            || elapsed_inputs.len() > MAX_TRAVEL_PREVIEW_INPUTS
            || elapsed_inputs.iter().any(|&v| v > MAX_ELAPSED_MS)
            || elapsed_inputs.iter().map(|&v| u32::from(v)).sum::<u32>() > MAX_TOTAL_ELAPSED
        {
            return Err(NavigationSessionError::InvalidElapsed);
        }
        let (mut world, mut clock, controls) = decode(setup, source)?;
        let mut points = Vec::with_capacity(elapsed_inputs.len() + 1);
        let snapshot = |world: &MobilityWorld, clock: Counters| {
            let resident = world
                .navigation_checkpoint()
                .agents
                .into_iter()
                .find(|row| row.id == resident_id)
                .ok_or(NavigationSessionError::InvalidSetup)?;
            Ok::<_, NavigationSessionError>(NavigationTravelPoint {
                tick: clock.ticks,
                time: world.time(),
                debt_ms: clock.debt_ms,
                resident,
            })
        };
        points.push(snapshot(&world, clock)?);
        for &elapsed in elapsed_inputs {
            if !controls.paused {
                let next = restored_scheduler(clock)?
                    .preview(f64::from(elapsed), false)
                    .map_err(NavigationSessionError::Clock)?;
                for _ in 0..next.batch {
                    world
                        .step(
                            Config::default().tick_ms / 1000.0,
                            controls.speed.multiplier(),
                        )
                        .map_err(NavigationSessionError::World)?;
                }
                clock = next.counters;
                if world.tick() != clock.ticks {
                    return Err(NavigationSessionError::InvalidState);
                }
            }
            points.push(snapshot(&world, clock)?);
        }
        let final_state = if controls.paused {
            source.to_vec()
        } else {
            encode(setup, &world, clock, controls)?
        };
        Ok(NavigationTravelPreview {
            paused: controls.paused,
            points,
            final_state,
        })
    }

    /// Check the entire resulting navigation and scheduler state against a
    /// later published checkpoint, not just its selected resident. Receipts of
    /// actual commands are intentionally outside the equality check.
    pub fn matches_travel_preview(&self, preview: &NavigationTravelPreview) -> bool {
        self.session.state() == preview.final_state
    }
}
