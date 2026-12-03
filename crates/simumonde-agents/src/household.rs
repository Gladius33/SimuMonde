//! Abstract household links between stable paired population slots.

use crate::LegacyPopulation;

impl LegacyPopulation {
    /// The other slot in this pair, or none for an invalid/unpaired slot.
    pub fn household_partner(&self, slot: usize) -> Option<usize> {
        let partner = slot ^ 1;
        (slot < self.count() && partner < self.count()).then_some(partner)
    }

    /// The shared bounded bond, symmetric for the two members.
    pub fn household_bond(&self, slot: usize) -> Option<u8> {
        self.household_partner(slot)
            .map(|_| self.household_trust[slot / 2])
    }

    /// Partner-home preference for an already selected Social activity.
    #[cfg(all(feature = "navigation", feature = "behavior"))]
    pub(crate) fn social_visit_partner(&self, slot: usize) -> Option<usize> {
        self.household_partner(slot)
            .filter(|_| self.household_bond(slot).is_some_and(|bond| bond >= 75))
    }

    /// Apply a signed change to the shared bond. Returns false only if no
    /// valid pair exists (a successful clamped change can leave it unchanged).
    pub fn adjust_household_bond(&mut self, slot: usize, delta: i32) -> bool {
        let Some(old) = self.household_bond(slot) else {
            return false;
        };
        self.household_trust[slot / 2] = i32::from(old).saturating_add(delta).clamp(0, 100) as u8;
        true
    }

    /// Buy one unit using this resident's actual wallet and paired household.
    /// The partner is derived from the stable slot, never provided by the caller.
    /// A rejected purchase changes neither population nor the two accounts.
    /// This does not change hunger, write a journal, or schedule a service;
    /// the caller supplies the targeted market, its open status and the aid account.
    #[cfg(all(feature = "economy", feature = "physiology"))]
    pub fn buy_food(
        &mut self,
        slot: usize,
        market: &mut crate::food_queue::FoodMarket,
        aid: &mut crate::food_queue::FoodAid,
        open: bool,
    ) -> bool {
        self.transact_food(slot, market, aid, open, false)
    }

    #[cfg(feature = "legacy-full")]
    pub(crate) fn serve_household_food(
        &mut self,
        slot: usize,
        market: &mut crate::food_queue::FoodMarket,
        aid: &mut crate::food_queue::FoodAid,
    ) -> bool {
        self.transact_food(slot, market, aid, true, true)
    }

    #[cfg(all(feature = "economy", feature = "physiology"))]
    fn transact_food(
        &mut self,
        slot: usize,
        market: &mut crate::food_queue::FoodMarket,
        aid: &mut crate::food_queue::FoodAid,
        open: bool,
        serve: bool,
    ) -> bool {
        use crate::food_queue::{FoodBuyer, FoodHousehold};

        let Some(&wallet) = self.wallet.get(slot) else {
            return false;
        };
        let mut buyer = FoodBuyer {
            wallet,
            hunger: self.hunger[slot],
        };
        let partner = self.household_partner(slot);
        let mut household = partner.map(|partner| FoodHousehold {
            partner_wallet: self.wallet[partner],
            trust: self.household_trust[slot / 2],
        });
        let purchased = if serve {
            market.serve_buyer(&mut buyer, household.as_mut(), aid, open)
        } else {
            market.purchase(&mut buyer, household.as_mut(), aid, open)
        };
        if !purchased {
            return false;
        }
        self.wallet[slot] = buyer.wallet;
        self.hunger[slot] = buyer.hunger;
        if let (Some(partner), Some(household)) = (partner, household) {
            self.wallet[partner] = household.partner_wallet;
            self.household_trust[slot / 2] = household.trust;
        }
        true
    }

    /// Actual social progress has already been calculated after movement.
    /// The paired agent must be within the historical meeting radius.
    #[cfg(feature = "navigation")]
    pub(crate) fn record_household_meeting(&mut self, slot: usize, social_delta: i32) {
        if social_delta <= 0 {
            return;
        }
        let Some(partner) = self.household_partner(slot) else {
            return;
        };
        let dx = f64::from(self.x[slot]) - f64::from(self.x[partner]);
        let dy = f64::from(self.y[slot]) - f64::from(self.y[partner]);
        if dx * dx + dy * dy <= 18.0 * 18.0 {
            self.adjust_household_bond(slot, social_delta);
        }
    }
}

#[cfg(all(test, feature = "navigation"))]
mod tests {
    use super::*;
    use crate::needs::ActivityContext;

    fn social_context(socialising_at_destination: bool) -> ActivityContext {
        ActivityContext {
            resting_at_destination: false,
            socialising_at_destination,
        }
    }

    #[test]
    fn v04126_household_meeting_observations_match() {
        let fixture = include_str!("../../../fixtures/household-meetings-v0.4.126.tsv");
        let parse_bond = |value: &str| {
            if value == "-" {
                None
            } else {
                Some(value.parse::<u8>().unwrap())
            }
        };
        let mut cases = 0;
        for line in fixture.lines().skip(1) {
            let fields: Vec<_> = line.split('\t').collect();
            let slot: usize = fields[2].parse().unwrap();
            let partner = slot ^ 1;
            let mut p = LegacyPopulation::new(fields[1].parse().unwrap(), 1).unwrap();
            p.x[slot] = 100.0;
            p.y[slot] = 100.0;
            p.social[slot] = 50;
            if let Some(bond) = parse_bond(fields[6]) {
                p.x[partner] = fields[3].parse().unwrap();
                p.y[partner] = 100.0;
                assert!(p.adjust_household_bond(slot, i32::from(bond) - 60));
            }
            p.advance_needs(
                slot,
                28_800.0 + fields[4].parse::<f64>().unwrap(),
                social_context(fields[5] == "1"),
            )
            .unwrap();
            assert_eq!(
                p.household_bond(slot),
                parse_bond(fields[7]),
                "{}",
                fields[0]
            );
            assert_eq!(
                p.household_bond(partner),
                parse_bond(fields[8]),
                "{}",
                fields[0]
            );
            cases += 1;
        }
        assert_eq!(cases, 9);
    }

    #[test]
    fn case_224_actual_meeting_then_departure_changes_the_link_once() {
        let mut p = LegacyPopulation::new(2, 1).unwrap();
        p.x.fill(100.0);
        p.y.fill(100.0);
        p.social[0] = 50;
        p.advance_needs(0, 28_980.0, social_context(true)).unwrap();
        assert_eq!(p.household_bond(0), Some(61));
        p.x[1] = 500.0;
        p.advance_needs(0, 29_160.0, social_context(true)).unwrap();
        assert_eq!(p.household_bond(0), Some(61));
        assert_eq!(p.household_bond(1), Some(61));
    }
}

#[cfg(test)]
mod pairing_tests {
    use super::*;

    #[test]
    fn valid_pairs_share_saturating_changes_and_odd_singletons_stay_unpaired() {
        let mut p = LegacyPopulation::new(3, 1).unwrap();
        assert!(p.adjust_household_bond(1, i32::MIN));
        assert_eq!(p.household_bond(0), Some(0));
        assert!(p.adjust_household_bond(0, i32::MAX));
        assert_eq!(p.household_bond(1), Some(100));
        assert!(!p.adjust_household_bond(2, 10));
        assert!(!p.adjust_household_bond(usize::MAX, 10));
        assert_eq!(p.household_bond(2), None);
        assert_eq!(p.household_bond(3), None);
    }
}

const DEFAULT_BOND: u8 = 60;
const HOUSEHOLD_V1: &[u8; 8] = b"SMHOLD01";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HouseholdRestoreError {
    Format,
    Population,
    Bond,
}

impl LegacyPopulation {
    /// Standalone V1 household section: magic, little-endian population
    /// size, and ceil(population/2) bond bytes. The unpaired final slot has
    /// no visible bond, but retain its stored value for exact round trips.
    /// This does not serialize the world or other social/agent columns.
    pub fn household_checkpoint(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(HOUSEHOLD_V1.len() + 4 + self.household_trust.len());
        bytes.extend_from_slice(HOUSEHOLD_V1);
        bytes.extend_from_slice(&(self.count() as u32).to_le_bytes());
        bytes.extend_from_slice(&self.household_trust);
        bytes
    }

    /// Restore a V1 section atomically. Bind historical pairs to the
    /// receiving population size even when adjacent sizes have equal row counts.
    pub fn restore_household_checkpoint(
        &mut self,
        bytes: &[u8],
    ) -> Result<(), HouseholdRestoreError> {
        let body = bytes
            .strip_prefix(HOUSEHOLD_V1)
            .ok_or(HouseholdRestoreError::Format)?;
        let (size, bonds) = body
            .split_first_chunk::<4>()
            .ok_or(HouseholdRestoreError::Format)?;
        if u32::from_le_bytes(*size) as usize != self.count() {
            return Err(HouseholdRestoreError::Population);
        }
        if bonds.len() != self.household_trust.len() {
            return Err(HouseholdRestoreError::Format);
        }
        if bonds.iter().any(|&value| value > 100) {
            return Err(HouseholdRestoreError::Bond);
        }
        self.household_trust.copy_from_slice(bonds);
        Ok(())
    }

    /// Import just the historical numeric household column. Explicit absence
    /// (older saves) restores every bond to 60. A present column must be
    /// complete and every value a whole number in 0..=100. No JSON or other
    /// World fields are consumed by this adapter.
    pub fn restore_historical_household_bonds(
        &mut self,
        values: Option<&[f64]>,
    ) -> Result<(), HouseholdRestoreError> {
        let Some(values) = values else {
            self.household_trust.fill(DEFAULT_BOND);
            return Ok(());
        };
        if values.len() != self.household_trust.len() {
            return Err(HouseholdRestoreError::Population);
        }
        if values
            .iter()
            .any(|&value| !(0.0..=100.0).contains(&value) || value.fract() != 0.0)
        {
            return Err(HouseholdRestoreError::Bond);
        }
        for (bond, &value) in self.household_trust.iter_mut().zip(values) {
            *bond = value as u8;
        }
        Ok(())
    }
}

#[cfg(all(test, feature = "legacy-full"))]
mod purchase_tests {
    use crate::LegacyPopulation;
    use crate::food_queue::{FoodAid, FoodMarket};
    use crate::mobility::MobilityWorld;
    use crate::road::RoadNetwork;

    #[test]
    fn v04126_household_food_purchase_commits_population_owned_columns() {
        // Observed with World.buyFood on the checked v0.4.126 archive. See fixture.
        let fixture = include_str!("../../../fixtures/household-food-v0.4.126.tsv");
        for row in fixture.lines().skip(1) {
            let (label, raw) = row.split_once('\t').unwrap();
            let v: Vec<u64> = raw.split('\t').map(|s| s.parse().unwrap()).collect();
            let [
                slot,
                w0,
                w1,
                w2,
                trust,
                stock,
                ledger,
                ok,
                ew0,
                ew1,
                ew2,
                etrust,
                estock,
                ecash,
                esales,
                etransfers,
                eseq,
                ehunger,
                total_delta,
            ] = v.try_into().unwrap();
            let slot = slot as usize;
            let mut p = LegacyPopulation::new(3, 1).unwrap();
            p.wallet.copy_from_slice(&[w0 as u16, w1 as u16, w2 as u16]);
            p.hunger.fill(50);
            p.adjust_household_bond(0, trust as i32 - 60);
            let initial_total = w0 + w1 + w2 + 1_000;
            let mut market = FoodMarket {
                stock,
                price: 3,
                cash: 0,
                sales: 0,
                ledger_seq: ledger,
            };
            let mut aid = FoodAid {
                treasury: 1_000,
                spent: 0,
                household_transfers: 0,
            };
            assert_eq!(
                p.buy_food(slot, &mut market, &mut aid, true),
                ok != 0,
                "{label}"
            );
            assert_eq!(p.wallet(), [ew0 as u16, ew1 as u16, ew2 as u16], "{label}");
            assert_eq!(p.household_bond(0), Some(etrust as u8), "{label}");
            assert_eq!(p.household_bond(1), Some(etrust as u8), "{label}");
            assert_eq!(p.household_bond(2), None, "{label}");
            assert_eq!(
                (market.stock, market.cash, market.sales, market.ledger_seq),
                (estock, ecash, esales, eseq),
                "{label}"
            );
            assert_eq!(aid.household_transfers, etransfers, "{label}");
            assert_eq!(u64::from(p.hunger[slot]), ehunger, "{label}");
            assert_eq!(
                p.wallet().iter().map(|&v| u64::from(v)).sum::<u64>() + market.cash + aid.treasury,
                initial_total + total_delta,
                "{label}"
            );
        }
        assert_eq!(fixture.lines().count(), 9);
    }

    #[test]
    fn scheduled_owner_exposes_purchase_without_clock_or_motion() {
        let road = RoadNetwork::default();
        let mut world = MobilityWorld::new(3, 1, road, &[]).unwrap();
        let before = world.mobility().population().wallet().to_vec();
        let clock = (world.time(), world.tick());
        let positions = world.mobility().population().x().to_vec();
        let price = before[0] + 1;
        let mut market = FoodMarket {
            stock: 1,
            price,
            cash: 0,
            ledger_seq: 0,
            sales: 0,
        };
        let mut aid = FoodAid {
            treasury: 0,
            spent: 0,
            household_transfers: 0,
        };
        assert!(!world.buy_food(usize::MAX, &mut market, &mut aid, true));
        assert!(!world.buy_food(0, &mut market, &mut aid, false));
        assert!(world.buy_food(0, &mut market, &mut aid, true));
        let p = world.mobility().population();
        assert_eq!(p.wallet(), [0, before[1] - 1, before[2]]);
        assert_eq!(p.household_bond(1), Some(62));
        assert_eq!(p.x(), positions);
        assert_eq!((world.time(), world.tick()), clock);
        assert_eq!(aid.household_transfers, 1);
    }
}
