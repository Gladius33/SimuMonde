//! Coordinate estimates over committed observations. Estimates are never
//! represented as committed frames and cannot be fed back into a scheduler.

use crate::render_frame::{ClockedObservation, FrameError, ObservedAgent};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PositionSource {
    OlderEndpoint,
    NewerEndpoint,
    Interpolated,
    NewerOnly,
    CoincidentNewer,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PositionEstimate {
    pub id: u32,
    pub xy: [f64; 2],
    pub source: PositionSource,
}

/// Evaluate a finite fractional read. If the ID has no matching predecessor,
/// use only the newer row's coordinates; never borrow another ID's position.
/// Non-finite queries or coordinates refuse. This does not interpolate flags.
pub fn estimate_coordinate(
    older: Option<&ObservedAgent>,
    newer: &ObservedAgent,
    fraction: f64,
) -> Result<PositionEstimate, FrameError> {
    fn point(row: &ObservedAgent) -> Result<[f64; 2], FrameError> {
        if row.id == 0 || !row.x.is_finite() || !row.y.is_finite() {
            return Err(FrameError::InvalidFrame);
        }
        Ok([f64::from(row.x), f64::from(row.y)])
    }
    if !fraction.is_finite() {
        return Err(FrameError::InvalidFrame);
    }
    let right = point(newer)?;
    let (xy, source) = match older.filter(|row| row.id == newer.id) {
        None => (right, PositionSource::NewerOnly),
        Some(row) => {
            let left = point(row)?;
            if fraction <= 0.0 {
                (left, PositionSource::OlderEndpoint)
            } else if fraction >= 1.0 {
                (right, PositionSource::NewerEndpoint)
            } else {
                (
                    std::array::from_fn(|i| left[i] + (right[i] - left[i]) * fraction),
                    PositionSource::Interpolated,
                )
            }
        }
    };
    Ok(PositionEstimate {
        id: newer.id,
        xy,
        source,
    })
}

/// Return a read-only estimate bound to two already published revisions.
/// The caller is responsible for selecting the same original stream; a
/// matching phase alone is not an authenticity or provenance guarantee.
pub fn estimate_observed_position(
    older: &ClockedObservation,
    newer: &ClockedObservation,
    id: u32,
    requested_seconds: f64,
) -> Result<Option<PositionEstimate>, FrameError> {
    older.validate()?;
    newer.validate()?;
    let old = &older.frame;
    let new = &newer.frame;
    if id == 0
        || !requested_seconds.is_finite()
        || older.phase_id != newer.phase_id
        || older.revision >= newer.revision
        || old.tick > new.tick
        || old.time_seconds > new.time_seconds
    {
        return Err(FrameError::InvalidFrame);
    }
    let Ok(next) = new.agents.binary_search_by_key(&id, |r| r.id) else {
        return Ok(None);
    };
    let next = &new.agents[next];
    let earlier = old
        .agents
        .binary_search_by_key(&id, |r| r.id)
        .ok()
        .map(|idx| &old.agents[idx]);
    if old.time_seconds == new.time_seconds {
        // A later publication at the same time is a discrete observation,
        // not an intermediate physical coordinate.
        let mut sample = estimate_coordinate(None, next, 1.0)?;
        sample.source = PositionSource::CoincidentNewer;
        return Ok(Some(sample));
    }
    let fraction = if requested_seconds <= old.time_seconds {
        0.0
    } else if requested_seconds >= new.time_seconds {
        1.0
    } else {
        (requested_seconds - old.time_seconds) / (new.time_seconds - old.time_seconds)
    };
    estimate_coordinate(earlier, next, fraction).map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn row(id: u32, x: f32, y: f32) -> ObservedAgent {
        ObservedAgent {
            id,
            x,
            y,
            moving: false,
            at_goal: false,
        }
    }

    #[test]
    fn neutral_coordinate_estimate_clamps_and_never_uses_another_identity() {
        let a = row(1, -0.0, 0.0);
        let b = row(1, 10.0, 20.0);
        let old = estimate_coordinate(Some(&a), &b, -10.0).unwrap();
        assert_eq!(old.xy[0].to_bits(), (-0.0_f64).to_bits());
        assert_eq!(old.source, PositionSource::OlderEndpoint);
        assert_eq!(
            estimate_coordinate(Some(&a), &b, 0.5).unwrap().xy,
            [5.0, 10.0]
        );
        assert_eq!(
            estimate_coordinate(Some(&a), &b, 5.0).unwrap().xy,
            [10.0, 20.0]
        );
        assert_eq!(
            estimate_coordinate(Some(&row(2, 55.0, 55.0)), &b, 0.0)
                .unwrap()
                .source,
            PositionSource::NewerOnly
        );
        assert!(estimate_coordinate(Some(&a), &b, f64::NAN).is_err());
        assert_eq!(a.x.to_bits(), (-0.0_f32).to_bits());
        let extremes =
            estimate_coordinate(Some(&row(1, -f32::MAX, 0.0)), &row(1, f32::MAX, 0.0), 0.5)
                .unwrap();
        assert_eq!(extremes.xy, [0.0, 0.0]);
    }
    #[test]
    fn published_position_sampling_refuses_wrong_phase_revision_and_time() {
        let older = ClockedObservation {
            phase_id: 7,
            revision: 3,
            frame: crate::render_frame::ObservationFrame {
                tick: 10,
                time_seconds: 4.0,
                agents: vec![row(1, 0.0, 0.0)],
            },
        };
        let mut newer = older.clone();
        newer.revision = 4;
        newer.frame.agents[0].x = 10.0;
        assert_eq!(
            estimate_observed_position(&older, &newer, 1, 4.0)
                .unwrap()
                .unwrap()
                .source,
            PositionSource::CoincidentNewer
        );
        newer.frame.time_seconds = 6.0;
        newer.frame.tick = 11;
        assert_eq!(
            estimate_observed_position(&older, &newer, 1, 5.0)
                .unwrap()
                .unwrap()
                .xy,
            [5.0, 0.0]
        );
        assert!(
            estimate_observed_position(&older, &newer, 2, 5.0)
                .unwrap()
                .is_none()
        );
        assert!(estimate_observed_position(&newer, &older, 1, 5.0).is_err());
        assert!(estimate_observed_position(&older, &newer, 1, f64::INFINITY).is_err());
        newer.phase_id = 8;
        assert!(estimate_observed_position(&older, &newer, 1, 5.0).is_err());
        assert_eq!(older.frame.agents[0].x, 0.0);
    }
}
