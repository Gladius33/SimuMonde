//! An ordinary Social decision and actual trip without other needs/markets.

use super::{MobilityError, MobilityWorld};
use crate::decision::{Activity, DestinationContinuity, JourneyStatus, Place, replan_delay};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScheduledSocialVisit {
    pub partner_id: Option<u32>,
    pub goal: [f32; 2],
    pub retained: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScheduledSocialVisitError {
    Slot,
    Park,
    Clock,
    Mobility(MobilityError),
}

impl MobilityWorld {
    /// Commit the historical destination rule for an already selected Social
    /// activity. The caller decides when social time is appropriate: this
    /// method does not choose priorities among work, rest or services.
    /// Continue with the ordinary scheduled needs step to observe movement,
    /// progress and household contact. A matching admission wait retains
    /// both its queue and goal without consuming route randomness.
    pub fn schedule_social_visit(
        &mut self,
        slot: usize,
        park: Place,
    ) -> Result<ScheduledSocialVisit, ScheduledSocialVisitError> {
        use ScheduledSocialVisitError::{Clock, Mobility, Park, Slot};
        if !park.valid() {
            return Err(Park);
        }
        let m = &mut self.mobility;
        let p = &m.population;
        if slot >= p.count() {
            return Err(Slot);
        }
        let partner = p.social_visit_partner(slot);
        let partner_id = partner.map(|idx| p.agent_ids()[idx]);
        let home = partner.map(|idx| [p.home_x[idx], p.home_y[idx]]);
        let old_goal = [p.goal_x[slot], p.goal_y[slot]];
        let from = [f64::from(p.x[slot]), f64::from(p.y[slot])];
        let dx = from[0] - f64::from(old_goal[0]);
        let dy = from[1] - f64::from(old_goal[1]);
        let continuity = DestinationContinuity {
            current_activity: p.activity[slot],
            selected_activity: Activity::Social,
            journey: JourneyStatus {
                route_count: p.route_count[slot],
                route_cursor: p.route_cursor[slot],
                distance_squared: dx * dx + dy * dy,
            },
            goal_matches: home.map_or_else(
                || park.contains(old_goal.map(f64::from)),
                |home| home == old_goal,
            ),
            at_workplace: false,
            has_admission_request: m.occupancy.has_waiting(slot as u32),
        };
        if let Some(delay) = continuity.retained_delay() {
            let deadline = self.time + f64::from(delay);
            if !deadline.is_finite() {
                return Err(Clock);
            }
            m.population.next_decision[slot] = deadline;
            return Ok(ScheduledSocialVisit {
                partner_id,
                goal: old_goal,
                retained: true,
            });
        }
        let mut rng = p.rng;
        let goal = home.unwrap_or_else(|| park.sample_goal(|| rng.next_f64()));
        let route = m
            .road
            .plan(from, goal.map(f64::from))
            .map_err(|error| Mobility(MobilityError::Road(error)))?;
        let delay = replan_delay(route.distance, rng.next_f64()).ok_or(Clock)?;
        let deadline = self.time + delay;
        if !deadline.is_finite() {
            return Err(Clock);
        }
        m.install_planned_goal(slot, goal, route);
        let p = &mut m.population;
        p.activity[slot] = Activity::Social as u8;
        p.next_decision[slot] = deadline;
        p.rng = rng;
        Ok(ScheduledSocialVisit {
            partner_id,
            goal,
            retained: false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{LegacyPopulation, mobility::Mobility, road::RoadNetwork};
    use std::path::PathBuf;

    const PARK: Place = Place {
        x: 950.0,
        y: 265.0,
        width: 205.0,
        height: 160.0,
    };

    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            let time = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let path = std::env::temp_dir().join(format!(
                "simumonde-social-only-{}-{time}",
                std::process::id()
            ));
            std::fs::create_dir(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn observe(world: &MobilityWorld) -> [f64; 13] {
        let p = world.mobility.population();
        [
            world.tick() as f64,
            world.time(),
            f64::from(p.activity[0]),
            f64::from(p.goal_x[0]),
            f64::from(p.goal_y[0]),
            f64::from(p.x[0]),
            f64::from(p.y[0]),
            f64::from(p.route_count[0]),
            p.next_decision[0],
            f64::from(p.social[0]),
            f64::from(p.social_acc[0].to_bits()),
            f64::from(p.household_bond(0).unwrap()),
            f64::from(p.rng_state()),
        ]
    }

    #[test]
    fn archived_social_visit_routes_and_meets_without_economy_or_physiology() {
        let fixture = include_str!("../../../../fixtures/independent-social-visit-v0.4.126.tsv");
        for bond in [74, 75] {
            let mut p = LegacyPopulation::new(2, 1).unwrap();
            p.x.copy_from_slice(&[100.0, 130.0]);
            p.y.fill(100.0);
            p.goal_x.copy_from_slice(&p.x);
            p.goal_y.copy_from_slice(&p.y);
            p.home_x[1] = 130.0;
            p.home_y[1] = 100.0;
            p.route_count.fill(0);
            p.route_cursor.fill(0);
            p.activity.fill(0);
            p.social.copy_from_slice(&[35, 70]);
            p.last_update.fill(68_400.0);
            p.next_decision.copy_from_slice(&[68_400.0, 78_000.0]);
            p.adjust_household_bond(0, bond - 60);
            let mobility = Mobility::new(p, RoadNetwork::default(), &[]).unwrap();
            let mut world = MobilityWorld::from_initial_mobility(mobility);
            world.time = 68_400.0;
            world.set_observer([100.0, 100.0]).unwrap();

            let before = observe(&world);
            assert_eq!(
                world.schedule_social_visit(0, Place { x: -1.0, ..PARK }),
                Err(ScheduledSocialVisitError::Park)
            );
            assert_eq!(
                world.schedule_social_visit(2, PARK),
                Err(ScheduledSocialVisitError::Slot)
            );
            assert_eq!(observe(&world), before);
            let decision = world.schedule_social_visit(0, PARK).unwrap();
            assert_eq!(decision.partner_id, (bond == 75).then_some(2));
            assert!(!decision.retained);

            let mut resumed = MobilityWorld::new(2, 360, RoadNetwork::default(), &[]).unwrap();
            for (_, row) in fixture
                .lines()
                .skip(1)
                .filter_map(|line| line.split_once('\t'))
                .filter(|(start, _)| start.parse::<i32>().unwrap() == bond)
            {
                let (phase, raw) = row.split_once('\t').unwrap();
                let expected: Vec<f64> = raw.split('\t').map(|col| col.parse().unwrap()).collect();
                match phase {
                    "decision" => {}
                    "step1" => {
                        world.step_with_needs(0.5, 8.0).unwrap();
                    }
                    "step4" => {
                        for _ in 0..3 {
                            world.step_with_needs(0.5, 8.0).unwrap();
                        }
                        let temp = TempDir::new();
                        let path = temp.0.join("social.bin");
                        world.save_household_visit_file(&path).unwrap();
                        resumed.recover_household_visit_file(&path).unwrap();
                        assert_eq!(observe(&resumed), observe(&world));
                    }
                    "step8" => {
                        for _ in 0..4 {
                            assert_eq!(
                                world.step_with_needs(0.5, 8.0).unwrap(),
                                resumed.step_with_needs(0.5, 8.0).unwrap()
                            );
                            assert_eq!(observe(&resumed), observe(&world));
                        }
                    }
                    _ => unreachable!(),
                }
                assert_eq!(observe(&world).as_slice(), expected, "{bond} {phase}");
            }
        }
        assert_eq!(fixture.lines().count(), 9);
    }
    #[test]
    fn matching_visit_keeps_the_observed_admission_wait_and_route_randomness() {
        let building = crate::occupancy::Rectangle {
            x: 120.0,
            y: 90.0,
            width: 40.0,
            height: 20.0,
        };
        let mut p = LegacyPopulation::new(2, 1).unwrap();
        p.x.copy_from_slice(&[100.0, 130.0]);
        p.y.fill(100.0);
        p.goal_x.copy_from_slice(&p.x);
        p.goal_y.copy_from_slice(&p.y);
        p.home_x[1] = 130.0;
        p.home_y[1] = 100.0;
        p.adjust_household_bond(0, 15);
        let mut world = MobilityWorld::from_initial_mobility(
            Mobility::new(p, RoadNetwork::default(), &[(building, 1)]).unwrap(),
        );
        world.set_observer([100.0, 100.0]).unwrap();
        world.schedule_social_visit(0, PARK).unwrap();
        for _ in 0..6 {
            world.step_with_needs(0.5, 8.0).unwrap();
            if world.mobility.occupancy().has_waiting(0) {
                break;
            }
        }
        assert!(world.mobility.occupancy().has_waiting(0));
        let before = world.mobility.population().rng_state();
        let checkpoint = world.admission_checkpoint();
        assert_eq!(
            world.schedule_social_visit(0, PARK),
            Ok(ScheduledSocialVisit {
                partner_id: Some(2),
                goal: [130.0, 100.0],
                retained: true,
            })
        );
        assert_eq!(
            world.mobility.population().next_decision()[0],
            world.time() + 420.0
        );
        assert_eq!(world.mobility.population().rng_state(), before);
        assert_eq!(world.admission_checkpoint(), checkpoint);
    }
}
