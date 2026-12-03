//! Shared food waiting age, independent market slots and resident-funded sales.
use super::{
    InvalidFrame, PairedMarketFile, PairedMarketSnapshot, RegionalSupplyFileError, StalePeriod,
    field, waiting_seal::WaitingSeal,
};
use crate::food_queue::{
    FoodAid, FoodBuyer, FoodFrame, FoodHousehold, FoodQueue, MAX_ACCOUNT_VALUE,
    fiscal::{FiscalCheckpoint, FiscalLedger},
};
use std::collections::BTreeMap;

const MAX_SERVICE_TIME: f64 = 9_007_199_254_740_991.0 / 8.0;
const WAIT_ROW_BYTES: usize = 4 + 8;
const PUBLIC_RECORD_BYTES: usize = 6 * 8;
const DAY: u64 = 86_400;
const ALLOWANCE: u64 = 120;
const TREASURY_RESERVE: u64 = 120;

#[derive(Debug, Clone, PartialEq)]
pub struct PairedCustomerState {
    observed_through: f64,
    tick: u64,
    hunger: Vec<u8>,
    waiting: BTreeMap<usize, f64>,
    seal: Option<WaitingSeal>,
    households: Option<Households>,
    public: Option<PairedPublicAid>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PairedPublicAid {
    /// Canonical public cash and sequence; not another service treasury.
    pub fiscal: FiscalCheckpoint,
    pub budget_day: u64,
    pub spent: u64,
}

impl PairedPublicAid {
    fn valid(self, economy: &PairedMarketSnapshot) -> bool {
        self.spent <= ALLOWANCE
            && self.budget_day <= economy.phase.last_period / DAY
            && FiscalLedger::from_checkpoint(self.fiscal, economy.phase.last_period).is_ok()
            && self.fiscal.ledger_seq >= economy.markets.iter().map(|m| m.ledger_seq).sum()
    }

    fn post_sequences(
        &mut self,
        before: &PairedMarketSnapshot,
        after: &PairedMarketSnapshot,
    ) -> Result<(), RegionalSupplyFileError> {
        let added = after
            .markets
            .iter()
            .zip(&before.markets)
            .try_fold(0_u64, |sum, (now, old)| {
                sum.checked_add(now.ledger_seq.checked_sub(old.ledger_seq)?)
            })
            .ok_or(InvalidFrame)?;
        self.fiscal.ledger_seq = self
            .fiscal
            .ledger_seq
            .checked_add(added)
            .filter(|&value| value <= MAX_ACCOUNT_VALUE)
            .ok_or(InvalidFrame)?;
        Ok(())
    }

    fn covers(self, need: u32) -> bool {
        u64::from(need) <= ALLOWANCE - self.spent
            && u64::from(need) <= self.fiscal.treasury.saturating_sub(TREASURY_RESERVE)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Households {
    /// One bond per complete XOR pair. The odd final resident has no partner.
    trust: Vec<u8>,
    transferred: u64,
}

impl PairedCustomerState {
    pub fn tick(&self) -> u64 {
        self.tick
    }
    pub fn observed_through(&self) -> f64 {
        self.observed_through
    }
    pub fn hunger(&self) -> &[u8] {
        &self.hunger
    }
    pub fn waiting(&self) -> &BTreeMap<usize, f64> {
        &self.waiting
    }

    pub(super) fn waiting_seal(&self) -> Option<&WaitingSeal> {
        self.seal.as_ref()
    }

    pub(super) fn clear_waiting_seal(&mut self) {
        self.seal = None;
    }

    pub fn household_trust(&self) -> Option<&[u8]> {
        self.households
            .as_ref()
            .map(|households| households.trust.as_slice())
    }

    /// Total resident-to-resident food assistance since household funding
    /// was attached. No public aid or other transfer kinds are counted.
    pub fn household_transferred(&self) -> Option<u64> {
        self.households
            .as_ref()
            .map(|households| households.transferred)
    }

    fn partner(&self, slot: usize, wallets: &[u16]) -> Option<FoodHousehold> {
        let bond = *self.household_trust()?.get(slot / 2)?;
        let partner_wallet = *wallets.get(slot ^ 1)?;
        Some(FoodHousehold {
            partner_wallet,
            trust: bond,
        })
    }

    pub(super) fn can_access(
        &self,
        market: crate::food_queue::FoodMarket,
        slot: usize,
        wallets: &[u16],
    ) -> bool {
        let available = u32::from(wallets[slot])
            + self
                .partner(slot, wallets)
                .filter(|pair| pair.trust >= 30)
                .map_or(0, |pair| u32::from(pair.partner_wallet));
        let need = u32::from(market.price).saturating_sub(available);
        need == 0
            || (market.stock != 0
                && self.hunger[slot] >= 90
                && self.public.is_some_and(|public| public.covers(need)))
    }

    #[cfg(all(feature = "behavior", feature = "social"))]
    pub(super) fn abandon_wait_if_redirected(&mut self, slot: usize) {
        self.waiting.remove(&slot);
        self.clear_waiting_seal();
    }

    pub fn public_food_aid(&self) -> Option<PairedPublicAid> {
        self.public
    }

    pub(super) fn post_economic_period(
        &mut self,
        before: &PairedMarketSnapshot,
        after: &PairedMarketSnapshot,
    ) -> Result<(), RegionalSupplyFileError> {
        if let Some(public) = self.public.as_mut() {
            public.post_sequences(before, after)?;
            let day = after.phase.last_period / DAY;
            if day > public.budget_day {
                public.budget_day = day;
                public.spent = 0;
            }
        }
        Ok(())
    }

    fn valid(&self, economy: &PairedMarketSnapshot) -> bool {
        let population = economy.payroll.wallets.len();
        (0.0..=MAX_SERVICE_TIME).contains(&self.observed_through)
            && self.hunger.len() == population
            && self.hunger.iter().all(|&value| value <= 100)
            && self.waiting.iter().all(|(&slot, &since)| {
                slot < population && (0.0..=self.observed_through).contains(&since)
            })
            && self
                .seal
                .as_ref()
                .is_none_or(|seal| seal.valid(&self.waiting))
            && self.households.as_ref().is_none_or(|households| {
                households.trust.len() == population / 2
                    && households.trust.iter().all(|&value| value <= 100)
                    && households.transferred <= MAX_ACCOUNT_VALUE
            })
            && self.public.is_none_or(|public| public.valid(economy))
    }

    pub(super) fn encode_into(
        &self,
        output: &mut Vec<u8>,
        economy: &PairedMarketSnapshot,
    ) -> Result<(), RegionalSupplyFileError> {
        if !self.valid(economy) {
            return Err(InvalidFrame);
        }
        output.extend_from_slice(&self.observed_through.to_le_bytes());
        output.extend_from_slice(&self.tick.to_le_bytes());
        output.extend_from_slice(
            &u32::try_from(self.waiting.len())
                .map_err(|_| InvalidFrame)?
                .to_le_bytes(),
        );
        output.extend_from_slice(&self.hunger);
        for (&slot, &since) in &self.waiting {
            output.extend_from_slice(&u32::try_from(slot).map_err(|_| InvalidFrame)?.to_le_bytes());
            output.extend_from_slice(&since.to_le_bytes());
        }
        if let Some(households) = &self.households {
            output.extend_from_slice(&households.transferred.to_le_bytes());
            output.extend_from_slice(&households.trust);
        }
        if let Some(public) = self.public {
            for field in [
                public.budget_day,
                public.spent,
                public.fiscal.assessed_day,
                public.fiscal.treasury,
                public.fiscal.revenue,
                public.fiscal.ledger_seq,
            ] {
                output.extend_from_slice(&field.to_le_bytes());
            }
        }
        Ok(())
    }

    pub(super) fn decode(
        mut data: &[u8],
        economy: &PairedMarketSnapshot,
        with_households: bool,
        with_public: bool,
        seal: Option<WaitingSeal>,
    ) -> Result<Self, RegionalSupplyFileError> {
        let population = economy.payroll.wallets.len();
        let observed_through = f64::from_le_bytes(field(&mut data)?);
        let tick = u64::from_le_bytes(field(&mut data)?);
        let count =
            usize::try_from(u32::from_le_bytes(field(&mut data)?)).map_err(|_| InvalidFrame)?;
        let household_len = if with_households {
            8 + population / 2
        } else {
            0
        };
        let public_len = if with_public { PUBLIC_RECORD_BYTES } else { 0 };
        if count > population
            || data.len() != population + count * WAIT_ROW_BYTES + household_len + public_len
        {
            return Err(InvalidFrame);
        }
        let (hunger, mut entries) = data.split_at(population);
        let mut waiting = BTreeMap::new();
        for _ in 0..count {
            let slot = usize::try_from(u32::from_le_bytes(field(&mut entries)?))
                .map_err(|_| InvalidFrame)?;
            let since = f64::from_le_bytes(field(&mut entries)?);
            if waiting.insert(slot, since).is_some() {
                return Err(InvalidFrame);
            }
        }
        let households = if with_households {
            Some(Households {
                transferred: u64::from_le_bytes(field(&mut entries)?),
                trust: {
                    let (trust, rest) = entries.split_at(population / 2);
                    entries = rest;
                    trust.to_vec()
                },
            })
        } else {
            None
        };
        let public = if with_public {
            Some(PairedPublicAid {
                budget_day: u64::from_le_bytes(field(&mut entries)?),
                spent: u64::from_le_bytes(field(&mut entries)?),
                fiscal: FiscalCheckpoint {
                    assessed_day: u64::from_le_bytes(field(&mut entries)?),
                    treasury: u64::from_le_bytes(field(&mut entries)?),
                    revenue: u64::from_le_bytes(field(&mut entries)?),
                    ledger_seq: u64::from_le_bytes(field(&mut entries)?),
                },
            })
        } else {
            None
        };
        let state = Self {
            observed_through,
            tick,
            hunger: hunger.to_vec(),
            waiting,
            seal,
            households,
            public,
        };
        if !state.valid(economy) {
            return Err(InvalidFrame);
        }
        Ok(state)
    }
}

/// Geometry/arrival checks are external. Candidates are stable resident slots
/// and must be disjoint across the two markets, regardless of operating flags.
pub struct PairedCustomerFrame<'a> {
    pub tick: u64,
    pub now: f64,
    pub central_arrivals: &'a [usize],
    pub east_arrivals: &'a [usize],
}

#[derive(Debug, Clone, PartialEq)]
pub struct PairedCustomerReport {
    pub central_served: Vec<usize>,
    pub east_served: Vec<usize>,
    pub central_wait_seconds: f64,
    pub east_wait_seconds: f64,
    pub abandoned: usize,
}

impl PairedMarketFile {
    pub fn customers(&self) -> Option<&PairedCustomerState> {
        self.customers.as_ref()
    }

    /// Attach local-wallet service once; an existing FIFO is never reset.
    /// Resident-funded household assistance is an independent opt-in;
    /// public subsidy is absent until its fiscal owner is transferred.
    pub fn attach_customers(
        &mut self,
        through_tick: u64,
        through_time: f64,
        hunger: &[u8],
    ) -> Result<(), RegionalSupplyFileError> {
        self.attach_customer_state(through_tick, through_time, hunger, BTreeMap::new(), None)
    }

    pub(in crate::food_queue::regional_supply::paired_period) fn attach_customer_state(
        &mut self,
        through_tick: u64,
        through_time: f64,
        hunger: &[u8],
        waiting: BTreeMap<usize, f64>,
        seal: Option<WaitingSeal>,
    ) -> Result<(), RegionalSupplyFileError> {
        if self.customers.is_some() || hunger.len() != self.state.payroll.wallets.len() {
            return Err(InvalidFrame);
        }
        self.commit_all(
            self.state.clone(),
            Some(PairedCustomerState {
                observed_through: through_time,
                tick: through_tick,
                hunger: hunger.to_vec(),
                waiting,
                seal,
                households: None,
                public: None,
            }),
        )
    }

    /// Turn on same-wallet-column household assistance for existing customers.
    /// Trust is supplied once for each complete stable XOR pair. Upgrading
    /// publishes the prior frontier, wallets and wait ages unchanged.
    pub fn attach_household_funding(
        &mut self,
        trust: &[u8],
    ) -> Result<(), RegionalSupplyFileError> {
        let mut customers = self.customers.clone().ok_or(InvalidFrame)?;
        if customers.households.is_some() || trust.len() != self.state.payroll.wallets.len() / 2 {
            return Err(InvalidFrame);
        }
        customers.households = Some(Households {
            trust: trust.to_vec(),
            transferred: 0,
        });
        self.commit_all(self.state.clone(), Some(customers))
    }

    /// Transfer the single fiscal owner into the paired checkpoint. The
    /// previous caller must stop posting against that treasury or making
    /// independent copies. This scope posts only paired activity; it does
    /// not create public cash, tax, run external expenses or rescue firms.
    /// An absent historical day starts on the current paired fiscal day
    /// without clearing the supplied spent allowance.
    pub fn attach_public_food_aid(
        &mut self,
        fiscal: FiscalLedger,
        budget_day: Option<u64>,
        spent: u64,
    ) -> Result<(), RegionalSupplyFileError> {
        let mut customers = self.customers.clone().ok_or(InvalidFrame)?;
        if customers.public.is_some() {
            return Err(InvalidFrame);
        }
        customers.public = Some(PairedPublicAid {
            fiscal: fiscal.checkpoint(),
            budget_day: budget_day.unwrap_or(self.state.phase.last_period / DAY),
            spent,
        });
        self.commit_all(self.state.clone(), Some(customers))
    }

    /// Post real purchases from the authoritative payroll wallets; update
    /// each receiving market's cash and its matching wage-ledger mirror.
    /// A trusted household may cover the exact deficit, using the partner's
    /// *current* staged wallet after any earlier sale in either outlet.
    /// Sharing one wait age is essential when a resident reaches another
    /// outlet. Source closure removes service capacity, not that resident's
    /// wait age if they are independently eligible at the other market.
    /// A frame must advance its tick; repeated or stale inputs never charge.
    pub fn serve_customers(
        &mut self,
        input: PairedCustomerFrame<'_>,
    ) -> Result<PairedCustomerReport, RegionalSupplyFileError> {
        if self.travel.is_some() {
            return Err(InvalidFrame);
        }
        self.serve_customers_from(self.state.clone(), input, None)
    }

    pub(in crate::food_queue::regional_supply::paired_period) fn serve_customers_from(
        &mut self,
        mut next: PairedMarketSnapshot,
        input: PairedCustomerFrame<'_>,
        travel: Option<super::travel::TravelRecord>,
    ) -> Result<PairedCustomerReport, RegionalSupplyFileError> {
        if travel.is_some() != self.travel.is_some() {
            return Err(InvalidFrame);
        }
        let mut customers = self.customers.clone().ok_or(InvalidFrame)?;
        if input.tick <= customers.tick || input.now < customers.observed_through {
            return Err(StalePeriod);
        }
        if !(0.0..=MAX_SERVICE_TIME).contains(&input.now) {
            return Err(InvalidFrame);
        }
        let population = next.payroll.wallets.len();
        let mut seen = vec![0u8; population];
        let mut eligible = [Vec::new(), Vec::new()];
        for (branch, arrivals) in [input.central_arrivals, input.east_arrivals]
            .into_iter()
            .enumerate()
        {
            for &slot in arrivals {
                let found = seen.get_mut(slot).ok_or(InvalidFrame)?;
                if std::mem::replace(found, 1) != 0 {
                    return Err(InvalidFrame);
                }
                let open = [next.policy.central_open, next.policy.east_open][branch]
                    && !next.payroll.accounts[branch].liquidating;
                let access =
                    customers.can_access(next.markets[branch], slot, &next.payroll.wallets);
                if open && customers.hunger[slot] >= 50 && access {
                    eligible[branch].push(slot);
                    *found = 2;
                }
            }
        }
        let mut next_waits = BTreeMap::new();
        let mut served = [Vec::new(), Vec::new()];
        let mut waited = [0.0; 2];
        let frame = FoodFrame {
            now: input.now,
            previous: customers.observed_through,
            tick: input.tick,
            population,
        };
        // Same order as the archived service path. Each market gets its own
        // throughput, but both see the sole published set of wallets.
        // A transient transaction view is discarded unless the sole
        // fiscal/wallet/stock/FIFO replacement commits together.
        let mut posting = FoodAid {
            treasury: customers.public.map_or(0, |public| public.fiscal.treasury),
            spent: customers.public.map_or(ALLOWANCE, |public| public.spent),
            household_transfers: customers.household_transferred().unwrap_or_default(),
        };
        for branch in [1, 0] {
            let arrivals = &eligible[branch];
            let older: Vec<_> = arrivals
                .iter()
                .filter_map(|&slot| customers.waiting.get(&slot).map(|&time| (slot, time)))
                .collect();
            let mut queue = FoodQueue::default();
            queue
                .restore_waiting(population, input.now, &older)
                .map_err(|_| InvalidFrame)?;
            let market = &mut next.markets[branch];
            let report = queue
                .serve(frame, arrivals, |slot| {
                    let mut buyer = FoodBuyer {
                        wallet: next.payroll.wallets[slot],
                        hunger: customers.hunger[slot],
                    };
                    let mut household = customers.partner(slot, &next.payroll.wallets);
                    if !market.serve_buyer(&mut buyer, household.as_mut(), &mut posting, true) {
                        return false;
                    }
                    next.payroll.wallets[slot] = buyer.wallet;
                    customers.hunger[slot] = buyer.hunger;
                    if let Some(pair) = household {
                        next.payroll.wallets[slot ^ 1] = pair.partner_wallet;
                        // partner() only yields a complete, validated pair.
                        if let Some(funding) = customers.households.as_mut() {
                            funding.trust[slot / 2] = pair.trust;
                        }
                    }
                    true
                })
                .map_err(|_| InvalidFrame)?;
            let debtor = &mut next.payroll.accounts[branch].account;
            debtor.cash = market.cash;
            debtor.ledger_seq = market.ledger_seq;
            served[branch] = report.served;
            waited[branch] = report.wait_seconds;
            next_waits.extend(queue.waiting());
        }
        let abandoned = customers
            .waiting
            .keys()
            .filter(|&&slot| seen[slot] != 2)
            .count();
        if let Some(funding) = customers.households.as_mut() {
            funding.transferred = posting.household_transfers;
        }
        if let Some(public) = customers.public.as_mut() {
            public.post_sequences(&self.state, &next)?;
            public.fiscal.treasury = posting.treasury;
            public.spent = posting.spent;
        }
        customers.waiting = next_waits;
        customers.clear_waiting_seal();
        customers.tick = input.tick;
        customers.observed_through = input.now;
        self.commit_travel(next, Some(customers), self.production, travel)?;
        let [central_served, east_served] = served;
        Ok(PairedCustomerReport {
            central_served,
            east_served,
            central_wait_seconds: waited[0],
            east_wait_seconds: waited[1],
            abandoned,
        })
    }
}
