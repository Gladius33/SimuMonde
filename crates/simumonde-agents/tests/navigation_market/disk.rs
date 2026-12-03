use super::{POLICY, before_boundary, same};
use simumonde_agents::navigation_market::{NavigationMarket, NavigationMarketFileError};
use simumonde_agents::navigation_session::NavigationSetup;
use simumonde_core::command_checkpoint;
use simumonde_core::command_receipts::CommandReceipts;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        loop {
            let path = std::env::temp_dir().join(format!(
                "simumonde-navigation-market-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => panic!("test directory: {e}"),
            }
        }
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn fresh_disk_restore_keeps_position_payroll_and_consumed_period_in_one_file() {
    let tmp = Scratch::new();
    let path = tmp.0.join("joint");
    let (setup, initial) = before_boundary();
    let mut continuous = NavigationMarket::from_checkpoint(setup.clone(), initial.clone()).unwrap();
    {
        let mut original =
            NavigationMarket::from_checkpoint(setup.clone(), initial.clone()).unwrap();
        let boundary = original.advance_to(29_100, POLICY, &[]).unwrap().unwrap();
        assert_eq!(boundary.market.unwrap().market.cash.wages, 7);
        original.save_file(&path).unwrap();
    }
    assert_eq!(fs::read_dir(&tmp.0).unwrap().count(), 1);
    let mut fresh = NavigationMarket::open_file(&path, setup).unwrap();
    let committed = fresh.checkpoint();
    assert!(committed.navigation.agents[0].position[0] > initial.navigation.agents[0].position[0]);
    assert_eq!(committed.market.state.wallets, [0, 7, 0]);
    assert_eq!(committed.market.state.clock.last_period(), 29_100);
    assert!(fresh.advance_to(29_100, POLICY, &[]).unwrap().is_none());
    same(&fresh.checkpoint(), &committed);

    continuous.advance_to(29_100, POLICY, &[]).unwrap();
    let report = continuous.advance_to(29_101, POLICY, &[]).unwrap();
    assert_eq!(fresh.advance_to(29_101, POLICY, &[]).unwrap(), report);
    same(&fresh.checkpoint(), &continuous.checkpoint());
}

#[test]
fn badly_formed_late_market_and_joint_header_leave_both_domains_unchanged() {
    let tmp = Scratch::new();
    let path = tmp.0.join("joint");
    let (setup, initial) = before_boundary();
    let mut active = NavigationMarket::from_checkpoint(setup.clone(), initial).unwrap();
    active.advance_to(29_100, POLICY, &[]).unwrap();
    active.save_file(&path).unwrap();
    let original = active.checkpoint();
    let data = command_checkpoint::load(&path).unwrap().state;
    assert!(matches!(
        NavigationMarket::open_file(&path, NavigationSetup { seed: 2, ..setup }),
        Err(NavigationMarketFileError::WrongScope)
    ));

    // Rebuild outer checksums intentionally so typed errors are exercised.
    let mut late = data.clone();
    *late.last_mut().unwrap() = 0x7f;
    command_checkpoint::save(&path, &late, &CommandReceipts::default()).unwrap();
    assert!(matches!(
        active.restore_file(&path),
        Err(NavigationMarketFileError::Market(_))
    ));
    same(&active.checkpoint(), &original);

    let mut invalid_time = data.clone();
    invalid_time[12..20].copy_from_slice(&29_101_u64.to_le_bytes());
    command_checkpoint::save(&path, &invalid_time, &CommandReceipts::default()).unwrap();
    assert!(matches!(
        active.restore_file(&path),
        Err(NavigationMarketFileError::Malformed)
    ));
    same(&active.checkpoint(), &original);

    let mut oversized = data;
    oversized[24..28].copy_from_slice(&(128 * 1024 + 1_u32).to_le_bytes());
    command_checkpoint::save(&path, &oversized, &CommandReceipts::default()).unwrap();
    assert!(matches!(
        active.restore_file(&path),
        Err(NavigationMarketFileError::TooLarge)
    ));
    same(&active.checkpoint(), &original);
}
