//! One neutral rectangular venue, with authoritative positions and FIFO.
use super::Request;
use crate::occupancy::{AdmissionCheckpoint, BuildingLoad, Occupancy, OccupancyError, Rectangle};

pub mod map;
pub mod storage;

pub const MAX_VENUE_RESIDENTS: usize = 4096;
const MAX_AXIS: f64 = 1_000_000.0;
const MAX_VENUE_TIME: f64 = 9_007_199_254_740_991.0;

#[derive(Debug, Clone)]
pub struct VenueSnapshot {
    pub rectangle: Rectangle,
    pub default_limit: u32,
    pub active_limit: u32,
    pub now: f64,
    pub positions: Vec<[f32; 2]>,
    pub waiting: Vec<Request>,
}

#[derive(Debug)]
pub enum VenueError {
    UnsupportedShape,
    Frontier,
    Slot,
    Occupancy(OccupancyError),
}

impl From<OccupancyError> for VenueError {
    fn from(error: OccupancyError) -> Self {
        Self::Occupancy(error)
    }
}

/// A scoped geometry owner, not a population controller or World save.
/// Slots are immutable zero-based indices into the initial population.
pub struct AdmissionVenue {
    rectangle: Rectangle,
    default_limit: u32,
    now: f64,
    positions: Vec<[f32; 2]>,
    occupancy: Occupancy,
}

fn signed_axis(value: f64) -> bool {
    (-MAX_AXIS..=MAX_AXIS).contains(&value) && value.to_bits() != (-0.0f64).to_bits()
}

fn point([x, y]: [f32; 2]) -> [f64; 2] {
    [f64::from(x), f64::from(y)]
}

fn valid_point(value: [f32; 2]) -> bool {
    point(value).into_iter().all(signed_axis)
}

fn valid_time(value: f64) -> bool {
    (0.0..=MAX_VENUE_TIME).contains(&value) && !value.is_sign_negative()
}

impl AdmissionVenue {
    pub fn from_snapshot(saved: &VenueSnapshot) -> Result<Self, VenueError> {
        let r = saved.rectangle;
        if !(1..=MAX_VENUE_RESIDENTS).contains(&saved.positions.len())
            || saved.waiting.len() > saved.positions.len()
            || !saved.positions.iter().copied().all(valid_point)
            || ![r.x, r.y, r.x + r.width, r.y + r.height]
                .into_iter()
                .all(signed_axis)
        {
            return Err(VenueError::UnsupportedShape);
        }
        if !valid_time(saved.now)
            || saved.waiting.iter().any(|entry| {
                !valid_time(entry.first)
                    || !valid_time(entry.last)
                    || saved
                        .positions
                        .get(entry.id as usize)
                        .is_none_or(|&pos| r.contains(point(pos)))
            })
        {
            return Err(VenueError::Frontier);
        }
        let (x, y) = saved
            .positions
            .iter()
            .map(|&[x, y]| (x, y))
            .unzip::<_, _, Vec<_>, Vec<_>>();
        let mut occupancy = Occupancy::new(&[(r, saved.default_limit)])?;
        let capacity_overrides = if saved.active_limit == saved.default_limit {
            Vec::new()
        } else {
            vec![(0, saved.active_limit)]
        };
        let queues = if saved.waiting.is_empty() {
            Vec::new()
        } else {
            vec![(0, saved.waiting.clone())]
        };
        occupancy.restore_admission_checkpoint(
            &AdmissionCheckpoint {
                capacity_overrides,
                queues,
            },
            &x,
            &y,
            saved.now,
        )?;
        Ok(Self {
            rectangle: r,
            default_limit: saved.default_limit,
            now: saved.now,
            positions: saved.positions.clone(),
            occupancy,
        })
    }

    pub fn snapshot(&self) -> VenueSnapshot {
        VenueSnapshot {
            rectangle: self.rectangle,
            default_limit: self.default_limit,
            active_limit: self.load().capacity,
            now: self.now,
            positions: self.positions.clone(),
            waiting: self
                .occupancy
                .queue(0)
                .expect("one venue")
                .requests()
                .collect(),
        }
    }

    pub fn load(&self) -> BuildingLoad {
        self.occupancy.building_load(0).expect("one venue")
    }

    /// Setting a zero limit cancels entries but does not evict anyone
    /// already inside. None restores the configured limit.
    pub fn set_limit(&mut self, limit: Option<u32>) -> Result<(), VenueError> {
        match limit {
            Some(limit) => self.occupancy.set_limit(0, limit)?,
            None => self.occupancy.reset_limit(0)?,
        }
        Ok(())
    }

    /// Cancel one known slot without evicting any occupant. A repeated
    /// cancellation of the same slot does not affect a different request.
    pub fn cancel_wait(&mut self, slot: u32, now: f64) -> Result<bool, VenueError> {
        if slot as usize >= self.positions.len() {
            return Err(VenueError::Slot);
        }
        if !valid_time(now) || now < self.now {
            return Err(VenueError::Frontier);
        }
        let removed = self.occupancy.queue(0).expect("one venue").contains(slot);
        self.occupancy.cancel(slot);
        self.now = now;
        Ok(removed)
    }

    /// Apply the existing strict age-since-last-contact rule. Report removed
    /// slots in their prior FIFO order; the caller explicitly supplies a TTL.
    pub fn expire_waits(&mut self, now: f64, ttl: f64) -> Result<Vec<u32>, VenueError> {
        if !valid_time(now) || now < self.now || !valid_time(ttl) {
            return Err(VenueError::Frontier);
        }
        let before = self
            .occupancy
            .queue(0)
            .expect("one venue")
            .requests()
            .map(|r| r.id)
            .collect::<Vec<_>>();
        self.occupancy.prune(now, ttl)?;
        let queue = self.occupancy.queue(0).expect("one venue");
        self.now = now;
        Ok(before
            .into_iter()
            .filter(|&id| !queue.contains(id))
            .collect())
    }

    /// A blocked crossing retains position and can register an arrival
    /// when the venue is not closed. A later entrant may not overtake FIFO.
    pub fn attempt(&mut self, slot: u32, target: [f32; 2], now: f64) -> Result<bool, VenueError> {
        let Some(&from) = self.positions.get(slot as usize) else {
            return Err(VenueError::Slot);
        };
        if !valid_time(now) || now < self.now || !valid_point(target) {
            return Err(VenueError::Frontier);
        }
        let mut staged = Self::from_snapshot(&self.snapshot())?;
        let allowed = staged
            .occupancy
            .admit(slot, point(from), point(target), now)?;
        if allowed {
            staged.occupancy.moved(point(from), point(target))?;
            staged
                .occupancy
                .admitted(slot, point(from), point(target))?;
            staged.positions[slot as usize] = target;
        }
        staged.now = now;
        *self = staged;
        Ok(allowed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn observed(limit: u32) -> VenueSnapshot {
        VenueSnapshot {
            rectangle: Rectangle {
                x: 10.0,
                y: 10.0,
                width: 10.0,
                height: 10.0,
            },
            default_limit: limit,
            active_limit: limit,
            now: 0.0,
            positions: vec![[15.0, 15.0], [0.0, 15.0], [0.0, 14.0], [0.0, 13.0]],
            waiting: vec![],
        }
    }

    #[test]
    fn venue_cancellation_and_strict_expiry_release_only_selected_fifo_slots() {
        let mut venue = AdmissionVenue::from_snapshot(&observed(1)).unwrap();
        assert!(!venue.attempt(1, [15.0, 15.0], 1.0).unwrap());
        assert!(!venue.attempt(2, [15.0, 15.0], 2.0).unwrap());
        assert!(venue.cancel_wait(1, 2.0).unwrap());
        assert!(!venue.cancel_wait(1, 2.0).unwrap());
        let before = venue.snapshot();
        assert!(venue.expire_waits(1.0, 3600.0).is_err());
        assert!(venue.expire_waits(3602.0, -0.5).is_err());
        assert_eq!(venue.snapshot().waiting, before.waiting);
        assert!(venue.expire_waits(3602.0, 3600.0).unwrap().is_empty());
        assert_eq!(venue.expire_waits(3603.0, 3600.0).unwrap(), [2]);
        assert!(venue.attempt(0, [0.0, 15.0], 3603.0).unwrap());
        assert!(venue.attempt(3, [15.0, 15.0], 3603.0).unwrap());
        assert_eq!(venue.load().occupants, 1);
    }

    #[test]
    fn venue_restores_fifo_and_zero_capacity_keeps_departure_open() {
        let mut venue = AdmissionVenue::from_snapshot(&observed(1)).unwrap();
        assert!(!venue.attempt(3, [15.0, 15.0], 1.0).unwrap());
        assert!(!venue.attempt(1, [15.0, 15.0], 2.0).unwrap());
        let cut = venue.snapshot();
        assert_eq!(
            cut.waiting.iter().map(|row| row.id).collect::<Vec<_>>(),
            [3, 1]
        );
        let mut old = AdmissionVenue::from_snapshot(&cut).unwrap();
        old.set_limit(Some(2)).unwrap();
        assert_eq!(old.snapshot().waiting, cut.waiting);
        assert!(!old.attempt(1, [15.0, 15.0], 3.0).unwrap());
        assert!(old.attempt(3, [15.0, 15.0], 3.0).unwrap());
        assert_eq!(old.load().occupants, 2);
        old.set_limit(Some(0)).unwrap();
        assert_eq!(old.load().over_capacity, 2);
        assert!(old.snapshot().waiting.is_empty());
        assert!(old.attempt(0, [0.0, 15.0], 4.0).unwrap());
        assert_eq!(old.load().occupants, 1);
        assert!(!old.attempt(0, [15.0, 15.0], 5.0).unwrap());
        assert!(old.snapshot().waiting.is_empty());
    }
}
