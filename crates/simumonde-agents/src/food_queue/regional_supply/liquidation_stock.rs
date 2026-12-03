//! Realize food stock in a closed simulated farm's estate.
use super::{FoodError, MAX_ACCOUNT_VALUE, RegionalSupply, RegionalSupplyError, SupplierTransfer};
use crate::wage::{
    Firm,
    claim_index::{ClaimIndex, PayrollSettlement},
};

pub struct FarmEstateSaleAccounts<'a> {
    pub seller: &'a mut PayrollSettlement,
    pub buyer: &'a mut PayrollSettlement,
    pub claims: &'a ClaimIndex,
    pub assignments: &'a [Option<Firm>],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FarmEstateSale {
    pub route: Vec<u8>,
    pub quantity: u64,
    /// Wholesale price is one unit, so proceeds equal quantity. Sequence
    /// belongs to the regional market ledger, not the public revenue ledger.
    pub transfer: Option<SupplierTransfer>,
}

impl RegionalSupply {
    /// Sell food from the liquidating farm to this active regional market.
    /// The farm and market payroll cash mirrors must agree before moving
    /// money. Protected buyer liquidity comes from the actual original
    /// debtor's claims and current staff, not a caller-entered number.
    ///
    /// The two assets stay with their respective debtors and sales are
    /// recorded only in the wholesale ledger. This does not settle wages,
    /// advance regular procurement, sell medicine, or dissolve the estate.
    pub fn sell_farm_estate_stock(
        &mut self,
        seller_closed: bool,
        buyer_open: bool,
        limit: u64,
        accounts: FarmEstateSaleAccounts<'_>,
    ) -> Result<FarmEstateSale, RegionalSupplyError> {
        let FarmEstateSaleAccounts {
            seller,
            buyer,
            claims,
            assignments,
        } = accounts;
        let buyer_firm = self.branch.firm();
        if !seller_closed
            || !buyer_open
            || !(1..=120).contains(&limit)
            || seller.firm != Firm::Farm
            || !seller.liquidating
            || buyer.firm != buyer_firm
            || buyer.liquidating
            || seller.account.cash != self.farm.cash
            || buyer.account.cash != self.market.cash
        {
            return Err(RegionalSupplyError::Account(FoodError));
        }
        let reserve = claims
            .reserves(assignments)
            .map_err(|_| RegionalSupplyError::Account(FoodError))?
            .for_firm(buyer_firm)
            .reserve;
        let route = self.supply_route()?;
        let quantity = if route.is_empty() {
            0
        } else {
            limit
                .min(self.farm.stock)
                .min(120u64.saturating_sub(self.market.stock))
                .min(self.market.cash.saturating_sub(reserve))
                .min(MAX_ACCOUNT_VALUE - self.farm.cash)
        };
        let transfer = if quantity == 0 {
            None
        } else {
            let sequence = self.market.ledger_seq + 1;
            if sequence > MAX_ACCOUNT_VALUE {
                return Err(RegionalSupplyError::CounterOverflow);
            }
            self.farm.stock -= quantity;
            self.farm.cash += quantity;
            self.market.stock += quantity;
            self.market.cash -= quantity;
            self.market.price = match self.market.stock {
                0..=19 => 4,
                20..=59 => 3,
                _ => 2,
            };
            self.market.ledger_seq = sequence;
            seller.account.cash = self.farm.cash;
            buyer.account.cash = self.market.cash;
            Some(SupplierTransfer {
                market: self.branch,
                amount: quantity,
                sequence,
            })
        };
        Ok(FarmEstateSale {
            route,
            quantity,
            transfer,
        })
    }
}
