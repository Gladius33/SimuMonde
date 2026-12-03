//! Stateful composition of the existing legacy decision predicates.
//! External services supply eligibility and a read-only route planner.

use crate::decision::{Activity, DecisionContext, DestinationContinuity, JourneyStatus};
use crate::decision::{replan_delay, select_activity};
use crate::{LegacyPopulation, ROUTE_CAP};
use simumonde_core::rng::LegacyRng;

#[derive(Debug, Clone, Copy)]
pub struct Place {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Place {
    pub(crate) fn valid(self) -> bool {
        self.x >= 0.0
            && self.y >= 0.0
            && self.width > 0.0
            && self.height > 0.0
            && self.x + self.width <= 2400.0
            && self.y + self.height <= 1600.0
    }

    fn contains(self, point: [f64; 2]) -> bool {
        (self.x..=self.x + self.width).contains(&point[0])
            && (self.y..=self.y + self.height).contains(&point[1])
    }
}

/// None means the corresponding service is unavailable or ineligible.
#[derive(Debug, Clone, Copy)]
pub struct DecisionPlaces {
    pub workplace: Option<Place>,
    pub clinic: Option<Place>,
    pub food: Option<Place>,
    pub park: Place,
    pub has_admission_request: bool,
    pub alternative_market_exists: bool,
    pub selected_market_changed: bool,
}

/// Route proposal computed against the rounded goal, without mutating the world.
/// A count of 255 marks an unreachable destination; zero is a direct route.
#[derive(Debug, Clone, Copy)]
pub struct RouteProposal {
    pub count: u8,
    pub nodes: [u8; ROUTE_CAP],
    pub distance: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecisionError {
    Slot,
    Time,
    Geometry,
    Route,
}

/// Queue changes are returned explicitly; the queue owner must apply them
/// before continuing the simulation. No external queue is implemented here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DecisionEffect {
    pub activity: Activity,
    pub retained: bool,
    pub cancel_admission: bool,
    pub cancel_food_wait: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecisionDestination {
    Home,
    PartnerHome { slot: usize },
    Park,
    Workplace,
    Clinic,
    Market,
}

/// Read-only prediction for a particular decision input. The caller still
/// owns scheduling/eligibility and the route may be unreachable. Repeating
/// this call does not advance the historical RNG.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DecisionPreview {
    pub activity: Activity,
    pub destination: DecisionDestination,
    pub goal: [f32; 2],
    pub retained: bool,
}

struct PreparedDecision {
    preview: DecisionPreview,
    retained_deadline: Option<f64>,
    rng: LegacyRng,
}

impl LegacyPopulation {
    /// Predict the next decision and exact target without changing the route,
    /// deadlines, random stream, or admission/service queues. When using the
    /// same state/inputs, the transaction commits this target if scheduling
    /// requests a decision and its route can be planned.
    pub fn preview_agent_decision(
        &self,
        slot: usize,
        now: f64,
        places: DecisionPlaces,
    ) -> Result<DecisionPreview, DecisionError> {
        Ok(self.prepare_decision(slot, now, places)?.preview)
    }

    fn prepare_decision(
        &self,
        slot: usize,
        now: f64,
        places: DecisionPlaces,
    ) -> Result<PreparedDecision, DecisionError> {
        if slot >= self.count() {
            return Err(DecisionError::Slot);
        }
        if !now.is_finite() || now < 0.0 {
            return Err(DecisionError::Time);
        }
        if !places.park.valid()
            || [places.workplace, places.clinic, places.food]
                .into_iter()
                .flatten()
                .any(|p| !p.valid())
        {
            return Err(DecisionError::Geometry);
        }

        let mut rng = self.rng;
        let selected = select_activity(
            DecisionContext {
                time_seconds: now,
                health: self.health[slot],
                energy: self.energy[slot],
                hunger: self.hunger[slot],
                social: self.social[slot],
                employed: self.jobs[slot] > 0,
                clinic_open: places.clinic.is_some(),
                market_eligible: places.food.is_some(),
                workplace_open: places.workplace.is_some(),
            },
            || rng.next_f64(),
        )
        .ok_or(DecisionError::Time)?;

        let partner = if selected == Activity::Social
            && self.household_bond(slot).is_some_and(|bond| bond >= 75)
        {
            self.household_partner(slot)
        } else {
            None
        };
        use DecisionDestination as Destination;
        let (place, destination) = match selected {
            Activity::Work => (places.workplace, Destination::Workplace),
            Activity::Food => (places.food, Destination::Market),
            Activity::Care => (places.clinic, Destination::Clinic),
            Activity::Social => partner.map_or((Some(places.park), Destination::Park), |slot| {
                (None, Destination::PartnerHome { slot })
            }),
            Activity::Rest => (None, Destination::Home),
        };
        let home_slot = partner.unwrap_or(slot);
        let home = [self.home_x[home_slot], self.home_y[home_slot]];
        let goal = [self.goal_x[slot], self.goal_y[slot]];
        let position = [self.x[slot], self.y[slot]];
        let dx = f64::from(position[0]) - f64::from(goal[0]);
        let dy = f64::from(position[1]) - f64::from(goal[1]);
        let current = self.activity[slot];
        let continuity = DestinationContinuity {
            current_activity: current,
            selected_activity: selected,
            journey: JourneyStatus {
                route_count: self.route_count[slot],
                route_cursor: self.route_cursor[slot],
                distance_squared: dx * dx + dy * dy,
            },
            goal_matches: place.map_or(goal == home, |p| p.contains(goal.map(f64::from))),
            at_workplace: places
                .workplace
                .is_some_and(|p| p.contains(position.map(f64::from))),
            has_admission_request: places.has_admission_request,
        };
        if let Some(delay) = continuity.retained_delay() {
            let deadline = now + f64::from(delay);
            if !deadline.is_finite() {
                return Err(DecisionError::Time);
            }
            return Ok(PreparedDecision {
                preview: DecisionPreview {
                    activity: selected,
                    destination,
                    goal,
                    retained: true,
                },
                retained_deadline: Some(deadline),
                rng,
            });
        }

        let target = if let Some(p) = place {
            [
                (p.x + 6.0 + rng.next_f64() * (p.width - 12.0)).clamp(0.0, 2400.0) as f32,
                (p.y + 6.0 + rng.next_f64() * (p.height - 12.0)).clamp(0.0, 1600.0) as f32,
            ]
        } else {
            home
        };
        Ok(PreparedDecision {
            preview: DecisionPreview {
                activity: selected,
                destination,
                goal: target,
                retained: false,
            },
            retained_deadline: None,
            rng,
        })
    }

    /// Select and commit one decision. Errors leave the population and RNG
    /// unchanged. Route planning must be read-only; its side effects are not
    /// covered by this transaction.
    pub fn decide_agent(
        &mut self,
        slot: usize,
        now: f64,
        places: DecisionPlaces,
        plan: impl FnOnce([f32; 2]) -> Option<RouteProposal>,
    ) -> Result<DecisionEffect, DecisionError> {
        let PreparedDecision {
            preview,
            retained_deadline,
            mut rng,
        } = self.prepare_decision(slot, now, places)?;
        let selected = preview.activity;
        if let Some(deadline) = retained_deadline {
            self.next_decision[slot] = deadline;
            self.rng = rng;
            return Ok(DecisionEffect {
                activity: selected,
                retained: true,
                cancel_admission: false,
                cancel_food_wait: false,
            });
        }
        let target = preview.goal;
        let current = self.activity[slot];
        let route = plan(target).ok_or(DecisionError::Route)?;
        if route.count != 255
            && (usize::from(route.count) > ROUTE_CAP
                || route.nodes[..usize::from(route.count)]
                    .iter()
                    .any(|&node| node >= 14))
        {
            return Err(DecisionError::Route);
        }
        let delay = replan_delay(route.distance, rng.next_f64()).ok_or(DecisionError::Route)?;
        let deadline = now + delay;
        if !deadline.is_finite() {
            return Err(DecisionError::Time);
        }
        self.activity[slot] = selected as u8;
        self.goal_x[slot] = target[0];
        self.goal_y[slot] = target[1];
        self.route_count[slot] = route.count;
        self.route_cursor[slot] = 0;
        if route.count != 255 {
            let offset = slot * ROUTE_CAP;
            let len = usize::from(route.count);
            self.route_nodes[offset..offset + len].copy_from_slice(&route.nodes[..len]);
        }
        self.next_decision[slot] = deadline;
        self.rng = rng;
        Ok(DecisionEffect {
            activity: selected,
            retained: false,
            cancel_admission: true,
            cancel_food_wait: places.alternative_market_exists
                && current == Activity::Food as u8
                && (selected != Activity::Food || places.selected_market_changed),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FARM: Place = Place {
        x: 420.0,
        y: 340.0,
        width: 200.0,
        height: 130.0,
    };
    const CLINIC: Place = Place {
        x: 1290.0,
        y: 770.0,
        width: 190.0,
        height: 130.0,
    };
    const MARKET: Place = Place {
        x: 830.0,
        y: 850.0,
        width: 190.0,
        height: 120.0,
    };
    const PARK: Place = Place {
        x: 950.0,
        y: 265.0,
        width: 205.0,
        height: 160.0,
    };

    fn places() -> DecisionPlaces {
        DecisionPlaces {
            workplace: Some(FARM),
            clinic: Some(CLINIC),
            food: Some(MARKET),
            park: PARK,
            has_admission_request: false,
            alternative_market_exists: false,
            selected_market_changed: false,
        }
    }

    fn direct(_: [f32; 2]) -> Option<RouteProposal> {
        Some(RouteProposal {
            count: 0,
            nodes: [0; ROUTE_CAP],
            distance: 600.0,
        })
    }

    #[test]
    fn historical_decision_transaction() {
        let fixture = include_str!("../../../fixtures/agent-decision-v0.4.126.tsv");
        let mut count = 0;
        for line in fixture.lines().skip(1) {
            let v: Vec<f64> = line.split('\t').map(|s| s.parse().unwrap()).collect();
            assert_eq!(v.len(), 13);
            let mut p = LegacyPopulation::new(v[1] as usize, v[0] as u32).unwrap();
            p.household_trust[0] = v[6] as u8;
            let mut context = places();
            context.clinic = (v[3] != 0.0).then_some(CLINIC);
            context.food = (v[4] != 0.0).then_some(MARKET);
            context.workplace = (v[5] != 0.0).then_some(FARM);
            let effect = p.decide_agent(0, v[2] * 3600.0, context, direct).unwrap();
            assert_eq!(p.activity[0], v[7] as u8);
            assert_eq!(p.goal_x[0].to_bits(), (v[8] as f32).to_bits());
            assert_eq!(p.goal_y[0].to_bits(), (v[9] as f32).to_bits());
            assert_eq!(p.next_decision[0], v[10]);
            assert_eq!(p.rng_state(), v[11] as u32);
            assert_eq!(effect.cancel_admission, v[12] != 0.0);
            count += 1;
        }
        assert_eq!(count, 10);
    }

    #[test]
    fn retained_work_does_not_consume_route_draws() {
        let mut p = LegacyPopulation::new(1, 731).unwrap();
        p.activity[0] = Activity::Work as u8;
        p.x[0] = 450.0;
        p.y[0] = 360.0;
        p.goal_x[0] = 450.0;
        p.goal_y[0] = 360.0;
        let seed = p.rng_state();
        let effect = p
            .decide_agent(0, 28_800.0, places(), |_| panic!("retained route"))
            .unwrap();
        assert!(effect.retained);
        assert!(!effect.cancel_admission);
        assert_eq!(p.next_decision[0], 29_220.0);
        assert_eq!(p.rng_state(), seed);
    }

    #[test]
    fn invalid_route_is_atomic_and_valid_route_commits() {
        let mut p = LegacyPopulation::new(1, 731).unwrap();
        let before = (p.rng_state(), p.goal_x[0], p.goal_y[0], p.activity[0]);
        let result = p.decide_agent(0, 28_800.0, places(), |_| {
            Some(RouteProposal {
                count: 13,
                nodes: [0; ROUTE_CAP],
                distance: 600.0,
            })
        });
        assert_eq!(result, Err(DecisionError::Route));
        assert_eq!(
            (p.rng_state(), p.goal_x[0], p.goal_y[0], p.activity[0]),
            before
        );
        let effect = p
            .decide_agent(0, 28_800.0, places(), |_| {
                let mut nodes = [0; ROUTE_CAP];
                nodes[..2].copy_from_slice(&[1, 6]);
                Some(RouteProposal {
                    count: 2,
                    nodes,
                    distance: 600.0,
                })
            })
            .unwrap();
        assert!(!effect.retained);
        assert_eq!(p.route_count[0], 2);
        assert_eq!(p.route_cursor[0], 0);
        assert_eq!(&p.route_nodes[..2], &[1, 6]);
    }
}

#[derive(Debug, Clone, Copy)]
pub struct DecisionRequest {
    pub slot: usize,
    pub places: DecisionPlaces,
}

impl LegacyPopulation {
    /// Execute an ordered decision pass, retaining legacy RNG draw order.
    /// A late invalid route restores every affected slot and the original RNG.
    /// The route planner must be read-only; external effects are returned only
    /// after the whole batch succeeds.
    pub fn decide_batch(
        &mut self,
        now: f64,
        requests: &[DecisionRequest],
        mut plan: impl FnMut(usize, [f32; 2]) -> Option<RouteProposal>,
    ) -> Result<Vec<DecisionEffect>, DecisionError> {
        if !now.is_finite() || now < 0.0 {
            return Err(DecisionError::Time);
        }
        let mut seen = std::collections::BTreeSet::new();
        if requests
            .iter()
            .any(|r| r.slot >= self.count() || !seen.insert(r.slot))
        {
            return Err(DecisionError::Slot);
        }
        let rng = self.rng;
        let mut undo = Vec::with_capacity(requests.len());
        let mut effects = Vec::with_capacity(requests.len());
        for request in requests {
            let i = request.slot;
            let offset = i * ROUTE_CAP;
            let mut nodes = [0; ROUTE_CAP];
            nodes.copy_from_slice(&self.route_nodes[offset..offset + ROUTE_CAP]);
            undo.push((
                i,
                self.activity[i],
                self.goal_x[i],
                self.goal_y[i],
                self.route_count[i],
                self.route_cursor[i],
                self.next_decision[i],
                nodes,
            ));
            match self.decide_agent(i, now, request.places, |goal| plan(i, goal)) {
                Ok(effect) => effects.push(effect),
                Err(error) => {
                    for (slot, activity, x, y, count, cursor, deadline, nodes) in undo {
                        self.activity[slot] = activity;
                        self.goal_x[slot] = x;
                        self.goal_y[slot] = y;
                        self.route_count[slot] = count;
                        self.route_cursor[slot] = cursor;
                        self.next_decision[slot] = deadline;
                        let offset = slot * ROUTE_CAP;
                        self.route_nodes[offset..offset + ROUTE_CAP].copy_from_slice(&nodes);
                    }
                    self.rng = rng;
                    return Err(error);
                }
            }
        }
        Ok(effects)
    }
}

#[cfg(test)]
mod decision_batch_tests {
    use super::*;

    #[test]
    fn ordered_batch_matches_single_calls_and_rolls_back_late_failure() {
        let mut batch = LegacyPopulation::new(2, 731).unwrap();
        let mut sequential = LegacyPopulation::new(2, 731).unwrap();
        let places = DecisionPlaces {
            workplace: None,
            clinic: None,
            food: None,
            park: Place {
                x: 950.0,
                y: 265.0,
                width: 205.0,
                height: 160.0,
            },
            has_admission_request: false,
            alternative_market_exists: false,
            selected_market_changed: false,
        };
        let requests = [
            DecisionRequest { slot: 1, places },
            DecisionRequest { slot: 0, places },
        ];
        let route = RouteProposal {
            count: 1,
            nodes: [1; ROUTE_CAP],
            distance: 100.0,
        };
        let initial_rng = batch.rng_state();
        let initial_goals = batch.goal_x.clone();
        let initial_deadlines = batch.next_decision.clone();
        assert_eq!(
            batch.decide_batch(28_800.0, &requests, |slot, _| {
                (slot == 1).then_some(route)
            }),
            Err(DecisionError::Route)
        );
        assert_eq!(batch.rng_state(), initial_rng);
        assert_eq!(batch.goal_x, initial_goals);
        assert_eq!(batch.next_decision, initial_deadlines);
        assert_eq!(batch.route_count, [0, 0]);
        assert!(batch.route_nodes.iter().all(|&n| n == 0));
        let expected: Vec<_> = requests
            .iter()
            .map(|r| {
                sequential
                    .decide_agent(r.slot, 28_800.0, r.places, |_| Some(route))
                    .unwrap()
            })
            .collect();
        assert_eq!(
            batch
                .decide_batch(28_800.0, &requests, |_, _| Some(route))
                .unwrap(),
            expected
        );
        assert_eq!(batch.rng_state(), sequential.rng_state());
        assert_eq!(batch.goal_x, sequential.goal_x);
        assert_eq!(batch.goal_y, sequential.goal_y);
        assert_eq!(batch.route_nodes, sequential.route_nodes);
        assert_eq!(batch.next_decision, sequential.next_decision);
    }
}
