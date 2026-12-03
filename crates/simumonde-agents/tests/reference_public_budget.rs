#![cfg(feature = "economy")]

use simumonde_agents::{
    food_queue::{
        FoodAid, FoodBuyer, FoodContinuity, FoodContinuityPolicy, FoodContinuityState, FoodMarket,
        WholesaleSupplier,
        fiscal::{
            EssentialAidBudget, EssentialArrearsAccount, EssentialPayrollPeriod, FiscalLedger,
            PublicBudgetAccounts, PublicBudgetEpoch, PublicBudgetSnapshot,
        },
    },
    wage::{
        ArrearsAccount, Firm,
        claim_index::{ClaimIndex, PayrollSettlement},
    },
};

const DAY: u64 = 86_400;
const MARKET: FoodMarket = FoodMarket {
    cash: 0,
    stock: 37,
    price: 3,
    ledger_seq: 4,
    sales: 2,
};

struct Owners {
    fiscal: FiscalLedger,
    food: FoodAid,
    rescue: FoodContinuity,
    essential: EssentialPayrollPeriod,
}

impl Owners {
    fn new(treasury: u64) -> Self {
        Self {
            fiscal: FiscalLedger::from_legacy_without_tax(treasury, 8, 0).unwrap(),
            food: FoodAid {
                treasury,
                spent: 0,
                household_transfers: 13,
            },
            rescue: FoodContinuity::from_checkpoint(FoodContinuityState {
                treasury,
                rescue_spent: 0,
                public_ledger_seq: 8,
                east: Some(MARKET),
                east_suspended: true,
            })
            .unwrap(),
            essential: EssentialPayrollPeriod::from_snapshot(
                0,
                EssentialAidBudget::from_spent(0, 0).unwrap(),
                0,
            )
            .unwrap(),
        }
    }

    fn budgets(&mut self) -> PublicBudgetAccounts<'_> {
        PublicBudgetAccounts {
            fiscal: &self.fiscal,
            food: &mut self.food,
            rescue: &mut self.rescue,
            essential: &mut self.essential,
        }
    }
}

fn verify_legacy_observation(label: &str, observed: PublicBudgetSnapshot) {
    // Measured via World.publicBudgetSnapshot above the actual JS economic
    // cycle and deserialize, not by using Rust to construct expectations.
    // These are only the component's day and spent observables, not money
    // or other outcomes of the global historical _economy.
    let (_, values) = include_str!("../../../fixtures/public-budget-v0.4.126.tsv")
        .lines()
        .skip(1)
        .filter_map(|line| line.split_once('\t'))
        .find(|(row, _)| *row == label)
        .unwrap();
    let expected: Vec<u64> = values.split('\t').map(|col| col.parse().unwrap()).collect();
    let [food, rescue, farm, clinic] = observed.spent();
    assert_eq!([observed.day(), food, rescue, farm, clinic], expected[..]);
}

fn exhausted() -> PublicBudgetSnapshot {
    PublicBudgetSnapshot::from_legacy(0, Some(0), Some(120), Some(120), Some([120; 2])).unwrap()
}

#[test]
fn observed_four_envelopes_renew_without_money_and_preserve_legacy_spent() {
    let mut system = Owners::new(6000);
    let fiscal_before = system.fiscal.checkpoint();
    let rescue_before = system.rescue.checkpoint();
    let mut epoch = PublicBudgetEpoch::restore(0, exhausted(), system.budgets()).unwrap();
    verify_legacy_observation("exhausted", epoch.checkpoint(0, &system.budgets()).unwrap());
    assert!(!epoch.renew(DAY - 1, system.budgets()).unwrap());
    verify_legacy_observation(
        "before",
        epoch.checkpoint(DAY - 1, &system.budgets()).unwrap(),
    );
    assert!(epoch.renew(DAY, system.budgets()).unwrap());
    verify_legacy_observation("at", epoch.checkpoint(DAY, &system.budgets()).unwrap());
    assert_eq!(system.fiscal.checkpoint(), fiscal_before);
    assert_eq!(system.rescue.checkpoint(), rescue_before);
    assert_eq!(system.food.household_transfers, 13);

    // Three genuine aided purchases use 9 from the renewed Food allowance.
    // The test only synchronizes treasury mirrors at the composition boundary
    // after actual cash movement. The coordinator never synchronizes money.
    let mut market = MARKET;
    for _ in 0..3 {
        assert!(market.purchase(
            &mut FoodBuyer {
                wallet: 0,
                hunger: 100
            },
            None,
            &mut system.food,
            true,
        ));
    }
    assert_eq!(system.food.treasury + market.cash, 6000);
    let mut next = system.fiscal.checkpoint();
    next.treasury = system.food.treasury;
    system.fiscal = FiscalLedger::from_checkpoint(next, DAY).unwrap();
    system.rescue = FoodContinuity::from_checkpoint(FoodContinuityState {
        treasury: next.treasury,
        ..system.rescue.checkpoint()
    })
    .unwrap();

    let bytes = epoch.checkpoint(DAY, &system.budgets()).unwrap().encode();
    let mut restored_owners = Owners::new(next.treasury);
    let mut restored = PublicBudgetEpoch::restore(
        DAY,
        PublicBudgetSnapshot::decode(&bytes, DAY).unwrap(),
        restored_owners.budgets(),
    )
    .unwrap();
    assert!(!restored.renew(DAY, restored_owners.budgets()).unwrap());
    assert!(!restored.renew(0, restored_owners.budgets()).unwrap());
    verify_legacy_observation(
        "same-day-restored",
        restored
            .checkpoint(DAY, &restored_owners.budgets())
            .unwrap(),
    );

    let mut older_save = Owners::new(next.treasury);
    let legacy_snapshot =
        PublicBudgetSnapshot::from_legacy(DAY, None, Some(9), None, None).unwrap();
    let mut legacy =
        PublicBudgetEpoch::restore(DAY, legacy_snapshot, older_save.budgets()).unwrap();
    assert!(!legacy.renew(DAY, older_save.budgets()).unwrap());
    verify_legacy_observation(
        "same-day-legacy",
        legacy.checkpoint(DAY, &older_save.budgets()).unwrap(),
    );

    assert!(restored.renew(5 * DAY, restored_owners.budgets()).unwrap());
    assert!(!restored.renew(5 * DAY, restored_owners.budgets()).unwrap());
    verify_legacy_observation(
        "day-five",
        restored
            .checkpoint(5 * DAY, &restored_owners.budgets())
            .unwrap(),
    );
    assert_eq!(restored_owners.fiscal.checkpoint().treasury, 5991);
}

#[test]
fn daily_renewal_never_unlocks_protected_cash_in_existing_services() {
    let mut system = Owners::new(120);
    let mut epoch = PublicBudgetEpoch::restore(0, exhausted(), system.budgets()).unwrap();
    assert!(epoch.renew(DAY, system.budgets()).unwrap());
    let fiscal_before = system.fiscal.checkpoint();
    let rescue_before = system.rescue.checkpoint();
    let mut market = MARKET;
    let mut buyer = FoodBuyer {
        wallet: 0,
        hunger: 100,
    };
    assert!(!market.purchase(&mut buyer, None, &mut system.food, true));
    assert_eq!(market, MARKET);

    let mut claims = ClaimIndex::new(1).unwrap();
    claims.set(Firm::Farm, 0, 50).unwrap();
    claims.set(Firm::Clinic, 0, 80).unwrap();
    assert_eq!(
        system
            .rescue
            .fund(
                FoodContinuityPolicy {
                    central_suspended: true,
                    central_administratively_open: true,
                    east_administratively_open: true,
                    farm_open: true,
                    connected: true,
                },
                &WholesaleSupplier { stock: 50, cash: 5 },
                &claims.reserves(&[None]).unwrap(),
            )
            .unwrap(),
        None
    );
    let employer = |firm| PayrollSettlement {
        firm,
        liquidating: false,
        account: ArrearsAccount {
            cash: 0,
            wages_paid: 0,
            ledger_seq: 0,
            cursor: 0,
        },
    };
    let mut farm = employer(Firm::Farm);
    let mut clinic = employer(Firm::Clinic);
    let mut wallets = [0];
    let report = system
        .essential
        .advance(
            DAY,
            &mut system.fiscal,
            EssentialArrearsAccount {
                payroll: &mut farm,
                open: true,
            },
            EssentialArrearsAccount {
                payroll: &mut clinic,
                open: true,
            },
            &mut claims,
            &mut wallets,
        )
        .unwrap();
    assert!(!report.renewed);
    assert!(report.funding.is_empty());
    assert_eq!(report.wages, [0; 2]);
    assert_eq!(wallets, [0]);
    assert_eq!(claims.claim(Firm::Farm, 0), Some(50));
    assert_eq!(claims.claim(Firm::Clinic, 0), Some(80));
    assert_eq!(system.fiscal.checkpoint(), fiscal_before);
    assert_eq!(system.rescue.checkpoint(), rescue_before);
    verify_legacy_observation(
        "cycle-at-reserve",
        epoch.checkpoint(DAY, &system.budgets()).unwrap(),
    );
}

#[test]
fn rejects_future_over_limit_and_mixed_owner_state_without_partial_renewal() {
    let mut system = Owners::new(6000);
    let mut epoch = PublicBudgetEpoch::restore(0, exhausted(), system.budgets()).unwrap();
    let before = exhausted().encode();
    assert!(PublicBudgetSnapshot::from_legacy(0, Some(1), None, None, None).is_err());
    assert!(PublicBudgetSnapshot::from_legacy(0, None, Some(121), None, None).is_err());
    assert!(PublicBudgetSnapshot::decode(&before[..47], 0).is_err());
    assert!(PublicBudgetSnapshot::decode(&[&before[..], &[0]].concat(), 0).is_err());
    for (offset, value) in [(0, 0), (8, 1), (16, 121), (24, 121), (32, 121), (40, 121)] {
        let mut bad = before;
        bad[offset] = value;
        assert!(PublicBudgetSnapshot::decode(&bad, 0).is_err());
    }
    system.food.treasury -= 1;
    assert!(epoch.renew(DAY, system.budgets()).is_err());
    assert_eq!(system.food.spent, 120);
    assert_eq!(system.rescue.checkpoint().rescue_spent, 120);
    assert_eq!(system.essential.snapshot().0, 0);
    system.food.treasury += 1;
    let tomorrow = PublicBudgetSnapshot::from_legacy(DAY, None, None, None, None).unwrap();
    assert!(PublicBudgetEpoch::restore(0, tomorrow, system.budgets()).is_err());
    assert_eq!(
        epoch.checkpoint(0, &system.budgets()).unwrap().encode(),
        before
    );
    system.essential = EssentialPayrollPeriod::from_snapshot(
        1,
        EssentialAidBudget::from_spent(4, 5).unwrap(),
        DAY,
    )
    .unwrap();
    assert!(epoch.renew(DAY, system.budgets()).is_err());
    assert_eq!(system.food.spent, 120);
    assert_eq!(system.rescue.checkpoint().rescue_spent, 120);
    assert_eq!(system.essential.snapshot().1.spent(), [4, 5]);
}
