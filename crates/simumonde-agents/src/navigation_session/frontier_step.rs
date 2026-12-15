//! Receipt-bearing, two-venue publication at one exact native step.
use super::{
    AdvanceError, Config, NavigationFrontierQuery, NavigationFrontierReport, NavigationFrontierRow,
    NavigationSession, NavigationSessionError, NavigationSpeed, decode, encode, field,
    restored_scheduler,
};
use crate::{ROUTE_CAP, occupancy::BuildingLoad};
use simumonde_core::command_transaction::{CommandError, CommandOutcome};
use std::time::Instant;

pub(super) const FRONTIER_PAIR_STEP_COMMAND: &[u8; 8] = b"SMNFSP01";
const ROW_BYTES: usize = 29;
const REPLY_BYTES: usize = 16 + 2 * ROW_BYTES;

impl NavigationSession {
    /// Advance exactly one fixed tick and atomically retain both observations.
    /// The two venues must differ; the same resident may be selected twice.
    /// Row order is part of the idempotency key payload, not a set or sort.
    /// Retrying a retained key returns the original report without advancing.
    pub fn advance_frontier_pair(
        &mut self,
        key: &str,
        expected_tick: u64,
        expected_speed: NavigationSpeed,
        pairs: [NavigationFrontierQuery; 2],
    ) -> Result<CommandOutcome<NavigationFrontierReport>, AdvanceError> {
        let sites = self.setup.places.len();
        let size = self.setup.population;
        let digest = request(expected_tick, expected_speed, pairs, sites, size)
            .ok_or(CommandError::Apply(NavigationSessionError::InvalidSetup))?;
        let mut elapsed = None;
        let result = self.session.submit_cooperative(key, digest, |state| {
            let (mut world, saved, controls) = decode(&self.setup, state)?;
            if world.tick() != expected_tick
                || saved.ticks != expected_tick
                || controls.speed != expected_speed
                || controls.paused
                || saved.debt_ms != 0.0
            {
                return Err(NavigationSessionError::ExactStepUnavailable);
            }
            let config = Config::default();
            let forecast = restored_scheduler(saved)?
                .preview(config.tick_ms, false)
                .map_err(NavigationSessionError::Clock)?;
            if forecast.batch != 1 || forecast.counters.debt_ms != 0.0 {
                return Err(NavigationSessionError::ExactStepUnavailable);
            }
            let started = Instant::now();
            world
                .step(config.tick_ms / 1000.0, controls.speed.multiplier())
                .map_err(NavigationSessionError::World)?;
            elapsed = Some(started.elapsed());
            if world.tick() != forecast.counters.ticks {
                return Err(NavigationSessionError::InvalidState);
            }
            let report = Self::frontier_report_at(&world, &pairs)?;
            let response = encode_report(&report).ok_or(NavigationSessionError::InvalidState)?;
            if verified_tick(&digest[8..], &response, sites, size).is_none() {
                return Err(NavigationSessionError::InvalidState);
            }
            *state = encode(&self.setup, &world, forecast.counters, controls)?;
            Ok(response)
        })?;
        let parse = |bytes: Vec<u8>| {
            validate_report(&digest[8..], &bytes, sites, size)
                .ok_or(CommandError::Apply(NavigationSessionError::InvalidState))
        };
        match result {
            CommandOutcome::Applied(bytes) => {
                let report = parse(bytes)?;
                self.timing.extend(elapsed);
                Ok(CommandOutcome::Applied(report))
            }
            CommandOutcome::Replayed(bytes) => Ok(CommandOutcome::Replayed(parse(bytes)?)),
        }
    }
}

fn request(
    tick: u64,
    rate: NavigationSpeed,
    pairs: [NavigationFrontierQuery; 2],
    site_count: usize,
    population: u16,
) -> Option<[u8; 32]> {
    if tick == u64::MAX
        || pairs[0].place == pairs[1].place
        || pairs.iter().any(|pair| {
            !(1..=u32::from(population)).contains(&pair.resident)
                || usize::from(pair.place) >= site_count
        })
    {
        return None;
    }
    let mut digest = [0; 32];
    digest[..8].copy_from_slice(FRONTIER_PAIR_STEP_COMMAND);
    digest[8..16].copy_from_slice(&tick.to_le_bytes());
    digest[16..24].copy_from_slice(&rate.multiplier().to_bits().to_le_bytes());
    for (row, pair) in digest[24..30].as_chunks_mut::<3>().0.iter_mut().zip(pairs) {
        row[..2].copy_from_slice(&u16::try_from(pair.resident).ok()?.to_le_bytes());
        row[2] = u8::try_from(pair.place).ok()?;
    }
    Some(digest)
}

fn encode_report(report: &NavigationFrontierReport) -> Option<Vec<u8>> {
    if report.rows.len() != 2 {
        return None;
    }
    let mut out = Vec::with_capacity(REPLY_BYTES);
    out.extend(report.tick.to_le_bytes());
    out.extend(report.time.to_bits().to_le_bytes());
    for row in &report.rows {
        out.extend(u16::try_from(row.query.resident).ok()?.to_le_bytes());
        out.push(u8::try_from(row.query.place).ok()?);
        for value in row.position {
            out.extend(value.to_bits().to_le_bytes());
        }
        out.push(row.route_cursor);
        out.push(row.route_count);
        out.extend(row.load.capacity.to_le_bytes());
        out.extend(row.load.occupants.to_le_bytes());
        out.extend(row.load.over_capacity.to_le_bytes());
        out.extend(u32::try_from(row.waiting).ok()?.to_le_bytes());
    }
    Some(out)
}

fn read_pair(bytes: &mut &[u8]) -> Option<NavigationFrontierQuery> {
    Some(NavigationFrontierQuery {
        resident: u32::from(u16::from_le_bytes(field(bytes).ok()?)),
        place: u16::from(field::<1>(bytes).ok()?[0]),
    })
}

fn validate_report(
    mut args: &[u8],
    mut response: &[u8],
    sites: usize,
    population: u16,
) -> Option<NavigationFrontierReport> {
    if response.len() != REPLY_BYTES {
        return None;
    }
    let prior = u64::from_le_bytes(field(&mut args).ok()?);
    let rate = NavigationSpeed::from_historical_factor(f64::from_le_bytes(field(&mut args).ok()?))?;
    let pairs = [read_pair(&mut args)?, read_pair(&mut args)?];
    if args != [0, 0] || request(prior, rate, pairs, sites, population).is_none() {
        return None;
    }
    let tick = u64::from_le_bytes(field(&mut response).ok()?);
    let time = f64::from_bits(u64::from_le_bytes(field(&mut response).ok()?));
    if prior.checked_add(1)? != tick || !time.is_finite() || time < 0.0 {
        return None;
    }
    let mut rows = Vec::with_capacity(2);
    for expected in pairs {
        let query = read_pair(&mut response)?;
        let position = [
            f32::from_bits(u32::from_le_bytes(field(&mut response).ok()?)),
            f32::from_bits(u32::from_le_bytes(field(&mut response).ok()?)),
        ];
        let [route_cursor, route_count] = field(&mut response).ok()?;
        let capacity = u32::from_le_bytes(field(&mut response).ok()?);
        let occupants = u32::from_le_bytes(field(&mut response).ok()?);
        let over_capacity = u32::from_le_bytes(field(&mut response).ok()?);
        let waiting = u32::from_le_bytes(field(&mut response).ok()?);
        let route = if route_count == u8::MAX {
            route_cursor == 0
        } else {
            usize::from(route_count) <= ROUTE_CAP && route_cursor <= route_count
        };
        if query != expected
            || !(0.0..=2400.0).contains(&position[0])
            || !(0.0..=1600.0).contains(&position[1])
            || !route
            || occupants > u32::from(population)
            || waiting > u32::from(population)
            || over_capacity != occupants.saturating_sub(capacity)
        {
            return None;
        }
        rows.push(NavigationFrontierRow {
            query,
            position,
            route_cursor,
            route_count,
            load: BuildingLoad {
                capacity,
                occupants,
                over_capacity,
            },
            waiting: usize::try_from(waiting).ok()?,
        });
    }
    response
        .is_empty()
        .then_some(NavigationFrontierReport { tick, time, rows })
}

pub(super) fn verified_tick(
    args: &[u8],
    response: &[u8],
    sites: usize,
    population: u16,
) -> Option<u64> {
    validate_report(args, response, sites, population).map(|report| report.tick)
}
