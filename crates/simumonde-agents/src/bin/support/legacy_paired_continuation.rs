//! Strict seed for the existing paired cash authority, not a World save.
use super::{
    east::publish_new,
    importer::{MAX_FRAME, decode, number, read, stdin_bytes},
};
use simumonde_agents::{
    MAX_AGENTS,
    food_queue::{
        FoodMarket, WholesaleSupplier,
        fiscal::{FiscalCheckpoint, FiscalLedger},
        legacy_economy::{ImportedLegacyEconomy, ImportedLegacyMarket},
        regional_supply::{
            PairedFarmProduction, PairedMarketFile, PairedMarketPhase, PairedMarketPolicy,
            PairedMarketSnapshot,
        },
    },
    road::{ROAD_EDGES, ROAD_NODES, RoadNetwork},
    wage::{
        ArrearsAccount, Firm, claim_index::PayrollSettlement, payroll_checkpoint::PayrollCheckpoint,
    },
};
use std::ffi::OsString;
use std::path::Path;

#[cfg(feature = "legacy-full")]
#[path = "legacy_paired_waiting.rs"]
mod waiting;

const MAGIC: &[u8; 8] = b"SMEV3D01";
const LEDGER_MAGIC: &[u8; 8] = b"SMEV3D02";
const AID_MAGIC: &[u8; 8] = b"SMEV3D03";
const SPENT_AID_MAGIC: &[u8; 8] = b"SMEV3D06";
const HOUSEHOLD_MAGIC: &[u8; 8] = b"SMEV3D04";
const AID_FIXED: usize = 5 * 8;
const MAX_TICK: u64 = 9_007_199_254_740_991;
const LEDGER_ROW: usize = 3 * 8 + 4 + 1;
const LEDGER_LIMIT: usize = 96;
const FIXED: usize = MAGIC.len() + 4 + 5 * 8 + 3;
const MAX: usize = FIXED
    + MAX_FRAME
    + 2 * MAX_AGENTS
    + MAX_AGENTS / 2
    + AID_FIXED
    + 2 * ROAD_EDGES.len()
    + LEDGER_LIMIT * LEDGER_ROW
    + 12
    + 18
    + 256 * (40 + 10);
const INVALID: &str = "invalid or unsupported paired legacy cash frame";
const INVALID_LEDGER: &str = "invalid or unreconciled paired legacy ledger proof";

#[derive(Clone, Copy, Default)]
struct PostingCounts {
    sales: u64,
    wages: u64,
    sequence: u64,
    freight: u64,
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

#[derive(Clone, Copy)]
struct Posting {
    time: u64,
    amount: u64,
    agent: usize,
    kind: u8,
}

fn posting_counts(
    mut rows: &[u8],
    economy: &ImportedLegacyEconomy,
    observed: u64,
    spent: Option<u64>,
) -> Result<[PostingCounts; 2], &'static str> {
    let count = rows.len() / LEDGER_ROW;
    let residents = economy.wallets.len();
    let mut totals = [PostingCounts::default(); 2];
    let mut previous_time = 0;
    let mut history = Vec::new();
    let mut pending: Option<Posting> = None;
    let mut aid_total = 0;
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
        if let Some(aid) = pending.take() {
            if !matches!(kind, 1 | 2)
                || (time, agent) != (aid.time, aid.agent)
                || amount < aid.amount
            {
                return Err(INVALID_LEDGER);
            }
            totals[usize::from(kind - 1)].sequence += 1;
        }
        let row = Posting {
            time,
            amount,
            agent,
            kind,
        };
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
                let owner = &mut totals[usize::from(kind - 5)];
                owner.sequence += 1;
                owner.freight += amount;
            }
            7 if spent.is_some() && resident && (1..=4).contains(&amount) => {
                aid_total += amount;
                pending = Some(row);
            }
            _ => return Err(INVALID_LEDGER),
        }
        if spent.is_some() {
            history.push(row);
        }
        previous_time = time;
    }
    if let Some(expected) = spent {
        if pending.is_some() || !(1..=120).contains(&expected) || aid_total != expected {
            return Err(INVALID_LEDGER);
        }
        verify_aided_flows(economy, &history)?;
    }
    Ok(totals)
}

/// Verify the projected saved balances permit this complete posting history.
/// Reconstruct only predecessor cash, not unrecorded opening stock or budgets.
fn verify_aided_flows(
    economy: &ImportedLegacyEconomy,
    history: &[Posting],
) -> Result<(), &'static str> {
    let limit = MAX_TICK;
    let bad = INVALID_LEDGER;
    let mut wallets: Vec<u64> = economy
        .wallets
        .iter()
        .map(|&money| u64::from(money))
        .collect();
    let mut market = [economy.central.cash, economy.east.ok_or(bad)?.cash];
    let mut farm = economy.farm_cash;
    let mut treasury = economy.treasury;
    for (index, row) in history.iter().enumerate().rev() {
        let amount = row.amount;
        match row.kind {
            1 | 2 => {
                let wallet = &mut wallets[row.agent - 1];
                if index > 0 && history[index - 1].kind == 7 && *wallet != 0 {
                    // Public aid fills exactly the shortfall; the sale leaves zero.
                    return Err(bad);
                }
                *wallet = wallet
                    .checked_add(amount)
                    .filter(|&value| value <= u64::from(u16::MAX))
                    .ok_or(bad)?;
                let cash = &mut market[usize::from(row.kind - 1)];
                *cash = cash.checked_sub(amount).ok_or(bad)?;
            }
            3 | 4 => {
                let wallet = &mut wallets[row.agent - 1];
                *wallet = wallet.checked_sub(amount).ok_or(bad)?;
                let cash = &mut market[usize::from(row.kind - 3)];
                *cash = cash
                    .checked_add(amount)
                    .filter(|&value| value <= limit)
                    .ok_or(bad)?;
            }
            5 | 6 => {
                farm = farm.checked_sub(amount).ok_or(bad)?;
                let cash = &mut market[usize::from(row.kind - 5)];
                *cash = cash
                    .checked_add(amount)
                    .filter(|&value| value <= limit)
                    .ok_or(bad)?;
            }
            7 => {
                if treasury < 120 {
                    return Err(bad);
                }
                treasury = treasury
                    .checked_add(amount)
                    .filter(|&value| value <= limit)
                    .ok_or(bad)?;
                let wallet = &mut wallets[row.agent - 1];
                *wallet = wallet.checked_sub(amount).ok_or(bad)?;
            }
            _ => return Err(bad),
        }
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Cash,
    Aid,
    SpentAid,
    Households,
}

struct ServiceSeed {
    tick: u64,
    public: Option<FiscalLedger>,
    spent: u64,
    hunger: Vec<u8>,
    trust: Vec<u8>,
}

struct Seed {
    state: PairedMarketSnapshot,
    service: Option<ServiceSeed>,
}

fn read_service(
    mut rows: &[u8],
    residents: usize,
    treasury: u64,
    sequence: u64,
    last_period: u64,
    mode: Mode,
) -> Result<ServiceSeed, &'static str> {
    let bad = "unsupported paired legacy food-service frontier";
    let tick = number(&mut rows)?;
    let (public, spent) = if matches!(mode, Mode::Aid | Mode::SpentAid) {
        let assessed_day = number(&mut rows)?;
        let revenue = number(&mut rows)?;
        let budget_day = number(&mut rows)?;
        let spent = number(&mut rows)?;
        if [assessed_day, revenue, budget_day] != [0; 3]
            || (mode == Mode::Aid && spent != 0)
            || (mode == Mode::SpentAid && !(1..=120).contains(&spent))
        {
            return Err(bad);
        }
        (
            Some(
                FiscalLedger::from_checkpoint(
                    FiscalCheckpoint {
                        assessed_day,
                        treasury,
                        revenue,
                        ledger_seq: sequence,
                    },
                    last_period,
                )
                .map_err(|_| bad)?,
            ),
            spent,
        )
    } else {
        (None, 0)
    };
    if tick > MAX_TICK
        || !residents.is_multiple_of(2)
        || rows.len() != residents + residents / 2
        || rows.iter().any(|&value| value > 100)
    {
        return Err(bad);
    }
    let (hunger, trust) = rows.split_at(residents);
    Ok(ServiceSeed {
        tick,
        public,
        spent,
        hunger: hunger.to_vec(),
        trust: trust.to_vec(),
    })
}

fn seed(
    mut data: &[u8],
    mode: Mode,
    production: Option<PairedFarmProduction>,
) -> Result<Seed, &'static str> {
    let (tail, has_ledger, wire_mode) = if let Some(tail) = data.strip_prefix(AID_MAGIC) {
        (tail, true, Mode::Aid)
    } else if let Some(tail) = data.strip_prefix(SPENT_AID_MAGIC) {
        (tail, true, Mode::SpentAid)
    } else if let Some(tail) = data.strip_prefix(HOUSEHOLD_MAGIC) {
        (tail, true, Mode::Households)
    } else if let Some(tail) = data.strip_prefix(LEDGER_MAGIC) {
        (tail, true, Mode::Cash)
    } else {
        (data.strip_prefix(MAGIC).ok_or(INVALID)?, false, Mode::Cash)
    };
    if wire_mode != mode {
        return Err(INVALID);
    }
    data = tail;
    let len = usize::try_from(u32::from_le_bytes(read(&mut data)?)).map_err(|_| INVALID)?;
    if len > MAX_FRAME {
        return Err(INVALID);
    }
    let (base, mut rows) = data.split_at_checked(len).ok_or(INVALID)?;
    let economy = decode(base)?;
    if (!matches!(mode, Mode::Aid | Mode::SpentAid) && economy.treasury != 0)
        || economy.clinic_cash != 0
    {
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
        if usize::from(number) > LEDGER_LIMIT || (mode == Mode::Cash && number == 0) {
            return Err(INVALID_LEDGER);
        }
        usize::from(number)
    } else {
        0
    };
    let residents = economy.wallets.len();
    let service_bytes = match mode {
        Mode::Cash => 0,
        Mode::Aid | Mode::SpentAid => AID_FIXED + residents + residents / 2,
        Mode::Households => 8 + residents + residents / 2,
    };
    if observed_through >= 86_400
        || observed_through
            .checked_sub(last_period)
            .is_none_or(|debt| debt >= 300)
        || cursors.into_iter().any(|slot| slot >= residents as u64)
        || open > 7
        || count > ROAD_EDGES.len()
        || rows.len() != 2 * count + residents + ledger_rows * LEDGER_ROW + service_bytes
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
    let (assignment_rows, rows) = rows.split_at(residents);
    let (ledger, service) = rows.split_at(ledger_rows * LEDGER_ROW);
    let service = if mode != Mode::Cash {
        Some(read_service(
            service,
            residents,
            economy.treasury,
            economy.global_ledger_seq,
            last_period,
            mode,
        )?)
    } else {
        None
    };
    let spent = service
        .as_ref()
        .filter(|_| mode == Mode::SpentAid)
        .map(|service| service.spent);
    let totals = posting_counts(ledger, &economy, observed_through, spent)?;
    if let Some(production) = production {
        let freight = totals[0].freight + totals[1].freight;
        if !(0.5..=2.0).contains(&production.yield_multiplier)
            || production.total_produced != economy.farm_stock + freight
            || economy.farm_cash < freight
            || last_period < 28_800
            || (last_period - 28_800) % 300 != 0
        {
            return Err("unreconciled historical farm production or due phase");
        }
    }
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
    let state = PairedMarketSnapshot {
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
    };
    Ok(Seed { state, service })
}

fn private_stage(_temp: &Path) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let directory = _temp.parent().ok_or("missing paired staging directory")?;
        std::fs::set_permissions(directory, std::fs::Permissions::from_mode(0o700))
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

pub(super) fn run(args: &[OsString]) -> Result<(), Box<dyn std::error::Error>> {
    let required_closed = match args {
        [_, _] => None,
        [_, _, flag, outlet] if flag == "--require-closed-outlet" => match outlet.to_str() {
            Some("market") => Some(false),
            Some("market-east") => Some(true),
            _ => return Err("unknown required paired outlet".into()),
        },
        _ => return Err("use the paired seed modes via the legacy JSON frontend".into()),
    };
    let mode = if args[0] == "seed-paired-aid" {
        Mode::Aid
    } else if args[0] == "seed-paired-spent-aid" {
        Mode::SpentAid
    } else if args[0] == "seed-paired-households" || args[0] == "seed-paired-waiting" {
        Mode::Households
    } else {
        Mode::Cash
    };
    let bytes = stdin_bytes(MAX)?;
    let waits = args[0] == "seed-paired-waiting";
    #[cfg(not(feature = "legacy-full"))]
    if waits {
        return Err("paired waiting requires legacy-full".into());
    }
    let frame = bytes.as_slice();
    #[cfg(feature = "legacy-full")]
    let (frame, observation) = if waits {
        let (cash, observed) = waiting::split(frame)?;
        (cash, Some(observed))
    } else {
        (frame, None)
    };
    let (frame, production) = if args[0] == "seed-paired-production" {
        let mut frame = frame.strip_prefix(b"SMEV3D07").ok_or(INVALID)?;
        let total_produced = number(&mut frame)?;
        let yield_multiplier = f64::from_le_bytes(read(&mut frame)?);
        (
            frame,
            Some(PairedFarmProduction {
                total_produced,
                yield_multiplier,
            }),
        )
    } else {
        (frame, None)
    };
    let Seed { state, service } = seed(frame, mode, production)?;
    if required_closed.is_some_and(|east| {
        if east {
            state.policy.east_open
        } else {
            state.policy.central_open
        }
    }) {
        return Err(
            "paired seed requires the selected outlet to be administratively closed".into(),
        );
    }
    let saved = (
        state.phase.last_period,
        state.phase.observed_through,
        state.payroll.wallets.len(),
        state.payroll.claims.len(),
    );
    let path = Path::new(&args[1]);
    let scope = if let Some(service) = service {
        let time = state.phase.observed_through as f64;
        publish_new(path, |temp| {
            private_stage(temp)?;
            let mut owner = PairedMarketFile::create(temp, state).map_err(|e| format!("{e:?}"))?;
            #[cfg(feature = "legacy-full")]
            if let Some(observation) = observation {
                waiting::attach(&mut owner, observation, service.tick, time, &service.hunger)?;
            } else {
                owner
                    .attach_customers(service.tick, time, &service.hunger)
                    .map_err(|e| format!("{e:?}"))?;
            }
            #[cfg(not(feature = "legacy-full"))]
            owner
                .attach_customers(service.tick, time, &service.hunger)
                .map_err(|e| format!("{e:?}"))?;
            owner
                .attach_household_funding(&service.trust)
                .map_err(|e| format!("{e:?}"))?;
            if let Some(public) = service.public {
                owner
                    .attach_public_food_aid(public, Some(0), service.spent)
                    .map_err(|e| format!("{e:?}"))?;
            }
            Ok(())
        })?;
        if waits {
            "native-paired-market-waiting"
        } else if mode == Mode::Aid {
            "native-paired-market-aid"
        } else if mode == Mode::SpentAid {
            "native-paired-market-spent-aid"
        } else {
            "native-paired-market-households"
        }
    } else if let Some(production) = production {
        publish_new(path, |temp| {
            private_stage(temp)?;
            let mut owner = PairedMarketFile::create(temp, state).map_err(|e| format!("{e:?}"))?;
            owner
                .attach_farm_production(production)
                .map_err(|e| format!("{e:?}"))
        })?;
        "native-paired-market-production"
    } else {
        PairedMarketFile::create(path, state)
            .map_err(|error| format!("paired cash owner refused seed: {error:?}"))?;
        "native-paired-market-cash"
    };
    println!(
        concat!(
            "{{\"scope\":\"{}\",\"action\":\"seed\",",
            "\"last_period\":{},\"observed_through\":{},\"population\":{},\"market_claims\":{}}}"
        ),
        scope, saved.0, saved.1, saved.2, saved.3
    );
    Ok(())
}
