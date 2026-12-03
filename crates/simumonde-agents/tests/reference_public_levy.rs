#![cfg(feature = "economy")]

use simumonde_agents::food_queue::fiscal::{
    DailyLevy, FiscalCheckpoint, FiscalLedger, LevyEntry, TaxableFirm,
};
use simumonde_agents::wage::{Firm, claim_index::ClaimIndex};

const FIRMS: [Firm; 4] = [Firm::Farm, Firm::Clinic, Firm::Market, Firm::EastMarket];
const DAY: u64 = 86_400;

#[test]
fn historical_surplus_levy_matches_four_firms_without_spending_protected_payroll() {
    // Measured via v0.4.126 with three paying firms and a closed clinic.
    let rows = include_str!("../../../fixtures/public-surplus-levy-v0.4.126.tsv");
    let values = |line: &str| {
        line.split('\t')
            .skip(1)
            .map(|field| field.parse::<u64>().unwrap())
            .collect::<Vec<_>>()
    };
    let before = values(rows.lines().nth(1).unwrap());
    let after = values(rows.lines().nth(2).unwrap());
    let mut liabilities = ClaimIndex::new(4).unwrap();
    liabilities.set(Firm::Farm, 0, 4).unwrap();
    liabilities.set(Firm::Market, 2, 3).unwrap();
    liabilities.set(Firm::EastMarket, 3, 14).unwrap();
    let payroll = liabilities.reserves(&FIRMS.map(Some)).unwrap();
    assert_eq!(
        FIRMS.map(|firm| payroll.for_firm(firm).reserve).as_slice(),
        &before[6..10]
    );
    let mut firms = std::array::from_fn::<_, 4, _>(|i| TaxableFirm {
        firm: FIRMS[i],
        cash: before[2 + i],
        operating: FIRMS[i] != Firm::Clinic,
    });
    // The levy must emit ledger entries in reference order, not caller order.
    firms.reverse();
    let mut ledger = FiscalLedger::from_checkpoint(
        FiscalCheckpoint {
            treasury: before[0],
            ledger_seq: before[1],
            revenue: before[10],
            assessed_day: before[11],
        },
        DAY,
    )
    .unwrap();
    let result = ledger.assess(DAY, DAY, &mut firms, &payroll).unwrap();
    assert_eq!(
        result,
        DailyLevy::Collected {
            total: 17,
            entries: vec![
                LevyEntry {
                    firm: Firm::Farm,
                    amount: 11,
                    sequence: 2
                },
                LevyEntry {
                    firm: Firm::Market,
                    amount: 2,
                    sequence: 3
                },
                LevyEntry {
                    firm: Firm::EastMarket,
                    amount: 4,
                    sequence: 4
                },
            ],
        }
    );
    firms.reverse();
    assert_eq!(firms.map(|firm| firm.cash).as_slice(), &after[2..6]);
    let checkpoint = ledger.checkpoint();
    assert_eq!(
        [
            checkpoint.treasury,
            checkpoint.ledger_seq,
            checkpoint.revenue,
            checkpoint.assessed_day
        ],
        [after[0], after[1], after[10], after[11]]
    );
    assert_eq!(
        before[0] + before[2..6].iter().sum::<u64>(),
        after[0] + firms.iter().map(|firm| firm.cash).sum::<u64>()
    );

    let mut reloaded = FiscalLedger::from_checkpoint(checkpoint, DAY + 300).unwrap();
    assert_eq!(
        reloaded
            .assess(DAY + 300, DAY + 300, &mut firms, &payroll)
            .unwrap(),
        DailyLevy::NotDue
    );
    assert_eq!(reloaded.checkpoint(), checkpoint);
}

#[test]
fn exhausted_counters_or_invalid_second_firm_cannot_move_cash_or_consume_the_day() {
    let reserves = ClaimIndex::new(1).unwrap().reserves(&[None]).unwrap();
    let first = TaxableFirm {
        firm: Firm::Farm,
        cash: 320,
        operating: true,
    };
    let second = TaxableFirm {
        firm: Firm::Clinic,
        cash: 140,
        operating: true,
    };
    let max = 9_007_199_254_740_991;
    for state in [
        FiscalCheckpoint {
            assessed_day: 0,
            treasury: 10,
            revenue: 0,
            ledger_seq: max - 1,
        },
        FiscalCheckpoint {
            assessed_day: 0,
            treasury: max - 10,
            revenue: 0,
            ledger_seq: 0,
        },
        FiscalCheckpoint {
            assessed_day: 0,
            treasury: 10,
            revenue: max - 10,
            ledger_seq: 0,
        },
    ] {
        let mut ledger = FiscalLedger::from_checkpoint(state, DAY).unwrap();
        let mut firms = [first, second];
        assert_eq!(
            ledger.assess(DAY, DAY, &mut firms, &reserves).unwrap(),
            DailyLevy::Deferred
        );
        assert_eq!(ledger.checkpoint(), state);
        assert_eq!(firms, [first, second]);
        let mut duplicate = [first, first];
        assert!(ledger.assess(DAY, DAY, &mut duplicate, &reserves).is_err());
        assert_eq!(ledger.checkpoint(), state);
    }
    let mut legacy = FiscalLedger::from_legacy_without_tax(10, 0, DAY).unwrap();
    let mut firms = [first, second];
    assert_eq!(
        legacy.assess(DAY, DAY, &mut firms, &reserves).unwrap(),
        DailyLevy::NotDue
    );
    assert_eq!(firms, [first, second]);
    assert!(
        FiscalLedger::from_checkpoint(
            FiscalCheckpoint {
                assessed_day: 2,
                ..legacy.checkpoint()
            },
            DAY
        )
        .is_err()
    );
}
