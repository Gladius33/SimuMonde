//! Joined one-branch regional and resident continuation; one wallet/cash owner.
//! V2 adds a Farm building binding and residual seconds to the existing resident rows.

use super::super::{
    HouseholdVisitCheckpoint, HouseholdVisitError, HouseholdVisitFileError, visit_checkpoint,
};
use super::{
    FoodQueue, MAX_SAFE, MarketBranch, MobilityWorld, RegionalEssentialCheckpoint,
    RegionalEssentialFile, RegionalHouseholdError, RegionalHouseholdLink, integer_time,
    linked_employer, linked_firm,
};
use crate::food_queue::fiscal::FiscalFileError;
use simumonde_core::{command_checkpoint, command_receipts::CommandReceipts};
use std::path::Path;

const LEGACY_MAGIC: &[u8; 8] = b"SMRHHF01";
const MAGIC: &[u8; 8] = b"SMRHHF02";
const RATE_MAGIC: &[u8; 8] = b"SMRHHF03";
const HEADER_SIZE: usize = MAGIC.len() + 5 * 4 + 2 * 8;
const LEGACY_RESIDENT_SIZE: usize = 4 + 2 * 4;
const RESIDENT_SIZE: usize = LEGACY_RESIDENT_SIZE + 4;
const WAIT_SIZE: usize = 4 + 8;
const NO_FARM: u32 = u32::MAX;

#[derive(Debug)]
pub enum RegionalHouseholdFileError {
    Storage(command_checkpoint::CheckpointError),
    Regional(FiscalFileError),
    Visit(HouseholdVisitFileError),
    Restore(HouseholdVisitError),
    Link(RegionalHouseholdError),
    UnsupportedWork,
    Format,
    TooLarge,
    UnexpectedReceipts,
}

impl From<command_checkpoint::CheckpointError> for RegionalHouseholdFileError {
    fn from(error: command_checkpoint::CheckpointError) -> Self {
        Self::Storage(error)
    }
}

/// Aggregate view of one verified joined owner. No resident values or IDs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RegionalTownRevision {
    pub tick: u64,
    pub time: f64,
    pub paused: bool,
    pub playback_rate: f64,
    pub regional_period: u64,
    pub admission_requests: usize,
    pub food_requests: usize,
    pub wallet_total: u64,
    pub public_ledger_sequence: u64,
}

/// Changes between two equally validated snapshots, not a choice of authority.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RegionalTownComparison {
    pub exact_bytes: bool,
    pub left: RegionalTownRevision,
    pub right: RegionalTownRevision,
    pub navigation_changed: bool,
    pub roads_changed: bool,
    pub admission_changed: bool,
    pub food_queue_changed: bool,
    pub wallets_changed: bool,
    pub work_credits_changed: bool,
    pub regional_accounts_changed: bool,
    pub wage_claims_changed: bool,
}

impl RegionalHouseholdLink {
    /// Save a single joined Central or East owner. Only the regional state carries
    /// wallets, balances and roster; the associated resident payload carries
    /// the movement/social state, ordered job codes, gameplay needs and FIFO.
    /// No alternate market, independent work accrual or external frame inputs.
    pub fn save_file(
        &self,
        world: &MobilityWorld,
        path: &Path,
    ) -> Result<(), RegionalHouseholdFileError> {
        let bytes = self.file_payload(world)?;
        command_checkpoint::save(path, &bytes, &CommandReceipts::default())
            .map_err(RegionalHouseholdFileError::Storage)
    }

    /// Check the exact native payload and all size/owner constraints without
    /// opening or modifying a file. Does not check a destination filesystem.
    pub fn validate_file_payload(
        &self,
        world: &MobilityWorld,
    ) -> Result<(), RegionalHouseholdFileError> {
        self.file_payload(world).map(drop)
    }

    fn file_payload(&self, world: &MobilityWorld) -> Result<Vec<u8>, RegionalHouseholdFileError> {
        use RegionalHouseholdFileError::{Format, Link, Regional, UnsupportedWork, Visit};
        self.validate(world).map_err(Link)?;
        let p = world.mobility.population();
        if p.work_seconds()
            .iter()
            .zip(p.jobs())
            .any(|(&credit, &job)| {
                !(0.0..1200.0).contains(&credit)
                    || (credit != 0.0 && (self.farm_building.is_none() || !matches!(job, 1 | 4)))
            })
        {
            return Err(UnsupportedWork);
        }
        let count = p.count();
        let waiting = self.queue.waiting().len();
        let rows: Vec<_> = (0..count)
            .map(|slot| ResidentRow {
                job: p.jobs[slot],
                meters: [p.health[slot], p.energy[slot], p.hunger[slot]],
                remainders: [p.energy_acc[slot], p.hunger_acc[slot]],
                work: p.work_seconds[slot],
            })
            .collect();
        if rows.iter().any(|row| !row.valid()) || waiting > count {
            return Err(Format);
        }
        let waiting: Vec<_> = self
            .queue
            .waiting()
            .iter()
            .map(|(&slot, &at)| (slot, at))
            .collect();
        stage_queue(count, world.time(), &waiting)?;
        let with_rate = self.playback_rate != 1.0;
        size(0, 0, count, waiting.len(), RESIDENT_SIZE, with_rate)?;
        let regional = self.economy.state_bytes().map_err(Regional)?;
        let visit =
            visit_checkpoint::file::encode(&world.household_visit_checkpoint()).map_err(Visit)?;
        let mut bytes = Vec::with_capacity(size(
            regional.len(),
            visit.len(),
            count,
            waiting.len(),
            RESIDENT_SIZE,
            with_rate,
        )?);
        bytes.extend_from_slice(if with_rate { RATE_MAGIC } else { MAGIC });
        let farm = match self.farm_building {
            None => NO_FARM,
            Some(building) => u32::try_from(building)
                .ok()
                .filter(|&value| value != NO_FARM)
                .ok_or(RegionalHouseholdFileError::TooLarge)?,
        };
        bytes.extend_from_slice(&farm.to_le_bytes());
        for value in [
            self.building,
            regional.len(),
            visit.len(),
            count,
            waiting.len(),
        ] {
            put_count(&mut bytes, value)?;
        }
        bytes.extend_from_slice(&self.food_spent.to_le_bytes());
        bytes.extend_from_slice(&self.household_transfers.to_le_bytes());
        if with_rate {
            bytes.extend_from_slice(&self.playback_rate.to_le_bytes());
        }
        bytes.extend_from_slice(&regional);
        bytes.extend_from_slice(&visit);
        for row in rows {
            bytes.push(row.job);
            bytes.extend_from_slice(&row.meters);
            for remainder in row.remainders {
                bytes.extend_from_slice(&remainder.to_le_bytes());
            }
            bytes.extend_from_slice(&row.work.to_le_bytes());
        }
        for (slot, at) in waiting {
            put_count(&mut bytes, slot)?;
            bytes.extend_from_slice(&at.to_le_bytes());
        }
        Ok(bytes)
    }

    /// Reopen into the receiving resident owner with matching IDs/layout and
    /// explicit Central building index. All late queue/regional/roster data is
    /// checked before replacing either owner. This is not a historical World save.
    pub fn open_file(
        world: &mut MobilityWorld,
        path: &Path,
        central_building: usize,
    ) -> Result<Self, RegionalHouseholdFileError> {
        Self::open_file_for_branch(world, path, central_building, MarketBranch::Central)
    }

    /// Reopen only the explicitly selected branch and matching outlet/
    /// resident layout. A Central checkpoint cannot substitute for East
    /// or vice versa, even when the resident and building counts match.
    pub fn open_file_for_branch(
        world: &mut MobilityWorld,
        path: &Path,
        outlet_building: usize,
        expected_branch: MarketBranch,
    ) -> Result<Self, RegionalHouseholdFileError> {
        let data = command_checkpoint::load(path)?;
        Self::open_checkpoint(world, &data, outlet_building, expected_branch)
    }

    /// Verify and back up a published joined checkpoint byte-for-byte, to
    /// a new unused path. The separately owned receiver provides the
    /// expected layout and stable roster and is not returned or published.
    /// This uses the same full typed restore as ordinary reopen, including
    /// regional/household consistency. No orphan stage can be promoted.
    pub fn backup_file_for_branch(
        mut receiver: MobilityWorld,
        source: &Path,
        destination: &Path,
        outlet_building: usize,
        expected_branch: MarketBranch,
    ) -> Result<(), RegionalHouseholdFileError> {
        command_checkpoint::backup_validated(source, destination, |data| {
            Self::open_checkpoint(&mut receiver, data, outlet_building, expected_branch).map(drop)
        })
    }

    /// Validate two published joined checkpoints using the same ordered receiving
    /// roster, layout, branch and outlet, then compare without writing either.
    /// The caller identifies the published files; equality and deltas do not
    /// prove lineage, and this never promotes a staging name.
    pub fn compare_files_for_branch(
        mut receiver: MobilityWorld,
        left: &Path,
        right: &Path,
        outlet_building: usize,
        expected_branch: MarketBranch,
    ) -> Result<RegionalTownComparison, RegionalHouseholdFileError> {
        let (left_bytes, checkpoint) = command_checkpoint::read_published_v2(left)?;
        let left =
            Self::open_checkpoint(&mut receiver, &checkpoint, outlet_building, expected_branch)?;
        drop(checkpoint);
        let left_nav = receiver.navigation_checkpoint();
        let left_work = receiver.mobility.population().work_seconds().to_vec();
        let left_economy = left.economy();

        let (right_bytes, checkpoint) = command_checkpoint::read_published_v2(right)?;
        let right =
            Self::open_checkpoint(&mut receiver, &checkpoint, outlet_building, expected_branch)?;
        drop(checkpoint);
        let right_nav = receiver.navigation_checkpoint();
        let right_economy = right.economy();
        let revision =
            |nav: &super::super::NavigationCheckpoint,
             link: &Self,
             economy: &RegionalEssentialCheckpoint| RegionalTownRevision {
                tick: nav.tick,
                time: nav.time,
                paused: nav.paused,
                playback_rate: link.playback_rate,
                regional_period: economy.market.state.clock.last_period(),
                admission_requests: nav
                    .infrastructure
                    .1
                    .queues
                    .iter()
                    .map(|(_, rows)| rows.len())
                    .sum(),
                food_requests: link.queue.waiting().len(),
                wallet_total: economy
                    .market
                    .state
                    .wallets
                    .iter()
                    .map(|&wallet| u64::from(wallet))
                    .sum(),
                public_ledger_sequence: economy.public.ledger_seq,
            };

        Ok(RegionalTownComparison {
            exact_bytes: left_bytes == right_bytes,
            left: revision(&left_nav, &left, &left_economy),
            right: revision(&right_nav, &right, &right_economy),
            navigation_changed: left_nav.observer != right_nav.observer
                || left_nav.agents.iter().zip(&right_nav.agents).any(|(l, r)| {
                    (
                        l.position,
                        l.goal,
                        l.moving,
                        l.route_count,
                        l.route_cursor,
                        l.route_nodes.get(..usize::from(l.route_count)),
                    ) != (
                        r.position,
                        r.goal,
                        r.moving,
                        r.route_count,
                        r.route_cursor,
                        r.route_nodes.get(..usize::from(r.route_count)),
                    )
                }),
            roads_changed: left_nav.infrastructure.0 != right_nav.infrastructure.0,
            admission_changed: left_nav.infrastructure.1 != right_nav.infrastructure.1,
            food_queue_changed: left.queue.waiting() != right.queue.waiting(),
            wallets_changed: left_economy.market.state.wallets
                != right_economy.market.state.wallets,
            work_credits_changed: left_work != receiver.mobility.population().work_seconds()
                || left_economy.market.state.credits != right_economy.market.state.credits
                || left_economy.market.state.remainders != right_economy.market.state.remainders,
            regional_accounts_changed: left_economy.public != right_economy.public
                || left_economy.supply.farm != right_economy.supply.farm
                || left_economy.supply.market != right_economy.supply.market
                || left_economy.last_posting != right_economy.last_posting
                || left_economy.farm != right_economy.farm
                || left_economy.clinic != right_economy.clinic
                || left_economy.market.state.debtor != right_economy.market.state.debtor
                || left_economy.essential != right_economy.essential
                || left.food_budget() != right.food_budget(),
            wage_claims_changed: left_economy.market.claims != right_economy.market.claims,
        })
    }

    fn open_checkpoint(
        world: &mut MobilityWorld,
        data: &command_checkpoint::CommandCheckpoint,
        outlet_building: usize,
        expected_branch: MarketBranch,
    ) -> Result<Self, RegionalHouseholdFileError> {
        use RegionalHouseholdFileError::{
            Format, Link, Regional, Restore, UnexpectedReceipts, Visit,
        };
        if !data.receipts.is_empty() {
            return Err(UnexpectedReceipts);
        }
        let (mut body, row_size, has_rate) = if let Some(body) = data.state.strip_prefix(RATE_MAGIC)
        {
            (body, RESIDENT_SIZE, true)
        } else if let Some(body) = data.state.strip_prefix(MAGIC) {
            (body, RESIDENT_SIZE, false)
        } else {
            (
                data.state.strip_prefix(LEGACY_MAGIC).ok_or(Format)?,
                LEGACY_RESIDENT_SIZE,
                false,
            )
        };
        let farm_building = if row_size == RESIDENT_SIZE {
            let code = u32::from_le_bytes(read(&mut body)?);
            (code != NO_FARM).then_some(code as usize)
        } else {
            None
        };
        let building = count_field(&mut body)?;
        let regional_len = count_field(&mut body)?;
        let visit_len = count_field(&mut body)?;
        let count = count_field(&mut body)?;
        let waits = count_field(&mut body)?;
        let food_spent = u64::from_le_bytes(read(&mut body)?);
        let household_transfers = u64::from_le_bytes(read(&mut body)?);
        let playback_rate = if has_rate {
            let rate = f64::from_le_bytes(read(&mut body)?);
            if !(0.25..=8.0).contains(&rate) || rate == 1.0 {
                return Err(Format);
            }
            rate
        } else {
            1.0
        };
        let places = world.mobility.occupancy.configured_places().len();
        if building != outlet_building
            || building >= places
            || farm_building.is_some_and(|id| id >= places || id == building)
            || count != world.mobility.population().count()
            || waits > count
            || food_spent > 120
            || household_transfers > MAX_SAFE
            || data.state.len() != size(regional_len, visit_len, count, waits, row_size, has_rate)?
        {
            return Err(Format);
        }
        let (regional_bytes, rest) = body.split_at(regional_len);
        let (visit_bytes, mut tail) = rest.split_at(visit_len);
        let mut residents = Vec::with_capacity(count);
        for _ in 0..count {
            let [job, health, energy, hunger] = read(&mut tail)?;
            let row = ResidentRow {
                job,
                meters: [health, energy, hunger],
                remainders: [
                    f32::from_le_bytes(read(&mut tail)?),
                    f32::from_le_bytes(read(&mut tail)?),
                ],
                // V1 rejected any nonzero work credit before saving.
                work: if row_size == RESIDENT_SIZE {
                    f32::from_le_bytes(read(&mut tail)?)
                } else {
                    0.0
                },
            };
            if !row.valid() {
                return Err(Format);
            }
            if !(0.0..1200.0).contains(&row.work)
                || (row.work != 0.0 && (farm_building.is_none() || !matches!(row.job, 1 | 4)))
            {
                return Err(RegionalHouseholdFileError::UnsupportedWork);
            }
            residents.push(row);
        }
        let mut waiting = Vec::with_capacity(waits);
        for _ in 0..waits {
            waiting.push((
                count_field(&mut tail)?,
                f64::from_le_bytes(read(&mut tail)?),
            ));
        }
        let saved = visit_checkpoint::file::decode(visit_bytes, places, count).map_err(Visit)?;
        let queue = stage_queue(count, saved.captured_time, &waiting)?;
        let economy = RegionalEssentialFile::from_state_bytes(regional_bytes).map_err(Regional)?;
        let region = economy.checkpoint();
        if region.supply.branch != expected_branch
            || (row_size == LEGACY_RESIDENT_SIZE && expected_branch != MarketBranch::Central)
        {
            return Err(Link(RegionalHouseholdError::Alignment));
        }
        validate_join(
            &saved,
            &region,
            &residents,
            building,
            economy.observed_seconds(),
            waits,
        )
        .map_err(Link)?;
        world
            .restore_household_visit_checkpoint(&saved)
            .map_err(Restore)?;
        let p = &mut world.mobility.population;
        for (slot, row) in residents.into_iter().enumerate() {
            p.jobs[slot] = row.job;
            // The chosen branch and validated assignment determine the
            // original shop employer; a job 3 in East stays employer 5.
            p.employer[slot] =
                linked_employer(expected_branch, row.job).expect("validated resident job code");
            [p.health[slot], p.energy[slot], p.hunger[slot]] = row.meters;
            [p.energy_acc[slot], p.hunger_acc[slot]] = row.remainders;
            p.work_seconds[slot] = row.work;
        }
        p.wallet.copy_from_slice(&region.market.state.wallets);
        Ok(Self {
            economy,
            residents: p.agent_ids().to_vec(),
            building,
            farm_building,
            queue,
            food_spent,
            household_transfers,
            playback_rate,
        })
    }

    /// Replace an existing link and mobility owner together.
    pub fn restore_file(
        &mut self,
        world: &mut MobilityWorld,
        path: &Path,
    ) -> Result<(), RegionalHouseholdFileError> {
        let branch = self.economy.checkpoint().supply.branch;
        *self = Self::open_file_for_branch(world, path, self.building, branch)?;
        Ok(())
    }
}

struct ResidentRow {
    job: u8,
    meters: [u8; 3],
    remainders: [f32; 2],
    work: f32,
}

impl ResidentRow {
    fn valid(&self) -> bool {
        self.job <= 4
            && self.meters.iter().all(|&value| value <= 100)
            && self
                .remainders
                .iter()
                .all(|value| (0.0..1.0).contains(&value.abs()))
    }
}

fn validate_join(
    visit: &HouseholdVisitCheckpoint,
    region: &RegionalEssentialCheckpoint,
    rows: &[ResidentRow],
    building: usize,
    observed: u64,
    waits: usize,
) -> Result<(), RegionalHouseholdError> {
    let market = &region.market.state;
    let nav = &visit.navigation;
    let (_, default) = nav
        .configured_places
        .get(building)
        .ok_or(RegionalHouseholdError::Alignment)?;
    let capacity = nav
        .infrastructure
        .1
        .capacity_overrides
        .iter()
        .find_map(|&(id, capacity)| (id == building).then_some(capacity))
        .unwrap_or(*default);
    if region.other_market.is_some()
        || market.debtor.liquidating
        || market.wallets.len() != rows.len()
        || market.assignments.len() != rows.len()
        || observed != integer_time(visit.captured_time)?
        || region.supply.closures != nav.infrastructure.0
        || (capacity == 0
            && (region.supply.branch != MarketBranch::Central
                || waits != 0
                || market.credits.iter().any(|&credit| credit != 0.0)
                || market.east_work_seconds.iter().any(|&work| work != 0.0)))
        || !rows
            .iter()
            .zip(&market.assignments)
            .all(|(row, assignment)| linked_firm(region.supply.branch, row.job) == *assignment)
    {
        return Err(RegionalHouseholdError::Alignment);
    }
    Ok(())
}

fn stage_queue(
    count: usize,
    time: f64,
    waiting: &[(usize, f64)],
) -> Result<FoodQueue, RegionalHouseholdFileError> {
    if waiting.windows(2).any(|p| p[0].0 >= p[1].0) {
        return Err(RegionalHouseholdFileError::Format);
    }
    let mut queue = FoodQueue::default();
    queue
        .restore_waiting(count, time, waiting)
        .map_err(|_| RegionalHouseholdFileError::Format)?;
    Ok(queue)
}

fn size(
    region: usize,
    visit: usize,
    count: usize,
    waits: usize,
    row_size: usize,
    has_rate: bool,
) -> Result<usize, RegionalHouseholdFileError> {
    count
        .checked_mul(row_size)
        .and_then(|n| n.checked_add(waits.checked_mul(WAIT_SIZE)?))
        .and_then(|n| {
            let version_fields =
                4 * usize::from(row_size == RESIDENT_SIZE) + 8 * usize::from(has_rate);
            n.checked_add(HEADER_SIZE + version_fields)
        })
        .and_then(|n| n.checked_add(region))
        .and_then(|n| n.checked_add(visit))
        .filter(|&n| n <= command_checkpoint::STATE_LIMIT)
        .ok_or(RegionalHouseholdFileError::TooLarge)
}

fn put_count(bytes: &mut Vec<u8>, value: usize) -> Result<(), RegionalHouseholdFileError> {
    bytes.extend_from_slice(
        &u32::try_from(value)
            .map_err(|_| RegionalHouseholdFileError::TooLarge)?
            .to_le_bytes(),
    );
    Ok(())
}
fn count_field(bytes: &mut &[u8]) -> Result<usize, RegionalHouseholdFileError> {
    Ok(u32::from_le_bytes(read(bytes)?) as usize)
}
fn read<const N: usize>(bytes: &mut &[u8]) -> Result<[u8; N], RegionalHouseholdFileError> {
    let (value, rest) = bytes
        .split_first_chunk()
        .ok_or(RegionalHouseholdFileError::Format)?;
    *bytes = rest;
    Ok(*value)
}

#[cfg(test)]
mod tests {
    use super::super::tests::{FRAME, fixture};
    use super::*;
    use crate::food_queue::fiscal::RegionalEssentialAdvance;
    use crate::mobility::Rectangle;
    use crate::road::RoadNetwork;

    struct TempDir(std::path::PathBuf);

    impl TempDir {
        fn new() -> Self {
            let time = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let dir = std::env::temp_dir().join(format!(
                "simumonde-region-household-{}-{time}",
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
    fn nondefault_rate_has_a_bounded_extension_and_malformed_data_never_restores() {
        let (world, mut link) = fixture();
        let original = link.file_payload(&world).unwrap();
        assert_eq!(&original[..8], MAGIC);
        let mut target = fixture().0;
        let old = command_checkpoint::CommandCheckpoint {
            state: original.clone(),
            receipts: CommandReceipts::default(),
        };
        let restored =
            RegionalHouseholdLink::open_checkpoint(&mut target, &old, 0, MarketBranch::Central)
                .unwrap();
        assert_eq!(restored.playback_rate(), 1.0);

        link.set_playback_rate(2.75).unwrap();
        let raw = link.file_payload(&world).unwrap();
        assert_eq!(&raw[..8], RATE_MAGIC);
        let rate_at = HEADER_SIZE + 4;
        assert_eq!(raw.len(), original.len() + 8);
        assert_eq!(&raw[8..rate_at], &original[8..rate_at]);
        assert_eq!(&raw[rate_at + 8..], &original[rate_at..]);
        let extension = command_checkpoint::CommandCheckpoint {
            state: raw.clone(),
            receipts: CommandReceipts::default(),
        };
        let restored = RegionalHouseholdLink::open_checkpoint(
            &mut target,
            &extension,
            0,
            MarketBranch::Central,
        )
        .unwrap();
        assert_eq!(restored.playback_rate(), 2.75);
        let before = restored.file_payload(&target).unwrap();
        for bad in [f64::NAN, f64::INFINITY, 0.0, 0.24, 8.01, 1.0] {
            let mut corrupted = command_checkpoint::CommandCheckpoint {
                state: raw.clone(),
                receipts: CommandReceipts::default(),
            };
            corrupted.state[rate_at..rate_at + 8].copy_from_slice(&bad.to_le_bytes());
            assert!(matches!(
                RegionalHouseholdLink::open_checkpoint(
                    &mut target,
                    &corrupted,
                    0,
                    MarketBranch::Central,
                ),
                Err(RegionalHouseholdFileError::Format)
            ));
            assert_eq!(restored.file_payload(&target).unwrap(), before);
            if bad != 1.0 {
                assert!(link.set_playback_rate(bad).is_err());
                assert_eq!(link.playback_rate(), 2.75);
            }
        }
        link.set_playback_rate(1.0).unwrap();
        assert_eq!(link.file_payload(&world).unwrap(), original);
    }

    #[test]
    fn restored_administrative_central_closure_can_use_existing_typed_reopen() {
        let (mut town, mut link) = fixture();
        town.edit_household_market_capacity(0, Some(0), &mut link.queue)
            .unwrap();
        let data = command_checkpoint::CommandCheckpoint {
            state: link.file_payload(&town).unwrap(),
            receipts: CommandReceipts::default(),
        };
        let (mut receiver, _) = fixture();
        let mut reopened =
            RegionalHouseholdLink::open_checkpoint(&mut receiver, &data, 0, MarketBranch::Central)
                .unwrap();
        assert_eq!(
            receiver
                .mobility
                .occupancy
                .building_load(0)
                .unwrap()
                .capacity,
            0
        );
        let first = reopened
            .step(&mut receiver, 0.5 / 12.0, 1.0, &[FRAME; 2], true)
            .unwrap();
        assert!(first.service.served.is_empty());
        assert_eq!(first.schedule.time, 86_399.5);
        assert!(reopened.queue.waiting().is_empty());
        receiver
            .edit_household_market_capacity(0, None, &mut reopened.queue)
            .unwrap();
        assert_eq!(
            receiver
                .mobility
                .occupancy
                .building_load(0)
                .unwrap()
                .capacity,
            5
        );
        let after = reopened
            .step(&mut receiver, 0.5 / 12.0, 1.0, &[FRAME; 2], true)
            .unwrap();
        let RegionalEssentialAdvance::Committed(cycle) = after.regional else {
            panic!("expected due period after explicit reopen");
        };
        assert_eq!(
            cycle
                .regional
                .regional
                .period
                .market
                .cash
                .procurement
                .quantity,
            10
        );
    }

    #[test]
    fn actual_central_arrival_observes_post_restart_procurement_and_payroll_once() {
        let (mut original, mut link) = fixture();
        original.mobility.population.x[0] = 829.5;
        let first = link
            .step(&mut original, 0.5 / 12.0, 1.0, &[FRAME; 2], true)
            .unwrap();
        assert_eq!(first.schedule.time, 86_399.5);
        assert!(original.mobility.population().x()[0] > 830.0);
        assert_eq!(link.queue.waiting().get(&0), Some(&86_399.5));
        assert!(first.service.served.is_empty());
        assert_eq!(link.economy().market.state.market.stock, 0);

        let temp = TempDir::new();
        let path = temp.0.join("joined.bin");
        let bad = temp.0.join("bad.bin");
        link.save_file(&original, &path).unwrap();
        let raw = command_checkpoint::load(&path).unwrap().state;
        let len = raw.len();

        let (mut target, mut target_link) = fixture();
        let economic = target_link.economy();
        let initial_positions = target.mobility.population().x().to_vec();
        let initial_wallet = target.mobility.population().wallet().to_vec();
        for malformed_queue in [true, false] {
            let mut corrupted = raw.clone();
            if malformed_queue {
                corrupted[len - 8..].copy_from_slice(&86_401.0_f64.to_le_bytes());
            } else {
                // Both resident rows precede the sole queue row. A valid farm
                // job is inconsistent with this saved regional roster.
                corrupted[len - WAIT_SIZE - 2 * RESIDENT_SIZE] = 1;
            }
            command_checkpoint::save(&bad, &corrupted, &CommandReceipts::default()).unwrap();
            let error = target_link.restore_file(&mut target, &bad);
            if malformed_queue {
                assert!(matches!(error, Err(RegionalHouseholdFileError::Format)));
            } else {
                assert!(matches!(
                    error,
                    Err(RegionalHouseholdFileError::Link(
                        RegionalHouseholdError::Alignment
                    ))
                ));
            }
            assert_eq!(target_link.economy(), economic);
            assert!(target_link.queue.waiting().is_empty());
            assert_eq!((target.time(), target.tick()), (86_399.0, 0));
            assert_eq!(target.mobility.population().x(), initial_positions);
            assert_eq!(target.mobility.population().wallet(), initial_wallet);
        }

        let central = Rectangle {
            x: 830.0,
            y: 850.0,
            width: 190.0,
            height: 120.0,
        };
        let mut fresh =
            MobilityWorld::new(2, 345, RoadNetwork::default(), &[(central, 5)]).unwrap();
        let mut resumed = RegionalHouseholdLink::open_file(&mut fresh, &path, 0).unwrap();
        assert_eq!(resumed.queue.waiting(), link.queue.waiting());
        assert_eq!(resumed.economy(), link.economy());
        assert_eq!(
            fresh.mobility.population().x(),
            original.mobility.population().x()
        );
        assert_eq!(
            fresh.mobility.population().wallet(),
            original.mobility.population().wallet()
        );
        let tick = resumed
            .step(&mut fresh, 0.5 / 12.0, 1.0, &[FRAME; 2], true)
            .unwrap();
        assert_eq!(
            tick,
            link.step(&mut original, 0.5 / 12.0, 1.0, &[FRAME; 2], true)
                .unwrap()
        );
        let RegionalEssentialAdvance::Committed(report) = tick.regional else {
            panic!("expected due period");
        };
        assert_eq!(report.essential.wages, [4, 0]);
        assert_eq!(
            report
                .regional
                .regional
                .period
                .market
                .cash
                .procurement
                .quantity,
            10
        );
        assert_eq!(tick.service.served, [0]);
        assert_eq!(tick.service.wait_seconds, 0.5);
        assert_eq!(resumed.economy().supply.market.stock, 9);
        assert_eq!(resumed.economy().supply.market.cash, 191);
        assert_eq!(fresh.mobility.population().wallet(), [0, 100]);
        assert_eq!(resumed.economy(), link.economy());
        let after = resumed
            .step(&mut fresh, 1.0 / 12.0, 1.0, &[FRAME; 2], true)
            .unwrap();
        assert_eq!(
            after,
            link.step(&mut original, 1.0 / 12.0, 1.0, &[FRAME; 2], true)
                .unwrap()
        );
        assert!(after.service.served.is_empty());
        assert_eq!(resumed.economy().supply.market.sales, 1);
    }
}
