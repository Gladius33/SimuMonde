#![cfg(feature = "economy")]

use simumonde_agents::food_queue::{
    FoodAid, FoodBuyer, FoodContinuity, FoodContinuityPolicy, FoodContinuityState, FoodHousehold,
    FoodRescue, FoodRescueCustomer, WholesaleSupplier,
};
use simumonde_agents::wage::claim_index::ClaimIndex;

const POLICY: FoodContinuityPolicy = FoodContinuityPolicy {
    central_suspended: true,
    central_administratively_open: true,
    east_administratively_open: true,
    farm_open: true,
    connected: true,
};
const BEFORE: FoodContinuityState = FoodContinuityState {
    treasury: 180,
    rescue_spent: 0,
    public_ledger_seq: 0,
    east: None,
    east_suspended: false,
};
const AID: FoodAid = FoodAid {
    treasury: 180,
    spent: 0,
    household_transfers: 0,
};
const STOCK: WholesaleSupplier = WholesaleSupplier {
    stock: 100,
    cash: 0,
};

#[test]
fn observed_alt_market_affordable_sale_commits_once_even_after_resume() {
    // Measured via v0.4.126 ensureFoodContinuity, restockMarket, chooseMarket
    // and buyFood. Native caller selects the East route and buyer explicitly.
    let row = include_str!("../../../fixtures/food-rescue-first-sale-v0.4.126.tsv")
        .lines()
        .nth(1)
        .unwrap();
    let expected = row
        .split('\t')
        .skip(1)
        .map(|field| field.parse::<u64>().unwrap())
        .collect::<Vec<_>>();
    let mut system = FoodContinuity::from_checkpoint(BEFORE).unwrap();
    let mut buyer = FoodBuyer {
        wallet: 10,
        hunger: 70,
    };
    let mut aid = AID;
    let mut farm = STOCK;
    let reserves = ClaimIndex::new(1).unwrap().reserves(&[None]).unwrap();
    let result = system
        .rescue_and_sell_east(
            POLICY,
            &mut farm,
            &reserves,
            FoodRescueCustomer {
                buyer: &mut buyer,
                household: None,
                aid: &mut aid,
            },
        )
        .unwrap()
        .unwrap();
    assert_eq!(result.rescue, FoodRescue::Opened { capital: 60 });
    assert_eq!(result.procurement.quantity, 60);
    let after = system.checkpoint();
    let market = after.east.unwrap();
    let money = after.treasury + market.cash + farm.cash + u64::from(buyer.wallet);
    assert_eq!(
        [
            after.treasury,
            after.rescue_spent,
            market.cash,
            market.stock,
            u64::from(result.price),
            farm.cash,
            farm.stock,
            u64::from(buyer.wallet),
            money - 190,
        ]
        .as_slice(),
        expected
    );
    assert_eq!(
        aid,
        FoodAid {
            treasury: after.treasury,
            ..AID
        }
    );

    let mut resumed = FoodContinuity::from_checkpoint(after).unwrap();
    let before_retry = (resumed.checkpoint(), farm, buyer, aid);
    assert_eq!(
        resumed
            .rescue_and_sell_east(
                POLICY,
                &mut farm,
                &reserves,
                FoodRescueCustomer {
                    buyer: &mut buyer,
                    household: None,
                    aid: &mut aid
                },
            )
            .unwrap(),
        None
    );
    assert_eq!((resumed.checkpoint(), farm, buyer, aid), before_retry);
}

#[test]
fn unaffordable_late_sale_leaves_all_owners_untouched_then_can_retry() {
    let mut system = FoodContinuity::from_checkpoint(BEFORE).unwrap();
    let mut buyer = FoodBuyer {
        wallet: 0,
        hunger: 99,
    };
    let mut household = FoodHousehold {
        partner_wallet: 7,
        trust: 29,
    };
    let mut aid = AID;
    let mut farm = STOCK;
    let reserves = ClaimIndex::new(1).unwrap().reserves(&[None]).unwrap();
    let before = (system.checkpoint(), farm, buyer, household, aid);
    // Procurement would succeed, but insufficient household trust and
    // public floor prevent the final sale. No staged rescue is published.
    assert_eq!(
        system
            .rescue_and_sell_east(
                POLICY,
                &mut farm,
                &reserves,
                FoodRescueCustomer {
                    buyer: &mut buyer,
                    household: Some(&mut household),
                    aid: &mut aid
                },
            )
            .unwrap(),
        None
    );
    assert_eq!((system.checkpoint(), farm, buyer, household, aid), before);

    household.trust = 30;
    assert!(
        system
            .rescue_and_sell_east(
                POLICY,
                &mut farm,
                &reserves,
                FoodRescueCustomer {
                    buyer: &mut buyer,
                    household: Some(&mut household),
                    aid: &mut aid
                },
            )
            .unwrap()
            .is_some()
    );
    assert_eq!(
        (buyer.wallet, household.partner_wallet, household.trust),
        (0, 5, 32)
    );
    assert_eq!(
        (aid.treasury, aid.spent, aid.household_transfers),
        (120, 0, 2)
    );
}
