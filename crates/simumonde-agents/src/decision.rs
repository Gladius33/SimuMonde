//! Pure selection and replanning delay from the historical decision stage.
//! Eligibility is supplied by the owning domains; no routing or service mutation.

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
    } else if input.social < 43 || (hour >= 18.0 && draw() < 0.36) {
        Activity::Social
    } else {
        Activity::Rest
    };
    Some(activity)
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
