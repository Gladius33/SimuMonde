//! Reconcile guarded graph and observer commands on one immutable native cut.
use super::{
    AdvanceError, NavigationSession, NavigationSessionError, ObserverPosition, RoadCommandReply,
    historical_candidate_setup, observer_command, road_command,
};
use crate::{mobility::geography::HistoricalLayout, road::ROAD_EDGES};
use simumonde_core::command_checkpoint;
use simumonde_core::command_receipts::ReceiptError;
use simumonde_core::command_transaction::CommandError;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum HistoricalControlQuery {
    Road {
        a: u8,
        b: u8,
        closed: bool,
        tick: u64,
    },
    Observer {
        point: [f64; 2],
        tick: u64,
    },
}

#[derive(Debug, PartialEq)]
pub enum HistoricalControlReceipt {
    Road(RoadCommandReply),
    Observer(ObserverPosition),
    Conflict,
    UnknownOrEvicted,
}

impl HistoricalControlQuery {
    fn digest(self) -> Result<[u8; 32], NavigationSessionError> {
        match self {
            Self::Road { a, b, closed, tick } => {
                if !ROAD_EDGES.contains(&(a.min(b), a.max(b))) {
                    return Err(NavigationSessionError::InvalidSetup);
                }
                Ok(road_command::request_digest(a, b, closed, Some(tick)))
            }
            Self::Observer { point, tick } => observer_command::request_digest(point, tick),
        }
    }

    fn decode(self, raw: &[u8]) -> Result<HistoricalControlReceipt, NavigationSessionError> {
        match self {
            Self::Road { .. } => Ok(HistoricalControlReceipt::Road(road_command::read(raw)?)),
            Self::Observer { .. } => Ok(HistoricalControlReceipt::Observer(
                observer_command::read_position(raw)?,
            )),
        }
    }
}

impl NavigationSession {
    /// Resolve up to 128 retained control receipts on one validated native
    /// checkpoint. This does not start a session, modify the world or replay
    /// a command. An absent key says nothing about an evicted receipt.
    pub fn check_historical_control_receipts(
        path: &Path,
        layout: HistoricalLayout,
        requests: &[(&str, HistoricalControlQuery)],
    ) -> Result<Vec<HistoricalControlReceipt>, AdvanceError> {
        if !(1..=128).contains(&requests.len()) {
            return Err(CommandError::Apply(NavigationSessionError::InvalidSetup));
        }
        let (_, candidate) =
            command_checkpoint::read_published_v2(path).map_err(CommandError::Persist)?;
        historical_candidate_setup(&candidate, layout).map_err(CommandError::Apply)?;
        requests
            .iter()
            .map(|(key, query)| {
                let digest = query.digest().map_err(CommandError::Apply)?;
                match candidate.receipts.lookup(key, digest) {
                    Ok(Some(raw)) => query.decode(raw).map_err(CommandError::Apply),
                    Ok(None) => Ok(HistoricalControlReceipt::UnknownOrEvicted),
                    Err(ReceiptError::ConflictingPayload) => Ok(HistoricalControlReceipt::Conflict),
                    Err(error) => Err(CommandError::Receipt(error)),
                }
            })
            .collect()
    }
}
