//! One authoritative position table and FIFO per neutral rectangular place.
use super::{MAX_VENUE_RESIDENTS, VenueError, point, signed_axis, valid_point, valid_time};
use crate::{
    admission::Request,
    occupancy::{
        AdmissionDiagnostic, BuildingCheckpoint, BuildingLoad, CapacityChange, Occupancy, Rectangle,
    },
};

pub mod clocked;
mod reviewed;
mod storage;

pub const MAX_ADMISSION_PLACES: usize = 16;

#[derive(Debug, Clone)]
pub struct PlaceSnapshot {
    pub rectangle: Rectangle,
    pub default_limit: u32,
    pub active_limit: u32,
    pub waiting: Vec<Request>,
}

#[derive(Debug, Clone)]
pub struct MapSnapshot {
    pub now: f64,
    pub positions: Vec<[f32; 2]>,
    pub places: Vec<PlaceSnapshot>,
}

/// Static geometry with the currently published admission limit. No resident
/// positions or queue entries are part of the catalogue.
#[derive(Debug, Clone, Copy)]
pub struct PlaceCatalogueEntry {
    pub id: usize,
    pub rectangle: Rectangle,
    pub default_limit: u32,
    pub active_limit: u32,
}

/// Place and resident IDs are immutable zero-based positions in the
/// supplied tables. All sites share the same position and time frontier.
pub struct AdmissionMap {
    now: f64,
    positions: Vec<[f32; 2]>,
    occupancy: Occupancy,
}

fn valid_rectangle(r: Rectangle) -> bool {
    let (right, bottom) = (r.x + r.width, r.y + r.height);
    [r.x, r.y, right, bottom].into_iter().all(signed_axis) && right > r.x && bottom > r.y
}

impl AdmissionMap {
    pub fn from_snapshot(saved: &MapSnapshot) -> Result<Self, VenueError> {
        if !(1..=MAX_ADMISSION_PLACES).contains(&saved.places.len())
            || !(1..=MAX_VENUE_RESIDENTS).contains(&saved.positions.len())
            || !saved.positions.iter().copied().all(valid_point)
            || saved.places.iter().any(|entry| {
                !valid_rectangle(entry.rectangle) || entry.waiting.len() > saved.positions.len()
            })
        {
            return Err(VenueError::UnsupportedShape);
        }
        if !valid_time(saved.now)
            || saved.places.iter().any(|place| {
                place.waiting.iter().any(|waiting| {
                    !valid_time(waiting.first)
                        || !valid_time(waiting.last)
                        || saved
                            .positions
                            .get(waiting.id as usize)
                            .is_none_or(|&pos| place.rectangle.contains(point(pos)))
                })
            })
        {
            return Err(VenueError::Frontier);
        }
        let configured: Vec<_> = saved
            .places
            .iter()
            .map(|site| (site.rectangle, site.default_limit))
            .collect();
        let checkpoint: Vec<_> = saved
            .places
            .iter()
            .map(|site| BuildingCheckpoint {
                limit: site.active_limit,
                requests: site.waiting.clone(),
            })
            .collect();
        let (x, y): (Vec<_>, Vec<_>) = saved.positions.iter().map(|&[x, y]| (x, y)).unzip();
        let mut occupancy = Occupancy::new(&configured)?;
        occupancy.restore_checkpoint(&checkpoint, &x, &y, saved.now)?;
        Ok(Self {
            now: saved.now,
            positions: saved.positions.clone(),
            occupancy,
        })
    }

    pub fn snapshot(&self) -> MapSnapshot {
        MapSnapshot {
            now: self.now,
            positions: self.positions.clone(),
            places: self
                .occupancy
                .configured_places()
                .zip(self.occupancy.checkpoint())
                .map(|((rectangle, default_limit), saved)| PlaceSnapshot {
                    rectangle,
                    default_limit,
                    active_limit: saved.limit,
                    waiting: saved.requests,
                })
                .collect(),
        }
    }

    /// Read configured places in their immutable numeric identity order.
    /// Returned geometry is copied from the authoritative map and can be
    /// inspected without cloning residents, expiring requests, or advancing time.
    pub fn catalogue(&self) -> impl ExactSizeIterator<Item = PlaceCatalogueEntry> + '_ {
        self.occupancy
            .configured_places()
            .enumerate()
            .map(|(id, (rectangle, default_limit))| PlaceCatalogueEntry {
                id,
                rectangle,
                default_limit,
                active_limit: self.load(id).expect("configured place").capacity,
            })
    }

    pub fn waiting_places(&self, slot: u32) -> impl Iterator<Item = usize> + '_ {
        self.occupancy.waiting_places(slot)
    }

    /// Explain waiting at the authoritative saved frontier without
    /// looking ahead, renewing an entry, or consuming the queue.
    pub fn waiting_report(&self, threshold: f64) -> Result<Vec<AdmissionDiagnostic>, VenueError> {
        if !valid_time(threshold) {
            return Err(VenueError::Frontier);
        }
        Ok(self.occupancy.waiting_report(self.now, threshold)?)
    }

    /// The age uses the first arrival rather than the last renewal.
    /// Unknown resident or place IDs are refused, not confused with an
    /// existing slot that is not waiting at the requested place.
    pub fn waiting_age(&self, slot: u32, place: usize) -> Result<Option<f64>, VenueError> {
        if slot as usize >= self.positions.len() {
            return Err(VenueError::Slot);
        }
        if self.occupancy.queue(place).is_none() {
            return Err(crate::occupancy::OccupancyError::Place.into());
        }
        Ok(self.occupancy.waiting_age(slot, place, self.now)?)
    }

    pub fn load(&self, place: usize) -> Option<BuildingLoad> {
        self.occupancy.building_load(place)
    }

    pub fn change_limits(&mut self, changes: &[CapacityChange]) -> Result<(), VenueError> {
        self.occupancy.change_limits(changes)?;
        Ok(())
    }

    fn validate_time(&self, now: f64) -> Result<(), VenueError> {
        if !valid_time(now) || now < self.now {
            return Err(VenueError::Frontier);
        }
        Ok(())
    }

    pub fn attempt(&mut self, slot: u32, target: [f32; 2], now: f64) -> Result<bool, VenueError> {
        let &from = self.positions.get(slot as usize).ok_or(VenueError::Slot)?;
        self.validate_time(now)?;
        if !valid_point(target) {
            return Err(VenueError::Frontier);
        }
        // Admission can record blocked requests in several places. Stage
        // the entire update so an error never publishes a partial crossing.
        let mut staged = Self::from_snapshot(&self.snapshot())?;
        let (from, to) = (point(from), point(target));
        let allowed = staged.occupancy.admit(slot, from, to, now)?;
        if allowed {
            staged.occupancy.moved(from, to)?;
            staged.occupancy.admitted(slot, from, to)?;
            staged.positions[slot as usize] = target;
        }
        staged.now = now;
        *self = staged;
        Ok(allowed)
    }

    pub fn cancel_waits(&mut self, slot: u32, now: f64) -> Result<Vec<usize>, VenueError> {
        if slot as usize >= self.positions.len() {
            return Err(VenueError::Slot);
        }
        self.validate_time(now)?;
        let affected = self.occupancy.waiting_places(slot).collect();
        self.occupancy.cancel(slot);
        self.now = now;
        Ok(affected)
    }

    /// Return expired rows in configured place order, then old FIFO order.
    /// No row expires at exact equality with the caller-supplied TTL.
    pub fn expire_waits(&mut self, now: f64, ttl: f64) -> Result<Vec<(usize, u32)>, VenueError> {
        self.validate_time(now)?;
        if !valid_time(ttl) {
            return Err(VenueError::Frontier);
        }
        let waiting = self.occupancy.admission_checkpoint().queues;
        let mut expired = Vec::new();
        for (place, requests) in waiting {
            expired.extend(
                requests
                    .into_iter()
                    .filter(|r| now - r.last > ttl)
                    .map(|r| (place, r.id)),
            );
        }
        self.occupancy.prune(now, ttl)?;
        self.now = now;
        Ok(expired)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn initial() -> MapSnapshot {
        MapSnapshot {
            now: 0.0,
            positions: vec![
                [15.0, 15.0],
                [0.0, 15.0],
                [30.0, 15.0],
                [0.0, 25.0],
                [45.0, 15.0],
            ],
            places: [10.0, 40.0]
                .into_iter()
                .map(|x| PlaceSnapshot {
                    rectangle: Rectangle {
                        x,
                        y: 10.0,
                        width: 10.0,
                        height: 10.0,
                    },
                    default_limit: 1,
                    active_limit: 1,
                    waiting: vec![],
                })
                .collect(),
        }
    }

    #[test]
    fn admission_diagnostics_use_the_saved_frontier_without_renewal_or_expiry() {
        let mut map = AdmissionMap::from_snapshot(&initial()).unwrap();
        assert!(!map.attempt(1, [45.0, 15.0], 10.0).unwrap());
        assert!(!map.attempt(1, [45.0, 15.0], 15.0).unwrap());
        assert!(!map.attempt(2, [45.0, 15.0], 20.0).unwrap());
        let before = map.snapshot();
        let report = map.waiting_report(10.0).unwrap();
        assert_eq!(
            report.iter().map(|r| r.waiting.waiting).collect::<Vec<_>>(),
            [1, 2]
        );
        assert_eq!(report[0].waiting.oldest_seconds, 10.0);
        assert_eq!(report[1].waiting.mean_seconds, 5.0);
        assert_eq!(report[1].waiting.overdue, 1);
        assert_eq!(map.waiting_age(1, 1).unwrap(), Some(10.0));
        assert_eq!(map.waiting_age(4, 0).unwrap(), None);
        assert!(map.waiting_age(9, 0).is_err());
        assert!(map.waiting_age(1, 9).is_err());
        assert!(map.waiting_report(-0.0).is_err());
        assert_eq!(map.snapshot().now, before.now);
        assert_eq!(map.snapshot().places[0].waiting, before.places[0].waiting);
        assert_eq!(map.snapshot().places[1].waiting, before.places[1].waiting);
    }

    #[test]
    fn neutral_map_indexes_cross_venue_waits_and_preserves_a_blocked_position() {
        let mut map = AdmissionMap::from_snapshot(&initial()).unwrap();
        assert!(!map.attempt(1, [45.0, 15.0], 1.0).unwrap());
        assert_eq!(map.waiting_places(1).collect::<Vec<_>>(), [0, 1]);
        assert_eq!(map.snapshot().positions[1], [0.0, 15.0]);
        assert!(map.attempt(1, [f32::NAN, 15.0], 2.0).is_err());
        assert_eq!(map.snapshot().now, 1.0);
        let mut restored = AdmissionMap::from_snapshot(&map.snapshot()).unwrap();
        assert!(
            restored
                .change_limits(&[
                    CapacityChange::Set { place: 0, limit: 0 },
                    CapacityChange::Reset { place: 8 }
                ])
                .is_err()
        );
        assert_eq!(restored.waiting_places(1).collect::<Vec<_>>(), [0, 1]);
        restored
            .change_limits(&[CapacityChange::Set { place: 0, limit: 0 }])
            .unwrap();
        assert_eq!(restored.load(0).unwrap().occupants, 1);
        assert_eq!(restored.waiting_places(1).collect::<Vec<_>>(), [1]);
        assert_eq!(restored.cancel_waits(1, 2.0).unwrap(), [1]);
        assert_eq!(restored.waiting_places(1).count(), 0);
    }
}
