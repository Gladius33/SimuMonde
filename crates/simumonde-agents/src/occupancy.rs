//! Multi-building occupancy and sparse admission index.

use crate::admission::{AdmissionQueue, QueueError, Request, WaitingStats};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy)]
pub struct Rectangle {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rectangle {
    fn valid(self) -> bool {
        [self.x, self.y, self.width, self.height]
            .iter()
            .all(|v| v.is_finite())
            && self.width > 0.0
            && self.height > 0.0
            && (self.x + self.width).is_finite()
            && (self.y + self.height).is_finite()
    }

    pub fn contains(self, point: [f64; 2]) -> bool {
        (self.x..=self.x + self.width).contains(&point[0])
            && (self.y..=self.y + self.height).contains(&point[1])
    }

    /// Closed segment intersection; touching a boundary counts as contact.
    pub fn intersects(self, from: [f64; 2], to: [f64; 2]) -> bool {
        let mut lo: f64 = 0.0;
        let mut hi: f64 = 1.0;
        for (start, end, min, max) in [
            (from[0], to[0], self.x, self.x + self.width),
            (from[1], to[1], self.y, self.y + self.height),
        ] {
            let delta = end - start;
            if delta == 0.0 {
                if start < min || start > max {
                    return false;
                }
            } else {
                let a = (min - start) / delta;
                let b = (max - start) / delta;
                lo = lo.max(a.min(b));
                hi = hi.min(a.max(b));
                if lo > hi {
                    return false;
                }
            }
        }
        lo <= hi
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OccupancyError {
    Geometry,
    Place,
    Count,
    Queue(QueueError),
    DuplicatePlace,
}

/// Update a place's live limit or remove its override.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CapacityChange {
    Set { place: usize, limit: u32 },
    Reset { place: usize },
}

struct Building {
    rectangle: Rectangle,
    default_limit: u32,
    limit: u32,
    count: u32,
    queue: AdmissionQueue,
}

impl Building {
    fn gates_admission(&self) -> bool {
        self.count >= self.limit || !self.queue.is_empty()
    }
}

/// Current capacity and attendance for a configured place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BuildingLoad {
    pub capacity: u32,
    pub occupants: u32,
    pub over_capacity: u32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AdmissionDiagnostic {
    pub place: usize,
    pub waiting: WaitingStats,
    pub available: u32,
}

/// First governing reason on one crossed admission gate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryBlockReason {
    Closed,
    AtCapacity,
    BehindQueue,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EntryBlock {
    pub place: usize,
    pub reason: EntryBlockReason,
}

pub struct Occupancy {
    buildings: Vec<Building>,
    // Sorted so overlapping building crossings keep their original evaluation order.
    admission_gates: BTreeSet<usize>,
    by_agent: BTreeMap<u32, BTreeSet<usize>>,
}

fn valid_points(a: [f64; 2], b: [f64; 2]) -> bool {
    a.into_iter().chain(b).all(f64::is_finite)
        && (b[0] - a[0]).is_finite()
        && (b[1] - a[1]).is_finite()
}

fn entry_blocker(b: &Building, id: u32, from: [f64; 2], to: [f64; 2]) -> Option<EntryBlockReason> {
    use EntryBlockReason::{AtCapacity, BehindQueue, Closed};
    if b.rectangle.contains(from) || !b.rectangle.intersects(from, to) {
        None
    } else if b.limit == 0 {
        Some(Closed)
    } else if b.count >= b.limit {
        Some(AtCapacity)
    } else if b.queue.first_id().is_some_and(|head| head != id) {
        Some(BehindQueue)
    } else {
        None
    }
}

impl Occupancy {
    pub fn new(places: &[(Rectangle, u32)]) -> Result<Self, OccupancyError> {
        if places.iter().any(|(r, _)| !r.valid()) {
            return Err(OccupancyError::Geometry);
        }
        Ok(Self {
            buildings: places
                .iter()
                .map(|&(rectangle, limit)| Building {
                    rectangle,
                    default_limit: limit,
                    limit,
                    count: 0,
                    queue: AdmissionQueue::default(),
                })
                .collect(),
            admission_gates: places
                .iter()
                .enumerate()
                .filter_map(|(place, &(_, limit))| (limit == 0).then_some(place))
                .collect(),
            by_agent: BTreeMap::new(),
        })
    }

    pub(crate) fn configured_places(&self) -> impl ExactSizeIterator<Item = (Rectangle, u32)> + '_ {
        self.buildings
            .iter()
            .map(|b| (b.rectangle, b.default_limit))
    }

    pub fn counts(&self) -> impl Iterator<Item = u32> + '_ {
        self.buildings.iter().map(|b| b.count)
    }

    /// Includes existing occupants when a place closes or its limit falls.
    pub fn building_load(&self, place: usize) -> Option<BuildingLoad> {
        self.buildings.get(place).map(|building| BuildingLoad {
            capacity: building.limit,
            occupants: building.count,
            over_capacity: building.count.saturating_sub(building.limit),
        })
    }

    pub fn queue(&self, place: usize) -> Option<&AdmissionQueue> {
        self.buildings.get(place).map(|b| &b.queue)
    }

    /// Read-only admission statistics in configured building order.
    pub fn waiting_report(
        &self,
        now: f64,
        threshold: f64,
    ) -> Result<Vec<AdmissionDiagnostic>, OccupancyError> {
        if !now.is_finite() || now < 0.0 || !threshold.is_finite() || threshold < 0.0 {
            return Err(OccupancyError::Queue(QueueError::InvalidTime));
        }
        self.buildings
            .iter()
            .enumerate()
            .map(|(place, building)| {
                let waiting = building
                    .queue
                    .report(now, threshold)
                    .map_err(OccupancyError::Queue)?;
                Ok(AdmissionDiagnostic {
                    place,
                    waiting,
                    available: building.limit.saturating_sub(building.count),
                })
            })
            .collect()
    }

    /// An unknown place or an agent without a request has no waiting age.
    pub fn waiting_age(
        &self,
        id: u32,
        place: usize,
        now: f64,
    ) -> Result<Option<f64>, OccupancyError> {
        if !now.is_finite() || now < 0.0 {
            return Err(OccupancyError::Queue(QueueError::InvalidTime));
        }
        self.queue(place).map_or(Ok(None), |queue| {
            queue.waiting_age(id, now).map_err(OccupancyError::Queue)
        })
    }

    pub fn waiting_places(&self, id: u32) -> impl Iterator<Item = usize> + '_ {
        self.by_agent.get(&id).into_iter().flatten().copied()
    }

    fn refresh_gate(&mut self, place: usize) {
        if self.buildings[place].gates_admission() {
            self.admission_gates.insert(place);
        } else {
            self.admission_gates.remove(&place);
        }
    }

    fn rebuild_gates(&mut self) {
        self.admission_gates.clear();
        self.admission_gates.extend(
            self.buildings
                .iter()
                .enumerate()
                .filter_map(|(place, b)| b.gates_admission().then_some(place)),
        );
    }

    fn remove(&mut self, place: usize, id: u32) {
        if self.buildings[place].queue.cancel(id) {
            if !self.buildings[place].gates_admission() {
                self.admission_gates.remove(&place);
            }
            let set = self.by_agent.get_mut(&id).expect("reverse index");
            set.remove(&place);
            if set.is_empty() {
                self.by_agent.remove(&id);
            }
        }
    }

    /// Withdraw one observed queue entry without affecting any other venue.
    pub(crate) fn withdraw_exact(&mut self, place: usize, id: u32, first: f64) -> bool {
        if self
            .queue(place)
            .and_then(|queue| queue.exact_request(id))
            .is_none_or(|request| request.first.to_bits() != first.to_bits())
        {
            return false;
        }
        self.remove(place, id);
        true
    }

    pub fn cancel(&mut self, id: u32) {
        while let Some(place) = self.by_agent.get(&id).and_then(|s| s.first().copied()) {
            self.remove(place, id);
        }
    }

    pub fn set_limit(&mut self, place: usize, limit: u32) -> Result<(), OccupancyError> {
        if place >= self.buildings.len() {
            return Err(OccupancyError::Place);
        }
        self.apply_limit(place, limit);
        Ok(())
    }

    fn apply_limit(&mut self, place: usize, limit: u32) {
        self.buildings[place].limit = limit;
        if limit == 0 {
            while let Some(id) = self.buildings[place].queue.first_id() {
                self.remove(place, id);
            }
        }
        self.refresh_gate(place);
    }

    /// Restore the configured limit, not the limit from the latest checkpoint.
    pub fn reset_limit(&mut self, place: usize) -> Result<(), OccupancyError> {
        let limit = self
            .buildings
            .get(place)
            .ok_or(OccupancyError::Place)?
            .default_limit;
        self.set_limit(place, limit)
    }

    /// Apply a sparse batch of limit changes. An invalid or duplicate place
    /// leaves all limits, queues and attendance unchanged. Closing a place
    /// clears its queue but does not remove current occupants.
    pub fn change_limits(&mut self, changes: &[CapacityChange]) -> Result<(), OccupancyError> {
        let mut places = BTreeSet::new();
        for change in changes {
            let place = match *change {
                CapacityChange::Set { place, .. } | CapacityChange::Reset { place } => place,
            };
            if place >= self.buildings.len() {
                return Err(OccupancyError::Place);
            }
            if !places.insert(place) {
                return Err(OccupancyError::DuplicatePlace);
            }
        }
        for change in changes {
            let (place, limit) = match *change {
                CapacityChange::Set { place, limit } => (place, limit),
                CapacityChange::Reset { place } => (place, self.buildings[place].default_limit),
            };
            self.apply_limit(place, limit);
        }
        Ok(())
    }

    /// Check every gated and crossed building, recording blocked requests without
    /// consuming the head until movement actually succeeds.
    pub fn admit(
        &mut self,
        id: u32,
        from: [f64; 2],
        to: [f64; 2],
        now: f64,
    ) -> Result<bool, OccupancyError> {
        if !valid_points(from, to) {
            return Err(OccupancyError::Geometry);
        }
        if !now.is_finite() || now < 0.0 {
            return Err(OccupancyError::Queue(QueueError::InvalidTime));
        }
        let mut allowed = true;
        for &j in &self.admission_gates {
            let b = &mut self.buildings[j];
            if entry_blocker(b, id, from, to).is_some() {
                allowed = false;
                if b.limit > 0 {
                    b.queue.request(id, now).map_err(OccupancyError::Queue)?;
                    self.by_agent.entry(id).or_default().insert(j);
                }
            }
        }
        Ok(allowed)
    }

    /// Read the same geometric, capacity and FIFO gates as `admit`, in
    /// configured order. No request is inserted, renewed, pruned or consumed.
    /// The ID uses the same slot convention as the existing admission queue.
    pub fn preview_entry(
        &self,
        id: u32,
        from: [f64; 2],
        to: [f64; 2],
    ) -> Result<Vec<EntryBlock>, OccupancyError> {
        if !valid_points(from, to) {
            return Err(OccupancyError::Geometry);
        }
        Ok(self
            .admission_gates
            .iter()
            .filter_map(|&place| {
                entry_blocker(&self.buildings[place], id, from, to)
                    .map(|reason| EntryBlock { place, reason })
            })
            .collect())
    }

    /// Remove only requests for buildings actually crossed.
    pub fn admitted(
        &mut self,
        id: u32,
        from: [f64; 2],
        to: [f64; 2],
    ) -> Result<(), OccupancyError> {
        if !valid_points(from, to) {
            return Err(OccupancyError::Geometry);
        }
        let places: Vec<_> = self.waiting_places(id).collect();
        for j in places {
            let r = self.buildings[j].rectangle;
            if !r.contains(from) && r.intersects(from, to) {
                self.remove(j, id);
            }
        }
        Ok(())
    }

    /// Update derived occupancy after a successful movement. Validate all
    /// counter changes first so an inconsistent movement cannot partly commit.
    pub fn moved(&mut self, from: [f64; 2], to: [f64; 2]) -> Result<(), OccupancyError> {
        if !valid_points(from, to) {
            return Err(OccupancyError::Geometry);
        }
        for b in &self.buildings {
            match (b.rectangle.contains(from), b.rectangle.contains(to)) {
                (true, false) if b.count == 0 => return Err(OccupancyError::Count),
                (false, true) if b.count == u32::MAX => return Err(OccupancyError::Count),
                _ => {}
            }
        }
        for place in 0..self.buildings.len() {
            let b = &mut self.buildings[place];
            let was_gated = b.gates_admission();
            match (b.rectangle.contains(from), b.rectangle.contains(to)) {
                (true, false) => b.count -= 1,
                (false, true) => b.count += 1,
                _ => continue,
            }
            if was_gated != b.gates_admission() {
                self.refresh_gate(place);
            }
        }
        Ok(())
    }

    pub fn prune(&mut self, now: f64, ttl: f64) -> Result<(), OccupancyError> {
        if !now.is_finite() || now < 0.0 || !ttl.is_finite() || ttl < 0.0 {
            return Err(OccupancyError::Queue(QueueError::InvalidTime));
        }
        for j in 0..self.buildings.len() {
            let expired: Vec<_> = self.buildings[j]
                .queue
                .requests()
                .filter(|r| now - r.last > ttl)
                .map(|r| r.id)
                .collect();
            for id in expired {
                self.remove(j, id);
            }
        }
        Ok(())
    }

    /// Atomic replacement of every queue and its reverse index.
    pub fn restore(
        &mut self,
        rows: &[(usize, Vec<Request>)],
        population: u32,
        now: f64,
    ) -> Result<(), OccupancyError> {
        if !now.is_finite() || now < 0.0 {
            return Err(OccupancyError::Queue(QueueError::InvalidTime));
        }
        let mut queues: Vec<_> = (0..self.buildings.len())
            .map(|_| AdmissionQueue::default())
            .collect();
        let mut index: BTreeMap<u32, BTreeSet<usize>> = BTreeMap::new();
        let mut seen = BTreeSet::new();
        for (j, requests) in rows {
            if *j >= queues.len() || !seen.insert(*j) || self.buildings[*j].limit == 0 {
                return Err(OccupancyError::Queue(QueueError::InvalidSnapshot));
            }
            queues[*j]
                .restore(requests, population, now)
                .map_err(OccupancyError::Queue)?;
            for r in requests {
                index.entry(r.id).or_default().insert(*j);
            }
        }
        for (b, q) in self.buildings.iter_mut().zip(queues) {
            b.queue = q;
        }
        self.by_agent = index;
        self.rebuild_gates();
        Ok(())
    }
}

/// Indicative usable-area density, not a regulatory building capacity.
pub fn capacity_for(
    kind: &str,
    width: f64,
    height: f64,
    explicit: Option<u32>,
) -> Result<u32, OccupancyError> {
    if let Some(value) = explicit {
        return Ok(value);
    }
    if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 {
        return Err(OccupancyError::Geometry);
    }
    let area = match kind {
        "farm" => 12.0,
        "clinic" => 10.0,
        "homes" => 20.0,
        "depot" => 15.0,
        _ => 4.0,
    };
    Ok(((width * height / area).floor().max(1.0)) as u32)
}

impl Occupancy {
    /// Reconstruct derived counters from the grid without changing queues.
    /// Stage every count before publication to avoid partial rebuilds.
    pub fn rebuild(
        &mut self,
        grid: &crate::spatial::SpatialGrid,
        x: &[f32],
        y: &[f32],
    ) -> Result<(), OccupancyError> {
        let counts = self
            .buildings
            .iter()
            .map(|b| {
                grid.rectangle_count(b.rectangle, x, y)
                    .map_err(|_| OccupancyError::Geometry)
                    .and_then(|n| u32::try_from(n).map_err(|_| OccupancyError::Count))
            })
            .collect::<Result<Vec<_>, _>>()?;
        for (b, count) in self.buildings.iter_mut().zip(counts) {
            b.count = count;
        }
        self.rebuild_gates();
        Ok(())
    }

    pub fn has_waiting(&self, id: u32) -> bool {
        self.by_agent.contains_key(&id)
    }

    /// Read-only saturation gate, independent of FIFO priority.
    pub fn allows(&self, from: [f64; 2], to: [f64; 2]) -> Result<bool, OccupancyError> {
        if !valid_points(from, to) {
            return Err(OccupancyError::Geometry);
        }
        Ok(!self.admission_gates.iter().any(|&place| {
            let b = &self.buildings[place];
            b.count >= b.limit && !b.rectangle.contains(from) && b.rectangle.intersects(from, to)
        }))
    }

    /// Cancel incidental queues beyond the margin, preserving goal queues.
    pub fn cancel_distant(
        &mut self,
        id: u32,
        position: [f64; 2],
        goal: [f64; 2],
        margin: f64,
    ) -> Result<(), OccupancyError> {
        if !valid_points(position, goal) || !margin.is_finite() || margin < 0.0 {
            return Err(OccupancyError::Geometry);
        }
        let remove: Vec<_> = self
            .waiting_places(id)
            .filter(|&j| {
                let r = self.buildings[j].rectangle;
                !r.contains(goal)
                    && (position[0] < r.x - margin
                        || position[0] > r.x + r.width + margin
                        || position[1] < r.y - margin
                        || position[1] > r.y + r.height + margin)
            })
            .collect();
        for j in remove {
            self.remove(j, id);
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct BuildingCheckpoint {
    pub limit: u32,
    pub requests: Vec<Request>,
}

/// Only mutable departures from the configured building layout.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AdmissionCheckpoint {
    pub capacity_overrides: Vec<(usize, u32)>,
    pub queues: Vec<(usize, Vec<Request>)>,
}

impl Occupancy {
    /// Capture non-default limits and nonempty queues, in building order.
    pub fn admission_checkpoint(&self) -> AdmissionCheckpoint {
        let mut saved = AdmissionCheckpoint::default();
        for (place, building) in self.buildings.iter().enumerate() {
            if building.limit != building.default_limit {
                saved.capacity_overrides.push((place, building.limit));
            }
            if !building.queue.is_empty() {
                saved
                    .queues
                    .push((place, building.queue.requests().collect()));
            }
        }
        saved
    }

    /// Restore admission state only. Missing overrides use the configured limits.
    /// Invalid or duplicate entries leave the current state untouched.
    pub fn restore_admission_checkpoint(
        &mut self,
        saved: &AdmissionCheckpoint,
        x: &[f32],
        y: &[f32],
        now: f64,
    ) -> Result<(), OccupancyError> {
        *self = self.stage_admission_checkpoint(saved, x, y, now)?;
        Ok(())
    }

    pub(crate) fn stage_admission_checkpoint(
        &self,
        saved: &AdmissionCheckpoint,
        x: &[f32],
        y: &[f32],
        now: f64,
    ) -> Result<Self, OccupancyError> {
        if saved.capacity_overrides.len() > self.buildings.len()
            || saved.queues.len() > self.buildings.len()
        {
            return Err(OccupancyError::Queue(QueueError::InvalidSnapshot));
        }
        let mut dense: Vec<_> = self
            .buildings
            .iter()
            .map(|building| BuildingCheckpoint {
                limit: building.default_limit,
                requests: Vec::new(),
            })
            .collect();
        let mut seen = BTreeSet::new();
        for &(place, limit) in &saved.capacity_overrides {
            let item = dense.get_mut(place).ok_or(OccupancyError::Place)?;
            if !seen.insert(place) {
                return Err(OccupancyError::Queue(QueueError::InvalidSnapshot));
            }
            item.limit = limit;
        }
        seen.clear();
        for (place, queue) in &saved.queues {
            let item = dense.get_mut(*place).ok_or(OccupancyError::Place)?;
            if !seen.insert(*place) || item.limit == 0 || queue.len() > x.len() {
                return Err(OccupancyError::Queue(QueueError::InvalidSnapshot));
            }
            item.requests.clone_from(queue);
        }
        self.stage_checkpoint(&dense, x, y, now)
    }

    /// Capture mutable capacity and queue order; counts are derived from positions.
    pub fn checkpoint(&self) -> Vec<BuildingCheckpoint> {
        self.buildings
            .iter()
            .map(|b| BuildingCheckpoint {
                limit: b.limit,
                requests: b.queue.requests().collect(),
            })
            .collect()
    }

    /// Restore against the existing geometry and authoritative positions.
    /// No state is replaced unless all queues and positions are valid.
    pub fn restore_checkpoint(
        &mut self,
        snapshot: &[BuildingCheckpoint],
        x: &[f32],
        y: &[f32],
        now: f64,
    ) -> Result<(), OccupancyError> {
        *self = self.stage_checkpoint(snapshot, x, y, now)?;
        Ok(())
    }

    fn stage_checkpoint(
        &self,
        snapshot: &[BuildingCheckpoint],
        x: &[f32],
        y: &[f32],
        now: f64,
    ) -> Result<Self, OccupancyError> {
        if snapshot.len() != self.buildings.len() || x.len() != y.len() {
            return Err(OccupancyError::Count);
        }
        if x.iter().chain(y).any(|v| !v.is_finite()) {
            return Err(OccupancyError::Geometry);
        }
        let population = u32::try_from(x.len()).map_err(|_| OccupancyError::Count)?;
        let places: Vec<_> = self
            .buildings
            .iter()
            .map(|b| (b.rectangle, b.default_limit))
            .collect();
        let mut candidate = Self::new(&places)?;
        let mut rows = Vec::new();
        for (i, s) in snapshot.iter().enumerate() {
            candidate.buildings[i].limit = s.limit;
            if !s.requests.is_empty() {
                rows.push((i, s.requests.clone()));
            }
        }
        candidate.restore(&rows, population, now)?;
        for b in &mut candidate.buildings {
            b.count = x
                .iter()
                .zip(y)
                .filter(|&(&px, &py)| b.rectangle.contains([f64::from(px), f64::from(py)]))
                .count() as u32;
        }
        candidate.rebuild_gates();
        Ok(candidate)
    }
}

#[cfg(test)]
mod occupancy_checkpoint_tests {
    use super::*;

    #[test]
    fn entry_preview_matches_authority_without_changing_slots_or_fifo() {
        let building = Rectangle {
            x: 10.0,
            y: 10.0,
            width: 10.0,
            height: 10.0,
        };
        let mut occupied = Occupancy::new(&[(building, 1)]).unwrap();
        let outside = [0.0, 15.0];
        let inside = [15.0, 15.0];
        occupied.moved(outside, inside).unwrap();
        let check = |o: &Occupancy, id, start, end| o.preview_entry(id, start, end).unwrap();
        assert_eq!(
            check(&occupied, 2, outside, inside),
            [EntryBlock {
                place: 0,
                reason: EntryBlockReason::AtCapacity
            }]
        );
        assert!(check(&occupied, 2, inside, outside).is_empty());
        assert!(occupied.queue(0).unwrap().is_empty());
        assert!(!occupied.admit(2, outside, inside, 10.0).unwrap());
        occupied.moved(inside, outside).unwrap();
        assert!(check(&occupied, 2, outside, inside).is_empty());
        assert_eq!(
            check(&occupied, 3, outside, inside),
            [EntryBlock {
                place: 0,
                reason: EntryBlockReason::BehindQueue
            }]
        );
        assert_eq!(occupied.queue(0).unwrap().first_id(), Some(2));
        assert_eq!(occupied.queue(0).unwrap().len(), 1);
        occupied.set_limit(0, 0).unwrap();
        assert_eq!(
            check(&occupied, 3, outside, inside),
            [EntryBlock {
                place: 0,
                reason: EntryBlockReason::Closed
            }]
        );
        assert!(occupied.preview_entry(3, [f64::NAN, 0.0], inside).is_err());
    }

    #[test]
    fn exact_withdrawal_preserves_other_memberships_and_gate_order() {
        let r = Rectangle {
            x: 0.0,
            y: 0.0,
            width: 10.0,
            height: 10.0,
        };
        let other = Rectangle { x: 20.0, ..r };
        let mut occupancy = Occupancy::new(&[(r, 1), (other, 1)]).unwrap();
        let request = |id, first| Request {
            id,
            first,
            last: first,
        };
        let seeded = AdmissionCheckpoint {
            capacity_overrides: vec![],
            queues: vec![
                (0, vec![request(1, 5.0), request(0, 6.0)]),
                (1, vec![request(1, 4.0)]),
            ],
        };
        occupancy
            .restore_admission_checkpoint(&seeded, &[-1.0; 2], &[5.0; 2], 7.0)
            .unwrap();
        assert!(!occupancy.withdraw_exact(0, 1, 4.0));
        assert_eq!(occupancy.admission_checkpoint(), seeded);
        assert!(occupancy.withdraw_exact(0, 1, 5.0));
        assert_eq!(occupancy.waiting_places(1).collect::<Vec<_>>(), [1]);
        assert_eq!(occupancy.queue(0).unwrap().first_id(), Some(0));
        assert_eq!(occupancy.queue(1).unwrap().first_id(), Some(1));
        assert!(!occupancy.withdraw_exact(0, 1, 5.0));
        assert_eq!(occupancy.counts().collect::<Vec<_>>(), [0, 0]);
        assert_eq!(occupancy.admission_checkpoint().capacity_overrides, []);
    }

    #[test]
    fn restores_limits_order_reverse_index_and_derived_counts() {
        let r = Rectangle {
            x: 0.0,
            y: 0.0,
            width: 10.0,
            height: 10.0,
        };
        let mut occupancy = Occupancy::new(&[(r, 1)]).unwrap();
        occupancy.moved([-1.0, 5.0], [1.0, 5.0]).unwrap();
        assert!(!occupancy.admit(2, [-1.0, 5.0], [1.0, 5.0], 5.0).unwrap());
        assert!(!occupancy.admit(1, [-1.0, 5.0], [1.0, 5.0], 6.0).unwrap());
        let snapshot = occupancy.checkpoint();
        occupancy.set_limit(0, 0).unwrap();
        occupancy
            .restore_checkpoint(&snapshot, &[1.0, -1.0, -1.0], &[5.0; 3], 7.0)
            .unwrap();
        assert_eq!(occupancy.checkpoint(), snapshot);
        assert_eq!(occupancy.counts().collect::<Vec<_>>(), [1]);
        assert_eq!(occupancy.queue(0).unwrap().first_id(), Some(2));
        assert_eq!(occupancy.waiting_places(1).collect::<Vec<_>>(), [0]);
        let mut invalid = snapshot.clone();
        invalid[0].limit = 0;
        assert!(
            occupancy
                .restore_checkpoint(&invalid, &[1.0; 3], &[5.0; 3], 7.0)
                .is_err()
        );
        assert_eq!(occupancy.checkpoint(), snapshot);
        assert_eq!(occupancy.counts().collect::<Vec<_>>(), [1]);
    }
}
