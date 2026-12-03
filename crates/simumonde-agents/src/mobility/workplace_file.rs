//! Workplace decision continuation. The nested visit payload already owns
//! exact layout, capacity overrides, admission queues, trip, clock and RNG.
use super::{HouseholdVisitError, HouseholdVisitFileError, MobilityWorld, visit_checkpoint};
use simumonde_core::{command_checkpoint, command_receipts::CommandReceipts};
use std::path::Path;

const MAGIC: &[u8; 8] = b"SMWORK01";
const HEADER_SIZE: usize = MAGIC.len() + 8;
const ROW_SIZE: usize = 16;
const UNASSIGNED: u32 = u32::MAX;

#[derive(Debug)]
pub enum WorkplaceFileError {
    Storage(command_checkpoint::CheckpointError),
    Visit(HouseholdVisitFileError),
    Restore(HouseholdVisitError),
    UnexpectedReceipts,
    Format,
    TooLarge,
    Binding,
    Resident(usize),
}

impl MobilityWorld {
    /// Save the workplace binding and daily decision slice. The existing visit
    /// payload provides the exact receiving layout and live overrides/queues.
    /// No work credits, payroll, wallets or external service inputs are saved.
    pub fn save_workplace_file(
        &self,
        path: &Path,
        assignments: &[Option<usize>],
    ) -> Result<(), WorkplaceFileError> {
        use WorkplaceFileError::{Binding, TooLarge, Visit};
        self.workplace_places(assignments).map_err(|_| Binding)?;
        let p = self.mobility.population();
        size(0, p.count())?;
        let visit =
            visit_checkpoint::file::encode(&self.household_visit_checkpoint()).map_err(Visit)?;
        let mut bytes = Vec::with_capacity(size(visit.len(), p.count())?);
        bytes.extend_from_slice(MAGIC);
        bytes.extend_from_slice(&(visit.len() as u32).to_le_bytes());
        bytes.extend_from_slice(&(p.count() as u32).to_le_bytes());
        bytes.extend_from_slice(&visit);
        for (slot, &assignment) in assignments.iter().enumerate() {
            let code = match assignment {
                Some(index) => u32::try_from(index)
                    .ok()
                    .filter(|&value| value != UNASSIGNED)
                    .ok_or(TooLarge)?,
                None => UNASSIGNED,
            };
            let row = Resident {
                job: p.jobs[slot],
                meters: [p.health[slot], p.energy[slot], p.hunger[slot]],
                remainders: [p.energy_acc[slot], p.hunger_acc[slot]],
            };
            row.validate(slot)?;
            bytes.extend_from_slice(&code.to_le_bytes());
            bytes.push(row.job);
            bytes.extend_from_slice(&row.meters);
            for remainder in row.remainders {
                bytes.extend_from_slice(&remainder.to_le_bytes());
            }
        }
        command_checkpoint::save(path, &bytes, &CommandReceipts::default())
            .map_err(WorkplaceFileError::Storage)
    }

    /// Restore the workplace decision boundary and return the saved assignment
    /// vector for the next scheduled step. Invalid files do not change the world.
    pub fn recover_workplace_file(
        &mut self,
        path: &Path,
    ) -> Result<Vec<Option<usize>>, WorkplaceFileError> {
        use WorkplaceFileError::{Binding, Format, Restore, UnexpectedReceipts, Visit};
        let data = command_checkpoint::load(path).map_err(WorkplaceFileError::Storage)?;
        if !data.receipts.is_empty() {
            return Err(UnexpectedReceipts);
        }
        let mut bytes = data.state.strip_prefix(MAGIC).ok_or(Format)?;
        let nested_len = u32::from_le_bytes(read(&mut bytes)?) as usize;
        let count = u32::from_le_bytes(read(&mut bytes)?) as usize;
        let places = self.mobility.occupancy.configured_places().len();
        if count != self.mobility.population().count()
            || size(nested_len, count)? != data.state.len()
        {
            return Err(Format);
        }
        let (nested, mut payload) = bytes.split_at(nested_len);
        let mut assignments = Vec::with_capacity(count);
        let mut residents = Vec::with_capacity(count);
        for slot in 0..count {
            let building = u32::from_le_bytes(read(&mut payload)?);
            assignments.push((building != UNASSIGNED).then_some(building as usize));
            let [job, health, energy, hunger] = read(&mut payload)?;
            let row = Resident {
                job,
                meters: [health, energy, hunger],
                remainders: [
                    f32::from_le_bytes(read(&mut payload)?),
                    f32::from_le_bytes(read(&mut payload)?),
                ],
            };
            row.validate(slot)?;
            residents.push(row);
        }
        self.workplace_places(&assignments).map_err(|_| Binding)?;
        let checkpoint = visit_checkpoint::file::decode(nested, places, count).map_err(Visit)?;
        self.restore_household_visit_checkpoint(&checkpoint)
            .map_err(Restore)?;
        let p = &mut self.mobility.population;
        for (slot, row) in residents.into_iter().enumerate() {
            p.jobs[slot] = row.job;
            [p.health[slot], p.energy[slot], p.hunger[slot]] = row.meters;
            [p.energy_acc[slot], p.hunger_acc[slot]] = row.remainders;
        }
        Ok(assignments)
    }
}

struct Resident {
    job: u8,
    meters: [u8; 3],
    remainders: [f32; 2],
}

impl Resident {
    fn validate(&self, slot: usize) -> Result<(), WorkplaceFileError> {
        if self.job > 4
            || self.meters.iter().any(|&value| value > 100)
            || self
                .remainders
                .iter()
                .any(|value| !(0.0..1.0).contains(&value.abs()))
        {
            return Err(WorkplaceFileError::Resident(slot));
        }
        Ok(())
    }
}

fn size(visits: usize, count: usize) -> Result<usize, WorkplaceFileError> {
    count
        .checked_mul(ROW_SIZE)
        .and_then(|n| n.checked_add(HEADER_SIZE))
        .and_then(|n| n.checked_add(visits))
        .filter(|&n| n <= command_checkpoint::STATE_LIMIT)
        .ok_or(WorkplaceFileError::TooLarge)
}

fn read<const N: usize>(data: &mut &[u8]) -> Result<[u8; N], WorkplaceFileError> {
    let (value, rest) = data.split_first_chunk().ok_or(WorkplaceFileError::Format)?;
    *data = rest;
    Ok(*value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::LegacyPopulation;
    use crate::decision::Activity;
    use crate::decision_transaction::{DecisionPlaces, Place};
    use crate::mobility::{DecisionFrame, Mobility};
    use crate::occupancy::Rectangle;
    use crate::road::RoadNetwork;

    struct TempDir(std::path::PathBuf);

    impl TempDir {
        fn new() -> Self {
            let time = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let dir = std::env::temp_dir()
                .join(format!("simumonde-workplace-{}-{time}", std::process::id()));
            std::fs::create_dir(&dir).unwrap();
            Self(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn reopened_workplace_keeps_park_trip_until_the_archived_due_boundary() {
        let buildings = [
            (
                Rectangle {
                    x: 420.0,
                    y: 340.0,
                    width: 200.0,
                    height: 130.0,
                },
                20,
            ),
            (
                Rectangle {
                    x: 830.0,
                    y: 850.0,
                    width: 190.0,
                    height: 120.0,
                },
                20,
            ),
        ];
        let park = Place {
            x: 950.0,
            y: 265.0,
            width: 205.0,
            height: 160.0,
        };
        let frame = DecisionFrame {
            places: DecisionPlaces {
                workplace: None,
                clinic: None,
                food: None,
                park,
                has_admission_request: false,
                alternative_market_exists: false,
                selected_market_changed: false,
            },
            current_market: park,
            market_open: false,
            market_has_stock: false,
            market_accessible: false,
            food_waiting: false,
        };
        let mut p = LegacyPopulation::new(2, 1).unwrap();
        p.x.copy_from_slice(&[490.0, 900.0]);
        p.y.copy_from_slice(&[400.0, 910.0]);
        p.goal_x.copy_from_slice(&[490.0, 900.0]);
        p.goal_y.copy_from_slice(&[400.0, 910.0]);
        p.home_x.copy_from_slice(&[570.0, 650.0]);
        p.home_y.copy_from_slice(&[470.0, 450.0]);
        p.route_count.fill(0);
        p.route_cursor.fill(0);
        p.activity.fill(Activity::Work as u8);
        p.jobs.copy_from_slice(&[1, 3]);
        p.health.fill(100);
        p.energy.fill(60);
        p.social.fill(35);
        p.hunger.fill(0);
        p.last_update.fill(32_400.0);
        p.next_decision.fill(33_400.0);
        let mut source = MobilityWorld::from_initial_mobility(
            Mobility::new(p, RoadNetwork::default(), &buildings).unwrap(),
        );
        source.time = 32_400.0;
        source.set_observer([490.0, 400.0]).unwrap();
        let assignments = [Some(0), Some(1)];
        assert_eq!(source.set_workplace_capacity(0, 0, &assignments), Ok(1));

        let temp = TempDir::new();
        let path = temp.0.join("work.bin");
        source.save_workplace_file(&path, &assignments).unwrap();
        let mut world = MobilityWorld::new(2, 312, RoadNetwork::default(), &buildings).unwrap();
        let before = world.mobility.population().jobs().to_vec();
        let bad = temp.0.join("bad.bin");
        let mut state = command_checkpoint::load(&path).unwrap().state;
        let corrupt_job = state.len() - ROW_SIZE + 4;
        state[corrupt_job] = 100;
        command_checkpoint::save(&bad, &state, &CommandReceipts::default()).unwrap();
        assert!(matches!(
            world.recover_workplace_file(&bad),
            Err(WorkplaceFileError::Resident(1))
        ));
        assert_eq!(world.mobility.population().jobs(), before);
        assert_eq!(
            world
                .mobility
                .occupancy()
                .building_load(0)
                .unwrap()
                .capacity,
            20
        );
        assert_eq!(world.time(), 28_800.0);

        let recovered = world.recover_workplace_file(&path).unwrap();
        assert_eq!(recovered, assignments);
        assert_eq!(world.mobility.population().jobs(), [1, 3]);
        assert_eq!(
            world
                .mobility
                .occupancy()
                .building_load(0)
                .unwrap()
                .capacity,
            0
        );
        assert_eq!(world.mobility.population().activity(), [0, 1]);
        assert_eq!(world.time(), 32_400.0);

        let mut cancelled = vec![];
        for (engine, bindings) in [(&mut source, &assignments[..]), (&mut world, &recovered)] {
            engine
                .step_with_workplaces(0.1, 1.0, &[frame; 2], bindings, &mut cancelled)
                .unwrap();
            assert_eq!(engine.set_workplace_capacity(0, 15, bindings), Ok(0));
            engine
                .step_with_workplaces(0.1, 1.0, &[frame; 2], bindings, &mut cancelled)
                .unwrap();
            assert_eq!(
                engine.mobility.population().activity()[0],
                Activity::Social as u8
            );
        }
        let fixture = include_str!("../../../../fixtures/workplace-reopen-v0.4.126.tsv");
        for (index, row) in fixture.lines().skip(1).enumerate() {
            if index == 0 {
                for _ in 0..18 {
                    world
                        .step_with_workplaces(0.5, 8.0, &[frame; 2], &recovered, &mut cancelled)
                        .unwrap();
                    source
                        .step_with_workplaces(0.5, 8.0, &[frame; 2], &assignments, &mut cancelled)
                        .unwrap();
                }
            }
            world
                .step_with_workplaces(0.5, 8.0, &[frame; 2], &recovered, &mut cancelled)
                .unwrap();
            source
                .step_with_workplaces(0.5, 8.0, &[frame; 2], &assignments, &mut cancelled)
                .unwrap();
            let p = world.mobility.population();
            let control = source.mobility.population();
            assert_eq!(
                (p.x(), p.y(), p.activity(), p.next_decision()),
                (
                    control.x(),
                    control.y(),
                    control.activity(),
                    control.next_decision()
                )
            );
            let expected: Vec<f64> = row.split('\t').map(|col| col.parse().unwrap()).collect();
            assert_eq!(
                [
                    (19 + index) as f64,
                    world.time(),
                    f64::from(p.activity[0]),
                    f64::from(p.goal_x[0]),
                    f64::from(p.goal_y[0]),
                    f64::from(p.x[0]),
                    f64::from(p.y[0]),
                    f64::from(p.route_count[0]),
                    p.next_decision[0],
                ]
                .as_slice(),
                expected
            );
        }
        assert_eq!(fixture.lines().count(), 4);
    }
}
