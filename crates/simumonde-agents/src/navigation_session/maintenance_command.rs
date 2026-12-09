//! Neutral maintenance of the navigation scenario's fixed admission place.

use super::{AdvanceError, NavigationSession, NavigationSessionError, decode, encode, field};
use crate::mobility::MobilityWorld;
use simumonde_core::command_transaction::{CommandError, CommandOutcome};

pub(super) const MAINTENANCE_COMMAND: &[u8; 8] = b"SMNMNT01";
const FIXED_PLACE: usize = 0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MaintenanceStatus {
    pub active: bool,
    pub changed: bool,
    pub capacity: u32,
    pub world_tick: u64,
}

pub(super) fn capacity(world: &MobilityWorld) -> Result<u32, NavigationSessionError> {
    world
        .mobility()
        .occupancy()
        .building_load(FIXED_PLACE)
        .map(|building| building.capacity)
        .ok_or(NavigationSessionError::InvalidSetup)
}

impl NavigationSession {
    pub fn maintenance_status(&self) -> Result<MaintenanceStatus, NavigationSessionError> {
        let (world, _, controls) = decode(&self.setup, self.session.state())?;
        Ok(MaintenanceStatus {
            active: controls.maintenance_restore.is_some(),
            changed: false,
            capacity: capacity(&world)?,
            world_tick: world.tick(),
        })
    }

    /// Close the fixed admission site for maintenance and remember its exact
    /// previous positive capacity, or reopen a maintenance close from this
    /// owner. A closure configured elsewhere is never reopened or captured as
    /// a maintenance event. This uses real admission policy; cancelled waiting
    /// entries are not reinstated. No simulation tick is advanced.
    pub fn set_maintenance(
        &mut self,
        key: &str,
        close: bool,
    ) -> Result<CommandOutcome<MaintenanceStatus>, AdvanceError> {
        let mut digest = [0; 32];
        digest[..8].copy_from_slice(MAINTENANCE_COMMAND);
        digest[8] = u8::from(close);
        let receipt = self.session.submit_cooperative(key, digest, |state| {
            let (mut world, counters, mut controls) = decode(&self.setup, state)?;
            let old = capacity(&world)?;
            let changed = match (close, controls.maintenance_restore) {
                (true, None) if old > 0 => {
                    world
                        .set_building_limit(FIXED_PLACE, 0)
                        .map_err(NavigationSessionError::World)?;
                    controls.maintenance_restore = Some(old);
                    true
                }
                (false, Some(previous)) => {
                    world
                        .set_building_limit(FIXED_PLACE, previous)
                        .map_err(NavigationSessionError::World)?;
                    controls.maintenance_restore = None;
                    true
                }
                (true, None) => return Err(NavigationSessionError::InvalidState),
                _ => false,
            };
            let current = capacity(&world)?;
            let mut answer = Vec::with_capacity(14);
            answer.extend_from_slice(&[
                u8::from(controls.maintenance_restore.is_some()),
                u8::from(changed),
            ]);
            answer.extend_from_slice(&current.to_le_bytes());
            answer.extend_from_slice(&world.tick().to_le_bytes());
            if changed {
                *state = encode(&self.setup, &world, counters, controls)?;
            }
            Ok(answer)
        })?;
        match receipt {
            CommandOutcome::Applied(bytes) => read(&bytes)
                .map(CommandOutcome::Applied)
                .map_err(CommandError::Apply),
            CommandOutcome::Replayed(bytes) => read(&bytes)
                .map(CommandOutcome::Replayed)
                .map_err(CommandError::Apply),
        }
    }
}

pub(super) fn read(mut bytes: &[u8]) -> Result<MaintenanceStatus, NavigationSessionError> {
    let [active, changed] = field(&mut bytes)?;
    let capacity = u32::from_le_bytes(field(&mut bytes)?);
    let world_tick = u64::from_le_bytes(field(&mut bytes)?);
    if !bytes.is_empty()
        || active > 1
        || changed > 1
        || (active == 1 && capacity != 0)
        || (active == 0 && changed == 1 && capacity == 0)
    {
        return Err(NavigationSessionError::InvalidState);
    }
    Ok(MaintenanceStatus {
        active: active == 1,
        changed: changed == 1,
        capacity,
        world_tick,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{navigation_session::NavigationSetup, occupancy::Rectangle};
    use simumonde_core::{command_checkpoint::CommandSession, scheduler::Counters};
    use std::{
        fs,
        path::PathBuf,
        sync::atomic::{AtomicU64, Ordering},
    };

    struct Scratch(PathBuf);
    impl Scratch {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            for _ in 0..128 {
                let serial = NEXT.fetch_add(1, Ordering::Relaxed);
                let path = std::env::temp_dir().join(format!(
                    "simumonde-maintenance-{}-{serial}",
                    std::process::id()
                ));
                match fs::create_dir(&path) {
                    Ok(()) => return Self(path),
                    Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                    Err(error) => panic!("cannot reserve maintenance test directory: {error}"),
                }
            }
            panic!("exhausted maintenance test directory attempts");
        }
    }
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn maintenance_restores_the_exact_old_override_and_does_not_reopen_an_external_closure() {
        let temp = Scratch::new();
        let setup = NavigationSetup {
            population: 4,
            seed: 1,
            places: vec![(
                Rectangle {
                    x: 240.0,
                    y: 160.0,
                    width: 3.0,
                    height: 3.0,
                },
                3,
            )],
        };
        let seeded = |limit| {
            let mut world = super::super::new_world(&setup).unwrap();
            world.set_building_limit(0, limit).unwrap();
            let path = temp.0.join(format!("site-{limit}"));
            CommandSession::create(
                &path,
                encode(&setup, &world, Counters::default(), Default::default()).unwrap(),
            )
            .unwrap();
            path
        };

        let override_path = seeded(7);
        let mut session = NavigationSession::open(&override_path, setup.clone()).unwrap();
        assert_eq!(session.maintenance_status().unwrap().capacity, 7);
        assert!(matches!(
            session
                .set_maintenance("maintenance-override-close-01", true)
                .unwrap(),
            CommandOutcome::Applied(MaintenanceStatus {
                active: true,
                changed: true,
                capacity: 0,
                world_tick: 0
            })
        ));
        let closed = fs::read(&override_path).unwrap();
        assert!(session.preview_checkpoint(&closed).unwrap().matches_current);
        drop(session);
        let mut reopened = NavigationSession::open(&override_path, setup.clone()).unwrap();
        assert!(reopened.maintenance_status().unwrap().active);
        reopened
            .set_maintenance("maintenance-override-reopen-01", false)
            .unwrap();
        assert_eq!(
            reopened.maintenance_status().unwrap(),
            MaintenanceStatus {
                active: false,
                changed: false,
                capacity: 7,
                world_tick: 0,
            }
        );
        let (world, _, _) = decode(&setup, reopened.session.state()).unwrap();
        assert_eq!(world.admission_checkpoint().capacity_overrides, [(0, 7)]);
        let restored = fs::read(&override_path).unwrap();
        assert!(matches!(
            reopened
                .set_maintenance("maintenance-override-close-01", true)
                .unwrap(),
            CommandOutcome::Replayed(MaintenanceStatus { active: true, .. })
        ));
        assert_eq!(fs::read(override_path).unwrap(), restored);
        assert_eq!(reopened.maintenance_status().unwrap().capacity, 7);

        let external_path = seeded(0);
        let mut external = NavigationSession::open(&external_path, setup).unwrap();
        let before = fs::read(&external_path).unwrap();
        assert!(matches!(
            external.set_maintenance("maintenance-external-close-01", true),
            Err(CommandError::Apply(NavigationSessionError::InvalidState))
        ));
        assert_eq!(fs::read(&external_path).unwrap(), before);
        external
            .set_maintenance("maintenance-external-reopen-01", false)
            .unwrap();
        assert_eq!(external.maintenance_status().unwrap().capacity, 0);
        assert!(!external.maintenance_status().unwrap().active);
    }
}
