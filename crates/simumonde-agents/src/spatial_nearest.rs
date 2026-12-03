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
        self.rectangle_candidates_into(
            Rectangle {
                x: left,
                y: top,
                width,
                height,
            },
            x,
            y,
            candidates,
        )?;

        // Use squared distances for normal ranges. Hypot avoids overflow and
        // underflow when a finite radius lies outside that safe range.
        let squared = (f64::MIN_POSITIVE.sqrt()..=f64::MAX.sqrt() / 2.0).contains(&radius);
        let limit = if squared { radius * radius } else { radius };
        let mut best: Option<(usize, f64)> = None;
        for &slot in candidates.iter() {
            let dx = f64::from(x[slot]) - center[0];
            let dy = f64::from(y[slot]) - center[1];
            let distance = if squared {
                dx * dx + dy * dy
            } else {
                dx.hypot(dy)
            };
            if distance <= limit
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
}
