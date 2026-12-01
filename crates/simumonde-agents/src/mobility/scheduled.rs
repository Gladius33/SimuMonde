//! Clocked navigation stage of the reference world, without services or economy.

use super::{Mobility, MobilityError, MobilityFrame, RoadChange};
use crate::LegacyPopulation;
use crate::movement::MovementError;
use crate::occupancy::Rectangle;
use crate::road::RoadNetwork;
use simumonde_core::lod::Lod;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScheduleError {
    Mobility(MobilityError),
    Time,
    Speed,
    Observer,
    TickOverflow,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct MobilityTick {
    pub tick: u64,
    pub time: f64,
    pub elapsed: f64,
    pub near: usize,
    pub medium: usize,
    pub distant: usize,
    pub simulated: usize,
    pub travelling: usize,
}

/// Owns the population, grid, admission queues and logical clock.
/// No services, autonomous decisions or needs are executed by this stage.
pub struct MobilityWorld {
    mobility: Mobility,
    moving: Vec<bool>,
    time: f64,
    tick: u64,
    paused: bool,
    observer: [f64; 2],
}

impl MobilityWorld {
    pub fn new(
        count: usize,
        seed: u32,
        road: RoadNetwork,
        places: &[(Rectangle, u32)],
    ) -> Result<Self, ScheduleError> {
        let p = LegacyPopulation::new(count, seed)
            .map_err(|_| ScheduleError::Mobility(MobilityError::Movement(MovementError::Agent)))?;
        let mobility = Mobility::new(p, road, places).map_err(ScheduleError::Mobility)?;
        Ok(Self::from_initial_mobility(mobility))
    }

    fn from_initial_mobility(mobility: Mobility) -> Self {
        let moving = vec![false; mobility.population.count()];
        Self {
            mobility,
            moving,
            time: 28_800.0,
            tick: 0,
            paused: false,
            observer: [1100.0, 740.0],
        }
    }

    pub fn mobility(&self) -> &Mobility {
        &self.mobility
    }

    pub fn moving(&self) -> &[bool] {
        &self.moving
    }

    pub fn time(&self) -> f64 {
        self.time
    }

    pub fn tick(&self) -> u64 {
        self.tick
    }

    pub fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
    }

    pub fn set_observer(&mut self, observer: [f64; 2]) -> Result<(), ScheduleError> {
        if !observer.into_iter().all(f64::is_finite) {
            return Err(ScheduleError::Observer);
        }
        self.observer = [
            observer[0].clamp(0.0, 2400.0),
            observer[1].clamp(0.0, 1600.0),
        ];
        Ok(())
    }

    pub fn set_goal(&mut self, slot: usize, goal: [f32; 2]) -> Result<(), ScheduleError> {
        self.mobility
            .set_goal(slot, goal)
            .map_err(ScheduleError::Mobility)
    }

    pub fn set_road_closed(
        &mut self,
        a: u8,
        b: u8,
        closed: bool,
    ) -> Result<RoadChange, ScheduleError> {
        self.mobility
            .set_road_closed(a, b, closed)
            .map_err(ScheduleError::Mobility)
    }

    /// Rebuild the reference indexes in ascending slot order at every tick,
    /// prune admission requests, then advance only agents due at their LOD.
    /// Elapsed time is measured since each agent's own last update.
    pub fn step(&mut self, real_seconds: f64, speed: f64) -> Result<MobilityTick, ScheduleError> {
        self.step_inner(real_seconds, speed, |p, slot, time, _| {
            p.last_update[slot] = time;
        })
    }

    /// Compose movement with the selected abstract needs, using the final
    /// arrival status. Autonomous decisions and service effects remain separate.
    #[cfg(all(feature = "behavior", any(feature = "physiology", feature = "social")))]
    pub fn step_with_needs(
        &mut self,
        real_seconds: f64,
        speed: f64,
    ) -> Result<MobilityTick, ScheduleError> {
        self.step_inner(real_seconds, speed, |p, slot, time, outcome| {
            let context = crate::needs::ActivityContext {
                resting_at_destination: outcome.at_destination
                    && p.activity[slot] == crate::decision::Activity::Rest as u8,
                socialising_at_destination: outcome.at_destination
                    && p.activity[slot] == crate::decision::Activity::Social as u8,
            };
            p.advance_needs(slot, time, context)
                .expect("validated owned slot and monotonic clock");
        })
    }

    fn step_inner(
        &mut self,
        real_seconds: f64,
        speed: f64,
        mut after: impl FnMut(&mut LegacyPopulation, usize, f64, crate::movement::MovementOutcome),
    ) -> Result<MobilityTick, ScheduleError> {
        if !real_seconds.is_finite() {
            return Err(ScheduleError::Time);
        }
        if !(0.25..=8.0).contains(&speed) {
            return Err(ScheduleError::Speed);
        }
        if self.paused {
            return Ok(MobilityTick {
                tick: self.tick,
                time: self.time,
                ..MobilityTick::default()
            });
        }
        let elapsed = real_seconds.clamp(0.0, 0.5) * speed * 12.0;
        let time = self.time + elapsed;
        if !time.is_finite() {
            return Err(ScheduleError::Time);
        }
        let tick = self
            .tick
            .checked_add(1)
            .ok_or(ScheduleError::TickOverflow)?;

        let m = &mut self.mobility;
        // The owner never exposes mutable positions or routes. All grid and
        // occupancy inputs below are derived from already validated state.
        m.grid
            .rebuild(m.population.x(), m.population.y())
            .expect("owned population and grid");
        m.occupancy
            .rebuild(&m.grid, m.population.x(), m.population.y())
            .expect("owned occupancy and grid");
        m.occupancy
            .prune(time, 3600.0)
            .expect("validated logical time");
        let mut stats = MobilityTick {
            tick,
            time,
            elapsed,
            ..MobilityTick::default()
        };
        for slot in 0..m.population.count() {
            let p = &m.population;
            let dx = f64::from(p.x[slot]) - self.observer[0];
            let dy = f64::from(p.y[slot]) - self.observer[1];
            let lod = Lod::from_distance_squared(dx * dx + dy * dy).expect("bounded geometry");
            match lod {
                Lod::Near => stats.near += 1,
                Lod::Medium => stats.medium += 1,
                Lod::Distant => stats.distant += 1,
            }
            if !lod.is_due(tick, slot as u64) {
                continue;
            }
            let frame = MobilityFrame {
                now: time,
                elapsed: (time - p.last_update[slot]).clamp(0.0, 86_400.0),
                tick,
                lod_stride: lod.period(),
                physical: lod == Lod::Near,
                was_moving: self.moving[slot],
                previous_final_leg: p.route_count[slot] != 255
                    && p.route_cursor[slot] >= p.route_count[slot],
                radius: 0.6,
                cell_limit: 32,
            };
            let step = m
                .advance(slot, frame)
                .expect("validated owned movement frame");
            after(&mut m.population, slot, time, step.outcome);
            self.moving[slot] = step.outcome.moving;
            stats.simulated += 1;
            stats.travelling += usize::from(step.outcome.moving);
        }
        self.time = time;
        self.tick = tick;
        Ok(stats)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn historical_world_mobility_clock() {
        let mut p = LegacyPopulation::new(3, 1).unwrap();
        p.x.copy_from_slice(&[100.0, 500.0, 1000.0]);
        p.y.fill(100.0);
        let mut m = Mobility::new(p, RoadNetwork::default(), &[]).unwrap();
        for (slot, x) in [200.0, 600.0, 1100.0].into_iter().enumerate() {
            m.set_goal(slot, [x, 100.0]).unwrap();
        }
        let mut world = MobilityWorld::from_initial_mobility(m);
        world.set_observer([100.0, 100.0]).unwrap();
        let mut previous = 0;
        let mut cases = 0;
        for row in include_str!("../../../../fixtures/world-mobility-v0.4.126.tsv")
            .lines()
            .skip(1)
        {
            let v: Vec<f64> = row.split('\t').map(|s| s.parse().unwrap()).collect();
            assert_eq!(v.len(), 15);
            let tick = v[0] as u64;
            let mut stats = MobilityTick::default();
            for _ in previous..tick {
                stats = world.step(0.125, 1.0).unwrap();
            }
            previous = tick;
            assert_eq!(stats.tick, tick);
            assert_eq!(stats.time, v[1]);
            assert_eq!(stats.near, v[2] as usize);
            assert_eq!(stats.medium, v[3] as usize);
            assert_eq!(stats.distant, v[4] as usize);
            assert_eq!(stats.simulated, v[5] as usize);
            let p = world.mobility().population();
            for slot in 0..3 {
                assert_eq!(p.x()[slot].to_bits(), v[6 + slot] as u32, "tick {tick}");
                assert_eq!(p.y()[slot], 100.0);
                assert_eq!(p.last_update()[slot], v[9 + slot]);
                assert_eq!(world.moving()[slot], v[12 + slot] != 0.0);
            }
            assert_eq!(world.mobility().grid().density().total, 3);
            cases += 1;
        }
        assert_eq!(cases, 10);
        assert_eq!(world.tick(), 55);
    }

    #[test]
    fn paused_and_invalid_frames_preserve_clock_and_state() {
        let mut world = MobilityWorld::new(1, 1, RoadNetwork::default(), &[]).unwrap();
        let position = world.mobility().population().x()[0];
        let before = world.mobility().metrics();
        assert_eq!(world.step(f64::NAN, 1.0), Err(ScheduleError::Time));
        assert_eq!(world.step(0.1, 9.0), Err(ScheduleError::Speed));
        assert_eq!(
            world.set_observer([f64::NAN, 0.0]),
            Err(ScheduleError::Observer)
        );
        world.set_paused(true);
        assert_eq!(world.step(0.5, 1.0).unwrap().tick, 0);
        assert_eq!(world.time(), 28_800.0);
        assert_eq!(world.mobility().population().x()[0], position);
        assert_eq!(world.mobility().metrics(), before);
        world.set_paused(false);
        world.set_observer([1000.0, 1000.0]).unwrap();
        assert_eq!(world.step(0.0, 1.0).unwrap().tick, 1);
        assert_eq!(world.time(), 28_800.0);
    }

    #[cfg(feature = "legacy-full")]
    #[test]
    fn historical_world_mobility_and_needs_share_elapsed_time() {
        let mut p = LegacyPopulation::new(3, 1).unwrap();
        p.x.copy_from_slice(&[100.0, 500.0, 1000.0]);
        p.y.fill(100.0);
        p.health.fill(100);
        p.hunger.fill(20);
        p.energy.fill(60);
        p.social.fill(55);
        p.activity.copy_from_slice(&[3, 6, 3]);
        let mut m = Mobility::new(p, RoadNetwork::default(), &[]).unwrap();
        for (slot, x) in [200.0, 600.0, 1100.0].into_iter().enumerate() {
            m.set_goal(slot, [x, 100.0]).unwrap();
        }
        let mut world = MobilityWorld::from_initial_mobility(m);
        world.set_observer([100.0, 100.0]).unwrap();
        let mut previous = 0;
        let mut cases = 0;
        for row in include_str!("../../../../fixtures/world-mobility-needs-v0.4.126.tsv")
            .lines()
            .skip(1)
        {
            let v: Vec<u64> = row.split('\t').map(|s| s.parse().unwrap()).collect();
            assert_eq!(v.len(), 19);
            let tick = v[0];
            for _ in previous..tick {
                world.step_with_needs(0.5, 1.0).unwrap();
            }
            previous = tick;
            let p = world.mobility().population();
            for slot in 0..3 {
                assert_eq!(u64::from(p.hunger[slot]), v[1 + slot], "tick {tick}");
                assert_eq!(u64::from(p.energy[slot]), v[4 + slot], "tick {tick}");
                assert_eq!(u64::from(p.social[slot]), v[7 + slot], "tick {tick}");
                assert_eq!(
                    u64::from(p.hunger_acc[slot].to_bits()),
                    v[10 + slot],
                    "tick {tick}"
                );
                assert_eq!(
                    u64::from(p.energy_acc[slot].to_bits()),
                    v[13 + slot],
                    "tick {tick}"
                );
                assert_eq!(
                    u64::from(p.social_acc[slot].to_bits()),
                    v[16 + slot],
                    "tick {tick}"
                );
            }
            cases += 1;
        }
        assert_eq!(cases, 10);
        assert_eq!(world.tick(), 55);
    }
}
