//! Strict mapping for a typed projection of v3 legacy JSON. A caller-owned
//! JSON reader must extract these exact fields and validate integer tokens;
//! this module does not parse the full save or default missing fields.
use super::{FoodError, MAX_ACCOUNT_VALUE};
use crate::MAX_AGENTS;
use crate::wage::{
    Firm,
    claim_index::{ClaimIndex, IndexedClaim},
};

#[derive(Debug, Clone, Copy)]
pub struct LegacyExtraMarket<'a> {
    pub id: &'a str,
    pub stock: u64,
    pub cash: u64,
    pub price: u64,
}

/// Field names match v3 save keys (snake_case here), including arrays.wallet.
/// The two arrears lists use different slot encodings in that JSON format.
#[derive(Debug, Clone, Copy)]
pub struct LegacyEconomyV3<'a> {
    pub v: u32,
    pub capacity: usize,
    pub treasury: u64,
    pub business_cash: [u64; 4],
    pub food: u64,
    pub food_price: u64,
    pub farm_stock: u64,
    pub sales: u64,
    pub wages_paid: u64,
    pub ledger_seq: u64,
    pub extra_market_accounts: &'a [LegacyExtraMarket<'a>],
    pub legacy_wage_arrears: &'a [(u64, u64)],
    pub east_wage_arrears: &'a [(u64, u64)],
    pub wallets: &'a [u64],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImportedLegacyMarket {
    pub stock: u64,
    pub cash: u64,
    pub price: u16,
}

/// A starting slice, not a runnable World. The save's sales, wages and ledger
/// totals are global and are deliberately not copied into individual markets.
pub struct ImportedLegacyEconomy {
    pub treasury: u64,
    pub farm_stock: u64,
    pub farm_cash: u64,
    pub clinic_cash: u64,
    pub central: ImportedLegacyMarket,
    pub east: Option<ImportedLegacyMarket>,
    pub global_sales: u64,
    pub global_wages_paid: u64,
    pub global_ledger_seq: u64,
    pub wallets: Vec<u16>,
    pub claims: ClaimIndex,
}

/// Validate every supported field, rejecting unknown extra market accounts,
/// duplicate arrears and amounts outside the legacy safe-integer domain.
/// Missing extraMarketAccounts is represented by an empty slice only.
pub fn import_economy_v3(input: LegacyEconomyV3<'_>) -> Result<ImportedLegacyEconomy, FoodError> {
    let n = input.capacity;
    if input.v != 3
        || !(1..=MAX_AGENTS).contains(&n)
        || input.wallets.len() != n
        || input.legacy_wage_arrears.len() > n * 3
        || input.east_wage_arrears.len() > n
        || input.business_cash[0] != 0
        || input.farm_stock > 20_000
        || [
            input.treasury,
            input.sales,
            input.wages_paid,
            input.ledger_seq,
        ]
        .into_iter()
        .chain(input.business_cash)
        .any(|v| v > MAX_ACCOUNT_VALUE)
    {
        return Err(FoodError);
    }
    let central = market(input.food, input.business_cash[3], input.food_price)?;
    let east = match input.extra_market_accounts {
        [] if input.east_wage_arrears.is_empty() => None,
        [account] if account.id == "market-east" => {
            Some(market(account.stock, account.cash, account.price)?)
        }
        _ => return Err(FoodError),
    };
    let wallets = input
        .wallets
        .iter()
        .map(|&v| u16::try_from(v).map_err(|_| FoodError))
        .collect::<Result<Vec<_>, _>>()?;
    let mut rows =
        Vec::with_capacity(input.legacy_wage_arrears.len() + input.east_wage_arrears.len());
    for &(key, due) in input.legacy_wage_arrears {
        let key = usize::try_from(key).map_err(|_| FoodError)?;
        let firm = match key / n {
            1 => Firm::Farm,
            2 => Firm::Clinic,
            3 => Firm::Market,
            _ => return Err(FoodError),
        };
        rows.push(IndexedClaim {
            firm,
            slot: key % n,
            due,
        });
    }
    for &(slot, due) in input.east_wage_arrears {
        rows.push(IndexedClaim {
            firm: Firm::EastMarket,
            slot: usize::try_from(slot).map_err(|_| FoodError)?,
            due,
        });
    }
    let mut claims = ClaimIndex::new(n).map_err(|_| FoodError)?;
    claims.restore(&rows).map_err(|_| FoodError)?;

    Ok(ImportedLegacyEconomy {
        treasury: input.treasury,
        farm_stock: input.farm_stock,
        farm_cash: input.business_cash[1],
        clinic_cash: input.business_cash[2],
        central,
        east,
        global_sales: input.sales,
        global_wages_paid: input.wages_paid,
        global_ledger_seq: input.ledger_seq,
        wallets,
        claims,
    })
}

fn market(stock: u64, cash: u64, price: u64) -> Result<ImportedLegacyMarket, FoodError> {
    if stock > MAX_ACCOUNT_VALUE || cash > MAX_ACCOUNT_VALUE || !(2..=4).contains(&price) {
        return Err(FoodError);
    }
    Ok(ImportedLegacyMarket {
        stock,
        cash,
        price: price as u16,
    })
}

mod continuation;
pub use continuation::{LegacyMarketContinuation, LegacyMarketCounters};
