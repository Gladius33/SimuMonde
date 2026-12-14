//! Post-movement clinic service integration for the historical world.
#[path = "clinic_file.rs"]
mod file;
use super::{DecisionFrame, MobilityTick, MobilityWorld, ScheduleError};
use crate::clinic_queue::{ClinicCandidate, ClinicQueue, ClinicReport, ServiceWaitSnapshot};
use crate::decision::Activity;
use crate::decision_transaction::Place;
pub use file::{ClinicPlannedOutcome, ClinicServiceFileError};

const MAX_SERVICE_TIME_FOR_STEP: f64 = 9_007_199_254_740_991.0 / 4.0 - 48.0;

/// Typed state of the optional historical game service. The enclosing
/// navigation and decision owner must be restored independently. This is
/// neither a disk format nor a complete historical World checkpoint.
#[derive(Clone)]
pub struct ClinicServiceCut {
    place: Place,
    tick: u64,
    roster: Vec<u32>,
    wait: ServiceWaitSnapshot,
    medicine: usize,
    treated: u64,
    open: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClinicServiceCutError {
    Boundary,
    Wait,
}

pub struct ClinicWorld {
    world: MobilityWorld,
    place: Place,
    queue: ClinicQueue,
    medicine: usize,
    treated: u64,
    open: bool,
}

impl ClinicWorld {
    pub fn new(world: MobilityWorld, place: Place, medicine: usize) -> Result<Self, ScheduleError> {
        if !place.valid() {
            return Err(ScheduleError::DecisionInput);
        }
        Ok(Self {
            world,
            place,
            queue: ClinicQueue::default(),
            medicine,
            treated: 0,
            open: true,
        })
    }

    /// Keep stock, total service and original wait ages at one boundary.
    pub fn service_cut(&self) -> Result<ClinicServiceCut, ClinicServiceCutError> {
        let p = self.world.mobility().population();
        let wait = self
            .queue
            .snapshot(self.world.time(), p.count())
            .map_err(|_| ClinicServiceCutError::Wait)?;
        Ok(ClinicServiceCut {
            place: self.place,
            tick: self.world.tick(),
            roster: p.agent_ids().to_vec(),
            wait,
            medicine: self.medicine,
            treated: self.treated,
            open: self.open,
        })
    }

    /// Reattach only to the same configured venue, instant and ordered stable
    /// IDs. The caller must supply the independently restored population,
    /// decisions and navigation; matching coordinates do not prove their bytes.
    /// No state is installed if the cut and receiving boundary disagree.
    pub fn restore_service_cut(
        &mut self,
        cut: &ClinicServiceCut,
    ) -> Result<(), ClinicServiceCutError> {
        let p = self.world.mobility().population();
        if !same_place(self.place, cut.place)
            || self.world.time().to_bits() != cut.wait.observed_at.to_bits()
            || self.world.tick() != cut.tick
            || p.agent_ids() != cut.roster
            || p.count() != cut.wait.capacity
        {
            return Err(ClinicServiceCutError::Boundary);
        }
        let mut queue = ClinicQueue::default();
        queue
            .restore(&cut.wait)
            .map_err(|_| ClinicServiceCutError::Wait)?;
        self.queue = queue;
        self.medicine = cut.medicine;
        self.treated = cut.treated;
        self.open = cut.open;
        Ok(())
    }

    pub fn world(&self) -> &MobilityWorld {
        &self.world
    }

    /// Hand off the exact running mobility owner without simulating a tick.
    /// Capture `service_cut` first if its separate service state is needed.
    pub fn into_mobility(self) -> MobilityWorld {
        self.world
    }

    pub fn medicine(&self) -> usize {
        self.medicine
    }

    pub fn treated(&self) -> u64 {
        self.treated
    }

    pub fn set_open(&mut self, open: bool) {
        self.open = open;
    }

    pub fn set_medicine(&mut self, medicine: usize) {
        self.medicine = medicine;
    }

    pub fn set_paused(&mut self, paused: bool) {
        self.world.set_paused(paused);
    }

    pub fn set_observer(&mut self, observer: [f64; 2]) -> Result<(), ScheduleError> {
        self.world.set_observer(observer)
    }

    /// Decisions, movement, needs, then service over every slot, regardless of LOD.
    /// The caller still resolves market and employment inputs.
    pub fn step(
        &mut self,
        real_seconds: f64,
        speed: f64,
        frames: &[DecisionFrame],
        cancelled_food: &mut Vec<usize>,
    ) -> Result<(MobilityTick, ClinicReport), ScheduleError> {
        // Closure and geometry must agree with the decisions used this tick.
        if frames.iter().any(|frame| match frame.places.clinic {
            Some(p) => !self.open || !same_place(p, self.place),
            None => self.open,
        }) {
            return Err(ScheduleError::DecisionInput);
        }
        let previous = self.world.time();
        let old_tick = self.world.tick();
        if previous > MAX_SERVICE_TIME_FOR_STEP {
            return Err(ScheduleError::Time);
        }
        let stats = self
            .world
            .step_with_decisions(real_seconds, speed, frames, cancelled_food)?;
        if stats.tick == old_tick {
            return Ok((stats, ClinicReport::default()));
        }
        let p = &mut self.world.mobility.population;
        let mut candidates = Vec::new();
        if self.open {
            for i in 0..p.count() {
                let x = f64::from(p.x[i]);
                let y = f64::from(p.y[i]);
                let dx = x - f64::from(p.goal_x[i]);
                let dy = y - f64::from(p.goal_y[i]);
                if p.activity[i] == Activity::Care as u8
                    && p.health[i] < 75
                    && p.route_count[i] != 255
                    && p.route_cursor[i] >= p.route_count[i]
                    && dx * dx + dy * dy <= 324.0
                    && (self.place.x..=self.place.x + self.place.width).contains(&x)
                    && (self.place.y..=self.place.y + self.place.height).contains(&y)
                {
                    candidates.push(ClinicCandidate {
                        slot: i,
                        health: p.health[i],
                    });
                }
            }
        }
        let available =
            (9_007_199_254_740_991_u64 - self.treated).min(self.medicine as u64) as usize;
        let report = self
            .queue
            .serve(
                stats.time,
                previous,
                stats.tick,
                p.count(),
                available,
                &candidates,
            )
            .expect("owned monotonic clock and unique eligible slots");
        for &i in &report.treated {
            p.health[i] = (p.health[i] + 20).min(100);
            p.next_decision[i] = stats.time;
        }
        self.medicine -= report.treated.len();
        self.treated += report.treated.len() as u64;
        Ok((stats, report))
    }
}

fn same_place(a: Place, b: Place) -> bool {
    [a.x, a.y, a.width, a.height] == [b.x, b.y, b.width, b.height]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::LegacyPopulation;
    use crate::decision_transaction::DecisionPlaces;
    use crate::mobility::Mobility;
    use crate::road::RoadNetwork;

    pub(super) fn single_arrival() -> (ClinicWorld, DecisionFrame, Place) {
        let place = Place {
            x: 100.0,
            y: 100.0,
            width: 40.0,
            height: 40.0,
        };
        let mut p = LegacyPopulation::new(1, 1).unwrap();
        p.x[0] = 120.0;
        p.y[0] = 120.0;
        p.goal_x[0] = 120.0;
        p.goal_y[0] = 120.0;
        p.activity[0] = Activity::Care as u8;
        p.health[0] = 40;
        p.next_decision[0] = 1e9;
        let m = Mobility::new(p, RoadNetwork::default(), &[]).unwrap();
        let world = MobilityWorld::from_initial_mobility(m);
        let clinic = ClinicWorld::new(world, place, 2).unwrap();
        let frame = DecisionFrame {
            places: DecisionPlaces {
                workplace: None,
                clinic: Some(place),
                food: None,
                park: place,
                has_admission_request: false,
                alternative_market_exists: false,
                selected_market_changed: false,
            },
            current_market: place,
            market_open: false,
            market_has_stock: false,
            market_accessible: false,
            food_waiting: false,
        };
        (clinic, frame, place)
    }

    fn service_test_dir() -> std::path::PathBuf {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "simumonde-clinic-file-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&path).unwrap();
        path
    }

    #[test]
    fn game_service_disk_reopen_replays_two_native_passes_without_a_live_handoff() {
        let dir = service_test_dir();
        let checkpoint = dir.join("service.native");
        let resulting = dir.join("reference.native");
        let reopened_result = dir.join("resumed.native");
        let (mut original, input, _) = single_arrival();
        let mut cancelled = Vec::new();
        assert_eq!(
            original
                .step(0.1, 1.0, &[input], &mut cancelled)
                .unwrap()
                .1
                .treated,
            [0]
        );
        original.create_service_continuation(&checkpoint).unwrap();
        let saved_bytes = std::fs::read(&checkpoint).unwrap();
        assert!(original.create_service_continuation(&checkpoint).is_err());
        assert_eq!(std::fs::read(&checkpoint).unwrap(), saved_bytes);
        let expected = original.step(0.1, 1.0, &[input], &mut cancelled).unwrap();
        original.create_service_continuation(&resulting).unwrap();
        drop(original);

        let (mut reopened, _, _) = single_arrival();
        assert_eq!(reopened.world().tick(), 0);
        reopened.set_medicine(0);
        reopened.recover_service_continuation(&checkpoint).unwrap();
        assert_eq!(reopened.world().tick(), 1);
        assert_eq!(reopened.world().mobility().population().health(), &[60]);
        assert_eq!(reopened.medicine(), 1);
        assert_eq!(
            reopened.step(0.1, 1.0, &[input], &mut cancelled).unwrap(),
            expected
        );
        reopened
            .create_service_continuation(&reopened_result)
            .unwrap();
        assert_eq!(std::fs::read(&checkpoint).unwrap(), saved_bytes);
        assert_eq!(
            std::fs::read(&resulting).unwrap(),
            std::fs::read(&reopened_result).unwrap()
        );
        assert!(cancelled.is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn game_service_disk_restores_wait_age_and_rejects_late_malformed_section_atomically() {
        use simumonde_core::command_checkpoint::{self, CommandSession};
        let dir = service_test_dir();
        let checkpoint = dir.join("queued.native");
        let bad = dir.join("invalid.native");
        let before = dir.join("before.native");
        let after = dir.join("after.native");
        let (mut original, input, _) = single_arrival();
        let mut cancelled = Vec::new();
        original.set_medicine(0);
        let (arrival, _) = original.step(0.1, 1.0, &[input], &mut cancelled).unwrap();
        assert_eq!(original.queue.waiting().get(&0), Some(&arrival.time));
        original.create_service_continuation(&checkpoint).unwrap();
        drop(original);
        let mut state = command_checkpoint::load_published(&checkpoint)
            .unwrap()
            .state;
        let last = state.len() - 8;
        state[last..].copy_from_slice(&(arrival.time + 1.0).to_le_bytes());
        // Valid envelope and checksum, invalid late queue row. The failure
        // must not install a navigation tick, population, queue or counters.
        CommandSession::create_published(&bad, state).unwrap();
        let (mut reopened, _, _) = single_arrival();
        reopened.create_service_continuation(&before).unwrap();
        assert!(matches!(
            reopened.recover_service_continuation(&bad),
            Err(ClinicServiceFileError::Format)
        ));
        reopened.create_service_continuation(&after).unwrap();
        assert_eq!(
            std::fs::read(&before).unwrap(),
            std::fs::read(&after).unwrap()
        );

        reopened.recover_service_continuation(&checkpoint).unwrap();
        assert_eq!(reopened.queue.waiting().get(&0), Some(&arrival.time));
        assert_eq!(reopened.medicine(), 0);
        reopened.set_medicine(1);
        let (tick, served) = reopened.step(0.1, 1.0, &[input], &mut cancelled).unwrap();
        assert_eq!(served.treated, [0]);
        assert_eq!(
            served.wait_seconds.to_bits(),
            (tick.time - arrival.time).to_bits()
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn game_service_handoff_retains_arrival_across_expired_decision() {
        let (mut original, input, place) = single_arrival();
        let (mut second, _, _) = single_arrival();
        let mut cancelled = Vec::new();
        for clinic in [&mut original, &mut second] {
            let (tick, report) = clinic.step(0.1, 1.0, &[input], &mut cancelled).unwrap();
            let p = clinic.world().mobility().population();
            assert_eq!(report.treated, [0]);
            assert_eq!(p.health[0], 60);
            assert_eq!(p.next_decision[0], tick.time);
            assert!(clinic.queue.waiting().is_empty());
        }

        let saved = second.service_cut().unwrap();
        let mut reopened = ClinicWorld::new(second.into_mobility(), place, 0).unwrap();
        reopened.restore_service_cut(&saved).unwrap();
        assert_eq!(reopened.medicine(), 1);
        assert_eq!(reopened.treated(), 1);
        let left = original.step(0.1, 1.0, &[input], &mut cancelled).unwrap();
        let right = reopened.step(0.1, 1.0, &[input], &mut cancelled).unwrap();
        assert_eq!(left, right);
        let a = original.world().mobility().population();
        let b = reopened.world().mobility().population();
        assert_eq!(left.1.treated, [0]);
        assert_eq!(a.health, [80]);
        assert_eq!(a.health, b.health);
        assert_eq!(a.activity, [Activity::Care as u8]);
        assert_eq!(a.activity, b.activity);
        assert_eq!(a.goal_x, [120.0]);
        assert_eq!(a.goal_x, b.goal_x);
        assert_eq!(a.goal_y, [120.0]);
        assert_eq!(a.goal_y, b.goal_y);
        assert_eq!(a.next_decision, b.next_decision);
        assert_eq!(a.rng.state(), b.rng.state());
        assert_eq!(reopened.treated(), 2);
        assert_eq!(reopened.medicine(), 0);
        assert!(reopened.queue.waiting().is_empty());
        assert!(cancelled.is_empty());
    }

    #[test]
    fn game_service_cut_restores_original_wait_age_and_refuses_mismatched_cuts() {
        let (mut original, input, place) = single_arrival();
        original.set_medicine(0);
        let mut cancelled = Vec::new();
        let (arrived, report) = original.step(0.1, 1.0, &[input], &mut cancelled).unwrap();
        assert!(report.treated.is_empty());
        assert_eq!(original.queue.waiting().get(&0), Some(&arrived.time));
        let queued = original.service_cut().unwrap();

        let mut reopened = ClinicWorld::new(original.into_mobility(), place, 9).unwrap();
        let wrong_venue = ClinicServiceCut {
            place: Place {
                x: place.x + 1.0,
                ..place
            },
            ..queued.clone()
        };
        let wrong_tick = ClinicServiceCut {
            tick: queued.tick + 1,
            ..queued.clone()
        };
        let wrong_roster = ClinicServiceCut {
            roster: vec![99],
            ..queued.clone()
        };
        for foreign in [wrong_venue, wrong_tick, wrong_roster] {
            assert!(matches!(
                reopened.restore_service_cut(&foreign),
                Err(ClinicServiceCutError::Boundary)
            ));
            assert_eq!(reopened.medicine(), 9);
            assert!(reopened.queue.waiting().is_empty());
        }
        let mut invalid_wait = queued.clone();
        invalid_wait.wait.waiting[0].since = arrived.time + 1.0;
        assert!(matches!(
            reopened.restore_service_cut(&invalid_wait),
            Err(ClinicServiceCutError::Wait)
        ));
        assert_eq!(reopened.medicine(), 9);
        assert!(reopened.queue.waiting().is_empty());

        reopened.restore_service_cut(&queued).unwrap();
        assert_eq!(reopened.medicine(), 0);
        assert_eq!(reopened.queue.waiting().get(&0), Some(&arrived.time));
        reopened.set_medicine(1);
        let (served, report) = reopened.step(0.1, 1.0, &[input], &mut cancelled).unwrap();
        assert_eq!(report.treated, [0]);
        assert_eq!(
            report.wait_seconds.to_bits(),
            (served.time - arrived.time).to_bits()
        );
        assert!(reopened.queue.waiting().is_empty());
        assert!(matches!(
            reopened.restore_service_cut(&queued),
            Err(ClinicServiceCutError::Boundary)
        ));
        assert_eq!(reopened.treated(), 1);
    }

    #[test]
    fn clinic_serves_arrived_slots_even_when_lod_skips_them() {
        let place = Place {
            x: 100.0,
            y: 100.0,
            width: 40.0,
            height: 40.0,
        };
        let mut p = LegacyPopulation::new(3, 1).unwrap();
        p.x.fill(120.0);
        p.y.fill(120.0);
        p.goal_x.fill(120.0);
        p.goal_y.fill(120.0);
        p.activity.fill(Activity::Care as u8);
        p.health.fill(40);
        p.health[1] = 10;
        p.route_count[2] = 255;
        p.next_decision.fill(1e9);
        let m = Mobility::new(p, RoadNetwork::default(), &[]).unwrap();
        let world = MobilityWorld::from_initial_mobility(m);
        let mut clinic = ClinicWorld::new(world, place, 2).unwrap();
        clinic.set_observer([2400.0, 1600.0]).unwrap();
        let input = DecisionFrame {
            places: DecisionPlaces {
                workplace: None,
                clinic: Some(place),
                food: None,
                park: place,
                has_admission_request: false,
                alternative_market_exists: false,
                selected_market_changed: false,
            },
            current_market: place,
            market_open: false,
            market_has_stock: false,
            market_accessible: false,
            food_waiting: false,
        };
        let mut cancelled = Vec::new();
        let (_, report) = clinic.step(0.1, 1.0, &[input; 3], &mut cancelled).unwrap();
        assert_eq!(report.treated, [1, 0]);
        assert_eq!(clinic.medicine(), 0);
        assert_eq!(clinic.treated(), 2);
        assert_eq!(
            clinic.world().mobility().population().health(),
            &[60, 30, 40]
        );
        clinic.set_open(false);
        assert!(matches!(
            clinic.step(0.1, 1.0, &[input; 3], &mut cancelled),
            Err(ScheduleError::DecisionInput)
        ));
        assert_eq!(clinic.world().tick(), 1);
        clinic.set_open(true);
        clinic.set_paused(true);
        assert!(
            clinic
                .step(0.1, 1.0, &[input; 3], &mut cancelled)
                .unwrap()
                .1
                .treated
                .is_empty()
        );
    }
}
