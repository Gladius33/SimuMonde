//! An ordinary Social decision and actual trip without other needs/markets.

use super::{Mobility, MobilityError, MobilityTick, MobilityWorld, ScheduleError};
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
    Schedule(ScheduleError),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScheduledHomeChangeError {
    UnknownResident,
    InvalidHome,
}

impl MobilityWorld {
    /// Set a future ordinary home destination by stable ID, returning its
    /// previous location. The current route, position, decision deadline,
    /// household bond, random stream and clock remain untouched.
    pub fn change_scheduled_home(
        &mut self,
        resident_id: u32,
        home: [f32; 2],
    ) -> Result<[f32; 2], ScheduledHomeChangeError> {
        if !(0.0..=2400.0).contains(&home[0]) || !(0.0..=1600.0).contains(&home[1]) {
            return Err(ScheduledHomeChangeError::InvalidHome);
        }
        let p = &mut self.mobility.population;
        let slot = p
            .agent_ids()
            .binary_search(&resident_id)
            .map_err(|_| ScheduledHomeChangeError::UnknownResident)?;
        let previous = [p.home_x[slot], p.home_y[slot]];
        [p.home_x[slot], p.home_y[slot]] = home;
        Ok(previous)
    }

    /// Apply a signed change to the live household bond by stable resident ID.
    /// Both residents observe the same clamped bond; returns (before, after).
    /// Unknown IDs and unpaired residents return `None` without changes.
    /// This does not consume randomness, edit an existing route, or schedule a
    /// new decision. The next ordinary decision reads the updated bond, and
    /// the normal household visit checkpoint retains it.
    pub fn adjust_scheduled_household_bond(
        &mut self,
        resident_id: u32,
        delta: i32,
    ) -> Option<(u8, u8)> {
        let p = &mut self.mobility.population;
        // The owner assigns stable IDs in slot order and rejects checkpoints
        // with mismatching ID ordering.
        let slot = p.agent_ids().binary_search(&resident_id).ok()?;
        let before = p.household_bond(slot)?;
        let _ = p.adjust_household_bond(slot, delta);
        let after = p
            .household_bond(slot)
            .expect("matched household still exists");
        Some((before, after))
    }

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
        if !park.valid() {
            return Err(ScheduledSocialVisitError::Park);
        }
        let m = &mut self.mobility;
        if slot >= m.population.count() {
            return Err(ScheduledSocialVisitError::Slot);
        }
        commit_ordinary(m, slot, self.time, park, false)
    }

    /// Run one scheduled movement/needs tick with the historical ordinary
    /// home-or-social decision enabled for this off-duty resident only.
    /// The caller reserves this resident from work and service policies.
    /// Other residents move and update meters without choosing new activities.
    pub fn step_with_ordinary_social_routine(
        &mut self,
        slot: usize,
        park: Place,
        real_seconds: f64,
        speed: f64,
    ) -> Result<MobilityTick, ScheduledSocialVisitError> {
        self.step_with_ordinary_social_routines(&[slot], park, real_seconds, speed)
    }

    /// Enable ordinary home/social decisions for multiple caller-designated
    /// off-duty residents in the same movement/needs tick. Slots must be
    /// unique and ascending (an empty slice advances without decisions).
    /// Each decision sees contacts and bond changes already published by
    /// earlier scheduled slots, rather than a start-of-tick bond snapshot.
    pub fn step_with_ordinary_social_routines(
        &mut self,
        slots: &[usize],
        park: Place,
        real_seconds: f64,
        speed: f64,
    ) -> Result<MobilityTick, ScheduledSocialVisitError> {
        if !park.valid() {
            return Err(ScheduledSocialVisitError::Park);
        }
        let p = &self.mobility.population;
        if slots.len() > p.count()
            || slots.last().is_some_and(|&last| last >= p.count())
            || slots.windows(2).any(|pair| pair[0] >= pair[1])
        {
            return Err(ScheduledSocialVisitError::Slot);
        }
        // Check homes before advancing any clock, including the partner's
        // home because their bond can change during this tick.
        for &slot in slots {
            for resident in [Some(slot), p.household_partner(slot)]
                .into_iter()
                .flatten()
            {
                if !(0.0..=2400.0).contains(&p.home_x[resident])
                    || !(0.0..=1600.0).contains(&p.home_y[resident])
                {
                    return Err(ScheduledSocialVisitError::Mobility(MobilityError::Road(
                        crate::road::RoadError::Geometry,
                    )));
                }
            }
        }
        let mut selected = slots.iter().copied().peekable();
        self.step_inner(
            real_seconds,
            speed,
            |m, agent, now| {
                let p = &m.population;
                // step_inner visits only LOD-due rows, so consume any
                // selected slots skipped by the owner's LOD schedule.
                while selected.peek().is_some_and(|&slot| slot < agent) {
                    selected.next();
                }
                if selected.peek() == Some(&agent)
                    && p.route_count[agent] != 255
                    && now >= p.next_decision[agent]
                {
                    commit_ordinary(m, agent, now, park, true)
                        .expect("world positions, homes, park, and tick time were validated");
                }
            },
            super::advance_scheduled_needs,
        )
        .map_err(ScheduledSocialVisitError::Schedule)
    }
}

fn commit_ordinary(
    m: &mut Mobility,
    slot: usize,
    now: f64,
    park: Place,
    choose_activity: bool,
) -> Result<ScheduledSocialVisit, ScheduledSocialVisitError> {
    use ScheduledSocialVisitError::{Clock, Mobility};
    let p = &m.population;
    let mut rng = p.rng;
    let hour = (now / 3600.0) % 24.0;
    let activity = if !choose_activity
        || ((6.0..22.0).contains(&hour)
            && crate::decision::ordinary_social_choice(hour, p.social[slot], || rng.next_f64()))
    {
        Activity::Social
    } else {
        Activity::Rest
    };
    let partner = (activity == Activity::Social)
        .then(|| p.social_visit_partner(slot))
        .flatten();
    let partner_id = partner.map(|idx| p.agent_ids()[idx]);
    let home = if activity == Activity::Rest {
        Some([p.home_x[slot], p.home_y[slot]])
    } else {
        partner.map(|idx| [p.home_x[idx], p.home_y[idx]])
    };
    let old_goal = [p.goal_x[slot], p.goal_y[slot]];
    let from = [f64::from(p.x[slot]), f64::from(p.y[slot])];
    let dx = from[0] - f64::from(old_goal[0]);
    let dy = from[1] - f64::from(old_goal[1]);
    let continuity = DestinationContinuity {
        current_activity: p.activity[slot],
        selected_activity: activity,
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
        let deadline = now + f64::from(delay);
        if !deadline.is_finite() {
            return Err(Clock);
        }
        m.population.next_decision[slot] = deadline;
        m.population.rng = rng;
        return Ok(ScheduledSocialVisit {
            partner_id,
            goal: old_goal,
            retained: true,
        });
    }
    let goal = home.unwrap_or_else(|| park.sample_goal(|| rng.next_f64()));
    let route = m
        .road
        .plan(from, goal.map(f64::from))
        .map_err(|error| Mobility(MobilityError::Road(error)))?;
    let delay = replan_delay(route.distance, rng.next_f64()).ok_or(Clock)?;
    let deadline = now + delay;
    if !deadline.is_finite() {
        return Err(Clock);
    }
    m.install_planned_goal(slot, goal, route);
    let p = &mut m.population;
    p.activity[slot] = activity as u8;
    p.next_decision[slot] = deadline;
    p.rng = rng;
    Ok(ScheduledSocialVisit {
        partner_id,
        goal,
        retained: false,
    })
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
            use std::sync::atomic::{AtomicU64, Ordering};
            static NEXT: AtomicU64 = AtomicU64::new(0);
            for _ in 0..128 {
                let serial = NEXT.fetch_add(1, Ordering::Relaxed);
                let path = std::env::temp_dir().join(format!(
                    "simumonde-social-only-{}-{time}-{serial}",
                    std::process::id()
                ));
                match std::fs::create_dir(&path) {
                    Ok(()) => return Self(path),
                    Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                    Err(error) => panic!("cannot reserve social test directory: {error}"),
                }
            }
            panic!("exhausted social test directory attempts")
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
    fn archived_ordinary_routine_misses_absent_partner_and_goes_home_after_contact() {
        // Node World.step(0.5), 2 residents, speed 8, neutral higher
        // priorities, xorshift state 1, tick 0, observer [100, 100].
        let fixture = include_str!("../../../../fixtures/ordinary-social-routine-v0.4.126.tsv");
        let routine_observation = |w: &MobilityWorld| {
            let mut observed = observe(w).to_vec();
            observed.push(f64::from(w.mobility.population().x()[1]));
            observed
        };
        for (scenario, now, activity, social, x, deadline) in [
            ("day", 72_000.0, Activity::Rest, 35, 100.0, 72_000.0),
            ("night", 79_128.0, Activity::Social, 86, 130.0, 80_000.0),
        ] {
            let mut p = LegacyPopulation::new(2, 1).unwrap();
            p.x.copy_from_slice(&[x, 140.0]);
            p.y.fill(100.0);
            p.home_x.copy_from_slice(&[100.0, 130.0]);
            p.home_y.fill(100.0);
            p.goal_x.copy_from_slice(&[x, 200.0]);
            p.goal_y.fill(100.0);
            p.activity.copy_from_slice(&[activity as u8, 0]);
            p.route_count.fill(0);
            p.route_cursor.fill(0);
            p.social.copy_from_slice(&[social, 70]);
            p.social_acc[0] = if scenario == "night" { 0.8 } else { 0.0 };
            p.rng = simumonde_core::rng::LegacyRng::new(1);
            p.adjust_household_bond(0, 15);
            p.last_update.fill(now);
            p.next_decision.copy_from_slice(&[deadline, now + 2500.0]);
            #[cfg(feature = "physiology")]
            p.energy.fill(80);

            let mut world = MobilityWorld::from_initial_mobility(
                Mobility::new(p, RoadNetwork::default(), &[]).unwrap(),
            );
            world.time = now;
            world.set_observer([100.0; 2]).unwrap();
            let temp = TempDir::new();
            let path = temp.0.join("routine.bin");
            let mut resumed = MobilityWorld::new(2, 363, RoadNetwork::default(), &[]).unwrap();
            // The visit file deliberately excludes other gameplay meters.
            // If compiled, neutralize the unrelated Rest-energy branch.
            #[cfg(feature = "physiology")]
            resumed.mobility.population.energy.fill(80);
            for (step, (_, row)) in fixture
                .lines()
                .skip(1)
                .filter_map(|line| line.split_once('\t'))
                .filter(|(label, _)| *label == scenario)
                .enumerate()
            {
                if step != 0 {
                    let actual = world
                        .step_with_ordinary_social_routine(0, PARK, 0.5, 8.0)
                        .unwrap();
                    if step == 1 {
                        world.save_household_visit_file(&path).unwrap();
                        resumed.recover_household_visit_file(&path).unwrap();
                    } else {
                        assert_eq!(
                            resumed
                                .step_with_ordinary_social_routine(0, PARK, 0.5, 8.0)
                                .unwrap(),
                            actual
                        );
                    }
                    assert_eq!(routine_observation(&resumed), routine_observation(&world));
                }
                let expected: Vec<f64> = row.split('\t').map(|col| col.parse().unwrap()).collect();
                assert_eq!(
                    routine_observation(&world),
                    expected,
                    "{scenario} step {step}"
                );
            }
        }
        assert_eq!(fixture.lines().count(), 15);
    }

    #[test]
    fn archived_earlier_contact_changes_later_residents_decision_in_the_same_tick() {
        let fixture = include_str!("../../../../fixtures/ordered-social-contact-v0.4.126.tsv");
        let observe_pair = |w: &MobilityWorld| {
            let p = w.mobility.population();
            let mut row = vec![
                w.tick() as f64,
                w.time(),
                f64::from(p.household_bond(0).unwrap()),
                f64::from(p.rng_state()),
            ];
            for slot in 0..2 {
                row.extend([
                    f64::from(p.x[slot]),
                    f64::from(p.goal_x[slot]),
                    f64::from(p.activity[slot]),
                    f64::from(p.social[slot]),
                    f64::from(p.social_acc[slot].to_bits()),
                    p.next_decision[slot],
                ]);
            }
            row
        };
        for (scenario, x1) in [("meeting", 142.0), ("absent", 154.0)] {
            let mut p = LegacyPopulation::new(2, 1).unwrap();
            p.x.copy_from_slice(&[130.0, x1]);
            p.y.fill(100.0);
            p.goal_x.copy_from_slice(&[130.0, x1]);
            p.goal_y.fill(100.0);
            p.home_x.copy_from_slice(&[100.0, 130.0]);
            p.home_y.fill(100.0);
            p.activity
                .copy_from_slice(&[Activity::Social as u8, Activity::Rest as u8]);
            p.route_count.fill(0);
            p.route_cursor.fill(0);
            p.social.copy_from_slice(&[50, 35]);
            p.social_acc[0] = 0.8;
            p.rng = simumonde_core::rng::LegacyRng::new(1);
            p.adjust_household_bond(0, 14);
            p.last_update.fill(72_000.0);
            p.next_decision.copy_from_slice(&[72_144.0, 72_048.0]);
            #[cfg(feature = "physiology")]
            p.energy.fill(80);

            let mut world = MobilityWorld::from_initial_mobility(
                Mobility::new(p, RoadNetwork::default(), &[]).unwrap(),
            );
            world.time = 72_000.0;
            world.set_observer([100.0; 2]).unwrap();
            let temp = TempDir::new();
            let path = temp.0.join("pair.bin");
            let replay_path = temp.0.join("replay.bin");
            world.save_household_visit_file(&path).unwrap();
            let checkpoint = std::fs::read(&path).unwrap();
            for invalid in [[1, 0], [0, 0], [0, 2]] {
                assert_eq!(
                    world.step_with_ordinary_social_routines(&invalid, PARK, 0.5, 8.0),
                    Err(ScheduledSocialVisitError::Slot)
                );
                world.save_household_visit_file(&replay_path).unwrap();
                assert_eq!(std::fs::read(&replay_path).unwrap(), checkpoint);
            }
            let mut resumed = MobilityWorld::new(2, 366, RoadNetwork::default(), &[]).unwrap();
            #[cfg(feature = "physiology")]
            resumed.mobility.population.energy.fill(80);
            resumed.recover_household_visit_file(&path).unwrap();
            assert_eq!(resumed.mobility.population().agent_ids(), &[1, 2]);

            for (step, (_, row)) in fixture
                .lines()
                .skip(1)
                .filter_map(|line| line.split_once('\t'))
                .filter(|(label, _)| *label == scenario)
                .enumerate()
            {
                if step != 0 {
                    assert_eq!(
                        world
                            .step_with_ordinary_social_routines(&[0, 1], PARK, 0.5, 8.0)
                            .unwrap(),
                        resumed
                            .step_with_ordinary_social_routines(&[0, 1], PARK, 0.5, 8.0)
                            .unwrap()
                    );
                }
                let expected: Vec<f64> = row.split('\t').map(|col| col.parse().unwrap()).collect();
                assert_eq!(observe_pair(&world), expected, "{scenario} {step}");
                world.save_household_visit_file(&path).unwrap();
                resumed.save_household_visit_file(&replay_path).unwrap();
                assert_eq!(
                    std::fs::read(&path).unwrap(),
                    std::fs::read(&replay_path).unwrap()
                );
            }
        }
        assert_eq!(fixture.lines().count(), 15);
    }

    #[test]
    fn live_household_bond_edits_persist_and_change_the_next_ordinary_destination() {
        let mut p = LegacyPopulation::new(3, 1).unwrap();
        p.x.copy_from_slice(&[100.0, 130.0, 2200.0]);
        p.y.copy_from_slice(&[100.0, 100.0, 1500.0]);
        p.goal_x.copy_from_slice(&p.x);
        p.goal_y.copy_from_slice(&p.y);
        p.home_x.copy_from_slice(&p.x);
        p.home_y.copy_from_slice(&p.y);
        p.route_count.fill(0);
        p.route_cursor.fill(0);
        p.activity.fill(0);
        p.social.copy_from_slice(&[35, 70, 70]);
        p.last_update.fill(68_400.0);
        p.next_decision
            .copy_from_slice(&[68_400.0, 78_000.0, 78_000.0]);
        p.rng = simumonde_core::rng::LegacyRng::new(1);
        #[cfg(feature = "physiology")]
        p.energy.fill(80);

        let mut live = MobilityWorld::from_initial_mobility(
            Mobility::new(p, RoadNetwork::default(), &[]).unwrap(),
        );
        live.time = 68_400.0;
        live.set_observer([100.0; 2]).unwrap();
        let mut actual = Vec::new();
        let mut capture = |label: &str, changed: &str, world: &MobilityWorld| {
            let p = world.mobility.population();
            let trace = observe(world);
            let row = [
                trace[0].to_string(),
                trace[1].to_string(),
                trace[11].to_string(),
                p.household_bond(1).unwrap().to_string(),
                p.household_bond(2)
                    .map_or_else(|| "-".into(), |v| v.to_string()),
                trace[2].to_string(),
                trace[3].to_string(),
                trace[4].to_string(),
                trace[5].to_string(),
                trace[6].to_string(),
                trace[8].to_string(),
                trace[9].to_string(),
                trace[10].to_string(),
                trace[12].to_string(),
            ];
            actual.push(format!("{label}\t{changed}\t{}", row.join("\t")));
        };

        for (label, id, amount, expected) in [
            ("lower", 1, -40, Some((60, 20))),
            ("lower-clamped", 1, i32::MIN, Some((20, 0))),
            ("upper", 2, i32::MAX, Some((0, 100))),
            ("below-threshold", 1, -26, Some((100, 74))),
            ("unpaired", 3, 100, None),
            ("bad-slot", 4, 100, None),
        ] {
            assert_eq!(live.adjust_scheduled_household_bond(id, amount), expected);
            capture(
                label,
                if expected.is_some() { "true" } else { "false" },
                &live,
            );
        }

        let temp = TempDir::new();
        let checkpoint = temp.0.join("bond.bin");
        let replay_checkpoint = temp.0.join("replay.bin");
        live.save_household_visit_file(&checkpoint).unwrap();
        let original = std::fs::read(&checkpoint).unwrap();
        assert_eq!(live.adjust_scheduled_household_bond(0, 7), None);
        live.save_household_visit_file(&replay_checkpoint).unwrap();
        assert_eq!(std::fs::read(&replay_checkpoint).unwrap(), original);
        let reopen = |path: &std::path::Path| {
            let mut receiver = MobilityWorld::new(3, 99, RoadNetwork::default(), &[]).unwrap();
            #[cfg(feature = "physiology")]
            receiver.mobility.population.energy.fill(80);
            receiver.recover_household_visit_file(path).unwrap();
            receiver
        };
        let mut weak = reopen(&checkpoint);
        assert_eq!(weak.mobility.population().agent_ids(), &[1, 2, 3]);
        assert_eq!(live.adjust_scheduled_household_bond(2, 1), Some((74, 75)));
        capture("stronger", "true", &live);
        live.save_household_visit_file(&checkpoint).unwrap();
        let mut strong = reopen(&checkpoint);

        for index in 1..=2 {
            weak.step_with_ordinary_social_routine(0, PARK, 0.5, 8.0)
                .unwrap();
            assert_eq!(
                live.step_with_ordinary_social_routine(0, PARK, 0.5, 8.0)
                    .unwrap(),
                strong
                    .step_with_ordinary_social_routine(0, PARK, 0.5, 8.0)
                    .unwrap()
            );
            capture(&format!("weak-{index}"), "-", &weak);
            capture(&format!("strong-{index}"), "-", &strong);
            live.save_household_visit_file(&checkpoint).unwrap();
            strong
                .save_household_visit_file(&replay_checkpoint)
                .unwrap();
            assert_eq!(
                std::fs::read(&checkpoint).unwrap(),
                std::fs::read(&replay_checkpoint).unwrap()
            );
        }
        let expected = include_str!("../../../../fixtures/household-live-bond-v0.4.126.tsv");
        assert_eq!(actual, expected.lines().skip(1).collect::<Vec<_>>());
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
