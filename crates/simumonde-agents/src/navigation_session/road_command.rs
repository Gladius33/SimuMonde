//! Receipt-bearing edits to the real navigation graph.
use super::{AdvanceError, NavigationSession, NavigationSessionError, decode, encode, field};
use crate::road::RoadNetwork;
use simumonde_core::command_transaction::{CommandError, CommandOutcome};

pub(super) const ROAD_COMMAND: &[u8; 8] = b"SMNRDE01";
pub(super) const ROAD_AT_TICK_COMMAND: &[u8; 8] = b"SMNRDE02";
const RECEIPT_BYTES: usize = 15;

#[derive(Debug, PartialEq, Eq)]
pub struct RoadCommandReply {
    pub endpoints: (u8, u8),
    pub closed: bool,
    pub changed: bool,
    pub replanned: u32,
    pub world_tick: u64,
}

#[derive(Debug, PartialEq, Eq)]
pub struct RoadObservation {
    pub world_tick: u64,
    pub closed_edges: Vec<(u8, u8)>,
    pub route: Vec<u8>,
}

impl NavigationSession {
    /// Close or reopen one undirected edge, replanning through MobilityWorld
    /// and committing the resulting state and receipt without advancing time.
    /// A replay returns the original change result even after the road's
    /// state changes again. Reversing the endpoint order is the same command.
    pub fn edit_road(
        &mut self,
        key: &str,
        a: u8,
        b: u8,
        closed: bool,
    ) -> Result<CommandOutcome<RoadCommandReply>, AdvanceError> {
        self.edit_road_inner(key, a, b, closed, None)
    }

    /// Edit against the current logical tick without advancing it. A confirmed
    /// receipt can still be replayed after the clock or topology changes.
    pub fn edit_road_at_tick(
        &mut self,
        key: &str,
        a: u8,
        b: u8,
        closed: bool,
        expected_tick: u64,
    ) -> Result<CommandOutcome<RoadCommandReply>, AdvanceError> {
        self.edit_road_inner(key, a, b, closed, Some(expected_tick))
    }

    fn edit_road_inner(
        &mut self,
        key: &str,
        a: u8,
        b: u8,
        closed: bool,
        expected_tick: Option<u64>,
    ) -> Result<CommandOutcome<RoadCommandReply>, AdvanceError> {
        let (a, b) = (a.min(b), a.max(b));
        let digest = request_digest(a, b, closed, expected_tick);
        let result = self.session.submit_cooperative(key, digest, |state| {
            let (mut world, saved, controls) = decode(&self.setup, state)?;
            if expected_tick.is_some_and(|tick| world.tick() != tick) {
                return Err(NavigationSessionError::RoadEditTickChanged);
            }
            let changed = world
                .set_road_closed(a, b, closed)
                .map_err(NavigationSessionError::World)?;
            let count = u32::try_from(changed.replanned)
                .map_err(|_| NavigationSessionError::InvalidState)?;
            let mut answer = Vec::with_capacity(RECEIPT_BYTES);
            answer.extend_from_slice(&[a, b, u8::from(closed) | (u8::from(changed.changed) << 1)]);
            answer.extend_from_slice(&count.to_le_bytes());
            answer.extend_from_slice(&world.tick().to_le_bytes());
            *state = encode(&self.setup, &world, saved, controls)?;
            Ok(answer)
        })?;
        match result {
            CommandOutcome::Applied(bytes) => Ok(CommandOutcome::Applied(
                read(&bytes).map_err(CommandError::Apply)?,
            )),
            CommandOutcome::Replayed(bytes) => Ok(CommandOutcome::Replayed(
                read(&bytes).map_err(CommandError::Apply)?,
            )),
        }
    }

    /// Read the committed closed edges and deterministic graph route between
    /// two junctions. An empty route means they are unreachable.
    pub fn observe_road(
        &self,
        from: u8,
        to: u8,
    ) -> Result<RoadObservation, NavigationSessionError> {
        let (world, _, _) = decode(&self.setup, self.session.state())?;
        let checkpoint = world.road_closure_checkpoint();
        let mut graph = RoadNetwork::default();
        graph
            .restore_closures(&checkpoint)
            .map_err(NavigationSessionError::Road)?;
        let route = graph.path(from, to).map_err(NavigationSessionError::Road)?;
        Ok(RoadObservation {
            world_tick: world.tick(),
            closed_edges: checkpoint.closed_edges,
            route,
        })
    }
}

pub(super) fn request_digest(a: u8, b: u8, closed: bool, expected_tick: Option<u64>) -> [u8; 32] {
    let (a, b) = (a.min(b), a.max(b));
    let mut digest = [0; 32];
    digest[..8].copy_from_slice(if expected_tick.is_some() {
        ROAD_AT_TICK_COMMAND
    } else {
        ROAD_COMMAND
    });
    digest[8..11].copy_from_slice(&[a, b, u8::from(closed)]);
    if let Some(tick) = expected_tick {
        digest[11..19].copy_from_slice(&tick.to_le_bytes());
    }
    digest
}

pub(super) fn read(mut bytes: &[u8]) -> Result<RoadCommandReply, NavigationSessionError> {
    if bytes.len() != RECEIPT_BYTES {
        return Err(NavigationSessionError::InvalidState);
    }
    let [a, b, flags] = field(&mut bytes)?;
    if a >= b || flags > 3 {
        return Err(NavigationSessionError::InvalidState);
    }
    Ok(RoadCommandReply {
        endpoints: (a, b),
        closed: flags & 1 != 0,
        changed: flags & 2 != 0,
        replanned: u32::from_le_bytes(field(&mut bytes)?),
        world_tick: u64::from_le_bytes(field(&mut bytes)?),
    })
}
