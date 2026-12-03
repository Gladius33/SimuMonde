//! Optional ordinary Farm work in the joined Central owner.

use super::{
    DecisionFrame, Firm, MAX_SAFE, MobilityWorld, RegionalEssentialCheckpoint,
    RegionalEssentialFile, RegionalHouseholdError, RegionalHouseholdLink, RegionalHouseholdTick,
};
use crate::decision::Activity;
use crate::mobility::{HouseholdWorkPeriod, ScheduleError};
use crate::wage::claim_index::IndexedClaim;

const WAGE_PER_PERIOD: u64 = 3;

#[derive(Debug, PartialEq)]
pub struct RegionalHouseholdWorkTick {
    pub tick: RegionalHouseholdTick,
    /// Informational only: Farm debt was already posted to the regional owner.
    pub posted_farm_work: Vec<HouseholdWorkPeriod>,
}

impl RegionalHouseholdLink {
    /// Use one explicitly configured Farm building for the regional roster's
    /// farmers and beekeepers. Admitted scheduled work progresses exactly as
    /// in town work accounting; completed Farm periods become debt in the
    /// existing regional owner, payable at a later regional payroll boundary.
    /// No other workplace accrual is consumed by this optional step.
    pub fn step_with_farm_work(
        &mut self,
        world: &mut MobilityWorld,
        real_seconds: f64,
        speed: f64,
        frames: &[DecisionFrame],
        clinic_open: bool,
        farm_building: usize,
    ) -> Result<RegionalHouseholdWorkTick, RegionalHouseholdError> {
        self.step_inner(
            world,
            real_seconds,
            speed,
            frames,
            clinic_open,
            Some(farm_building),
        )
    }
}

pub(super) fn prepare_farm_work(
    link: &RegionalHouseholdLink,
    world: &MobilityWorld,
    building: usize,
    now: f64,
    region: &RegionalEssentialCheckpoint,
    frames: &mut [DecisionFrame],
) -> Result<(), RegionalHouseholdError> {
    use RegionalHouseholdError::{Alignment, Regional, Schedule};
    if building == link.building
        || link.farm_building.is_some_and(|known| known != building)
        || world.mobility.occupancy.building_load(building).is_none()
    {
        return Err(Alignment);
    }
    let p = world.mobility.population();
    let assignments: Vec<_> = p
        .jobs()
        .iter()
        .map(|&job| matches!(job, 1 | 4).then_some(building))
        .collect();
    let places = world.workplace_places(&assignments).map_err(Schedule)?;
    let mut farm_due = vec![0; frames.len()];
    for claim in region
        .market
        .claims
        .iter()
        .filter(|row| row.firm == Firm::Farm)
    {
        farm_due[claim.slot] = claim.due;
    }
    for (slot, (frame, place)) in frames.iter_mut().zip(places).enumerate() {
        if assignments[slot].is_none() {
            continue;
        }
        frame.places.workplace = place;
        let residual = p.work_seconds[slot];
        if !(0.0..1200.0).contains(&residual) {
            return Err(Schedule(ScheduleError::WorkplaceInput));
        }
        if place.is_none() || p.activity[slot] != Activity::Work as u8 {
            continue;
        }
        // Preflight an upper bound after the staged regional settlement, so
        // applying the actual period count after movement cannot overflow.
        let elapsed = (now - p.last_update[slot]).clamp(0.0, 86_400.0);
        let upper = (f64::from(residual) + elapsed) as f32;
        let max_due = (f64::from(upper) / 1200.0).floor() as u64 * WAGE_PER_PERIOD;
        if farm_due[slot] > MAX_SAFE - max_due {
            return Err(Regional);
        }
    }
    Ok(())
}

pub(super) fn post_farm_work(
    next: RegionalEssentialFile,
    completed: &[HouseholdWorkPeriod],
) -> RegionalEssentialFile {
    let mut saved = next.checkpoint();
    let index: std::collections::BTreeMap<_, _> = saved
        .market
        .claims
        .iter()
        .enumerate()
        .filter(|(_, row)| row.firm == Firm::Farm)
        .map(|(index, row)| (row.slot, index))
        .collect();
    for period in completed {
        debug_assert!(matches!(period.employer, 1 | 4));
        let due = u64::from(period.periods) * WAGE_PER_PERIOD;
        if let Some(&row) = index.get(&period.slot) {
            saved.market.claims[row].due += due;
        } else {
            saved.market.claims.push(IndexedClaim {
                firm: Firm::Farm,
                slot: period.slot,
                due,
            });
        }
    }
    RegionalEssentialFile::from_checkpoint(saved)
        .expect("staged Farm claim additions have bounded values and checked roster")
}

#[cfg(test)]
mod tests {
    use super::super::tests::{FRAME, fixture};
    use super::*;
    use crate::mobility::{Mobility, RegionalHouseholdFileError};
    use crate::occupancy::Rectangle;
    use crate::road::RoadNetwork;
    use simumonde_core::{command_checkpoint, command_receipts::CommandReceipts};

    struct TempDir(std::path::PathBuf);

    impl TempDir {
        fn new() -> Self {
            let time = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let dir = std::env::temp_dir().join(format!(
                "simumonde-central-farm-{}-{time}",
                std::process::id()
            ));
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
    fn actual_farm_residual_restarts_in_joined_owner_and_posts_once() {
        let buildings = [
            (
                Rectangle {
                    x: 830.0,
                    y: 850.0,
                    width: 190.0,
                    height: 120.0,
                },
                5,
            ),
            (
                Rectangle {
                    x: 420.0,
                    y: 340.0,
                    width: 200.0,
                    height: 130.0,
                },
                5,
            ),
        ];
        let (base, prior) = fixture();
        let mut p = base.mobility.population;
        p.x[0] = 621.0;
        p.y[0] = 450.0;
        p.goal_x[0] = 610.0;
        p.goal_y[0] = 450.0;
        p.hunger[0] = 0;
        p.activity[0] = Activity::Work as u8;
        p.jobs[0] = 4;
        p.employer[0] = 4;
        let mut town = MobilityWorld::from_initial_mobility(
            Mobility::new(p, RoadNetwork::default(), &buildings).unwrap(),
        );
        town.time = 86_399.0;
        town.set_observer([621.0, 450.0]).unwrap();
        let mut economy = prior.economy();
        economy.market.state.assignments[0] = Some(Firm::Farm);
        economy.market.claims.clear();
        let economy = RegionalEssentialFile::from_checkpoint(economy).unwrap();
        let ids = town.mobility.population().agent_ids().to_vec();
        let mut link = RegionalHouseholdLink::bind(&town, economy, &ids, 0, 0, 0).unwrap();
        assert_eq!(town.mobility.population().work_seconds()[0], 0.0);
        let invalid = link.step_with_farm_work(&mut town, 0.5, 1.0, &[FRAME; 2], true, 0);
        assert!(matches!(invalid, Err(RegionalHouseholdError::Alignment)));
        assert_eq!(town.tick(), 0);
        for i in 1..=8 {
            let report = link
                .step_with_farm_work(&mut town, 0.5, 1.0, &[FRAME; 2], true, 1)
                .unwrap();
            assert!(report.posted_farm_work.is_empty());
            if i == 1 {
                assert!(town.mobility.population().x()[0] < 621.0);
                assert_eq!(town.mobility.population().work_seconds()[0], 0.0);
            }
        }
        let residual = town.mobility.population().work_seconds()[0];
        assert!((39.0..41.0).contains(&residual), "{residual}");

        let temp = TempDir::new();
        let path = temp.0.join("joined.bin");
        link.save_file(&town, &path).unwrap();
        let raw = command_checkpoint::load(&path).unwrap().state;
        let mut bad = raw.clone();
        let len = raw.len();
        bad[len - 4..].copy_from_slice(&f32::NAN.to_le_bytes());
        let bad_path = temp.0.join("bad.bin");
        command_checkpoint::save(&bad_path, &bad, &CommandReceipts::default()).unwrap();
        let mut restarted = MobilityWorld::new(2, 348, RoadNetwork::default(), &buildings).unwrap();
        assert!(matches!(
            RegionalHouseholdLink::open_file(&mut restarted, &bad_path, 0),
            Err(RegionalHouseholdFileError::UnsupportedWork)
        ));
        assert_eq!(restarted.tick(), 0);
        assert_eq!(restarted.mobility.population().work_seconds(), [0.0; 2]);

        let mut legacy = raw.clone();
        // Queue is empty. Remove the work tail from each serialized resident.
        legacy.drain(len - 4..len);
        legacy.drain(len - 20..len - 16);
        legacy.drain(8..12); // V1 had no Farm building binding.
        legacy[..8].copy_from_slice(b"SMRHHF01");
        let legacy_path = temp.0.join("v1.bin");
        command_checkpoint::save(&legacy_path, &legacy, &CommandReceipts::default()).unwrap();
        let original_scope =
            RegionalHouseholdLink::open_file(&mut restarted, &legacy_path, 0).unwrap();
        assert_eq!(restarted.mobility.population().work_seconds(), [0.0; 2]);
        assert_eq!(original_scope.economy(), link.economy());

        let mut resumed = RegionalHouseholdLink::open_file(&mut restarted, &path, 0).unwrap();
        assert_eq!(restarted.mobility.population().work_seconds()[0], residual);
        assert_eq!(restarted.mobility.population().employer(), [4, 0]);
        assert_eq!(resumed.farm_building, Some(1));
        assert_eq!(resumed.economy(), link.economy());
        let mut periods = Vec::new();
        for tick in 9..=203 {
            if tick == 202 {
                let prior = link.economy();
                let mut overflow = prior.clone();
                overflow.market.claims.push(IndexedClaim {
                    firm: Firm::Farm,
                    slot: 0,
                    due: MAX_SAFE - 1,
                });
                link.economy = RegionalEssentialFile::from_checkpoint(overflow.clone()).unwrap();
                let before = town.mobility.population().work_seconds().to_vec();
                assert!(matches!(
                    link.step_with_farm_work(&mut town, 0.5, 1.0, &[FRAME; 2], true, 1),
                    Err(RegionalHouseholdError::Regional)
                ));
                assert_eq!(town.tick(), 201);
                assert_eq!(town.mobility.population().work_seconds(), before);
                assert_eq!(link.economy(), overflow);
                link.economy = RegionalEssentialFile::from_checkpoint(prior).unwrap();
            }

            let actual = resumed
                .step_with_farm_work(&mut restarted, 0.5, 1.0, &[FRAME; 2], true, 1)
                .unwrap();
            let expected = link
                .step_with_farm_work(&mut town, 0.5, 1.0, &[FRAME; 2], true, 1)
                .unwrap();
            assert_eq!(actual, expected);
            periods.extend(actual.posted_farm_work);
            assert_eq!(
                restarted.mobility.population().work_seconds(),
                town.mobility.population().work_seconds()
            );
        }
        assert_eq!(
            periods,
            [HouseholdWorkPeriod {
                slot: 0,
                resident_id: 1,
                employer: 4,
                periods: 1
            }]
        );
        assert_eq!(
            resumed.economy().market.claims,
            [IndexedClaim {
                firm: Firm::Farm,
                slot: 0,
                due: 3
            }]
        );
        assert_eq!(resumed.economy(), link.economy());
    }
}
