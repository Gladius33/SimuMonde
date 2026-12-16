//! Dense cell index with intrusive agent lists, matching the reference traversal order.

use crate::occupancy::Rectangle;
use std::collections::BTreeSet;

const NONE: u32 = u32::MAX;
const MAX_CELLS: usize = 1_000_000;
pub const CHECK_BUDGET: u64 = 512;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GridError {
    Dimensions,
    Capacity,
    Geometry,
    Slot,
    DuplicateSlot,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RectangleCandidates {
    Written { written: usize },
    NeedCapacity { required: usize },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpatialUpdate {
    pub slot: usize,
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct GridMetrics {
    pub queries: u64,
    pub checks: u64,
    pub budget_stops: u64,
    pub blocked: u64,
    pub capacity_stops: u64,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Density {
    pub occupied: usize,
    pub max: u32,
    pub total: usize,
}

/// The index does not duplicate agent coordinates. The owner must update
/// coordinates and index together, and rebuild before queries after bulk edits.
pub struct SpatialGrid {
    cell: f64,
    cols: usize,
    rows: usize,
    count: Vec<u32>,
    head: Vec<u32>,
    next: Vec<u32>,
    prev: Vec<u32>,
    keys: Vec<u32>,
    active: usize,
    metrics: GridMetrics,
}

impl SpatialGrid {
    pub fn new(width: f64, height: f64, capacity: usize, cell: f64) -> Result<Self, GridError> {
        if ![width, height, cell]
            .iter()
            .all(|v| v.is_finite() && *v > 0.0)
        {
            return Err(GridError::Dimensions);
        }
        let cols = (width / cell).ceil() + 1.0;
        let rows = (height / cell).ceil() + 1.0;
        if cols * rows > MAX_CELLS as f64 {
            return Err(GridError::Dimensions);
        }
        if capacity > crate::MAX_AGENTS {
            return Err(GridError::Capacity);
        }
        let (cols, rows) = (cols as usize, rows as usize);
        Ok(Self {
            cell,
            cols,
            rows,
            count: vec![0; cols * rows],
            head: vec![NONE; cols * rows],
            next: vec![NONE; capacity],
            prev: vec![NONE; capacity],
            keys: vec![NONE; capacity],
            active: 0,
            metrics: GridMetrics::default(),
        })
    }

    pub fn metrics(&self) -> GridMetrics {
        self.metrics
    }

    pub fn reset_metrics(&mut self) {
        self.metrics = GridMetrics::default();
    }

    pub fn allocated_bytes(&self) -> usize {
        4 * (self.count.len()
            + self.head.len()
            + self.next.len()
            + self.prev.len()
            + self.keys.len())
    }

    pub fn key(&self, x: f64, y: f64) -> Result<usize, GridError> {
        if !x.is_finite() || !y.is_finite() {
            return Err(GridError::Geometry);
        }
        let col = ((x / self.cell).floor() as usize).min(self.cols - 1);
        let row = ((y / self.cell).floor() as usize).min(self.rows - 1);
        Ok(row * self.cols + col)
    }

    fn insert(&mut self, i: usize, k: usize) {
        self.count[k] += 1;
        self.keys[i] = k as u32;
        self.prev[i] = NONE;
        self.next[i] = self.head[k];
        if self.next[i] != NONE {
            self.prev[self.next[i] as usize] = i as u32;
        }
        self.head[k] = i as u32;
    }

    pub fn rebuild(&mut self, x: &[f32], y: &[f32]) -> Result<(), GridError> {
        if x.len() != y.len() || x.len() > self.next.len() {
            return Err(GridError::Capacity);
        }
        if !x.iter().chain(y).all(|v| v.is_finite()) {
            return Err(GridError::Geometry);
        }
        self.active = x.len();
        self.head.fill(NONE);
        self.count.fill(0);
        for (i, (&x, &y)) in x.iter().zip(y).enumerate() {
            let k = self.key(f64::from(x), f64::from(y))?;
            self.insert(i, k);
        }
        Ok(())
    }

    pub fn update(&mut self, i: usize, x: f64, y: f64) -> Result<(), GridError> {
        if i >= self.active {
            return Err(GridError::Slot);
        }
        let k = self.key(x, y)?;
        self.update_key(i, k);
        Ok(())
    }

    /// Validate every slot and coordinate before changing cell membership.
    /// On success, updates have the same ordering as individual calls to
    /// `update`; duplicate slots are rejected. The caller still owns the
    /// coordinates and must publish them alongside the committed index.
    pub fn update_batch(&mut self, updates: &[SpatialUpdate]) -> Result<(), GridError> {
        let mut slots = BTreeSet::new();
        let mut staged = Vec::new();
        for &SpatialUpdate { slot, x, y } in updates {
            if slot >= self.active {
                return Err(GridError::Slot);
            }
            if !slots.insert(slot) {
                return Err(GridError::DuplicateSlot);
            }
            staged.push((slot, self.key(x, y)?));
        }
        for (slot, key) in staged {
            self.update_key(slot, key);
        }
        Ok(())
    }

    fn update_key(&mut self, i: usize, k: usize) {
        let old = self.keys[i] as usize;
        if k == old {
            return;
        }
        self.count[old] -= 1;
        let (p, n) = (self.prev[i], self.next[i]);
        if p == NONE {
            self.head[old] = n;
        } else {
            self.next[p as usize] = n;
        }
        if n != NONE {
            self.prev[n as usize] = p;
        }
        self.insert(i, k);
    }

    pub fn density(&self) -> Density {
        let mut d = Density::default();
        for &n in &self.count {
            if n != 0 {
                d.occupied += 1;
                d.max = d.max.max(n);
                d.total += n as usize;
            }
        }
        d
    }

    pub fn admit(&mut self, i: usize, x: f64, y: f64, limit: u32) -> Result<bool, GridError> {
        if i >= self.active {
            return Err(GridError::Slot);
        }
        let k = self.key(x, y)?;
        if k == self.keys[i] as usize || self.count[k] < limit {
            return Ok(true);
        }
        self.metrics.capacity_stops += 1;
        Ok(false)
    }

    fn lengths(&self, x: &[f32], y: &[f32]) -> Result<(), GridError> {
        if x.len() != self.active || y.len() != self.active {
            return Err(GridError::Capacity);
        }
        Ok(())
    }

    fn rectangle_bounds(
        &self,
        r: Rectangle,
        x: &[f32],
        y: &[f32],
    ) -> Result<[usize; 2], GridError> {
        self.lengths(x, y)?;
        if r.width < 0.0 || r.height < 0.0 {
            return Err(GridError::Geometry);
        }
        Ok([
            self.key(r.x, r.y)?,
            self.key(r.x + r.width, r.y + r.height)?,
        ])
    }

    fn visit_rectangle(
        &self,
        r: Rectangle,
        x: &[f32],
        y: &[f32],
        [lo, hi]: [usize; 2],
        mut visit: impl FnMut(usize),
    ) {
        for row in lo / self.cols..=hi / self.cols {
            for col in lo % self.cols..=hi % self.cols {
                let mut i = self.head[row * self.cols + col];
                while i != NONE {
                    let j = i as usize;
                    if r.contains([f64::from(x[j]), f64::from(y[j])]) {
                        visit(j);
                    }
                    i = self.next[j];
                }
            }
        }
    }

    /// Exact closed rectangle query in legacy cell and linked-list order.
    /// Reuse a caller-owned output buffer; rejected geometry leaves it unchanged.
    pub fn rectangle_candidates_into(
        &self,
        r: Rectangle,
        x: &[f32],
        y: &[f32],
        out: &mut Vec<usize>,
    ) -> Result<(), GridError> {
        let bounds = self.rectangle_bounds(r, x, y)?;
        out.clear();
        self.visit_rectangle(r, x, y, bounds, |slot| out.push(slot));
        Ok(())
    }

    /// Write legacy-ordered candidates into fixed caller storage, without allocation.
    /// Invalid input and insufficient capacity leave the entire slice unchanged.
    /// Success only replaces the first `written` elements.
    pub fn rectangle_candidates_slice(
        &self,
        r: Rectangle,
        x: &[f32],
        y: &[f32],
        out: &mut [usize],
    ) -> Result<RectangleCandidates, GridError> {
        let bounds = self.rectangle_bounds(r, x, y)?;
        let mut required = 0;
        self.visit_rectangle(r, x, y, bounds, |_| required += 1);
        if required > out.len() {
            return Ok(RectangleCandidates::NeedCapacity { required });
        }
        let mut written = 0;
        self.visit_rectangle(r, x, y, bounds, |slot| {
            out[written] = slot;
            written += 1;
        });
        Ok(RectangleCandidates::Written { written })
    }

    /// Count fully covered interior cells without walking their linked lists.
    pub fn rectangle_count(&self, r: Rectangle, x: &[f32], y: &[f32]) -> Result<usize, GridError> {
        let [lo, hi] = self.rectangle_bounds(r, x, y)?;
        let right = r.x + r.width;
        let bottom = r.y + r.height;
        let mut total = 0;
        for row in lo / self.cols..=hi / self.cols {
            for col in lo % self.cols..=hi % self.cols {
                let k = row * self.cols + col;
                let c = self.cell;
                if col > 0
                    && row > 0
                    && col < self.cols - 1
                    && row < self.rows - 1
                    && col as f64 * c >= r.x
                    && (col + 1) as f64 * c <= right
                    && row as f64 * c >= r.y
                    && (row + 1) as f64 * c <= bottom
                {
                    total += self.count[k] as usize;
                    continue;
                }
                let mut i = self.head[k];
                while i != NONE {
                    let j = i as usize;
                    if r.contains([f64::from(x[j]), f64::from(y[j])]) {
                        total += 1;
                    }
                    i = self.next[j];
                }
            }
        }
        Ok(total)
    }

    /// Swept-disc collision against indexed stationary neighbours. A budget
    /// exhaustion is a conservative refusal, never permission to tunnel.
    pub fn fraction(
        &mut self,
        i: usize,
        from: [f64; 2],
        to: [f64; 2],
        x: &[f32],
        y: &[f32],
        radius: f64,
    ) -> Result<f64, GridError> {
        self.lengths(x, y)?;
        if i >= self.active {
            return Err(GridError::Slot);
        }
        if !from.into_iter().chain(to).all(f64::is_finite) || !radius.is_finite() || radius < 0.0 {
            return Err(GridError::Geometry);
        }
        let [sx, sy] = from;
        let [tx, ty] = to;
        let (dx, dy) = (tx - sx, ty - sy);
        let a = dx * dx + dy * dy;
        let r2 = radius * radius;
        if !a.is_finite() || !r2.is_finite() {
            return Err(GridError::Geometry);
        }
        if a == 0.0 {
            return Ok(1.0);
        }
        let low_x = sx.min(tx) - radius;
        let high_x = sx.max(tx) + radius;
        let low_y = sy.min(ty) - radius;
        let high_y = sy.max(ty) + radius;
        if ![low_x, high_x, low_y, high_y].iter().all(|v| v.is_finite()) {
            return Err(GridError::Geometry);
        }
        self.metrics.queries += 1;
        let margin = 0.001 / a.sqrt();
        let mut fraction = 1.0;
        let mut checks = 0;
        let min_x = ((low_x / self.cell).floor() as i64).max(0);
        let max_x = ((high_x / self.cell).floor() as i64).min(self.cols as i64 - 1);
        let min_y = ((low_y / self.cell).floor() as i64).max(0);
        let max_y = ((high_y / self.cell).floor() as i64).min(self.rows as i64 - 1);
        for cy in min_y..=max_y {
            for cx in min_x..=max_x {
                let mut node = self.head[cy as usize * self.cols + cx as usize];
                while node != NONE {
                    let j = node as usize;
                    node = self.next[j];
                    if j == i {
                        continue;
                    }
                    self.metrics.checks += 1;
                    checks += 1;
                    if checks > CHECK_BUDGET {
                        self.metrics.budget_stops += 1;
                        return Ok(0.0);
                    }
                    let (px, py) = (f64::from(x[j]), f64::from(y[j]));
                    if px < low_x || px > high_x || py < low_y || py > high_y {
                        continue;
                    }
                    let (ox, oy) = (sx - px, sy - py);
                    let b = ox * dx + oy * dy;
                    let c = ox * ox + oy * oy - r2;
                    if c <= 0.0 {
                        if b < 0.0 {
                            self.metrics.blocked += 1;
                            return Ok(0.0);
                        }
                        continue;
                    }
                    if b >= 0.0 {
                        continue;
                    }
                    let disc = b * b - a * c;
                    if disc < 0.0 {
                        continue;
                    }
                    let t = (-b - disc.sqrt()) / a;
                    if t >= 0.0 && t < fraction {
                        fraction = (t - margin).max(0.0);
                        if fraction == 0.0 {
                            self.metrics.blocked += 1;
                            return Ok(0.0);
                        }
                    }
                }
            }
        }
        Ok(fraction)
    }
}
