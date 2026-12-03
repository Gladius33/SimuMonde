//! Single authorized writer for a native paired posting, not World persistence.
mod east_work;
mod production;
#[cfg(feature = "behavior")]
mod recruitment;
mod service;
pub(super) mod travel;
pub(super) mod waiting_seal;
use super::{
    PairedMarketAccounts, PairedMarketPeriod, PairedMarketPhase, PairedMarketPolicy,
    PairedMarketStep, RegionalSupplyError,
};
use crate::{
    food_queue::{
        FoodMarket, MarketBranch, WholesaleSupplier,
        regional_supply::{RegionalSupplyCheckpoint, RegionalSupplyFileError, disk},
    },
    road::{RoadClosureCheckpoint, RoadNetwork},
    wage::{
        Firm,
        claim_index::{ClaimIndex, PayrollSettlement},
        payroll_checkpoint::PayrollCheckpoint,
    },
};
pub use production::PairedFarmProduction;
#[cfg(feature = "behavior")]
pub use recruitment::PairedOpenEastRecruitmentStep;
pub use service::{
    PairedCustomerFrame, PairedCustomerReport, PairedCustomerState, PairedPublicAid,
};
use simumonde_core::{
    command_checkpoint::{self, CommandSession},
    command_receipts::CommandReceipts,
};
use std::path::{Path, PathBuf};
#[cfg(all(feature = "behavior", feature = "social"))]
pub use travel::{JointTravelFrontier, WaitingTravelFrontier};

use RegionalSupplyFileError::{InvalidFrame, StalePeriod, UnexpectedReceipts};
const MAGIC: &[u8; 8] = b"SMPAIR01";
const WITH_CUSTOMERS: &[u8; 8] = b"SMPAIR02";
const WITH_HOUSEHOLDS: &[u8; 8] = b"SMPAIR03";
const WITH_PUBLIC_AID: &[u8; 8] = b"SMPAIR04";
const STAGE_PREFIX: &[u8] = b".simumonde-stage-";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairedMarketSnapshot {
    pub phase: PairedMarketPhase,
    pub policy: PairedMarketPolicy,
    pub closures: RoadClosureCheckpoint,
    pub farm: WholesaleSupplier,
    pub markets: [FoodMarket; 2],
    /// Central and East only. Other debtor estates are outside this owner.
    pub payroll: PayrollCheckpoint,
    pub assignments: Vec<Option<Firm>>,
}

/// A read-only current observation from the caller's East workplace owner.
/// The paired runtime stores neither these columns nor a second work owner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EastIdleWorkObservation {
    pub resident_id: u32,
    pub credited_seconds: f32,
    pub debtor_remainder_seconds: f64,
    pub working: bool,
}

#[derive(Debug)]
pub struct PairedIdleEastStep {
    pub market: Option<PairedMarketStep>,
    pub reassigned: Option<u32>,
}

/// Owns the sole native publication for the two-market cash stage. The
/// checkpoint binds both balances and original debtors, the reserve inputs,
/// common wallets, live freight closures, supplier and phase. Optional
/// customer service, optional household support and its optional public
/// food-aid treasury and optional periodic farm production share this
/// publication. Movement, other public expenses and the full World are
/// separate from this scope.
///
/// Use one serialized writer in a private directory on a local filesystem.
/// Prior bytes are checked to reject ordinary stale owners; this is not a
/// concurrent compare-and-swap, signed record or power-loss-safe journal.
pub struct PairedMarketFile {
    // None is a private staged fork: commits update in-memory typed bytes
    // but no filename until the checked final no-clobber publication.
    path: Option<PathBuf>,
    state: PairedMarketSnapshot,
    customers: Option<PairedCustomerState>,
    production: Option<PairedFarmProduction>,
    travel: Option<travel::TravelRecord>,
    east_work: Option<east_work::EastWork>,
    published: Vec<u8>,
}

impl PairedMarketFile {
    pub fn create(
        path: &Path,
        snapshot: PairedMarketSnapshot,
    ) -> Result<Self, RegionalSupplyFileError> {
        let path = verified_path(path)?;
        let state = snapshot.validated()?;
        let published = encode(&state)?;
        CommandSession::create(&path, published.clone())?;
        Ok(Self {
            path: Some(path),
            state,
            customers: None,
            production: None,
            travel: None,
            east_work: None,
            published,
        })
    }

    pub fn open(path: &Path) -> Result<Self, RegionalSupplyFileError> {
        let path = verified_path(path)?;
        let published = load(&path)?;
        let (body, east_work) = east_work::unwrap(&published)?;
        let (body, travel) = travel::unwrap_owner(body)?;
        if travel
            .as_ref()
            .is_some_and(|record| record.staffed() != east_work.is_some())
        {
            return Err(InvalidFrame);
        }
        let (body, production) = production::unwrap_owner(body)?;
        let (state, customers) = decode_owner(body)?;
        // Refuse ambiguous, noncanonical data rather than silently rewriting
        // the authority. Files created by this owner round-trip exactly.
        if east_work::wrap(
            travel::wrap_owner(
                production::wrap_owner(
                    encode_owner(&state, customers.as_ref())?,
                    &state,
                    production,
                )?,
                &state,
                customers.as_ref(),
                travel.as_ref(),
            )?,
            &state,
            east_work.as_ref(),
        )? != published
        {
            return Err(InvalidFrame);
        }
        Ok(Self {
            path: Some(path),
            state,
            customers,
            production,
            travel,
            east_work,
            published,
        })
    }

    pub fn snapshot(&self) -> &PairedMarketSnapshot {
        &self.state
    }

    pub fn set_route_closed(
        &mut self,
        a: u8,
        b: u8,
        closed: bool,
    ) -> Result<bool, RegionalSupplyFileError> {
        let mut roads = roads(&self.state.closures)?;
        let changed = roads
            .set_closed(a, b, closed)
            .map_err(RegionalSupplyError::Road)?;
        let mut next = self.state.clone();
        next.closures = roads.closure_checkpoint();
        self.commit(next)?;
        Ok(changed)
    }

    pub fn set_policy(
        &mut self,
        policy: PairedMarketPolicy,
    ) -> Result<bool, RegionalSupplyFileError> {
        if self.east_work.is_some() && policy.east_open != self.state.policy.east_open {
            return Err(InvalidFrame);
        }
        let changed = policy != self.state.policy;
        let mut next = self.state.clone();
        next.policy = policy;
        self.commit(next)?;
        Ok(changed)
    }

    /// The exact due/observed time is persisted together with both firms'
    /// movements, or none of them publish. Equal observations do not post
    /// either wage or delivery a second time.
    pub fn advance(
        &mut self,
        now_seconds: u64,
    ) -> Result<Option<PairedMarketStep>, RegionalSupplyFileError> {
        Ok(self.advance_market(now_seconds, None, None)?.market)
    }

    /// Scoped historical closed-East staffing at the same due period as
    /// wage payment and supply. The caller must borrow a complete, current
    /// observation from the actual East work owner and serialize it against
    /// other work updates. Only wholly idle, zero-credit East rosters are
    /// supported; active workplace closure/credit conversion is not.
    pub fn advance_idle_east_staff(
        &mut self,
        now_seconds: u64,
        observed_through: u64,
        east_workers: &[EastIdleWorkObservation],
    ) -> Result<PairedIdleEastStep, RegionalSupplyFileError> {
        if self.travel.is_some()
            || self.east_work.is_some()
            || now_seconds != observed_through
            || self.state.policy.east_open
            || !self.state.policy.central_open
            || self.state.payroll.accounts.iter().any(|a| a.liquidating)
        {
            return Err(InvalidFrame);
        }
        let due = self
            .state
            .phase
            .last_period
            .checked_add(super::PERIOD_SECONDS)
            .ok_or(InvalidFrame)?;
        if now_seconds > due {
            return Err(InvalidFrame);
        }
        let mut input = east_workers.iter();
        for (slot, firm) in self.state.assignments.iter().enumerate() {
            if *firm != Some(Firm::EastMarket) {
                continue;
            }
            let worker = input.next().ok_or(InvalidFrame)?;
            if usize::try_from(worker.resident_id) != Ok(slot + 1)
                || worker.working
                || worker.credited_seconds != 0.0
                || worker.debtor_remainder_seconds != 0.0
            {
                return Err(InvalidFrame);
            }
        }
        if input.next().is_some() {
            return Err(InvalidFrame);
        }
        let first = east_workers.first().map(|worker| worker.resident_id);
        self.advance_market(now_seconds, first, None)
    }

    fn advance_market(
        &mut self,
        now_seconds: u64,
        idle_east_candidate: Option<u32>,
        east_recruit: Option<usize>,
    ) -> Result<PairedIdleEastStep, RegionalSupplyFileError> {
        let mut next = self.state.clone();
        let mut phase = PairedMarketPeriod::from_phase(next.phase)?;
        let roads = roads(&next.closures)?;
        let (mut claims, mut accounts, mut wallets) = next.payroll_owners()?;
        let mut production = self.production;
        if let Some(input) = &mut production {
            input.stage_period(&mut next, now_seconds)?;
        }
        let (result, recruited) = phase.advance_recruiting(
            now_seconds,
            &roads,
            next.policy,
            PairedMarketAccounts {
                balances: &mut next.markets,
                debtors: &mut accounts,
                supplier: &mut next.farm,
                claims: &mut claims,
                wallets: &mut wallets,
                assignments: &next.assignments,
            },
            east_recruit,
        )?;
        // The archived closed-East release occurs after the booked-wage
        // posting. It changes future assignment/reserve, never the debtor
        // identity of any remaining claim or accrued credit.
        let reassigned = idle_east_candidate.filter(|_| result.is_some());
        if let Some(resident) = reassigned {
            next.assignments[resident as usize - 1] = Some(Firm::Market);
        }
        if let Some(slot) = recruited {
            next.assignments[slot] = Some(Firm::EastMarket);
        }
        next.phase = phase.checkpoint();
        next.payroll =
            PayrollCheckpoint::capture(&claims, &accounts, &wallets).map_err(|_| InvalidFrame)?;
        let mut customers = self.customers.clone();
        if result.is_some()
            && let Some(customers) = &mut customers
        {
            customers.post_economic_period(&self.state, &next)?;
        }
        self.commit_production(next, customers, production)?;
        Ok(PairedIdleEastStep {
            market: result,
            reassigned: reassigned.or_else(|| recruited.map(|slot| (slot + 1) as u32)),
        })
    }

    fn commit(&mut self, next: PairedMarketSnapshot) -> Result<(), RegionalSupplyFileError> {
        self.commit_all(next, self.customers.clone())
    }

    fn commit_all(
        &mut self,
        next: PairedMarketSnapshot,
        customers: Option<PairedCustomerState>,
    ) -> Result<(), RegionalSupplyFileError> {
        self.commit_production(next, customers, self.production)
    }

    fn commit_production(
        &mut self,
        next: PairedMarketSnapshot,
        customers: Option<PairedCustomerState>,
        production: Option<PairedFarmProduction>,
    ) -> Result<(), RegionalSupplyFileError> {
        self.commit_travel(next, customers, production, self.travel.clone())
    }

    fn commit_travel(
        &mut self,
        next: PairedMarketSnapshot,
        customers: Option<PairedCustomerState>,
        production: Option<PairedFarmProduction>,
        travel: Option<travel::TravelRecord>,
    ) -> Result<(), RegionalSupplyFileError> {
        self.commit_east_work(next, customers, production, travel, self.east_work.clone())
    }

    fn commit_east_work(
        &mut self,
        next: PairedMarketSnapshot,
        customers: Option<PairedCustomerState>,
        production: Option<PairedFarmProduction>,
        travel: Option<travel::TravelRecord>,
        east_work: Option<east_work::EastWork>,
    ) -> Result<(), RegionalSupplyFileError> {
        if travel
            .as_ref()
            .is_some_and(|record| record.staffed() != east_work.is_some())
        {
            return Err(InvalidFrame);
        }
        if let Some(path) = &self.path
            && load(path)? != self.published
        {
            return Err(StalePeriod);
        }
        if next != self.state
            || customers != self.customers
            || production != self.production
            || travel != self.travel
            || east_work != self.east_work
        {
            let bytes = east_work::wrap(
                travel::wrap_owner(
                    production::wrap_owner(
                        encode_owner(&next, customers.as_ref())?,
                        &next,
                        production,
                    )?,
                    &next,
                    customers.as_ref(),
                    travel.as_ref(),
                )?,
                &next,
                east_work.as_ref(),
            )?;
            if let Some(path) = &self.path {
                command_checkpoint::save(path, &bytes, &CommandReceipts::default())?;
            }
            self.state = next;
            self.customers = customers;
            self.production = production;
            self.travel = travel;
            self.east_work = east_work;
            self.published = bytes;
        }
        Ok(())
    }
}

impl PairedMarketSnapshot {
    fn payroll_owners(
        &self,
    ) -> Result<(ClaimIndex, [PayrollSettlement; 2], Vec<u16>), RegionalSupplyFileError> {
        let mut accounts: [PayrollSettlement; 2] = self
            .payroll
            .accounts
            .as_slice()
            .try_into()
            .map_err(|_| InvalidFrame)?;
        let count = self.payroll.wallets.len();
        let mut claims = ClaimIndex::new(count).map_err(|_| InvalidFrame)?;
        let mut wallets = vec![0; count];
        self.payroll
            .restore(&mut claims, &mut accounts, &mut wallets)
            .map_err(|_| InvalidFrame)?;
        Ok((claims, accounts, wallets))
    }

    fn validated(mut self) -> Result<Self, RegionalSupplyFileError> {
        let mut phase = PairedMarketPeriod::from_phase(self.phase)?;
        let roads = roads(&self.closures)?;
        let (mut claims, mut accounts, mut wallets) = self.payroll_owners()?;
        // Use the ordinary phase validator with a no-op time observation
        // to validate the ordered debtor and reserve/market relationships.
        phase.advance(
            self.phase.observed_through,
            &roads,
            self.policy,
            PairedMarketAccounts {
                balances: &mut self.markets,
                debtors: &mut accounts,
                supplier: &mut self.farm,
                claims: &mut claims,
                wallets: &mut wallets,
                assignments: &self.assignments,
            },
        )?;
        self.closures = roads.closure_checkpoint();
        self.payroll =
            PayrollCheckpoint::capture(&claims, &accounts, &wallets).map_err(|_| InvalidFrame)?;
        Ok(self)
    }
}

fn roads(closures: &RoadClosureCheckpoint) -> Result<RoadNetwork, RegionalSupplyFileError> {
    let mut network = RoadNetwork::default();
    network
        .restore_closures(closures)
        .map_err(RegionalSupplyError::Road)?;
    Ok(network)
}

fn verified_path(path: &Path) -> Result<PathBuf, RegionalSupplyFileError> {
    let name = path.file_name().ok_or(InvalidFrame)?.as_encoded_bytes();
    if name
        .get(..STAGE_PREFIX.len())
        .is_some_and(|p| p.eq_ignore_ascii_case(STAGE_PREFIX))
    {
        return Err(InvalidFrame);
    }
    std::path::absolute(path).map_err(|e| command_checkpoint::CheckpointError::Io(e).into())
}

fn load(path: &Path) -> Result<Vec<u8>, RegionalSupplyFileError> {
    let metadata =
        std::fs::symlink_metadata(path).map_err(command_checkpoint::CheckpointError::Io)?;
    if !metadata.file_type().is_file() {
        return Err(InvalidFrame);
    }
    let stored = command_checkpoint::load(path)?;
    if !stored.receipts.is_empty() {
        return Err(UnexpectedReceipts);
    }
    Ok(stored.state)
}

fn encode(state: &PairedMarketSnapshot) -> Result<Vec<u8>, RegionalSupplyFileError> {
    let central = disk::encode(
        &RegionalSupplyCheckpoint {
            branch: MarketBranch::Central,
            closures: state.closures.clone(),
            farm: state.farm,
            market: state.markets[0],
            blocked_periods: state.phase.blocked_periods,
        },
        Some(state.phase.last_period),
    );
    let payroll = state.payroll.encode_v1().map_err(|_| InvalidFrame)?;
    let mut bytes = Vec::new();
    bytes.extend_from_slice(MAGIC);
    bytes.extend_from_slice(&state.phase.observed_through.to_le_bytes());
    bytes.push(
        u8::from(state.policy.farm_open)
            | u8::from(state.policy.central_open) << 1
            | u8::from(state.policy.east_open) << 2,
    );
    bytes.extend_from_slice(
        &u16::try_from(central.len())
            .map_err(|_| InvalidFrame)?
            .to_le_bytes(),
    );
    bytes.extend_from_slice(
        &u32::try_from(payroll.len())
            .map_err(|_| InvalidFrame)?
            .to_le_bytes(),
    );
    let east = state.markets[1];
    // Single authority for East cash and posting sequence: the payroll row.
    bytes.extend_from_slice(&east.stock.to_le_bytes());
    bytes.extend_from_slice(&east.price.to_le_bytes());
    bytes.extend_from_slice(&east.sales.to_le_bytes());
    bytes.extend_from_slice(&central);
    bytes.extend_from_slice(&payroll);
    bytes.extend(state.assignments.iter().map(|firm| match firm {
        None => 0,
        Some(Firm::Farm) => 1,
        Some(Firm::Clinic) => 2,
        Some(Firm::Market) => 3,
        Some(Firm::EastMarket) => 4,
    }));
    Ok(bytes)
}

fn field<const N: usize>(data: &mut &[u8]) -> Result<[u8; N], RegionalSupplyFileError> {
    let (a, rest) = data.split_first_chunk().ok_or(InvalidFrame)?;
    *data = rest;
    Ok(*a)
}

fn decode(data: &[u8]) -> Result<PairedMarketSnapshot, RegionalSupplyFileError> {
    let mut data = data.strip_prefix(MAGIC).ok_or(InvalidFrame)?;
    let observed_through = u64::from_le_bytes(field(&mut data)?);
    let [flags] = field(&mut data)?;
    if flags & !7 != 0 {
        return Err(InvalidFrame);
    }
    let central_len = usize::from(u16::from_le_bytes(field(&mut data)?));
    let payroll_len =
        usize::try_from(u32::from_le_bytes(field(&mut data)?)).map_err(|_| InvalidFrame)?;
    let east_stock = u64::from_le_bytes(field(&mut data)?);
    let east_price = u16::from_le_bytes(field(&mut data)?);
    let east_sales = u64::from_le_bytes(field(&mut data)?);
    let (central_data, rest) = data.split_at_checked(central_len).ok_or(InvalidFrame)?;
    let (payroll_data, assignments) = rest.split_at_checked(payroll_len).ok_or(InvalidFrame)?;
    let (central, last_period) = disk::decode(central_data)?;
    if central.branch != MarketBranch::Central {
        return Err(InvalidFrame);
    }
    let payroll = PayrollCheckpoint::decode_v1(payroll_data).map_err(|_| InvalidFrame)?;
    let [_, east] = payroll.accounts.as_slice() else {
        return Err(InvalidFrame);
    };
    if assignments.len() != payroll.wallets.len() {
        return Err(InvalidFrame);
    }
    let assignments = assignments
        .iter()
        .map(|code| {
            Ok(match code {
                0 => None,
                1 => Some(Firm::Farm),
                2 => Some(Firm::Clinic),
                3 => Some(Firm::Market),
                4 => Some(Firm::EastMarket),
                _ => return Err(InvalidFrame),
            })
        })
        .collect::<Result<_, _>>()?;
    PairedMarketSnapshot {
        phase: PairedMarketPhase {
            last_period: last_period.ok_or(InvalidFrame)?,
            observed_through,
            blocked_periods: central.blocked_periods,
        },
        policy: PairedMarketPolicy {
            farm_open: flags & 1 != 0,
            central_open: flags & 2 != 0,
            east_open: flags & 4 != 0,
        },
        closures: central.closures,
        farm: central.farm,
        markets: [
            central.market,
            FoodMarket {
                cash: east.account.cash,
                stock: east_stock,
                price: east_price,
                ledger_seq: east.account.ledger_seq,
                sales: east_sales,
            },
        ],
        payroll,
        assignments,
    }
    .validated()
}

fn encode_owner(
    economy: &PairedMarketSnapshot,
    customers: Option<&PairedCustomerState>,
) -> Result<Vec<u8>, RegionalSupplyFileError> {
    let base = encode(economy)?;
    let Some(customers) = customers else {
        return Ok(base);
    };
    let mut bytes = Vec::new();
    let households = customers.household_trust().is_some();
    let public = customers.public_food_aid().is_some();
    bytes.extend_from_slice(if public {
        WITH_PUBLIC_AID
    } else if households {
        WITH_HOUSEHOLDS
    } else {
        WITH_CUSTOMERS
    });
    bytes.extend_from_slice(
        &u32::try_from(base.len())
            .map_err(|_| InvalidFrame)?
            .to_le_bytes(),
    );
    bytes.extend_from_slice(&base);
    if public {
        bytes.push(u8::from(households));
    }
    customers.encode_into(&mut bytes, economy)?;
    waiting_seal::wrap(bytes, customers.waiting_seal())
}

fn decode_owner(
    data: &[u8],
) -> Result<(PairedMarketSnapshot, Option<PairedCustomerState>), RegionalSupplyFileError> {
    let (data, seal) = waiting_seal::unwrap(data)?;
    let (mut data, legacy_households, with_public) =
        if let Some(record) = data.strip_prefix(WITH_PUBLIC_AID) {
            (record, false, true)
        } else if let Some(record) = data.strip_prefix(WITH_HOUSEHOLDS) {
            (record, true, false)
        } else if let Some(record) = data.strip_prefix(WITH_CUSTOMERS) {
            (record, false, false)
        } else {
            if seal.is_some() {
                return Err(InvalidFrame);
            }
            return Ok((decode(data)?, None));
        };
    let len = usize::try_from(u32::from_le_bytes(field(&mut data)?)).map_err(|_| InvalidFrame)?;
    let (base, mut service) = data.split_at_checked(len).ok_or(InvalidFrame)?;
    let base = decode(base)?;
    let with_households = if with_public {
        match field::<1>(&mut service)?[0] {
            0 => false,
            1 => true,
            _ => return Err(InvalidFrame),
        }
    } else {
        legacy_households
    };
    let customers =
        PairedCustomerState::decode(service, &base, with_households, with_public, seal)?;
    Ok((base, Some(customers)))
}
