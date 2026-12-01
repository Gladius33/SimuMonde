//! Primary movement planning and commit, independent of collision/admission policy.

use crate::road::{ROAD_NODES, RoadNetwork};
use crate::{MAX_AGENTS, ROUTE_CAP};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MovementError {
    Geometry,
    Time,
    Route,
    Agent,
    Fraction,
}

#[derive(Debug, Clone, Copy)]
pub struct MovementInput {
    pub position: [f32; 2],
    pub goal: [f32; 2],
    pub route_count: u8,
    pub route_cursor: u8,
    pub nodes: [u8; ROUTE_CAP],
    pub elapsed: f64,
    pub physical: bool,
    pub population: usize,
    pub agent_id: u32,
    /// Capture before the decision stage, not after a possible replan.
    pub previous_final_leg: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct MovementPlan {
    from: [f64; 2],
    goal: [f64; 2],
    target: [f64; 2],
    desired: [f64; 2],
    cursor: u8,
    count: u8,
    elapsed: f64,
    distance: f64,
    travel: f64,
    previous_final_leg: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MovementOutcome {
    pub position: [f32; 2],
    pub route_cursor: u8,
    pub moving: bool,
    pub at_destination: bool,
    pub arrived: bool,
    pub direct_arrival_seconds: f64,
}

fn squared(a: [f64; 2], b: [f64; 2]) -> f64 {
    let (x, y) = (a[0] - b[0], a[1] - b[1]);
    x * x + y * y
}

fn valid(p: [f32; 2]) -> bool {
    (0.0..=2400.0).contains(&p[0]) && (0.0..=1600.0).contains(&p[1])
}

impl MovementPlan {
    pub fn new(input: MovementInput, road: &RoadNetwork) -> Result<Self, MovementError> {
        if !valid(input.position) || !valid(input.goal) {
            return Err(MovementError::Geometry);
        }
        if !input.elapsed.is_finite() {
            return Err(MovementError::Time);
        }
        if input.population == 0 || input.population > MAX_AGENTS || input.agent_id == 0 {
            return Err(MovementError::Agent);
        }
        let count = input.route_count;
        let mut cursor = input.route_cursor;
        if count != 255
            && (usize::from(count) > ROUTE_CAP
                || cursor > count
                || input.nodes[..usize::from(count)]
                    .iter()
                    .any(|&n| usize::from(n) >= ROAD_NODES.len()))
        {
            return Err(MovementError::Route);
        }
        let from = input.position.map(f64::from);
        let goal = input.goal.map(f64::from);
        let mut target = goal;
        let junction = |index: u8| {
            let node = input.nodes[usize::from(index)];
            if input.population > 32 {
                road.junction(node, input.agent_id).expect("validated node")
            } else {
                ROAD_NODES[usize::from(node)]
            }
        };
        if count == 255 {
            target = from;
        } else if cursor < count {
            target = junction(cursor);
            let threshold = if road.any_closed() { 0.000001 } else { 9.0 };
            if squared(from, target) < threshold {
                cursor += 1;
                target = if cursor < count {
                    junction(cursor)
                } else {
                    goal
                };
            }
        }
        let (dx, dy) = (target[0] - from[0], target[1] - from[1]);
        let distance = dx.hypot(dy);
        let elapsed = input.elapsed.clamp(0.0, 86_400.0);
        let travel = distance.min(elapsed * 1.8);
        let travel = if input.physical {
            travel.min(8.0)
        } else {
            travel
        };
        let desired = if distance > 0.001 && travel > 0.0 {
            [
                (from[0] + dx / distance * travel).clamp(0.0, 2400.0),
                (from[1] + dy / distance * travel).clamp(0.0, 1600.0),
            ]
        } else {
            from
        };
        Ok(Self {
            from,
            goal,
            target,
            desired,
            cursor,
            count,
            elapsed,
            distance,
            travel,
            previous_final_leg: input.previous_final_leg,
        })
    }

    pub fn desired(&self) -> [f64; 2] {
        self.desired
    }

    pub(crate) fn origin(&self) -> [f64; 2] {
        self.from
    }

    pub(crate) fn travel(&self) -> f64 {
        self.travel
    }

    pub(crate) fn has_pending_node(&self) -> bool {
        self.cursor < self.count && self.count != 255
    }

    pub fn target(&self) -> [f64; 2] {
        self.target
    }

    pub fn attempts_movement(&self) -> bool {
        self.distance > 0.001 && self.travel > 0.0
    }

    fn at(&self, position: [f64; 2]) -> bool {
        self.count != 255 && self.cursor >= self.count && squared(position, self.goal) <= 324.0
    }

    /// Commit an accepted sidestep without crediting direct-arrival idle time.
    pub(crate) fn commit_detour(self, position: [f32; 2]) -> MovementOutcome {
        let rounded = position.map(f64::from);
        let at_destination = self.at(rounded);
        MovementOutcome {
            position,
            route_cursor: self.cursor,
            moving: rounded != self.from,
            at_destination,
            arrived: at_destination && !self.at(self.from),
            direct_arrival_seconds: 0.0,
        }
    }

    /// The caller obtains the allowed fraction from collision and capacity
    /// gates; this pure commit rounds once to legacy Float32Array coordinates.
    pub fn commit(self, fraction: f64) -> Result<MovementOutcome, MovementError> {
        if !(0.0..=1.0).contains(&fraction) {
            return Err(MovementError::Fraction);
        }
        let attempted = self.attempts_movement();
        let position = [
            (self.from[0] + (self.desired[0] - self.from[0]) * fraction) as f32,
            (self.from[1] + (self.desired[1] - self.from[1]) * fraction) as f32,
        ];
        let rounded = position.map(f64::from);
        let at_destination = self.at(rounded);
        let direct_arrival_seconds = if attempted
            && self.previous_final_leg
            && fraction == 1.0
            && self.target == self.goal
            && rounded == self.target
            && self.travel == self.distance
        {
            (self.elapsed - self.distance / 1.8).max(0.0)
        } else {
            0.0
        };
        Ok(MovementOutcome {
            position,
            route_cursor: self.cursor,
            moving: attempted && fraction > 0.0,
            at_destination,
            arrived: at_destination && !self.at(self.from),
            direct_arrival_seconds,
        })
    }
}
