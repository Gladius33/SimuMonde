//! Strict seed for the existing paired cash authority, not a World save.
use super::importer::{MAX_FRAME, decode, number, read, stdin_bytes};
use simumonde_agents::{
    MAX_AGENTS,
    food_queue::{
        FoodMarket, WholesaleSupplier,
        legacy_economy::ImportedLegacyMarket,
        regional_supply::{
            PairedMarketFile, PairedMarketPhase, PairedMarketPolicy, PairedMarketSnapshot,
        },
    },
    road::{ROAD_EDGES, ROAD_NODES, RoadNetwork},
    wage::{
        ArrearsAccount, Firm, claim_index::PayrollSettlement, payroll_checkpoint::PayrollCheckpoint,
    },
};
use std::ffi::OsString;
use std::path::Path;

const MAGIC: &[u8; 8] = b"SMEV3D01";
const FIXED: usize = MAGIC.len() + 4 + 5 * 8 + 2;
const MAX: usize = FIXED + MAX_FRAME + MAX_AGENTS + 2 * ROAD_EDGES.len();
const INVALID: &str = "invalid or unsupported paired legacy cash frame";

fn market(saved: ImportedLegacyMarket) -> FoodMarket {
    FoodMarket {
        stock: saved.stock,
        cash: saved.cash,
        price: saved.price,
        // All historical posting aggregates were proven exactly zero.
        ledger_seq: 0,
        sales: 0,
    }
}

fn seed(mut data: &[u8]) -> Result<PairedMarketSnapshot, &'static str> {
    data = data.strip_prefix(MAGIC).ok_or(INVALID)?;
    let len = usize::try_from(u32::from_le_bytes(read(&mut data)?)).map_err(|_| INVALID)?;
    if len > MAX_FRAME {
        return Err(INVALID);
    }
    let (base, mut rows) = data.split_at_checked(len).ok_or(INVALID)?;
    let economy = decode(base)?;
    if [
        economy.treasury,
        economy.clinic_cash,
        economy.global_sales,
        economy.global_wages_paid,
        economy.global_ledger_seq,
    ]
    .into_iter()
    .any(|value| value != 0)
    {
        return Err("unowned cash or ambiguous global posting history in paired seed");
    }
    let balances = [
        market(economy.central),
        market(economy.east.ok_or(INVALID)?),
    ];
    let last_period = number(&mut rows)?;
    let observed_through = number(&mut rows)?;
    let blocked_periods = number(&mut rows)?;
    let cursors = [number(&mut rows)?, number(&mut rows)?];
    let [open, count] = read::<2>(&mut rows)?;
    let count = usize::from(count);
    let residents = economy.wallets.len();
    if observed_through >= 86_400
        || observed_through
            .checked_sub(last_period)
            .is_none_or(|debt| debt >= 300)
        || cursors.into_iter().any(|slot| slot >= residents as u64)
        || open > 7
        || count > ROAD_EDGES.len()
        || rows.len() != 2 * count + residents
    {
        return Err(INVALID);
    }
    let mut roads = RoadNetwork::default();
    for _ in 0..count {
        let key = usize::from(u16::from_le_bytes(read(&mut rows)?));
        let a = u8::try_from(key / ROAD_NODES.len()).map_err(|_| INVALID)?;
        let b = u8::try_from(key % ROAD_NODES.len()).map_err(|_| INVALID)?;
        if a >= b || !roads.set_closed(a, b, true).map_err(|_| INVALID)? {
            return Err(INVALID);
        }
    }
    let assignments = rows
        .iter()
        .map(|&code| match code {
            0 => Ok(None),
            1 => Ok(Some(Firm::Farm)),
            2 => Ok(Some(Firm::Clinic)),
            3 => Ok(Some(Firm::Market)),
            5 => Ok(Some(Firm::EastMarket)),
            _ => Err(INVALID),
        })
        .collect::<Result<Vec<_>, _>>()?;
    let debtors = [Firm::Market, Firm::EastMarket];
    let owners = std::array::from_fn::<_, 2, _>(|index| PayrollSettlement {
        firm: debtors[index],
        liquidating: false,
        account: ArrearsAccount {
            cash: balances[index].cash,
            cursor: cursors[index] as usize,
            wages_paid: 0,
            ledger_seq: 0,
        },
    });
    let payroll = PayrollCheckpoint::capture(&economy.claims, &owners, &economy.wallets)
        .map_err(|_| "paired cash seed cannot carry claims owned by a nonmarket debtor")?;
    Ok(PairedMarketSnapshot {
        phase: PairedMarketPhase {
            last_period,
            observed_through,
            blocked_periods,
        },
        policy: PairedMarketPolicy {
            farm_open: open & 1 != 0,
            central_open: open & 2 != 0,
            east_open: open & 4 != 0,
        },
        closures: roads.closure_checkpoint(),
        farm: WholesaleSupplier {
            stock: economy.farm_stock,
            cash: economy.farm_cash,
        },
        markets: balances,
        payroll,
        assignments,
    })
}

pub(super) fn run(args: &[OsString]) -> Result<(), Box<dyn std::error::Error>> {
    if args.len() != 2 {
        return Err("use --seed-paired-cash via the legacy JSON frontend".into());
    }
    let bytes = stdin_bytes(MAX)?;
    let owner = PairedMarketFile::create(Path::new(&args[1]), seed(&bytes)?)
        .map_err(|error| format!("paired cash owner refused seed: {error:?}"))?;
    let saved = owner.snapshot();
    println!(
        concat!(
            "{{\"scope\":\"native-paired-market-cash\",\"action\":\"seed\",",
            "\"last_period\":{},\"observed_through\":{},\"population\":{},\"market_claims\":{}}}"
        ),
        saved.phase.last_period,
        saved.phase.observed_through,
        saved.payroll.wallets.len(),
        saved.payroll.claims.len(),
    );
    Ok(())
}
