//! Single-writer native navigation owner. Each receipt, scheduler state and
//! actual MobilityWorld state share one checkpoint. Omits services, economy,
//! social/behaviour, rendering/UI and legacy World compatibility.
mod capacity_command;
mod capacity_reset;
mod checkpoint_preview;
mod control_receipt;
mod destination_command;
mod frontier_report;
mod frontier_step;
mod maintenance_command;
mod observed_step;
mod observer_command;
mod road_command;
mod route_preview;
mod timing;
mod wait_withdrawal;
use crate::admission::WaitingStats;
use crate::mobility::{
    MobilityWorld, NavigationCheckpoint, NavigationFileError, ScheduleError, Weather,
    geography::HistoricalLayout,
};
use crate::mobility_observation::{
    VISIBLE_FRAME_LIMIT, observe_mobility, observe_visible_mobility,
};
use crate::occupancy::{BuildingLoad, EntryBlock, Rectangle};
use crate::road::RoadNetwork;
pub use capacity_command::{CapacityCommandReply, CapacityPairReceipt, CapacityPairReply};
pub use capacity_reset::{CapacityResetReceipt, CapacityResetReply};
pub use checkpoint_preview::{
    MAX_PREVIEW_BYTES, NavigationCheckpointPreview, NavigationCheckpointPreviewError,
    PreparedNavigationFork,
};
pub use control_receipt::{HistoricalControlQuery, HistoricalControlReceipt};
pub use destination_command::{DestinationReply, HistoricalDestinationReceipt};
pub use frontier_report::{
    MAX_FRONTIER_QUERIES, NavigationFrontierQuery, NavigationFrontierReport, NavigationFrontierRow,
};
pub use maintenance_command::MaintenanceStatus;
pub use observed_step::{
    MAX_OBSERVED_STEP_QUERIES, ObservedNavigationStep, ObservedStepQuery, ObservedStepReceipt,
    ObservedStepReceipts,
};
pub use observer_command::{ObserverDirection, ObserverPosition};
pub use road_command::{RoadCommandReply, RoadObservation};
pub use route_preview::{
    MAX_TRAVEL_PREVIEW_INPUTS, NavigationTravelPoint, NavigationTravelPreview,
};
use simumonde_core::command_checkpoint::{
    self, CheckpointError, CommandCheckpoint, CommandSession, TypedRecoveryInspection,
};
use simumonde_core::command_receipts::ReceiptError;
use simumonde_core::command_transaction::{CommandError, CommandOutcome};
use simumonde_core::lod::Lod;
use simumonde_core::render_frame::ObservationFrame;
use simumonde_core::scheduler::{Config, Counters, Error, Scheduler};
use std::path::Path;
use std::time::Instant;
pub use timing::NavigationTiming;
use timing::TimingWindow;
pub use wait_withdrawal::{HistoricalWaitObservation, WaitWithdrawal, WaitWithdrawalReceipt};

const MAGIC: &[u8; 8] = b"SMNSES01";
const SPEED_STATE_MAGIC: &[u8; 8] = b"SMNSES02";
const SPEED_COMMAND: &[u8; 8] = b"SMNSPD01";
const PAUSED_STATE_MAGIC: &[u8; 8] = b"SMNSES03";
const PAUSE_COMMAND: &[u8; 8] = b"SMNPAU01";
const WEATHER_STATE_MAGIC: &[u8; 8] = b"SMNSES04";
const WEATHER_COMMAND: &[u8; 8] = b"SMNWTH01";
const SAVE_COMMAND: &[u8; 8] = b"SMNSAV01";
const MAINTENANCE_STATE_MAGIC: &[u8; 8] = b"SMNSES05";
const EXACT_STEP_COMMAND: &[u8; 8] = b"SMNEXA01";
const HISTORICAL_RATE_STATE_MAGIC: &[u8; 8] = b"SMNSES06";
const HISTORICAL_RATE_COMMAND: &[u8; 8] = b"SMNSPD02";
const HISTORICAL_EXACT_STEP_COMMAND: &[u8; 8] = b"SMNEXA02";

#[derive(Clone, Copy, Default)]
struct NavigationControls {
    speed: NavigationSpeed,
    paused: bool,
    maintenance_restore: Option<u32>,
}

/// A finite archived playback factor in the original bounded range,
/// represented by its unchanged binary64 bits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HistoricalPlaybackFactor(u64);

/// Native playback rate. Existing presets retain their persistent bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NavigationSpeed {
    #[default]
    Normal,
    Double,
    Quadruple,
    Octuple,
    Quarter,
    Half,
    Historical(HistoricalPlaybackFactor),
}

impl NavigationSpeed {
    pub fn from_multiplier(value: u8) -> Option<Self> {
        match value {
            1 => Some(Self::Normal),
            2 => Some(Self::Double),
            4 => Some(Self::Quadruple),
            8 => Some(Self::Octuple),
            _ => None,
        }
    }

    /// Factor used for simulation time, never an encoded receipt byte.
    pub const fn multiplier(self) -> f64 {
        match self {
            Self::Quarter => 0.25,
            Self::Half => 0.5,
            Self::Normal => 1.0,
            Self::Double => 2.0,
            Self::Quadruple => 4.0,
            Self::Octuple => 8.0,
            Self::Historical(HistoricalPlaybackFactor(bits)) => f64::from_bits(bits),
        }
    }

    pub fn from_factor(value: f64) -> Option<Self> {
        match value {
            0.25 => Some(Self::Quarter),
            0.5 => Some(Self::Half),
            1.0 => Some(Self::Normal),
            2.0 => Some(Self::Double),
            4.0 => Some(Self::Quadruple),
            8.0 => Some(Self::Octuple),
            _ => None,
        }
    }

    /// Read the actual binary64 value an older World could load, without
    /// rounding it to a preset. Runtime preset APIs need not widen.
    pub fn from_historical_factor(value: f64) -> Option<Self> {
        Self::from_factor(value).or_else(|| {
            (0.25..=8.0)
                .contains(&value)
                .then(|| Self::Historical(HistoricalPlaybackFactor(value.to_bits())))
        })
    }

    const fn wire_code(self) -> Option<u8> {
        Some(match self {
            Self::Normal => 1,
            Self::Double => 2,
            Self::Quadruple => 4,
            Self::Octuple => 8,
            Self::Quarter => 9,
            Self::Half => 10,
            Self::Historical(_) => return None,
        })
    }

    fn from_wire_code(value: u8) -> Option<Self> {
        match value {
            9 => Some(Self::Quarter),
            10 => Some(Self::Half),
            _ => Self::from_multiplier(value),
        }
    }

    fn from_historical_bits(raw: [u8; 8]) -> Option<Self> {
        Self::from_historical_factor(f64::from_le_bytes(raw))
            .filter(|value| matches!(value, Self::Historical(_)))
    }

    fn from_receipt_bytes(raw: &[u8]) -> Option<Self> {
        match raw {
            [value] => Self::from_wire_code(*value),
            _ => Self::from_historical_bits(raw.try_into().ok()?),
        }
    }
}
/// Largest population supported by an authoritative navigation session.
pub const MAX_POPULATION: u16 = 2048;
const MAX_PLACES: usize = 1024;
const MAX_ELAPSED_MS: u16 = 1000;

#[derive(Clone)]
pub struct NavigationSetup {
    pub population: u16,
    pub seed: u32,
    pub places: Vec<(Rectangle, u32)>,
}

impl NavigationSetup {
    /// Build the exact publicly catalogued geometry and admission indices.
    /// Seed is the source identity; navigation restores actual positions.
    pub fn historical(layout: HistoricalLayout, population: u16, seed: u32) -> Self {
        Self {
            population,
            seed,
            places: layout
                .places()
                .iter()
                .filter_map(|place| place.default_capacity.map(|cap| (place.rectangle, cap)))
                .collect(),
        }
    }
}

pub struct NavigationStatus {
    pub weather: Weather,
    pub paused: bool,
    pub speed: NavigationSpeed,
    pub clock: Counters,
    pub frame: ObservationFrame,
}

#[derive(Debug, PartialEq, Eq)]
pub struct AdvanceReply {
    pub ticks: u32,
    pub world_tick: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HistoricalAdvanceReceipt {
    Matched { world_tick: u64, ticks: u32 },
    Conflict,
    UnknownOrEvicted,
}

/// Result of a read-only reconciliation of one exact pause/resume command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HistoricalPauseReceipt {
    Matched { recorded_paused: bool },
    Conflict,
    UnknownOrEvicted,
}

#[derive(Debug)]
pub enum NavigationSessionError {
    Checkpoint(CheckpointError),
    Navigation(NavigationFileError),
    World(ScheduleError),
    Road(crate::road::RoadError),
    Clock(Error),
    InvalidState,
    InvalidSetup,
    InvalidElapsed,
    ExactStepUnavailable,
    DestinationTickChanged,
    CapacityResetTickChanged,
    RoadEditTickChanged,
    ObserverTickChanged,
    CapacityPairTickChanged,
    WaitWithdrawalChanged,
}

pub type AdvanceError = CommandError<NavigationSessionError, CheckpointError>;

/// A bounded summary of a projected cut accepted by the native receiver.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NavigationCutPreflight {
    pub population: u16,
    pub ticks: u64,
    pub closed_roads: usize,
    pub waiting_requests: usize,
}

/// Reconstructed physical load and any currently retained admission waits.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NavigationBuildingLoad {
    pub place: usize,
    pub load: BuildingLoad,
    pub waiting: WaitingStats,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NavigationAdmissionSnapshot {
    pub ticks: u64,
    pub time: f64,
    pub buildings: Vec<NavigationBuildingLoad>,
}

/// A hypothetical crossing, not a route plan or a reservation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NavigationEntryPreview {
    pub ticks: u64,
    pub blocks: Vec<EntryBlock>,
}

/// Read-only cadence for one resident at the checkpoint's current distance
/// and observer position. This is eligibility, not a promise of movement.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NavigationResidentSchedule {
    pub resident_id: u32,
    pub ticks: u64,
    pub last_update_seconds: f64,
    pub lod: Lod,
    pub paused: bool,
    pub next_due_tick: Option<u64>,
}

pub struct NavigationSession {
    setup: NavigationSetup,
    session: CommandSession,
    timing: TimingWindow,
}

impl NavigationSession {
    /// Initialize a fresh navigation world without overwriting existing files.
    /// The caller provides the same setup on every open. The initial goals are
    /// persisted; only the last bounded window of receipt keys can be replayed.
    pub fn create(
        path: &Path,
        setup: NavigationSetup,
        observer: [f64; 2],
        goals: &[(usize, [f32; 2])],
    ) -> Result<Self, NavigationSessionError> {
        if goals.len() > usize::from(setup.population) {
            return Err(NavigationSessionError::InvalidSetup);
        }
        let mut world = new_world(&setup)?;
        world
            .set_observer(observer)
            .map_err(NavigationSessionError::World)?;
        for &(slot, goal) in goals {
            world
                .set_goal(slot, goal)
                .map_err(NavigationSessionError::World)?;
        }
        let state = encode(
            &setup,
            &world,
            Counters::default(),
            NavigationControls::default(),
        )?;
        let session =
            CommandSession::create(path, state).map_err(NavigationSessionError::Checkpoint)?;
        Ok(Self {
            setup,
            session,
            timing: TimingWindow::default(),
        })
    }

    /// Publish an explicitly projected navigation cut in a fresh native
    /// session. The source layout and roster must match; no archived
    /// receipts or host-wall debt are inferred. Weather is metadata only.
    pub fn create_from_cut(
        path: &Path,
        setup: NavigationSetup,
        cut: NavigationCheckpoint,
        speed: NavigationSpeed,
        weather: Weather,
    ) -> Result<Self, NavigationSessionError> {
        let state = Self::prepare_projected_cut(&setup, cut, speed, weather)?;
        let session = CommandSession::create_published(path, state)
            .map_err(NavigationSessionError::Checkpoint)?;
        Ok(Self {
            setup,
            session,
            timing: TimingWindow::default(),
        })
    }

    /// Check all typed restore and native serialization rules without
    /// allocating a published or staging path or exposing resident data.
    pub fn preflight_cut(
        setup: &NavigationSetup,
        cut: NavigationCheckpoint,
        speed: NavigationSpeed,
        weather: Weather,
    ) -> Result<NavigationCutPreflight, NavigationSessionError> {
        let state = Self::prepare_projected_cut(setup, cut, speed, weather)?;
        let (world, counters, _) = decode(setup, &state)?;
        let accepted = world.navigation_checkpoint();
        Ok(NavigationCutPreflight {
            population: setup.population,
            ticks: counters.ticks,
            closed_roads: accepted.infrastructure.0.closed_edges.len(),
            waiting_requests: accepted
                .infrastructure
                .1
                .queues
                .iter()
                .map(|(_, rows)| rows.len())
                .sum(),
        })
    }

    /// Reconstruct the initial V2 seed using precisely the publication encoder.
    /// No receipt, scheduler debt, or independently advanced state may be present.
    pub fn verify_projected_seed(
        path: &Path,
        setup: &NavigationSetup,
        cut: NavigationCheckpoint,
        speed: NavigationSpeed,
        weather: Weather,
    ) -> Result<usize, NavigationSessionError> {
        let state = Self::prepare_projected_cut(setup, cut, speed, weather)?;
        let expected = command_checkpoint::encode_v2(&CommandCheckpoint {
            state,
            receipts: Default::default(),
        })
        .map_err(NavigationSessionError::Checkpoint)?;
        let (actual, _) = command_checkpoint::read_published_v2(path)
            .map_err(NavigationSessionError::Checkpoint)?;
        if actual != expected {
            return Err(NavigationSessionError::InvalidState);
        }
        Ok(actual.len())
    }

    fn prepare_projected_cut(
        setup: &NavigationSetup,
        mut cut: NavigationCheckpoint,
        speed: NavigationSpeed,
        weather: Weather,
    ) -> Result<Vec<u8>, NavigationSessionError> {
        if cut.time > 9_007_199_254_740_991.0 || cut.tick > 9_007_199_254_740_991 {
            return Err(NavigationSessionError::InvalidState);
        }
        let mut world = new_world(setup)?;
        let paused = cut.paused;
        cut.paused = false; // Native session pause is owned by Controls.
        for (place, rows) in &cut.infrastructure.1.queues {
            let rect = cut
                .configured_places
                .get(*place)
                .ok_or(NavigationSessionError::InvalidState)?
                .0;
            if rows.iter().any(|request| {
                cut.agents
                    .get(request.id as usize)
                    .is_none_or(|agent| rect.contains(agent.position.map(f64::from)))
            }) {
                return Err(NavigationSessionError::InvalidState);
            }
        }
        world.restore_navigation_checkpoint(&cut).map_err(|error| {
            NavigationSessionError::Navigation(NavigationFileError::World(error))
        })?;
        world.set_weather(weather);
        let counters = Counters {
            ticks: cut.tick,
            ..Counters::default()
        };
        restored_scheduler(counters)?;
        encode(
            setup,
            &world,
            counters,
            NavigationControls {
                speed,
                paused,
                maintenance_restore: None,
            },
        )
    }

    /// Observe the same committed navigation cut used by status. Useful for
    /// comparing the retained topology and FIFO without opening domain state.
    pub fn navigation_cut(&self) -> Result<NavigationCheckpoint, NavigationSessionError> {
        let (world, _, controls) = decode(&self.setup, self.session.state())?;
        let mut checkpoint = world.navigation_checkpoint();
        checkpoint.paused = controls.paused;
        Ok(checkpoint)
    }

    /// Reopen a frozen native V2 file on one explicitly declared geometry.
    /// Infer only the bounded population and seed from its checked header;
    /// the complete typed layout and roster still have to match.
    pub fn open_historical(
        path: &Path,
        layout: HistoricalLayout,
    ) -> Result<Self, NavigationSessionError> {
        let (_, candidate) = simumonde_core::command_checkpoint::read_published_v2(path)
            .map_err(NavigationSessionError::Checkpoint)?;
        let setup = historical_candidate_setup(&candidate, layout)?;
        let session = CommandSession::open(path).map_err(NavigationSessionError::Checkpoint)?;
        if !session
            .matches_checkpoint(&candidate)
            .map_err(NavigationSessionError::Checkpoint)?
        {
            return Err(NavigationSessionError::InvalidState);
        }
        Ok(Self {
            setup,
            session,
            timing: TimingWindow::default(),
        })
    }

    /// Classify the exact committed destination and one explicit stage against
    /// the named geometry. Neither file is ever written, promoted or selected
    /// as authority by this report. Use a private, quiescent directory.
    pub fn inspect_historical_recovery(
        committed: &Path,
        staging: &Path,
        layout: HistoricalLayout,
    ) -> Result<TypedRecoveryInspection, NavigationSessionError> {
        command_checkpoint::inspect_validated_recovery(committed, staging, |candidate| {
            historical_candidate_setup(candidate, layout).is_ok()
        })
        .map_err(NavigationSessionError::Checkpoint)
    }

    /// Reconcile an uncertain `advance` against one typed published snapshot.
    /// No command is retried or registered; no named staging file is accepted.
    pub fn check_historical_advance_receipt(
        path: &Path,
        layout: HistoricalLayout,
        key: &str,
        elapsed_ms: u16,
    ) -> Result<HistoricalAdvanceReceipt, AdvanceError> {
        let mut results =
            Self::check_historical_advance_receipts(path, layout, &[(key, elapsed_ms)])?;
        results
            .pop()
            .ok_or(CommandError::Apply(NavigationSessionError::InvalidState))
    }

    /// Check an ordered list against one snapshot. An invalid command
    /// rejects the whole result, without applying or recording anything.
    pub fn check_historical_advance_receipts(
        path: &Path,
        layout: HistoricalLayout,
        requests: &[(&str, u16)],
    ) -> Result<Vec<HistoricalAdvanceReceipt>, AdvanceError> {
        if !(1..=128).contains(&requests.len()) {
            return Err(CommandError::Apply(NavigationSessionError::InvalidSetup));
        }
        let (_, candidate) =
            command_checkpoint::read_published_v2(path).map_err(CommandError::Persist)?;
        historical_candidate_setup(&candidate, layout).map_err(CommandError::Apply)?;
        requests
            .iter()
            .map(|(key, elapsed_ms)| {
                let digest = elapsed_advance_digest(*elapsed_ms)?;
                match candidate.receipts.lookup(key, digest) {
                    Ok(Some(bytes)) => {
                        let reply = parse_reply(bytes)?;
                        Ok(HistoricalAdvanceReceipt::Matched {
                            world_tick: reply.world_tick,
                            ticks: reply.ticks,
                        })
                    }
                    Ok(None) => Ok(HistoricalAdvanceReceipt::UnknownOrEvicted),
                    Err(ReceiptError::ConflictingPayload) => Ok(HistoricalAdvanceReceipt::Conflict),
                    Err(error) => Err(CommandError::Receipt(error)),
                }
            })
            .collect()
    }

    /// Reconcile a lost pause/resume response. Read one typed committed
    /// checkpoint and never register a command, replay a write or start time.
    pub fn check_historical_pause_receipt(
        path: &Path,
        layout: HistoricalLayout,
        key: &str,
        paused: bool,
    ) -> Result<HistoricalPauseReceipt, AdvanceError> {
        let (_, candidate) =
            command_checkpoint::read_published_v2(path).map_err(CommandError::Persist)?;
        historical_candidate_setup(&candidate, layout).map_err(CommandError::Apply)?;
        match candidate.receipts.lookup(key, pause_digest(paused)) {
            Ok(Some(bytes)) => match bytes.as_slice() {
                [0] if !paused => Ok(HistoricalPauseReceipt::Matched {
                    recorded_paused: false,
                }),
                [1] if paused => Ok(HistoricalPauseReceipt::Matched {
                    recorded_paused: true,
                }),
                _ => Err(CommandError::Apply(NavigationSessionError::InvalidState)),
            },
            Ok(None) => Ok(HistoricalPauseReceipt::UnknownOrEvicted),
            Err(ReceiptError::ConflictingPayload) => Ok(HistoricalPauseReceipt::Conflict),
            Err(error) => Err(CommandError::Receipt(error)),
        }
    }

    /// Read load and waiting statistics from the same authoritative restored
    /// navigation state. No scheduler tick, expiration, or renewal is applied.
    pub fn admission_snapshot(
        &self,
        threshold: f64,
    ) -> Result<NavigationAdmissionSnapshot, NavigationSessionError> {
        let (world, counters, _) = decode(&self.setup, self.session.state())?;
        Self::admission_snapshot_at(&world, counters.ticks, threshold)
    }

    /// Compare a bounded list of thresholds on one restored native frontier,
    /// not a series of independently reopened states. Reject the entire list
    /// before returning a report if any threshold is invalid.
    pub fn admission_snapshot_batch(
        &self,
        thresholds: &[f64],
    ) -> Result<Vec<NavigationAdmissionSnapshot>, NavigationSessionError> {
        if thresholds.is_empty()
            || thresholds.len() > 16
            || thresholds
                .iter()
                .any(|value| !value.is_finite() || *value < 0.0)
        {
            return Err(NavigationSessionError::InvalidState);
        }
        let (world, counters, _) = decode(&self.setup, self.session.state())?;
        thresholds
            .iter()
            .map(|&threshold| Self::admission_snapshot_at(&world, counters.ticks, threshold))
            .collect()
    }

    fn admission_snapshot_at(
        world: &MobilityWorld,
        ticks: u64,
        threshold: f64,
    ) -> Result<NavigationAdmissionSnapshot, NavigationSessionError> {
        let occupancy = world.mobility().occupancy();
        let buildings = world
            .admission_diagnostics(threshold)
            .map_err(NavigationSessionError::World)?
            .into_iter()
            .map(|record| {
                let load = occupancy
                    .building_load(record.place)
                    .ok_or(NavigationSessionError::InvalidState)?;
                Ok(NavigationBuildingLoad {
                    place: record.place,
                    load,
                    waiting: record.waiting,
                })
            })
            .collect::<Result<Vec<_>, NavigationSessionError>>()?;
        Ok(NavigationAdmissionSnapshot {
            ticks,
            time: world.time(),
            buildings,
        })
    }

    /// Evaluate only entry gates along the segment from a known resident's
    /// published position. No movement, route planning or queue write occurs.
    pub fn preview_admission(
        &self,
        resident_id: u32,
        destination: [f64; 2],
    ) -> Result<NavigationEntryPreview, NavigationSessionError> {
        let (world, counters, _) = decode(&self.setup, self.session.state())?;
        let mobility = world.mobility();
        let population = mobility.population();
        let slot = population
            .agent_ids()
            .iter()
            .position(|&id| id == resident_id)
            .ok_or(NavigationSessionError::InvalidSetup)?;
        let from = [
            f64::from(population.x()[slot]),
            f64::from(population.y()[slot]),
        ];
        let blocks = mobility
            .occupancy()
            .preview_entry(slot as u32, from, destination)
            .map_err(|error| {
                NavigationSessionError::World(ScheduleError::Mobility(
                    crate::mobility::MobilityError::Occupancy(error),
                ))
            })?;
        Ok(NavigationEntryPreview {
            ticks: counters.ticks,
            blocks,
        })
    }

    pub fn historical_identity(&self) -> (u16, u32) {
        (self.setup.population, self.setup.seed)
    }

    /// Reopen a matching checkpoint. Unknown or invalid state is never reset.
    pub fn open(path: &Path, setup: NavigationSetup) -> Result<Self, NavigationSessionError> {
        let session = CommandSession::open(path).map_err(NavigationSessionError::Checkpoint)?;
        decode(&setup, session.state())?;
        Ok(Self {
            setup,
            session,
            timing: TimingWindow::default(),
        })
    }

    pub fn status(&self) -> Result<NavigationStatus, NavigationSessionError> {
        let (world, clock, controls) = decode(&self.setup, self.session.state())?;
        Ok(NavigationStatus {
            weather: world.weather(),
            speed: controls.speed,
            paused: controls.paused,
            clock,
            frame: observe_mobility(&world),
        })
    }

    /// Inspect scheduler eligibility without stepping or committing a receipt.
    /// No eligible tick is reported for a paused or exhausted clock.
    pub fn resident_schedule(
        &self,
        resident_id: u32,
    ) -> Result<NavigationResidentSchedule, NavigationSessionError> {
        let (world, clock, controls) = decode(&self.setup, self.session.state())?;
        let population = world.mobility().population();
        let slot = population
            .agent_ids()
            .iter()
            .position(|&id| id == resident_id)
            .ok_or(NavigationSessionError::InvalidSetup)?;
        let observer = world.observer();
        let dx = f64::from(population.x()[slot]) - observer[0];
        let dy = f64::from(population.y()[slot]) - observer[1];
        let lod = Lod::from_distance_squared(dx * dx + dy * dy)
            .ok_or(NavigationSessionError::InvalidState)?;
        let next_due_tick = if controls.paused {
            None
        } else {
            lod.next_due_after(clock.ticks, slot as u64)
        };
        Ok(NavigationResidentSchedule {
            resident_id,
            ticks: clock.ticks,
            last_update_seconds: population.last_update()[slot],
            lod,
            paused: controls.paused,
            next_due_tick,
        })
    }

    /// Read only the published observer's bounded visible projection.
    pub fn visible_frame(&self, limit: usize) -> Result<ObservationFrame, NavigationSessionError> {
        if !(1..=VISIBLE_FRAME_LIMIT).contains(&limit) {
            return Err(NavigationSessionError::InvalidSetup);
        }
        let (world, _, _) = decode(&self.setup, self.session.state())?;
        observe_visible_mobility(&world, limit).ok_or(NavigationSessionError::InvalidSetup)
    }

    /// Publish the current state and a save receipt without stepping or
    /// re-encoding the simulation. Success means the checkpoint transaction
    /// completed; replay returns the original saved tick without another write.
    pub fn save_current(&mut self, key: &str) -> Result<CommandOutcome<u64>, AdvanceError> {
        let mut digest = [0; 32];
        digest[..8].copy_from_slice(SAVE_COMMAND);
        let receipt = self.session.submit_cooperative(key, digest, |state| {
            let (world, _, _) = decode(&self.setup, state)?;
            Ok(world.tick().to_le_bytes().to_vec())
        })?;
        let read = |bytes: Vec<u8>| {
            bytes
                .try_into()
                .map(u64::from_le_bytes)
                .map_err(|_| CommandError::Apply(NavigationSessionError::InvalidState))
        };
        match receipt {
            CommandOutcome::Applied(bytes) => Ok(CommandOutcome::Applied(read(bytes)?)),
            CommandOutcome::Replayed(bytes) => Ok(CommandOutcome::Replayed(read(bytes)?)),
        }
    }

    /// Export only the exact committed, checked native navigation session.
    /// No path argument, model step, receipt or write is performed.
    pub fn published_checkpoint_bytes(&self) -> Result<Vec<u8>, NavigationSessionError> {
        self.session
            .published_v2_bytes()
            .map_err(NavigationSessionError::Checkpoint)
    }

    /// Process-local durations of the last committed mobility steps.
    /// No receipt replay, paused command, checkpoint I/O or HTTP work is measured.
    pub fn engine_timing(&self) -> NavigationTiming {
        self.timing.summary()
    }

    /// Supply at most 1,000 ms of measured input per command. The scheduler
    /// applies up to four fixed 100 ms model steps; each moves the actual
    /// world once, and any unconsumed scheduling debt survives a reopen.
    pub fn advance(
        &mut self,
        key: &str,
        elapsed_ms: u16,
    ) -> Result<CommandOutcome<AdvanceReply>, AdvanceError> {
        let digest = elapsed_advance_digest(elapsed_ms)?;
        self.advance_transaction(key, digest, f64::from(elapsed_ms), None)
    }

    /// Confirm only a previously published finite exact-step receipt.
    /// No missing or expired key can create a step here. The current disk
    /// checkpoint and in-memory owner must agree before returning history.
    pub fn published_exact_step_receipt(
        &self,
        key: &str,
        expected_tick: u64,
        expected_speed: NavigationSpeed,
    ) -> Result<Option<AdvanceReply>, AdvanceError> {
        self.session
            .published_v2_bytes()
            .map_err(CommandError::Persist)?;
        let digest = exact_step_digest(expected_tick, expected_speed);
        let receipt = self
            .session
            .lookup_receipt(key, digest)
            .map_err(CommandError::Receipt)?;
        receipt
            .map(|bytes| {
                let reply = parse_reply(bytes)?;
                if reply.ticks != 1 || expected_tick.checked_add(1) != Some(reply.world_tick) {
                    return Err(CommandError::Apply(NavigationSessionError::InvalidState));
                }
                Ok(reply)
            })
            .transpose()
    }

    /// Commit exactly one native step against the caller's observed clock
    /// and rate. A stale, paused or debt-bearing owner will not publish a
    /// fresh command. An already committed key still replays its old reply.
    pub fn advance_exact_step(
        &mut self,
        key: &str,
        expected_tick: u64,
        expected_speed: NavigationSpeed,
    ) -> Result<CommandOutcome<AdvanceReply>, AdvanceError> {
        self.advance_transaction(
            key,
            exact_step_digest(expected_tick, expected_speed),
            Config::default().tick_ms,
            Some((expected_tick, expected_speed)),
        )
    }

    fn advance_transaction(
        &mut self,
        key: &str,
        digest: simumonde_core::command_receipts::CommandDigest,
        elapsed_ms: f64,
        exact: Option<(u64, NavigationSpeed)>,
    ) -> Result<CommandOutcome<AdvanceReply>, AdvanceError> {
        let mut measured = Vec::new();
        let reply = self.session.submit_cooperative(key, digest, |bytes| {
            let (mut world, saved, controls) = decode(&self.setup, bytes)?;
            if exact.is_some_and(|(tick, speed)| {
                tick != world.tick()
                    || speed != controls.speed
                    || controls.paused
                    || saved.debt_ms != 0.0
            }) {
                return Err(NavigationSessionError::ExactStepUnavailable);
            }
            if controls.paused {
                let mut answer = Vec::with_capacity(12);
                answer.extend_from_slice(&0_u32.to_le_bytes());
                answer.extend_from_slice(&world.tick().to_le_bytes());
                return Ok(answer);
            }
            let config = Config::default();
            let forecast = restored_scheduler(saved)?
                .preview(elapsed_ms, false)
                .map_err(NavigationSessionError::Clock)?;
            if exact.is_some() && (forecast.batch != 1 || forecast.counters.debt_ms != 0.0) {
                return Err(NavigationSessionError::ExactStepUnavailable);
            }
            for _ in 0..forecast.batch {
                let begin = Instant::now();
                world
                    .step(config.tick_ms / 1000.0, controls.speed.multiplier())
                    .map_err(NavigationSessionError::World)?;
                measured.push(begin.elapsed());
            }
            if world.tick() != forecast.counters.ticks {
                return Err(NavigationSessionError::InvalidState);
            }
            let mut answer = Vec::with_capacity(12);
            answer.extend_from_slice(&forecast.batch.to_le_bytes());
            answer.extend_from_slice(&world.tick().to_le_bytes());
            *bytes = encode(&self.setup, &world, forecast.counters, controls)?;
            Ok(answer)
        })?;
        match reply {
            CommandOutcome::Applied(bytes) => {
                let reply = parse_reply(&bytes)?;
                self.timing.extend(measured);
                Ok(CommandOutcome::Applied(reply))
            }
            CommandOutcome::Replayed(bytes) => Ok(CommandOutcome::Replayed(parse_reply(&bytes)?)),
        }
    }
    /// Change the simulation rate without consuming time or scheduler debt.
    /// Replaying an old key returns its original rate without changing the
    /// active rate. Advances retain their original elapsed-input identity:
    /// replaying an advance after a speed change never reruns it.
    pub fn set_speed(
        &mut self,
        key: &str,
        new_speed: NavigationSpeed,
    ) -> Result<CommandOutcome<NavigationSpeed>, AdvanceError> {
        let mut digest = [0; 32];
        let response = if let Some(code) = new_speed.wire_code() {
            digest[..8].copy_from_slice(SPEED_COMMAND);
            digest[8] = code;
            vec![code]
        } else {
            digest[..8].copy_from_slice(HISTORICAL_RATE_COMMAND);
            let bits = new_speed.multiplier().to_le_bytes();
            digest[8..16].copy_from_slice(&bits);
            bits.to_vec()
        };
        let result = self.session.submit_cooperative(key, digest, |bytes| {
            let (world, counters, mut controls) = decode(&self.setup, bytes)?;
            controls.speed = new_speed;
            *bytes = encode(&self.setup, &world, counters, controls)?;
            Ok(response)
        })?;
        fn read(bytes: &[u8]) -> Result<NavigationSpeed, AdvanceError> {
            NavigationSpeed::from_receipt_bytes(bytes)
                .ok_or(CommandError::Apply(NavigationSessionError::InvalidState))
        }
        match result {
            CommandOutcome::Applied(bytes) => Ok(CommandOutcome::Applied(read(&bytes)?)),
            CommandOutcome::Replayed(bytes) => Ok(CommandOutcome::Replayed(read(&bytes)?)),
        }
    }
    /// Freeze or resume the authoritative navigation clock. Control commands
    /// consume no input time. Advance commands while frozen commit a zero-tick
    /// receipt, discard their own elapsed input and retain pre-existing debt.
    pub fn set_paused(
        &mut self,
        key: &str,
        paused: bool,
    ) -> Result<CommandOutcome<bool>, AdvanceError> {
        let result = self
            .session
            .submit_cooperative(key, pause_digest(paused), |bytes| {
                let (world, counters, mut controls) = decode(&self.setup, bytes)?;
                controls.paused = paused;
                *bytes = encode(&self.setup, &world, counters, controls)?;
                Ok(vec![u8::from(paused)])
            })?;
        fn read(bytes: &[u8]) -> Result<bool, AdvanceError> {
            match bytes {
                [0] => Ok(false),
                [1] => Ok(true),
                _ => Err(CommandError::Apply(NavigationSessionError::InvalidState)),
            }
        }
        match result {
            CommandOutcome::Applied(bytes) => Ok(CommandOutcome::Applied(read(&bytes)?)),
            CommandOutcome::Replayed(bytes) => Ok(CommandOutcome::Replayed(read(&bytes)?)),
        }
    }
    /// Change the world's descriptive weather without advancing its clock or
    /// modifying movement. Old receipts return the original weather without
    /// applying it a second time.
    pub fn set_weather(
        &mut self,
        key: &str,
        weather: Weather,
    ) -> Result<CommandOutcome<Weather>, AdvanceError> {
        let value = weather_code(weather);
        let mut digest = [0; 32];
        digest[..8].copy_from_slice(WEATHER_COMMAND);
        digest[8] = value;
        let result = self.session.submit_cooperative(key, digest, |bytes| {
            let (mut world, counters, controls) = decode(&self.setup, bytes)?;
            world.set_weather(weather);
            *bytes = encode(&self.setup, &world, counters, controls)?;
            Ok(vec![value])
        })?;
        fn read(bytes: &[u8]) -> Result<Weather, AdvanceError> {
            let [value] = bytes else {
                return Err(CommandError::Apply(NavigationSessionError::InvalidState));
            };
            read_weather(*value).map_err(CommandError::Apply)
        }
        match result {
            CommandOutcome::Applied(bytes) => Ok(CommandOutcome::Applied(read(&bytes)?)),
            CommandOutcome::Replayed(bytes) => Ok(CommandOutcome::Replayed(read(&bytes)?)),
        }
    }
}

fn pause_digest(paused: bool) -> [u8; 32] {
    let mut digest = [0; 32];
    digest[..8].copy_from_slice(PAUSE_COMMAND);
    digest[8] = u8::from(paused);
    digest
}

fn elapsed_advance_digest(elapsed_ms: u16) -> Result<[u8; 32], AdvanceError> {
    if elapsed_ms > MAX_ELAPSED_MS {
        return Err(CommandError::Apply(NavigationSessionError::InvalidElapsed));
    }
    let mut digest = [0; 32];
    digest[..8].copy_from_slice(MAGIC);
    digest[8..10].copy_from_slice(&elapsed_ms.to_le_bytes());
    Ok(digest)
}

fn exact_step_digest(tick: u64, speed: NavigationSpeed) -> [u8; 32] {
    let mut digest = [0; 32];
    digest[8..16].copy_from_slice(&tick.to_le_bytes());
    if let Some(code) = speed.wire_code() {
        digest[..8].copy_from_slice(EXACT_STEP_COMMAND);
        digest[16] = code;
    } else {
        digest[..8].copy_from_slice(HISTORICAL_EXACT_STEP_COMMAND);
        digest[16..24].copy_from_slice(&speed.multiplier().to_le_bytes());
    }
    digest
}

fn parse_reply(mut bytes: &[u8]) -> Result<AdvanceReply, AdvanceError> {
    if bytes.len() != 12 {
        return Err(CommandError::Apply(NavigationSessionError::InvalidState));
    }
    let ticks = field(&mut bytes)
        .map(u32::from_le_bytes)
        .map_err(CommandError::Apply)?;
    let world_tick = field(&mut bytes)
        .map(u64::from_le_bytes)
        .map_err(CommandError::Apply)?;
    Ok(AdvanceReply { ticks, world_tick })
}

fn new_world(setup: &NavigationSetup) -> Result<MobilityWorld, NavigationSessionError> {
    if !(1..=MAX_POPULATION).contains(&setup.population) || setup.places.len() > MAX_PLACES {
        return Err(NavigationSessionError::InvalidSetup);
    }
    MobilityWorld::new(
        usize::from(setup.population),
        setup.seed,
        RoadNetwork::default(),
        &setup.places,
    )
    .map_err(NavigationSessionError::World)
}

fn restored_scheduler(counters: Counters) -> Result<Scheduler, NavigationSessionError> {
    let mut scheduler = Scheduler::new(Config::default()).map_err(NavigationSessionError::Clock)?;
    scheduler
        .restore_checkpoint(counters, 0.0)
        .map_err(NavigationSessionError::Clock)?;
    Ok(scheduler)
}

fn weather_code(weather: Weather) -> u8 {
    match weather {
        Weather::Clear => 0,
        Weather::Cloudy => 1,
        Weather::Rain => 2,
    }
}

fn read_weather(value: u8) -> Result<Weather, NavigationSessionError> {
    match value {
        0 => Ok(Weather::Clear),
        1 => Ok(Weather::Cloudy),
        2 => Ok(Weather::Rain),
        _ => Err(NavigationSessionError::InvalidState),
    }
}

fn encode(
    setup: &NavigationSetup,
    world: &MobilityWorld,
    c: Counters,
    controls: NavigationControls,
) -> Result<Vec<u8>, NavigationSessionError> {
    let state = world
        .navigation_state_bytes()
        .map_err(NavigationSessionError::Navigation)?;
    let multiplier = [controls.speed.wire_code().unwrap_or(0)];
    let weather = world.weather();
    let weather_controls = [
        multiplier[0],
        u8::from(controls.paused),
        weather_code(weather),
    ];
    let mut maintenance_controls = [0; 7];
    let mut historical_controls = [0; 14];
    let (magic, rate): (&[u8; 8], &[u8]) = if controls.speed.wire_code().is_none() {
        historical_controls[..8].copy_from_slice(&controls.speed.multiplier().to_le_bytes());
        historical_controls[8..10].copy_from_slice(&weather_controls[1..3]);
        historical_controls[10..]
            .copy_from_slice(&controls.maintenance_restore.unwrap_or(0).to_le_bytes());
        (HISTORICAL_RATE_STATE_MAGIC, &historical_controls)
    } else if let Some(restore) = controls.maintenance_restore {
        maintenance_controls[..3].copy_from_slice(&weather_controls);
        maintenance_controls[3..].copy_from_slice(&restore.to_le_bytes());
        (MAINTENANCE_STATE_MAGIC, &maintenance_controls)
    } else if weather != Weather::Clear {
        (WEATHER_STATE_MAGIC, &weather_controls)
    } else if controls.paused {
        (PAUSED_STATE_MAGIC, &multiplier)
    } else if controls.speed == NavigationSpeed::Normal {
        (MAGIC, &[])
    } else {
        (SPEED_STATE_MAGIC, &multiplier)
    };
    Ok([
        magic.as_slice(),
        rate,
        &setup.population.to_le_bytes(),
        &setup.seed.to_le_bytes(),
        &c.ticks.to_le_bytes(),
        &c.last_batch.to_le_bytes(),
        &c.debt_ms.to_le_bytes(),
        &c.dropped_ms.to_le_bytes(),
        &c.gap_events.to_le_bytes(),
        &c.catch_up_events.to_le_bytes(),
        &state,
    ]
    .concat())
}

fn historical_candidate_setup(
    candidate: &CommandCheckpoint,
    layout: HistoricalLayout,
) -> Result<NavigationSetup, NavigationSessionError> {
    let variants = [
        (HISTORICAL_RATE_STATE_MAGIC, 14),
        (MAINTENANCE_STATE_MAGIC, 7),
        (WEATHER_STATE_MAGIC, 3),
        (PAUSED_STATE_MAGIC, 1),
        (SPEED_STATE_MAGIC, 1),
        (MAGIC, 0),
    ];
    let mut header = variants
        .into_iter()
        .find_map(|(magic, controls)| {
            candidate
                .state
                .strip_prefix(magic)
                .and_then(|state| state.get(controls..))
        })
        .ok_or(NavigationSessionError::InvalidState)?;
    let population = u16::from_le_bytes(field(&mut header)?);
    let seed = u32::from_le_bytes(field(&mut header)?);
    let setup = NavigationSetup::historical(layout, population, seed);
    let (world, _, _) = decode(&setup, &candidate.state)?;
    if !checkpoint_preview::valid_receipts(candidate, world.tick(), &setup) {
        return Err(NavigationSessionError::InvalidState);
    }
    Ok(setup)
}

fn decode(
    setup: &NavigationSetup,
    bytes: &[u8],
) -> Result<(MobilityWorld, Counters, NavigationControls), NavigationSessionError> {
    let (mut bytes, speed, paused, weather, maintenance_restore) =
        if let Some(mut payload) = bytes.strip_prefix(HISTORICAL_RATE_STATE_MAGIC) {
            let speed = NavigationSpeed::from_historical_bits(field(&mut payload)?)
                .ok_or(NavigationSessionError::InvalidState)?;
            let [paused, weather] = field(&mut payload)?;
            let restore = u32::from_le_bytes(field(&mut payload)?);
            if paused > 1 {
                return Err(NavigationSessionError::InvalidState);
            }
            (
                payload,
                speed,
                paused != 0,
                read_weather(weather)?,
                (restore != 0).then_some(restore),
            )
        } else if let Some(mut payload) = bytes.strip_prefix(MAINTENANCE_STATE_MAGIC) {
            let [rate, paused, weather] = field(&mut payload)?;
            let restore = u32::from_le_bytes(field(&mut payload)?);
            let speed = NavigationSpeed::from_wire_code(rate)
                .ok_or(NavigationSessionError::InvalidState)?;
            let weather = read_weather(weather)?;
            if paused > 1 || restore == 0 {
                return Err(NavigationSessionError::InvalidState);
            }
            (payload, speed, paused != 0, weather, Some(restore))
        } else if let Some(payload) = bytes.strip_prefix(MAGIC) {
            (
                payload,
                NavigationSpeed::Normal,
                false,
                Weather::Clear,
                None,
            )
        } else if let Some(mut payload) = bytes.strip_prefix(WEATHER_STATE_MAGIC) {
            let [rate, paused, weather] = field(&mut payload)?;
            let speed = NavigationSpeed::from_wire_code(rate)
                .ok_or(NavigationSessionError::InvalidState)?;
            let weather = read_weather(weather)?;
            if paused > 1 || weather == Weather::Clear {
                return Err(NavigationSessionError::InvalidState);
            }
            (payload, speed, paused != 0, weather, None)
        } else if let Some(mut payload) = bytes.strip_prefix(PAUSED_STATE_MAGIC) {
            let [rate] = field(&mut payload)?;
            let speed = NavigationSpeed::from_wire_code(rate)
                .ok_or(NavigationSessionError::InvalidState)?;
            (payload, speed, true, Weather::Clear, None)
        } else if let Some(mut payload) = bytes.strip_prefix(SPEED_STATE_MAGIC) {
            let [rate] = field(&mut payload)?;
            let speed = NavigationSpeed::from_wire_code(rate)
                .filter(|value| *value != NavigationSpeed::Normal)
                .ok_or(NavigationSessionError::InvalidState)?;
            (payload, speed, false, Weather::Clear, None)
        } else {
            return Err(NavigationSessionError::InvalidState);
        };
    if u16::from_le_bytes(field(&mut bytes)?) != setup.population
        || u32::from_le_bytes(field(&mut bytes)?) != setup.seed
    {
        return Err(NavigationSessionError::InvalidSetup);
    }
    let counters = Counters {
        ticks: u64::from_le_bytes(field(&mut bytes)?),
        last_batch: u32::from_le_bytes(field(&mut bytes)?),
        debt_ms: f64::from_le_bytes(field(&mut bytes)?),
        dropped_ms: f64::from_le_bytes(field(&mut bytes)?),
        gap_events: u64::from_le_bytes(field(&mut bytes)?),
        catch_up_events: u64::from_le_bytes(field(&mut bytes)?),
    };
    restored_scheduler(counters)?;
    let mut world = new_world(setup)?;
    world
        .restore_navigation_state_bytes(bytes)
        .map_err(NavigationSessionError::Navigation)?;
    if world.tick() != counters.ticks || world.navigation_checkpoint().paused {
        return Err(NavigationSessionError::InvalidState);
    }
    if maintenance_restore.is_some() && maintenance_command::capacity(&world)? != 0 {
        return Err(NavigationSessionError::InvalidState);
    }
    world.set_weather(weather);
    Ok((
        world,
        counters,
        NavigationControls {
            speed,
            paused,
            maintenance_restore,
        },
    ))
}

fn field<const N: usize>(bytes: &mut &[u8]) -> Result<[u8; N], NavigationSessionError> {
    let (value, rest) = bytes
        .split_first_chunk()
        .ok_or(NavigationSessionError::InvalidState)?;
    *bytes = rest;
    Ok(*value)
}
