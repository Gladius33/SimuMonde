#![cfg(feature = "economy")]

use simumonde_agents::food_queue::legacy_economy::{
    ImportedLegacyMarket, LegacyEconomyV3, LegacyExtraMarket, import_economy_v3,
};
use simumonde_agents::wage::Firm;

fn numbers(values: &str) -> Vec<u64> {
    values
        .split(',')
        .map(|value| value.parse().unwrap())
        .collect()
}

fn pairs(values: &str) -> Vec<(u64, u64)> {
    if values == "-" {
        return Vec::new();
    }
    values
        .split(',')
        .map(|row| {
            let (key, due) = row.split_once(':').unwrap();
            (key.parse().unwrap(), due.parse().unwrap())
        })
        .collect()
}

#[test]
fn measured_legacy_v3_projection_preserves_cash_stocks_wallets_and_original_debtors() {
    // Measured via v0.4.126 World(4).serialize() and reference deserialize.
    // These are numeric observations, not the original save or source.
    let rows = include_str!("../../../fixtures/legacy-economy-v3-v0.4.126.tsv")
        .lines()
        .skip(1);
    for row in rows {
        let f: Vec<_> = row.split('\t').collect();
        let n = |i: usize| f[i].parse::<u64>().unwrap();
        let business_cash = numbers(f[4]).try_into().unwrap();
        let extra = (f[11] != "-").then(|| {
            let values = numbers(f[11]);
            LegacyExtraMarket {
                id: "market-east",
                stock: values[0],
                cash: values[1],
                price: values[2],
            }
        });
        let legacy = pairs(f[12]);
        let east = pairs(f[13]);
        let wallets = numbers(f[14]);
        let projection = LegacyEconomyV3 {
            v: n(1) as u32,
            capacity: n(2) as usize,
            treasury: n(3),
            business_cash,
            food: n(5),
            food_price: n(6),
            farm_stock: n(7),
            sales: n(8),
            wages_paid: n(9),
            ledger_seq: n(10),
            extra_market_accounts: extra.as_slice(),
            legacy_wage_arrears: &legacy,
            east_wage_arrears: &east,
            wallets: &wallets,
        };
        let imported = import_economy_v3(projection).unwrap();
        assert_eq!(
            imported.central,
            ImportedLegacyMarket {
                cash: business_cash[3],
                stock: n(5),
                price: n(6) as u16
            }
        );
        assert_eq!(
            imported.east,
            extra.map(|x| ImportedLegacyMarket {
                cash: x.cash,
                stock: x.stock,
                price: x.price as u16
            })
        );
        assert_eq!(
            (
                imported.farm_cash,
                imported.clinic_cash,
                imported.farm_stock,
                imported.treasury
            ),
            (business_cash[1], business_cash[2], n(7), n(3))
        );
        assert_eq!(
            (
                imported.global_sales,
                imported.global_wages_paid,
                imported.global_ledger_seq
            ),
            (n(8), n(9), n(10))
        );
        assert_eq!(
            imported
                .wallets
                .iter()
                .map(|&x| u64::from(x))
                .collect::<Vec<_>>(),
            wallets
        );
        let totals = [Firm::Farm, Firm::Clinic, Firm::Market, Firm::EastMarket]
            .map(|firm| imported.claims.total(firm));
        assert_eq!(totals.as_slice(), numbers(f[15]), "{row}");
        if extra.is_some() {
            assert_eq!(imported.claims.claim(Firm::Farm, 0), Some(8));
            assert_eq!(imported.claims.claim(Firm::Market, 2), Some(7));
            assert_eq!(imported.claims.claim(Firm::EastMarket, 1), Some(9));
        }
    }
}

#[test]
fn unsupported_actors_and_bad_v3_fields_are_rejected_without_fabricating_state() {
    let east = LegacyExtraMarket {
        id: "market-east",
        stock: 5,
        cash: 12,
        price: 2,
    };
    let good = LegacyEconomyV3 {
        v: 3,
        capacity: 2,
        treasury: 10,
        business_cash: [0; 4],
        food: 20,
        food_price: 2,
        farm_stock: 0,
        sales: 0,
        wages_paid: 0,
        ledger_seq: 0,
        extra_market_accounts: &[east],
        legacy_wage_arrears: &[(2, 1)],
        east_wage_arrears: &[(0, 3)],
        wallets: &[1, u64::from(u16::MAX)],
    };
    assert!(import_economy_v3(good).is_ok());
    let other = LegacyExtraMarket {
        id: "market-west",
        ..east
    };
    let invalid_price = LegacyExtraMarket { price: 1, ..east };
    let extras = [east, other];
    for invalid in [
        LegacyEconomyV3 { v: 2, ..good },
        LegacyEconomyV3 {
            capacity: 3,
            ..good
        },
        LegacyEconomyV3 {
            wallets: &[1, 65_536],
            ..good
        },
        LegacyEconomyV3 {
            business_cash: [1, 0, 0, 0],
            ..good
        },
        LegacyEconomyV3 {
            ledger_seq: u64::MAX,
            ..good
        },
        LegacyEconomyV3 {
            extra_market_accounts: &extras,
            ..good
        },
        LegacyEconomyV3 {
            extra_market_accounts: std::slice::from_ref(&invalid_price),
            ..good
        },
        LegacyEconomyV3 {
            extra_market_accounts: &[],
            ..good
        },
        LegacyEconomyV3 {
            legacy_wage_arrears: &[(2, 1), (2, 2)],
            ..good
        },
        LegacyEconomyV3 {
            legacy_wage_arrears: &[(8, 1)],
            ..good
        },
        LegacyEconomyV3 {
            east_wage_arrears: &[(2, 1)],
            ..good
        },
        LegacyEconomyV3 {
            east_wage_arrears: &[(0, 0)],
            ..good
        },
    ] {
        assert!(import_economy_v3(invalid).is_err(), "{invalid:?}");
    }
}
