//! Native fixed-corridor supply from the northern farm to a southern market.
mod disk;
mod fiscal_disk;
mod fiscal_link;
mod liquidation_file;
mod liquidation_stock;
mod paired_period;
pub use fiscal_disk::{RegionalFiscalFile, RegionalFiscalFileError};
pub use fiscal_link::{RegionalFiscalAdvance, RegionalFiscalStep};
pub use liquidation_file::{
    FarmDissolution, FarmDissolutionBlocker, FarmLiquidationAttempt, FarmLiquidationFile,
    FarmLiquidationSnapshot, FarmLiquidationWrite,
};
pub use liquidation_stock::{
    FarmEstateSale, FarmEstateSaleAccounts, FarmLiquidation, FarmLiquidationAccounts,
};
#[cfg(feature = "behavior")]
pub use paired_period::PairedOpenEastRecruitmentStep;
mod payroll;
mod payroll_disk;
use super::{
    FoodError, FoodMarket, MAX_ACCOUNT_VALUE, MarketBranch, RestockReport, WholesaleSupplier,
};
use crate::road::{RoadClosureCheckpoint, RoadError, RoadNetwork};
use crate::wage::claim_index::PayrollReserves;
pub use disk::{RegionalSupplyFile, RegionalSupplyFileError, ShipmentPeriod};
pub use paired_period::{
    EastIdleWorkObservation, PairedCustomerFrame, PairedCustomerReport, PairedCustomerState,
    PairedFarmProduction, PairedIdleEastStep, PairedMarketAccounts, PairedMarketFile,
    PairedMarketPeriod, PairedMarketPhase, PairedMarketPolicy, PairedMarketSnapshot,
    PairedMarketStep, PairedPublicAid,
};
#[cfg(feature = "behavior")]
pub use paired_period::{HistoricalFoodWait, HistoricalFoodWaits, PairedHistoricalServiceError};
pub use payroll::{RegionalPayrollPolicy, RegionalPayrollStep};
pub use payroll_disk::RegionalPayrollFile;

const FARM_JUNCTION: u8 = 10;
const MARKET_JUNCTION: u8 = 6;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegionalSupplyCheckpoint {
    pub branch: MarketBranch,
    pub closures: RoadClosureCheckpoint,
    pub farm: WholesaleSupplier,
    pub market: FoodMarket,
    pub blocked_periods: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegionalSupplyError {
    Road(RoadError),
    Account(FoodError),
    CounterOverflow,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SupplierTransfer {
    pub market: MarketBranch,
    pub amount: u64,
    pub sequence: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegionalRestock {
    /// Live road graph path; an empty path is disconnected.
    pub route: Vec<u8>,
    pub procurement: RestockReport,
    pub transfer: Option<SupplierTransfer>,
}

pub struct RegionalSupply {
    branch: MarketBranch,
    roads: RoadNetwork,
    farm: WholesaleSupplier,
    market: FoodMarket,
    blocked_periods: u64,
}

impl RegionalSupply {
    /// Build a fresh typed owner, restoring only edge closures, not cached
    /// paths. All economic and road state must validate before publication.
    pub fn from_checkpoint(saved: RegionalSupplyCheckpoint) -> Result<Self, RegionalSupplyError> {
        if saved.blocked_periods > MAX_ACCOUNT_VALUE
            || !(2..=4).contains(&saved.market.price)
            || [
                saved.farm.cash,
                saved.farm.stock,
                saved.market.cash,
                saved.market.stock,
                saved.market.ledger_seq,
                saved.market.sales,
            ]
            .into_iter()
            .any(|v| v > MAX_ACCOUNT_VALUE)
        {
            return Err(RegionalSupplyError::Account(FoodError));
        }
        let mut roads = RoadNetwork::default();
        roads
            .restore_closures(&saved.closures)
            .map_err(RegionalSupplyError::Road)?;
        Ok(Self {
            branch: saved.branch,
            roads,
            farm: saved.farm,
            market: saved.market,
            blocked_periods: saved.blocked_periods,
        })
    }

    pub fn checkpoint(&self) -> RegionalSupplyCheckpoint {
        RegionalSupplyCheckpoint {
            branch: self.branch,
            closures: self.roads.closure_checkpoint(),
            farm: self.farm,
            market: self.market,
            blocked_periods: self.blocked_periods,
        }
    }

    #[cfg(feature = "legacy-full")]
    pub(crate) fn sync_household_market(&mut self, market: FoodMarket) {
        self.market = market;
    }

    pub fn restore(&mut self, saved: RegionalSupplyCheckpoint) -> Result<(), RegionalSupplyError> {
        if saved.branch != self.branch {
            return Err(RegionalSupplyError::Account(FoodError));
        }
        let candidate = Self::from_checkpoint(saved)?;
        *self = candidate;
        Ok(())
    }

    pub fn set_closed(&mut self, a: u8, b: u8, closed: bool) -> Result<bool, RegionalSupplyError> {
        self.roads
            .set_closed(a, b, closed)
            .map_err(RegionalSupplyError::Road)
    }

    pub fn supply_route(&self) -> Result<Vec<u8>, RegionalSupplyError> {
        self.roads
            .path(FARM_JUNCTION, MARKET_JUNCTION)
            .map_err(RegionalSupplyError::Road)
    }

    /// Apply one regional shipment attempt with the live freight path. A
    /// disconnected affordable demand increments the shortage counter but
    /// never transfers money or stock. A restored/reopened path can
    /// immediately resume a payroll-respecting cash shipment.
    pub fn restock(
        &mut self,
        farm_open: bool,
        market_open: bool,
        payroll: &PayrollReserves,
    ) -> Result<RegionalRestock, RegionalSupplyError> {
        let route = self.supply_route()?;
        let mut market = self.market;
        let mut farm = self.farm;
        let procurement = market
            .restock_from_payroll(
                &mut farm,
                payroll,
                self.branch,
                farm_open && market_open,
                !route.is_empty(),
            )
            .map_err(RegionalSupplyError::Account)?;
        let blocked = self.blocked_periods + u64::from(procurement.blocked_demand > 0);
        if blocked > MAX_ACCOUNT_VALUE {
            return Err(RegionalSupplyError::CounterOverflow);
        }
        let transfer = (procurement.quantity != 0).then_some(SupplierTransfer {
            market: self.branch,
            amount: procurement.quantity,
            sequence: market.ledger_seq,
        });

        self.market = market;
        self.farm = farm;
        self.blocked_periods = blocked;
        Ok(RegionalRestock {
            route,
            procurement,
            transfer,
        })
    }
}

#[cfg(all(feature = "behavior", feature = "social"))]
pub use paired_period::{JointTravelFrontier, WaitingTravelFrontier};
