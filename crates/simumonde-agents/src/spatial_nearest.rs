//! Radius-limited nearest-agent queries over the existing spatial grid.

use crate::occupancy::Rectangle;
use crate::spatial::{GridError, SpatialGrid};

// Keep outward rounding available at the workspace's Rust 1.85 MSRV.
fn step_up(value: f64) -> f64 {
    if value == f64::INFINITY {
        return value;
    }
    if value == 0.0 {
        return f64::from_bits(1);
    }
    let bits = value.to_bits();
    f64::from_bits(if value > 0.0 { bits + 1 } else { bits - 1 })
}

fn query_rectangle(center: [f64; 2], radius: f64) -> Result<Rectangle, GridError> {
    if !radius.is_finite() || radius < 0.0 || !center.into_iter().all(f64::is_finite) {
        return Err(GridError::Geometry);
    }
    let bounds = |coordinate: f64| {
        // Round outward and clamp to the domain of the stored f32 positions.
        // This also turns an overflowing finite query into a finite AABB.
        let minimum = f64::from(f32::MIN);
        let maximum = f64::from(f32::MAX);
        let lo = (-step_up(-(coordinate - radius))).clamp(minimum, maximum);
        let hi = step_up(coordinate + radius).clamp(minimum, maximum);
        (lo, step_up(hi - lo))
    };
    let (left, width) = bounds(center[0]);
    let (top, height) = bounds(center[1]);
    Ok(Rectangle {
        x: left,
        y: top,
        width,
        height,
    })
}

struct Distance {
    center: [f64; 2],
    squared: bool,
    limit: f64,
}

impl Distance {
    fn new(center: [f64; 2], radius: f64) -> Self {
        // Use squared distances for normal ranges. Hypot avoids overflow and
        // underflow when a finite radius lies outside that safe range.
        let squared = (f64::MIN_POSITIVE.sqrt()..=f64::MAX.sqrt() / 2.0).contains(&radius);
        let limit = if squared { radius * radius } else { radius };
        Self {
            center,
            squared,
            limit,
        }
    }

    fn measure(&self, x: f32, y: f32) -> f64 {
        let dx = f64::from(x) - self.center[0];
        let dy = f64::from(y) - self.center[1];
        if self.squared {
            dx * dx + dy * dy
        } else {
            dx.hypot(dy)
        }
    }
}

impl SpatialGrid {
    /// Return the nearest indexed agent within the closed radius (including
    /// exact boundary hits). Equal distances select the smaller slot, regardless
    /// of cell insertion order. The caller owns coordinates and must keep them
    /// synchronized with the index. Candidate storage is reusable scratch.
    pub fn nearest_within(
        &self,
        center: [f64; 2],
        radius: f64,
        x: &[f32],
        y: &[f32],
        candidates: &mut Vec<usize>,
    ) -> Result<Option<usize>, GridError> {
        let region = query_rectangle(center, radius)?;
        self.rectangle_candidates_into(region, x, y, candidates)?;
        let metric = Distance::new(center, radius);
        let mut best: Option<(usize, f64)> = None;
        for &slot in candidates.iter() {
            let distance = metric.measure(x[slot], y[slot]);
            if distance <= metric.limit
                && best.is_none_or(|(previous, previous_distance)| {
                    distance < previous_distance
                        || (distance == previous_distance && slot < previous)
                })
            {
                best = Some((slot, distance));
            }
        }
        Ok(best.map(|(slot, _)| slot))
    }

    /// Write up to `k` slots inside the closed radius, by ascending distance
    /// and then slot. The same reusable vector holds the spatial candidates and
    /// the result; neither selection nor output reserves space based on `k`.
    /// As with the single nearest query, coordinates must match the index.
    /// A zero limit validates center/radius and paired slice lengths but does not
    /// inspect the index or coordinates.
    pub fn k_nearest_within(
        &self,
        center: [f64; 2],
        radius: f64,
        x: &[f32],
        y: &[f32],
        k: usize,
        output: &mut Vec<usize>,
    ) -> Result<(), GridError> {
        let region = query_rectangle(center, radius)?;
        if k == 0 {
            if x.len() != y.len() {
                return Err(GridError::Capacity);
            }
            output.clear();
            return Ok(());
        }
        self.rectangle_candidates_into(region, x, y, output)?;
        let metric = Distance::new(center, radius);
        let distance_to = |slot: usize| metric.measure(x[slot], y[slot]);
        output.retain(|&slot| distance_to(slot) <= metric.limit);
        let compare =
            |&a: &usize, &b: &usize| distance_to(a).total_cmp(&distance_to(b)).then(a.cmp(&b));
        if k < output.len() {
            output.select_nth_unstable_by(k, compare);
            output.truncate(k);
        }
        output.sort_unstable_by(compare);
        Ok(())
    }
}
