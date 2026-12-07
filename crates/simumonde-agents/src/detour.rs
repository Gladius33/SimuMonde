//! Bounded forward sidesteps from the reference movement stage.

use crate::movement::MovementPlan;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    Collision,
    Budget,
    Capacity,
}

#[derive(Debug, Clone, Copy)]
pub struct DetourContext {
    pub slot: usize,
    pub tick: u64,
    pub lod_stride: u64,
    pub physical: bool,
    pub was_moving: bool,
    pub network_closed: bool,
    pub refusal: Refusal,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Detour {
    pub point: [f64; 2],
    pub steep: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DetourError {
    Stride,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DetourResult {
    pub endpoint: Option<[f32; 2]>,
    pub steep: bool,
    pub deferred: bool,
}

impl MovementPlan {
    /// Called only after primary movement was refused. The callback performs
    /// endpoint admission, swept collision and final admission in that order.
    /// No extra random draw, unbounded loop or allocation is required.
    pub fn detour(
        &self,
        context: DetourContext,
        mut try_move: impl FnMut(Detour) -> Option<[f32; 2]>,
    ) -> Result<DetourResult, DetourError> {
        if !matches!(context.lod_stride, 1 | 5 | 50) {
            return Err(DetourError::Stride);
        }
        let mut result = DetourResult {
            endpoint: None,
            steep: false,
            deferred: false,
        };
        let from = self.origin();
        let target = self.target();
        let dx = target[0] - from[0];
        let dy = target[1] - from[1];
        let distance = dx.hypot(dy);
        if context.network_closed
            || !self.attempts_movement()
            || !(distance > 18.0 || (self.has_pending_node() && distance > 3.0))
        {
            return Ok(result);
        }
        let phase = context.tick / context.lod_stride;
        let slot = context.slot as u64;
        if !context.was_moving && !(phase % 3 + slot % 3).is_multiple_of(3) {
            result.deferred = true;
            return Ok(result);
        }
        let side = if (slot % 2 + (phase / 3) % 2).is_multiple_of(2) {
            -1.0
        } else {
            1.0
        };
        let attempts = if context.physical && context.refusal == Refusal::Collision {
            4
        } else {
            2
        };
        for attempt in 0..attempts {
            let steep = attempt >= 2;
            let sign = if attempt % 2 == 0 { side } else { -side };
            let (forward, lateral, length) = if steep {
                (
                    0.25,
                    15.0_f64.sqrt() / 4.0,
                    self.travel().min(distance * 0.4),
                )
            } else {
                (
                    std::f64::consts::FRAC_1_SQRT_2,
                    std::f64::consts::FRAC_1_SQRT_2,
                    self.travel(),
                )
            };
            let point = [
                (from[0] + (forward * dx - sign * lateral * dy) / distance * length)
                    .clamp(0.0, 2400.0),
                (from[1] + (forward * dy + sign * lateral * dx) / distance * length)
                    .clamp(0.0, 1600.0),
            ];
            let rx = point[0] - target[0];
            let ry = point[1] - target[1];
            if rx * rx + ry * ry >= distance * distance {
                continue;
            }
            if let Some(endpoint) = try_move(Detour { point, steep }) {
                result.endpoint = Some(endpoint);
                result.steep = steep;
                break;
            }
        }
        Ok(result)
    }
}
