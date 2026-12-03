use super::{
    east::{FRAME_LIMIT, publish_new, seed},
    importer::{number, read, stdin_bytes},
};
use simumonde_agents::{
    food_queue::{
        MarketAvailability, MarketBranch, MarketOperatingState,
        fiscal::{
            EssentialAidBudget, EssentialPayrollPeriod, FiscalCheckpoint, RegionalEssentialAdvance,
            RegionalEssentialCheckpoint, RegionalEssentialFile,
        },
        regional_supply::{RegionalPayrollPolicy, RegionalSupplyCheckpoint},
    },
    road::{ROAD_EDGES, ROAD_NODES, RoadNetwork},
    wage::{ArrearsAccount, Firm, claim_index::PayrollSettlement},
};
use std::ffi::OsString;
use std::io::{self, Write};
use std::path::Path;

const MAGIC: &[u8; 8] = b"SMEV3R01";
pub(super) const MAX: usize = MAGIC.len() + 4 + FRAME_LIMIT + 8 * 8 + 1 + ROAD_EDGES.len() * 2;

pub(super) fn run(args: &[OsString]) -> Result<(), Box<dyn std::error::Error>> {
    match (args[0].to_str(), args.len()) {
        (Some("seed-regional"), 2) => {
            let frame = stdin_bytes(MAX)?;
            let owner = import(&frame)?;
            publish_new(Path::new(&args[1]), |path| {
                owner.save_file(path).map_err(|e| format!("{e:?}"))
            })?;
            report(&owner, "seed-fresh-local")?;
        }
        (Some("advance-regional"), 6) => {
            let mut owner = RegionalEssentialFile::open_file(Path::new(&args[1]))
                .map_err(|e| format!("cannot reopen joined checkpoint: {e:?}"))?;
            let saved = owner.checkpoint();
            if saved.supply.branch != MarketBranch::Central || saved.other_market.is_some() {
                return Err("this continuation only supports the Central regional slice".into());
            }
            if args[4] != "open" {
                return Err("future Central must be explicitly open".into());
            }
            let clinic_open = match args[5].to_str() {
                Some("open") => true,
                Some("closed") => false,
                _ => return Err("future Clinic must be explicitly open or closed".into()),
            };
            let at = args[3]
                .to_str()
                .ok_or("invalid simulated time")?
                .parse::<u64>()?;
            if at > 9_007_199_254_740_991 {
                return Err("simulated time exceeds legacy integer domain".into());
            }
            let mut action = "observed";
            publish_new(Path::new(&args[2]), |path| {
                let step = owner
                    .advance_and_save(
                        path,
                        at,
                        RegionalPayrollPolicy {
                            market_open: true,
                            staffing: MarketOperatingState {
                                central: MarketAvailability::Open,
                                east: MarketAvailability::Absent,
                            },
                        },
                        clinic_open,
                        &[],
                    )
                    .map_err(|e| format!("regional continuation failed: {e:?}"))?;
                match step {
                    RegionalEssentialAdvance::Deferred { period_end } => {
                        return Err(format!("regional accounting deferred at {period_end}"));
                    }
                    RegionalEssentialAdvance::ObservedOnly => {}
                    RegionalEssentialAdvance::Committed(_) => action = "committed",
                }
                if !path.exists() {
                    owner.save_file(path).map_err(|e| format!("{e:?}"))?;
                }
                Ok(())
            })?;
            report(&owner, action)?;
        }
        _ => {
            return Err(
                "see scripts/import-legacy-economy.py --help for regional continuation".into(),
            );
        }
    }
    Ok(())
}

pub(super) fn import(frame: &[u8]) -> Result<RegionalEssentialFile, &'static str> {
    let bad = "invalid or unsupported legacy regional fiscal data";
    let mut bytes = frame.strip_prefix(MAGIC).ok_or(bad)?;
    let len = usize::try_from(u32::from_le_bytes(read(&mut bytes)?)).map_err(|_| bad)?;
    if len > FRAME_LIMIT {
        return Err(bad);
    }
    let (market, mut tail) = bytes.split_at_checked(len).ok_or(bad)?;
    let seed = seed(market, MarketBranch::Central)?;
    if seed.economy.east.is_some() {
        return Err(bad);
    }
    let market = seed.market.checkpoint();
    let farm_cursor = usize::try_from(number(&mut tail)?).map_err(|_| bad)?;
    let clinic_cursor = usize::try_from(number(&mut tail)?).map_err(|_| bad)?;
    let public = FiscalCheckpoint {
        assessed_day: number(&mut tail)?,
        treasury: seed.economy.treasury,
        revenue: number(&mut tail)?,
        ledger_seq: seed.economy.global_ledger_seq,
    };
    let budget_day = number(&mut tail)?;
    let blocked_periods = number(&mut tail)?;
    let budget =
        EssentialAidBudget::from_spent(number(&mut tail)?, number(&mut tail)?).map_err(|_| bad)?;
    let essential = EssentialPayrollPeriod::from_snapshot(budget_day, budget, seed.saved_time)
        .map_err(|_| bad)?;
    let roads = usize::from(read::<1>(&mut tail)?[0]);
    if roads > ROAD_EDGES.len() || tail.len() != roads * 2 {
        return Err(bad);
    }
    let mut network = RoadNetwork::default();
    for _ in 0..roads {
        // The archived undirected edge key is min(a,b)*node_count + max(a,b).
        let key = usize::from(u16::from_le_bytes(read(&mut tail)?));
        let a = u8::try_from(key / ROAD_NODES.len()).map_err(|_| bad)?;
        let b = u8::try_from(key % ROAD_NODES.len()).map_err(|_| bad)?;
        if a >= b || !network.set_closed(a, b, true).map_err(|_| bad)? {
            return Err(bad);
        }
    }
    let supply = RegionalSupplyCheckpoint {
        branch: MarketBranch::Central,
        closures: network.closure_checkpoint(),
        farm: market.state.supplier,
        market: market.state.market,
        blocked_periods,
    };
    let debtor = |firm, cash, cursor| PayrollSettlement {
        firm,
        liquidating: false,
        account: ArrearsAccount {
            cash,
            cursor,
            ledger_seq: 0,
            wages_paid: 0,
        },
    };
    RegionalEssentialFile::from_checkpoint(RegionalEssentialCheckpoint {
        supply,
        market,
        public,
        essential,
        farm: debtor(Firm::Farm, seed.economy.farm_cash, farm_cursor),
        clinic: debtor(Firm::Clinic, seed.economy.clinic_cash, clinic_cursor),
        other_market: None,
        last_posting: None, // historic global sequence retained, local receipt history not reconstructed
    })
    .map_err(|_| bad)
}

fn report(owner: &RegionalEssentialFile, action: &str) -> io::Result<()> {
    let s = owner.checkpoint();
    let (day, budget) = s.essential.snapshot();
    let [farm_spent, clinic_spent] = budget.spent();
    let mut out = io::BufWriter::new(io::stdout().lock());
    write!(
        out,
        concat!(
            "{{\"scope\":\"native-regional-fiscal\",\"action\":\"{}\",",
            "\"last_period\":{},\"essential_day\":{},\"spent\":[{},{}],",
            "\"treasury\":{},\"tax_revenue\":{},\"public_sequence\":{},",
            "\"farm\":[{},{}],\"clinic_cash\":{},\"market\":[{},{}],",
            "\"closed_edges\":{},\"blocked_periods\":{},\"wallets\":["
        ),
        action,
        s.market.state.clock.last_period(),
        day,
        farm_spent,
        clinic_spent,
        s.public.treasury,
        s.public.revenue,
        s.public.ledger_seq,
        s.supply.farm.cash,
        s.supply.farm.stock,
        s.clinic.account.cash,
        s.supply.market.cash,
        s.supply.market.stock,
        s.supply.closures.closed_edges.len(),
        s.supply.blocked_periods
    )?;
    for (i, wallet) in s.market.state.wallets.iter().enumerate() {
        if i != 0 {
            write!(out, ",")?;
        }
        write!(out, "{wallet}")?;
    }
    let [farm, clinic, market] = [Firm::Farm, Firm::Clinic, Firm::Market].map(|firm| {
        s.market
            .claims
            .iter()
            .filter(|c| c.firm == firm)
            .map(|c| u128::from(c.due))
            .sum::<u128>()
    });
    writeln!(
        out,
        "],\"claim_totals\":[{farm},{clinic},{market}],\"wages_paid\":[{},{},{}]}}",
        s.farm.account.wages_paid,
        s.clinic.account.wages_paid,
        s.market.state.debtor.account.wages_paid
    )?;
    out.flush()
}
