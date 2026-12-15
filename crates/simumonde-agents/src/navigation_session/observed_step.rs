//! One native navigation/admission step and its committed observation.
use super::{
    AdvanceError, Config, NavigationSession, NavigationSessionError, NavigationSpeed, decode,
    encode, field, restored_scheduler,
};
use crate::occupancy::BuildingLoad;
use simumonde_core::command_receipts::ReceiptError;
use simumonde_core::command_transaction::{CommandError, CommandOutcome};
use std::time::Instant;

pub(super) const OBSERVED_STEP_COMMAND: &[u8; 8] = b"SMNOST01";

/// A bounded observation from the step's post-state, not a later read.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ObservedNavigationStep {
    pub tick: u64,
    pub time: f64,
    pub resident: u32,
    pub position: [f32; 2],
    pub place: u16,
    pub load: BuildingLoad,
    pub waiting: u32,
}

/// Identity of one exact observed step. Its original speed is required
/// even after a later rate change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ObservedStepQuery<'a> {
    pub key: &'a str,
    pub expected_tick: u64,
    pub expected_speed: NavigationSpeed,
    pub resident: u32,
    pub place: u16,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ObservedStepReceipt {
    Matched(ObservedNavigationStep),
    Conflict,
    /// Absence cannot distinguish a never-applied step from an evicted one.
    UnknownOrEvicted,
}

#[derive(Debug, PartialEq)]
pub struct ObservedStepReceipts {
    pub current_tick: u64,
    pub receipts: Vec<ObservedStepReceipt>,
}

pub const MAX_OBSERVED_STEP_QUERIES: usize = 128;

impl ObservedStepQuery<'_> {
    fn digest(self, places: usize, population: u16) -> Result<[u8; 32], NavigationSessionError> {
        if usize::from(self.place) >= places
            || self.resident == 0
            || self.resident > u32::from(population)
        {
            return Err(NavigationSessionError::InvalidSetup);
        }
        let mut digest = [0; 32];
        digest[..8].copy_from_slice(OBSERVED_STEP_COMMAND);
        digest[8..16].copy_from_slice(&self.expected_tick.to_le_bytes());
        digest[16..24].copy_from_slice(&self.expected_speed.multiplier().to_bits().to_le_bytes());
        digest[24..28].copy_from_slice(&self.resident.to_le_bytes());
        digest[28..30].copy_from_slice(&self.place.to_le_bytes());
        Ok(digest)
    }
}

impl NavigationSession {
    /// Resolve receipt acknowledgments from one exact published checkpoint.
    /// No missing key can create a step. An invalid row rejects the entire
    /// request; results retain the requested order, including duplicates.
    pub fn check_observed_step_receipts(
        &self,
        queries: &[ObservedStepQuery<'_>],
    ) -> Result<ObservedStepReceipts, AdvanceError> {
        if queries.is_empty() || queries.len() > MAX_OBSERVED_STEP_QUERIES {
            return Err(CommandError::Apply(NavigationSessionError::InvalidSetup));
        }
        self.session
            .published_v2_bytes()
            .map_err(CommandError::Persist)?;
        let current_tick = self.status().map_err(CommandError::Apply)?.clock.ticks;
        let places = self.setup.places.len();
        let population = self.setup.population;
        let receipts = queries
            .iter()
            .map(|query| {
                let digest = query
                    .digest(places, population)
                    .map_err(CommandError::Apply)?;
                match self.session.lookup_receipt(query.key, digest) {
                    Ok(Some(bytes)) => {
                        let tick = verified_tick(&digest[8..], bytes, places, population)
                            .ok_or(CommandError::Apply(NavigationSessionError::InvalidState))?;
                        if tick > current_tick {
                            return Err(CommandError::Apply(NavigationSessionError::InvalidState));
                        }
                        Ok(ObservedStepReceipt::Matched(
                            ObservedNavigationStep::decode(bytes).map_err(CommandError::Apply)?,
                        ))
                    }
                    Ok(None) => Ok(ObservedStepReceipt::UnknownOrEvicted),
                    Err(ReceiptError::ConflictingPayload) => Ok(ObservedStepReceipt::Conflict),
                    Err(error) => Err(CommandError::Receipt(error)),
                }
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(ObservedStepReceipts {
            current_tick,
            receipts,
        })
    }

    /// Apply one fixed step and publish the selected position, physical load
    /// and queue count in the same checkpoint and receipt. Exact retries
    /// return the recorded observation even when the owner has advanced.
    /// No external admission owner, domain, or independent time is consulted.
    pub fn advance_observed_step(
        &mut self,
        key: &str,
        expected_tick: u64,
        expected_speed: NavigationSpeed,
        resident: u32,
        place: u16,
    ) -> Result<CommandOutcome<ObservedNavigationStep>, AdvanceError> {
        let pages = self.setup.places.len();
        let population = self.setup.population;
        let digest = ObservedStepQuery {
            key,
            expected_tick,
            expected_speed,
            resident,
            place,
        }
        .digest(pages, population)
        .map_err(CommandError::Apply)?;

        let mut elapsed = None;
        let result = self.session.submit_cooperative(key, digest, |state| {
            let (mut world, saved, controls) = decode(&self.setup, state)?;
            if world.tick() != expected_tick
                || controls.speed != expected_speed
                || controls.paused
                || saved.debt_ms != 0.0
            {
                return Err(NavigationSessionError::ExactStepUnavailable);
            }
            let residents = world.mobility().population();
            let slot = residents
                .agent_ids()
                .iter()
                .position(|&id| id == resident)
                .ok_or(NavigationSessionError::InvalidSetup)?;
            let config = Config::default();
            let forecast = restored_scheduler(saved)?
                .preview(config.tick_ms, false)
                .map_err(NavigationSessionError::Clock)?;
            if forecast.batch != 1 || forecast.counters.debt_ms != 0.0 {
                return Err(NavigationSessionError::ExactStepUnavailable);
            }
            let begin = Instant::now();
            world
                .step(config.tick_ms / 1000.0, controls.speed.multiplier())
                .map_err(NavigationSessionError::World)?;
            elapsed = Some(begin.elapsed());
            if world.tick() != forecast.counters.ticks {
                return Err(NavigationSessionError::InvalidState);
            }
            let observation = Self::admission_snapshot_at(&world, world.tick(), 0.0)?
                .buildings
                .into_iter()
                .find(|row| row.place == usize::from(place))
                .ok_or(NavigationSessionError::InvalidSetup)?;
            let pop = world.mobility().population();
            let observation = ObservedNavigationStep {
                tick: world.tick(),
                time: world.time(),
                resident,
                position: [pop.x()[slot], pop.y()[slot]],
                place,
                load: observation.load,
                waiting: u32::try_from(observation.waiting.waiting)
                    .map_err(|_| NavigationSessionError::InvalidState)?,
            };
            let reply = observation.encode();
            if verified_tick(&digest[8..], &reply, pages, population).is_none() {
                return Err(NavigationSessionError::InvalidState);
            }
            *state = encode(&self.setup, &world, forecast.counters, controls)?;
            Ok(reply)
        })?;
        let verify = |bytes: Vec<u8>| {
            verified_tick(&digest[8..], &bytes, pages, population)
                .ok_or(CommandError::Apply(NavigationSessionError::InvalidState))?;
            ObservedNavigationStep::decode(&bytes).map_err(CommandError::Apply)
        };
        match result {
            CommandOutcome::Applied(bytes) => {
                let observation = verify(bytes)?;
                self.timing.extend(elapsed);
                Ok(CommandOutcome::Applied(observation))
            }
            CommandOutcome::Replayed(bytes) => Ok(CommandOutcome::Replayed(verify(bytes)?)),
        }
    }
}

impl ObservedNavigationStep {
    fn encode(self) -> Vec<u8> {
        let mut out = Vec::with_capacity(46);
        out.extend(self.tick.to_le_bytes());
        out.extend(self.time.to_bits().to_le_bytes());
        out.extend(self.resident.to_le_bytes());
        out.extend(self.place.to_le_bytes());
        for v in self.position {
            out.extend(v.to_bits().to_le_bytes());
        }
        out.extend(self.load.capacity.to_le_bytes());
        out.extend(self.load.occupants.to_le_bytes());
        out.extend(self.load.over_capacity.to_le_bytes());
        out.extend(self.waiting.to_le_bytes());
        out
    }

    fn decode(mut bytes: &[u8]) -> Result<Self, NavigationSessionError> {
        if bytes.len() != 46 {
            return Err(NavigationSessionError::InvalidState);
        }
        Ok(Self {
            tick: u64::from_le_bytes(field(&mut bytes)?),
            time: f64::from_bits(u64::from_le_bytes(field(&mut bytes)?)),
            resident: u32::from_le_bytes(field(&mut bytes)?),
            place: u16::from_le_bytes(field(&mut bytes)?),
            position: [
                f32::from_bits(u32::from_le_bytes(field(&mut bytes)?)),
                f32::from_bits(u32::from_le_bytes(field(&mut bytes)?)),
            ],
            load: BuildingLoad {
                capacity: u32::from_le_bytes(field(&mut bytes)?),
                occupants: u32::from_le_bytes(field(&mut bytes)?),
                over_capacity: u32::from_le_bytes(field(&mut bytes)?),
            },
            waiting: u32::from_le_bytes(field(&mut bytes)?),
        })
    }
}

pub(super) fn verified_tick(
    mut args: &[u8],
    response: &[u8],
    place_count: usize,
    population: u16,
) -> Option<u64> {
    let prior = u64::from_le_bytes(field(&mut args).ok()?);
    let factor = f64::from_bits(u64::from_le_bytes(field(&mut args).ok()?));
    let resident = u32::from_le_bytes(field(&mut args).ok()?);
    let place = u16::from_le_bytes(field(&mut args).ok()?);
    let r = ObservedNavigationStep::decode(response).ok()?;
    let pop = u32::from(population);
    (args == [0, 0]
        && NavigationSpeed::from_historical_factor(factor).is_some()
        && prior.checked_add(1) == Some(r.tick)
        && (1..=pop).contains(&resident)
        && resident == r.resident
        && usize::from(place) < place_count
        && place == r.place
        && r.time.is_finite()
        && r.time >= 0.0
        && r.position.iter().all(|v| v.is_finite())
        && r.load.occupants <= pop
        && r.waiting <= pop
        && r.load.over_capacity == r.load.occupants.saturating_sub(r.load.capacity))
    .then_some(r.tick)
}
