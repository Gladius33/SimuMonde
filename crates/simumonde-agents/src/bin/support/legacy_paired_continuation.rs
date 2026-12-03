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
const LEDGER_MAGIC: &[u8; 8] = b"SMEV3D02";
const LEDGER_ROW: usize = 3 * 8 + 4 + 1;
const LEDGER_LIMIT: usize = 96;
const FIXED: usize = MAGIC.len() + 4 + 5 * 8 + 3;
const MAX: usize =
    FIXED + MAX_FRAME + MAX_AGENTS + 2 * ROAD_EDGES.len() + LEDGER_LIMIT * LEDGER_ROW;
const INVALID: &str = "invalid or unsupported paired legacy cash frame";
const INVALID_LEDGER: &str = "invalid or unreconciled paired legacy ledger proof";

#[derive(Clone, Copy, Default)]
struct PostingCounts {
    sales: u64,
    wages: u64,
    sequence: u64,
}

fn market(saved: ImportedLegacyMarket, counts: PostingCounts) -> FoodMarket {
    FoodMarket {
        stock: saved.stock,
        cash: saved.cash,
        price: saved.price,
        ledger_seq: counts.sequence,
        sales: counts.sales,
    }
}

fn posting_counts(
    mut rows: &[u8],
    residents: usize,
    observed: u64,
) -> Result<[PostingCounts; 2], &'static str> {
    let count = rows.len() / LEDGER_ROW;
    let mut totals = [PostingCounts::default(); 2];
    let mut previous_time = 0;
    for ordinal in 1..=count as u64 {
        let sequence = number(&mut rows)?;
        let time = number(&mut rows)?;
        let amount = number(&mut rows)?;
        let agent = u32::from_le_bytes(read(&mut rows)?) as usize;
        let [kind] = read::<1>(&mut rows)?;
        if sequence != ordinal || time < previous_time || time > observed {
            return Err(INVALID_LEDGER);
        }
        let resident = (1..=residents).contains(&agent);
        match kind {
            1 | 2 if resident && (2..=4).contains(&amount) => {
                let owner = &mut totals[usize::from(kind - 1)];
                owner.sales += 1;
                owner.sequence += 1;
            }
            3 | 4 if resident && (1..=65_535).contains(&amount) => {
                let owner = &mut totals[usize::from(kind - 3)];
                owner.wages += amount;
                owner.sequence += 1;
            }
            5 | 6 if agent == 0 && (1..=20_000).contains(&amount) => {
                totals[usize::from(kind - 5)].sequence += 1;
            }
            _ => return Err(INVALID_LEDGER),
        }
        previous_time = time;
    }
    Ok(totals)
}

fn seed(mut data: &[u8]) -> Result<PairedMarketSnapshot, &'static str> {
    let has_ledger = if let Some(tail) = data.strip_prefix(LEDGER_MAGIC) {
        data = tail;
        true
    } else {
        data = data.strip_prefix(MAGIC).ok_or(INVALID)?;
        false
    };
    let len = usize::try_from(u32::from_le_bytes(read(&mut data)?)).map_err(|_| INVALID)?;
    if len > MAX_FRAME {
        return Err(INVALID);
    }
    let (base, mut rows) = data.split_at_checked(len).ok_or(INVALID)?;
    let economy = decode(base)?;
    if economy.treasury != 0 || economy.clinic_cash != 0 {
        return Err("unowned cash in paired seed");
    }
    let last_period = number(&mut rows)?;
    let observed_through = number(&mut rows)?;
    let blocked_periods = number(&mut rows)?;
    let cursors = [number(&mut rows)?, number(&mut rows)?];
    let [open, count] = read::<2>(&mut rows)?;
    let count = usize::from(count);
    let ledger_rows = if has_ledger {
        let [number] = read::<1>(&mut rows)?;
        if !(1..=LEDGER_LIMIT).contains(&usize::from(number)) {
            return Err(INVALID_LEDGER);
        }
        usize::from(number)
    } else {
        0
    };
    let residents = economy.wallets.len();
    if observed_through >= 86_400
        || observed_through
            .checked_sub(last_period)
            .is_none_or(|debt| debt >= 300)
        || cursors.into_iter().any(|slot| slot >= residents as u64)
        || open > 7
        || count > ROAD_EDGES.len()
        || rows.len() != 2 * count + residents + ledger_rows * LEDGER_ROW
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
    let (assignment_rows, ledger) = rows.split_at(residents);
    let totals = posting_counts(ledger, residents, observed_through)?;
    if totals[0].sales + totals[1].sales != economy.global_sales
        || totals[0].wages + totals[1].wages != economy.global_wages_paid
        || totals[0].sequence + totals[1].sequence != economy.global_ledger_seq
    {
        return Err(INVALID_LEDGER);
    }
    let balances = [
        market(economy.central, totals[0]),
        market(economy.east.ok_or(INVALID)?, totals[1]),
    ];
    let assignments = assignment_rows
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
            wages_paid: totals[index].wages,
            ledger_seq: totals[index].sequence,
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
