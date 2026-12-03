#![cfg(feature = "economy")]

use simumonde_agents::wage::{ClosedWorkAccrual, PayrollClaim, PayrollPool};

const MAX_SAFE: u64 = 9_007_199_254_740_991;

fn pool() -> PayrollPool {
    PayrollPool {
        cash: 20,
        treasury: 3,
        wages_paid: 4,
        ledger_seq: 5,
        essential_aid_spent: 6,
    }
}

#[test]
fn closing_selected_workers_accrues_units_once_without_moving_cash() {
    let employer = pool();
    let mut credits = [401.0, 800.0, 1.0, 1200.0, 123.0];
    let mut remainders = [0.0; 5];
    let mut claims = [PayrollClaim {
        wallet: 11,
        arrears: 0,
    }; 5];
    let selected = [3, 0, 1, 2];
    let first = employer
        .close_work(&mut credits, &mut remainders, &mut claims, &selected)
        .unwrap();
    assert_eq!(
        first,
        [
            ClosedWorkAccrual {
                slot: 3,
                accrued: 3,
                remainder_seconds: 0.0
            },
            ClosedWorkAccrual {
                slot: 0,
                accrued: 1,
                remainder_seconds: 1.0
            },
            ClosedWorkAccrual {
                slot: 1,
                accrued: 2,
                remainder_seconds: 0.0
            },
            ClosedWorkAccrual {
                slot: 2,
                accrued: 0,
                remainder_seconds: 1.0
            },
        ]
    );
    assert_eq!(credits, [0.0, 0.0, 0.0, 0.0, 123.0]);
    assert_eq!(remainders, [1.0, 0.0, 1.0, 0.0, 0.0]);
    assert_eq!(claims.map(|c| c.arrears), [1, 2, 0, 3, 0]);
    assert_eq!(claims.map(|c| c.wallet), [11; 5]);
    assert_eq!(employer, pool());
    let after_first = (credits, remainders, claims);
    assert!(
        employer
            .close_work(&mut credits, &mut remainders, &mut claims, &selected)
            .unwrap()
            .iter()
            .all(|report| report.accrued == 0)
    );
    assert_eq!((credits, remainders, claims), after_first);

    credits[0] = 399.0;
    assert_eq!(
        employer
            .close_work(&mut credits, &mut remainders, &mut claims, &[0])
            .unwrap()[0]
            .accrued,
        1
    );
    assert_eq!(claims[0].arrears, 2);
    assert_eq!(remainders[0], 0.0);
}

#[test]
fn invalid_later_work_and_overflow_never_clear_earlier_credits() {
    let employer = pool();
    let mut credits = [800.0, 401.0];
    let mut remainders = [29.0, 0.0];
    let mut claims = [
        PayrollClaim {
            wallet: 7,
            arrears: 3,
        },
        PayrollClaim {
            wallet: 8,
            arrears: MAX_SAFE - 1,
        },
    ];
    let before = (credits, remainders, claims);
    for slots in [[0, 0], [0, 2], [0, 1]] {
        assert!(
            employer
                .close_work(&mut credits, &mut remainders, &mut claims, &slots)
                .is_err()
        );
        assert_eq!((credits, remainders, claims), before);
    }
    credits[1] = 800.0;
    let above_limit = (credits, remainders, claims);
    assert!(
        employer
            .close_work(&mut credits, &mut remainders, &mut claims, &[0, 1])
            .is_err()
    );
    assert_eq!((credits, remainders, claims), above_limit);
    credits[1] = f32::NAN;
    assert!(
        employer
            .close_work(&mut credits, &mut remainders, &mut claims, &[0, 1])
            .is_err()
    );
    assert_eq!(credits[0], 800.0);
    assert!(credits[1].is_nan());
    assert_eq!((remainders, claims), (before.1, before.2));
    credits[1] = 400.0;
    employer
        .close_work(&mut credits, &mut remainders, &mut claims, &[0, 1])
        .unwrap();
    assert_eq!(credits, [0.0, 0.0]);
    assert_eq!(remainders, [29.0, 0.0]);
    assert_eq!(claims.map(|c| c.arrears), [5, MAX_SAFE]);
}
