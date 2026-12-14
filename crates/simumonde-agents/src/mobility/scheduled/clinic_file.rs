//! Optional historical game continuation. No clinical model or external World wire.
use super::{
    ClinicQueue, ClinicServiceCutError, ClinicWorld, DecisionFrame, Place, ServiceWaitSnapshot,
};
use crate::clinic_queue::ServiceWait;
use crate::decision_transaction::DecisionPlaces;
use crate::mobility::HouseholdVisitCheckpoint;
use simumonde_core::command_checkpoint::{self, CommandSession};
use std::path::Path;

use super::super::visit_checkpoint::file as visit;

const MAGIC: &[u8; 8] = b"SMCLFD01";
const MAX_TREATED: u64 = 9_007_199_254_740_991;

#[derive(Debug)]
pub enum ClinicServiceFileError {
    Service(ClinicServiceCutError),
    Storage(command_checkpoint::CheckpointError),
    Format,
    Layout,
}

type Error = ClinicServiceFileError;

struct Rows {
    values: [u8; 6],
    wallet: u16,
    meters: [f32; 3],
}

struct Decoded {
    visits: HouseholdVisitCheckpoint,
    rows: Vec<Rows>,
    queue: ClinicQueue,
    medicine: usize,
    treated: u64,
    open: bool,
}

struct Reader<'a>(&'a [u8]);
impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], Error> {
        let (prefix, rest) = self.0.split_at_checked(n).ok_or(Error::Format)?;
        self.0 = rest;
        Ok(prefix)
    }

    fn take_array<const N: usize>(&mut self) -> Result<[u8; N], Error> {
        self.take(N)?.try_into().map_err(|_| Error::Format)
    }
}

fn place_parts(place: Place) -> [f64; 4] {
    [place.x, place.y, place.width, place.height]
}

fn encode(world: &ClinicWorld) -> Result<Vec<u8>, Error> {
    let cut = world.service_cut().map_err(Error::Service)?;
    let visits =
        visit::encode(&world.world.household_visit_checkpoint()).map_err(|_| Error::Format)?;
    let p = world.world.mobility().population();
    let mut bytes = Vec::new();
    bytes.extend_from_slice(MAGIC);
    for value in place_parts(world.place) {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes.extend_from_slice(&(cut.medicine as u64).to_le_bytes());
    bytes.extend_from_slice(&cut.treated.to_le_bytes());
    bytes.push(u8::from(cut.open));
    bytes.extend_from_slice(
        &u32::try_from(visits.len())
            .map_err(|_| Error::Format)?
            .to_le_bytes(),
    );
    bytes.extend_from_slice(&visits);
    for i in 0..p.count() {
        bytes.extend_from_slice(&[
            p.health[i],
            p.energy[i],
            p.hunger[i],
            p.state[i],
            p.jobs[i],
            p.employer[i],
        ]);
        bytes.extend_from_slice(&p.wallet[i].to_le_bytes());
        for v in [p.work_seconds[i], p.hunger_acc[i], p.energy_acc[i]] {
            bytes.extend_from_slice(&v.to_le_bytes());
        }
    }
    bytes.extend_from_slice(&(cut.wait.waiting.len() as u32).to_le_bytes());
    for row in cut.wait.waiting {
        bytes.extend_from_slice(&(row.slot as u32).to_le_bytes());
        bytes.extend_from_slice(&row.since.to_le_bytes());
    }
    Ok(bytes)
}

fn decode(world: &ClinicWorld, bytes: &[u8]) -> Result<Decoded, Error> {
    let mut reader = Reader(bytes);
    if reader.take(MAGIC.len())? != MAGIC {
        return Err(Error::Format);
    }
    for value in place_parts(world.place) {
        if u64::from_le_bytes(reader.take_array()?) != value.to_bits() {
            return Err(Error::Layout);
        }
    }
    let medicine =
        usize::try_from(u64::from_le_bytes(reader.take_array()?)).map_err(|_| Error::Format)?;
    let treated = u64::from_le_bytes(reader.take_array()?);
    if treated > MAX_TREATED {
        return Err(Error::Format);
    }
    let open = match reader.take_array()? {
        [0] => false,
        [1] => true,
        _ => return Err(Error::Format),
    };
    let visit_len = u32::from_le_bytes(reader.take_array()?) as usize;
    let count = world.world.mobility().population().count();
    if count > crate::clinic_queue::MAX_SERVICE_SNAPSHOT_SLOTS {
        return Err(Error::Layout);
    }
    let places = world.world.mobility().occupancy().configured_places().len();
    let visits =
        visit::decode(reader.take(visit_len)?, places, count).map_err(|_| Error::Format)?;
    let mut rows = Vec::with_capacity(count);
    for _ in 0..count {
        let values: [u8; 6] = reader.take_array()?;
        let wallet = u16::from_le_bytes(reader.take_array()?);
        let meters = [
            f32::from_le_bytes(reader.take_array()?),
            f32::from_le_bytes(reader.take_array()?),
            f32::from_le_bytes(reader.take_array()?),
        ];
        if values[..3].iter().any(|&v| v > 100)
            || !meters[0].is_finite()
            || meters[0] < 0.0
            || meters[1..].iter().any(|v| !v.is_finite() || v.abs() >= 1.0)
        {
            return Err(Error::Format);
        }
        rows.push(Rows {
            values,
            wallet,
            meters,
        });
    }
    let waits = u32::from_le_bytes(reader.take_array()?) as usize;
    if waits > count {
        return Err(Error::Format);
    }
    let mut waiting = Vec::with_capacity(waits);
    for _ in 0..waits {
        waiting.push(ServiceWait {
            slot: u32::from_le_bytes(reader.take_array()?) as usize,
            since: f64::from_le_bytes(reader.take_array()?),
        });
    }
    if !reader.0.is_empty() {
        return Err(Error::Format);
    }
    let mut queue = ClinicQueue::default();
    queue
        .restore(&ServiceWaitSnapshot {
            observed_at: visits.captured_time,
            capacity: count,
            waiting,
        })
        .map_err(|_| Error::Format)?;
    Ok(Decoded {
        visits,
        rows,
        queue,
        medicine,
        treated,
        open,
    })
}

// Fixed-size rows use an explicit presence/flag byte. Geometry is lossless,
// not decimal text; absent optional places are omitted in a fixed order.
fn emit_frame(bytes: &mut Vec<u8>, frame: DecisionFrame) {
    let places = frame.places;
    bytes.push(
        u8::from(places.workplace.is_some())
            | (u8::from(places.clinic.is_some()) << 1)
            | (u8::from(places.food.is_some()) << 2)
            | (u8::from(places.has_admission_request) << 3)
            | (u8::from(places.alternative_market_exists) << 4)
            | (u8::from(places.selected_market_changed) << 5),
    );
    bytes.push(
        u8::from(frame.market_open)
            | (u8::from(frame.market_has_stock) << 1)
            | (u8::from(frame.market_accessible) << 2)
            | (u8::from(frame.food_waiting) << 3),
    );
    for place in [places.workplace, places.clinic, places.food]
        .into_iter()
        .flatten()
        .chain([places.park, frame.current_market])
    {
        for value in place_parts(place) {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
    }
}

fn read_place(reader: &mut Reader<'_>) -> Result<Place, Error> {
    let mut value = || reader.take_array().map(f64::from_le_bytes);
    Ok(Place {
        x: value()?,
        y: value()?,
        width: value()?,
        height: value()?,
    })
}

fn read_frame(reader: &mut Reader<'_>) -> Result<DecisionFrame, Error> {
    let [places, market] = reader.take_array::<2>()?;
    if places & !0x3f != 0 || market & !0x0f != 0 {
        return Err(Error::Format);
    }
    let mut optional = |bit| {
        if places & bit == 0 {
            Ok(None)
        } else {
            read_place(reader).map(Some)
        }
    };
    Ok(DecisionFrame {
        places: DecisionPlaces {
            workplace: optional(1)?,
            clinic: optional(2)?,
            food: optional(4)?,
            park: read_place(reader)?,
            has_admission_request: places & 8 != 0,
            alternative_market_exists: places & 16 != 0,
            selected_market_changed: places & 32 != 0,
        },
        current_market: read_place(reader)?,
        market_open: market & 1 != 0,
        market_has_stock: market & 2 != 0,
        market_accessible: market & 4 != 0,
        food_waiting: market & 8 != 0,
    })
}

impl ClinicWorld {
    /// Write one new native file, combining navigation/decision state with the
    /// queue and game counters. Never replaces an existing path.
    pub fn create_service_continuation(&self, path: &Path) -> Result<(), ClinicServiceFileError> {
        let bytes = encode(self)?;
        decode(self, &bytes)?;
        CommandSession::create_published(path, bytes)
            .map(drop)
            .map_err(Error::Storage)
    }

    /// Restore the optional historical service into the configured receiving
    /// owner. External decision inputs remain caller-owned; no World import.
    pub fn recover_service_continuation(
        &mut self,
        path: &Path,
    ) -> Result<(), ClinicServiceFileError> {
        let file = command_checkpoint::load_published(path).map_err(Error::Storage)?;
        if !file.receipts.is_empty() {
            return Err(Error::Format);
        }
        let Decoded {
            visits,
            rows,
            queue,
            medicine,
            treated,
            open,
        } = decode(self, &file.state)?;
        // This typed restore validates all fields before modifying either owner.
        self.world
            .restore_household_visit_checkpoint(&visits)
            .map_err(|_| Error::Layout)?;
        let p = &mut self.world.mobility.population;
        for (i, row) in rows.into_iter().enumerate() {
            [
                p.health[i],
                p.energy[i],
                p.hunger[i],
                p.state[i],
                p.jobs[i],
                p.employer[i],
            ] = row.values;
            p.wallet[i] = row.wallet;
            [p.work_seconds[i], p.hunger_acc[i], p.energy_acc[i]] = row.meters;
        }
        self.queue = queue;
        self.medicine = medicine;
        self.treated = treated;
        self.open = open;
        Ok(())
    }
}
