//! Pure selection and replanning delay from the historical decision stage.
//! Eligibility is supplied by the owning domains; no routing or service mutation.

#[derive(Debug, Clone, Copy)]
pub struct Place {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[cfg(all(feature = "social", feature = "navigation"))]
impl Place {
    pub(crate) fn valid(self) -> bool {
        self.x >= 0.0
            && self.y >= 0.0
            && self.width > 0.0
            && self.height > 0.0
            && self.x + self.width <= 2400.0
            && self.y + self.height <= 1600.0
    }

    pub(crate) fn contains(self, point: [f64; 2]) -> bool {
        (self.x..=self.x + self.width).contains(&point[0])
            && (self.y..=self.y + self.height).contains(&point[1])
    }
    pub(crate) fn sample_goal(self, mut draw: impl FnMut() -> f64) -> [f32; 2] {
        [
            (self.x + 6.0 + draw() * (self.width - 12.0)).clamp(0.0, 2400.0) as f32,
            (self.y + 6.0 + draw() * (self.height - 12.0)).clamp(0.0, 1600.0) as f32,
        ]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Activity {
    Work = 1,
    Rest = 3,
    Food = 4,
    Care = 5,
    Social = 6,
}

#[derive(Debug, Clone, Copy)]
pub struct DecisionContext {
    pub time_seconds: f64,
    pub health: u8,
    pub energy: u8,
    pub hunger: u8,
    pub social: u8,
    pub employed: bool,
    pub clinic_open: bool,
    pub market_eligible: bool,
    pub workplace_open: bool,
}

/// The draw is lazy: consume it only in the evening social branch.
pub fn select_activity(input: DecisionContext, draw: impl FnOnce() -> f64) -> Option<Activity> {
    if !input.time_seconds.is_finite() || input.time_seconds < 0.0 {
        return None;
    }
    let hour = (input.time_seconds / 3600.0) % 24.0;
    let activity = if input.health < 45 && input.clinic_open {
        Activity::Care
    } else if input.hunger > 74 && input.market_eligible {
        Activity::Food
    } else if input.energy < 25 || !(6.0..22.0).contains(&hour) {
        Activity::Rest
    } else if (8.0..18.0).contains(&hour) && input.employed && input.workplace_open {
        Activity::Work
    } else if ordinary_social_choice(hour, input.social, draw) {
        Activity::Social
    } else {
        Activity::Rest
    };
    Some(activity)
}

pub(crate) fn ordinary_social_choice(hour: f64, social: u8, draw: impl FnOnce() -> f64) -> bool {
    social < 43 || (hour >= 18.0 && draw() < 0.36)
}

/// Delay after a newly planned route. The caller owns the RNG and destination.
/// Invalid inputs are rejected rather than propagating non-finite time.
pub fn replan_delay(distance: f64, draw: f64) -> Option<f64> {
    if !distance.is_finite() || distance < 0.0 || !(0.0..1.0).contains(&draw) {
        return None;
    }
    let delay = ((distance / 1.8).ceil() + 180.0 + (draw * 300.0).round()).max(420.0);
    delay.is_finite().then_some(delay)
}

/** Route state from the legacy compact navigation columns. */
#[derive(Debug, Clone, Copy)]
pub struct JourneyStatus {
    pub route_count: u8,
    pub route_cursor: u8,
    pub distance_squared: f64,
}

impl JourneyStatus {
    pub fn reachable(self) -> bool {
        self.route_count != 255
    }

    pub fn arrived(self) -> bool {
        self.reachable()
            && self.route_cursor >= self.route_count
            && (0.0..=324.0).contains(&self.distance_squared)
    }
}

/// Read-only inputs from service, navigation and economic domains.
/// Eligibility and building presence are supplied by their owning domains.
#[derive(Debug, Clone, Copy)]
pub struct DecisionGateContext {
    pub current_activity: u8,
    pub health: u8,
    pub hunger: u8,
    pub energy: u8,
    pub employed: bool,
    pub workplace_open: bool,
    pub clinic_open: bool,
    pub market_open: bool,
    pub alternative_market: bool,
    pub market_has_stock: bool,
    pub market_accessible: bool,
    pub food_possible: bool,
    pub inside_clinic: bool,
    pub inside_market: bool,
    pub food_waiting: bool,
    pub journey: JourneyStatus,
    pub deadline_reached: bool,
}

impl DecisionGateContext {
    /// Historical urgency and waiting gate, before selecting a new activity.
    /// No state mutation or RNG consumption.
    pub fn should_redecide(self) -> bool {
        let work = self.current_activity == Activity::Work as u8;
        let care = self.current_activity == Activity::Care as u8;
        let food = self.current_activity == Activity::Food as u8;
        let rest = self.current_activity == Activity::Rest as u8;
        let closed_work = work && self.employed && !self.workplace_open;
        let urgent_need = if self.health < 45 && self.clinic_open {
            !care
        } else if self.hunger > 85 && self.food_possible {
            !food
        } else {
            self.energy < 17 && !(self.hunger > 74 && self.food_possible) && !rest
        };
        let urgent = closed_work
            || (care && !self.clinic_open)
            || (food
                && (!self.market_open
                    || (self.alternative_market && !self.market_has_stock && self.food_possible)))
            || urgent_need;
        let at_service = self.journey.arrived();
        let continuing_care =
            self.clinic_open && care && self.health < 75 && at_service && self.inside_clinic;
        let waiting_food = self.market_open
            && (!self.alternative_market || self.market_has_stock)
            && food
            && self.hunger >= 50
            && self.health >= 45
            && self.market_accessible
            && at_service
            && self.inside_market
            && self.food_waiting;
        !(continuing_care || waiting_food)
            && (self.journey.reachable() || closed_work)
            && (self.deadline_reached || urgent)
    }
}

/// Geometry/queue evidence for the selected destination, before route mutation.
#[derive(Debug, Clone, Copy)]
pub struct DestinationContinuity {
    pub current_activity: u8,
    pub selected_activity: Activity,
    pub journey: JourneyStatus,
    /// For work/place: goal lies in the selected rectangle (inclusive).
    /// For a home/partner destination: both goal coordinates match exactly.
    pub goal_matches: bool,
    pub at_workplace: bool,
    pub has_admission_request: bool,
}

impl DestinationContinuity {
    /// A retained route keeps its admission request and consumes no route RNG.
    /// The caller sets next_decision = now + the returned seconds.
    pub fn retained_delay(self) -> Option<u16> {
        if self.current_activity != self.selected_activity as u8 || !self.goal_matches {
            return None;
        }
        let keep_work =
            self.selected_activity == Activity::Work && self.journey.arrived() && self.at_workplace;
        let keep_queue = self.has_admission_request && self.journey.reachable();
        (keep_work || keep_queue).then_some(420)
    }
}
