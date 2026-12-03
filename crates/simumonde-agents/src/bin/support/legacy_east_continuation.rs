use super::importer::{MAX_FRAME, decode, number, read, stdin_bytes};
use simumonde_agents::{
    MAX_AGENTS,
    food_queue::{
        MarketAvailability, MarketBranch, MarketCashCycle, MarketOperatingState,
        MarketPeriodPolicy, MarketPeriodReport, MarketPeriodRuntime,
        legacy_economy::{LegacyMarketContinuation, LegacyMarketCounters},
    },
    wage::Firm,
};
use std::ffi::OsString;
use std::fs;
use std::io::{self, Write};
use std::path::Path;

const MAGIC: &[u8; 8] = b"SMEV3C01";
const FIXED: usize = MAGIC.len() + 4 + 3 * 8;
const ROW: usize = 3 + 4 + 8;
pub(super) const FRAME_LIMIT: usize = FIXED + MAX_FRAME + MAX_AGENTS * ROW;
const MAX_SAFE: u64 = 9_007_199_254_740_991;

pub(super) fn run(args: &[OsString]) -> Result<(), Box<dyn std::error::Error>> {
    match args.first().and_then(|a| a.to_str()) {
        Some("seed-east") if args.len() == 2 => {
            let frame = stdin_bytes(FRAME_LIMIT)?;
            let seed = seed(&frame, MarketBranch::East)?;
            let runtime = seed.market;
            publish_new(Path::new(&args[1]), |temp| runtime.save_file(temp).map_err(|error| format!("{error:?}")))?;
            report(&runtime, "seed-fresh-local", None)?;
        }
        Some("advance-east") if args.len() >= 7 && args.len() <= 7 + MAX_AGENTS => {
            let mut runtime = MarketPeriodRuntime::open_file(Path::new(&args[1]))
                .map_err(|error| format!("cannot reopen market checkpoint: {error:?}"))?;
            let state = runtime.checkpoint().state;
            if state.branch != MarketBranch::East {
                return Err("this continuation only supports the East market".into());
            }
            let at = args[3].to_str().ok_or("invalid at")?.parse::<u64>()?;
            if at > MAX_SAFE {
                return Err("at exceeds supported simulation time".into());
            }
            let connected = match args[4].to_str() {
                Some("connected") => true,
                Some("blocked") => false,
                _ => return Err("expected connected or blocked routing policy".into()),
            };
            let east = availability(&args[5])?;
            let central = availability(&args[6])?;
            let mut slots = Vec::new();
            for arg in &args[7..] {
                let slot = arg.to_str().ok_or("invalid close slot")?.parse::<usize>()?;
                if east == MarketAvailability::Open
                    || slot >= state.assignments.len()
                    || state.assignments[slot] != Some(Firm::EastMarket)
                {
                    return Err("closure slots must belong to a closed East debtor".into());
                }
                slots.push(slot);
            }
            slots.sort_unstable();
            if slots.windows(2).any(|pair| pair[0] == pair[1]) {
                return Err("duplicate close slot".into());
            }
            // No silent loss of closure intent when no period is due.
            if !slots.is_empty() && at.saturating_sub(state.clock.last_period()) < 300 {
                return Err("closure needs a complete market period".into());
            }
            let applied = runtime
                .advance(
                    at,
                    MarketPeriodPolicy {
                        cash: MarketCashCycle {
                            branch: MarketBranch::East,
                            open: east == MarketAvailability::Open,
                            connected,
                        },
                        staffing: MarketOperatingState { east, central },
                    },
                    &slots,
                )
                .map_err(|_| "invalid native market period or policy")?;
            publish_new(Path::new(&args[2]), |temp| runtime.save_file(temp).map_err(|error| format!("{error:?}")))?;
            report(&runtime, "advance", applied.as_ref())?;
        }
        _ => return Err("expected JSON frontend or native East continuation; see scripts/import-legacy-economy.py --help".into()),
    }
    Ok(())
}

fn availability(arg: &OsString) -> Result<MarketAvailability, &'static str> {
    match arg.to_str() {
        Some("open") => Ok(MarketAvailability::Open),
        Some("closed") => Ok(MarketAvailability::Closed),
        _ => Err("expected open or closed market"),
    }
}

pub(super) struct ContinuationSeed {
    pub market: MarketPeriodRuntime,
    #[cfg(feature = "navigation")]
    pub economy: simumonde_agents::food_queue::legacy_economy::ImportedLegacyEconomy,
    #[cfg(feature = "navigation")]
    pub saved_time: u64,
}

pub(super) fn seed(frame: &[u8], branch: MarketBranch) -> Result<ContinuationSeed, &'static str> {
    let bad = "invalid legacy market continuation framing";
    let mut bytes = frame.strip_prefix(MAGIC).ok_or(bad)?;
    let len = usize::try_from(u32::from_le_bytes(read(&mut bytes)?)).map_err(|_| bad)?;
    if len > MAX_FRAME {
        return Err(bad);
    }
    let (base, mut rows) = bytes.split_at_checked(len).ok_or(bad)?;
    let economy = decode(base)?;
    let last = number(&mut rows)?;
    let time = number(&mut rows)?;
    let cursor = usize::try_from(number(&mut rows)?).map_err(|_| bad)?;
    if MAX_SAFE < time || MAX_SAFE < last || rows.len() != economy.wallets.len() * ROW {
        return Err(bad);
    }

    let n = economy.wallets.len();
    let mut jobs = Vec::with_capacity(n);
    let mut employers = Vec::with_capacity(n);
    let mut working = Vec::with_capacity(n);
    let mut work_seconds = Vec::with_capacity(n);
    let mut debtor_remainders = Vec::with_capacity(n);
    for _ in 0..n {
        let [job, employer, activity] = read::<3>(&mut rows)?;
        let seconds = f32::from_le_bytes(read(&mut rows)?);
        if activity > 6 || !(0.0..=87_600.0).contains(&seconds) {
            return Err(bad);
        }
        if branch == MarketBranch::Central && employer != 3 && seconds != 0.0 {
            return Err(bad);
        }
        jobs.push(job);
        employers.push(employer);
        working.push(activity == 1);
        work_seconds.push(seconds);
        debtor_remainders.push(f64::from_le_bytes(read(&mut rows)?));
    }
    let market = economy
        .start_market(
            branch,
            LegacyMarketContinuation {
                last_economy_at: last,
                saved_time: time,
                jobs: &jobs,
                employers: &employers,
                work_seconds: &work_seconds,
                working: &working,
                debtor_remainders: &debtor_remainders,
                debtor_cursor: cursor,
                debtor_liquidating: false, // frontend accepts open, non-liquidating markets only
                counters: LegacyMarketCounters {
                    sales: 0,
                    wages_paid: 0,
                    ledger_seq: 0,
                },
            },
        )
        .map_err(|_| "invalid or unsupported legacy market continuation state")?;
    Ok(ContinuationSeed {
        market,
        #[cfg(feature = "navigation")]
        economy,
        #[cfg(feature = "navigation")]
        saved_time: time,
    })
}

/// Keep staging private to this operation and publish a complete file
/// without replacing a preexisting path (including an input alias).
pub(super) fn publish_new(
    destination: &Path,
    stage: impl FnOnce(&Path) -> Result<(), String>,
) -> Result<(), Box<dyn std::error::Error>> {
    let name = destination.file_name().ok_or("missing output file name")?;
    let parent = destination
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    for attempt in 0..64 {
        let folder = format!(".simumonde-legacy-import-{}-{attempt}", std::process::id());
        if name.to_string_lossy().eq_ignore_ascii_case(&folder) {
            continue;
        }
        let staging = parent.join(folder);
        match fs::create_dir(&staging) {
            Ok(()) => {
                let staged = staging.join("market");
                let result = stage(&staged).and_then(|()| {
                    fs::hard_link(&staged, destination)
                        .map_err(|error| format!("cannot create output checkpoint: {error}"))
                });
                let _ = fs::remove_file(staged);
                let _ = fs::remove_dir(staging);
                return result.map_err(Into::into);
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error.into()),
        }
    }
    Err("could not create legacy checkpoint staging directory".into())
}

fn report(
    runtime: &MarketPeriodRuntime,
    action: &str,
    applied: Option<&MarketPeriodReport>,
) -> io::Result<()> {
    let checkpoint = runtime.checkpoint();
    let s = checkpoint.state;
    let (paid, bought) = applied.map_or((0, 0), |r| {
        (r.market.cash.wages, r.market.cash.procurement.quantity)
    });
    let mut out = io::BufWriter::new(io::stdout().lock());
    write!(
        out,
        concat!(
            "{{\"scope\":\"native-east-market\",\"action\":\"{}\",",
            "\"last_period\":{},\"applied\":{},\"paid\":{},\"bought\":{},",
            "\"market\":[{},{},{}],\"farm\":[{},{}],\"ledger_seq\":{},\"wallets\":["
        ),
        action,
        s.clock.last_period(),
        applied.is_some(),
        paid,
        bought,
        s.market.cash,
        s.market.stock,
        s.market.price,
        s.supplier.cash,
        s.supplier.stock,
        s.market.ledger_seq
    )?;
    for (i, wallet) in s.wallets.iter().enumerate() {
        if i != 0 {
            write!(out, ",")?;
        }
        write!(out, "{wallet}")?;
    }
    let sums = [Firm::Farm, Firm::Clinic, Firm::Market, Firm::EastMarket].map(|firm| {
        checkpoint
            .claims
            .iter()
            .filter(|row| row.firm == firm)
            .map(|row| u128::from(row.due))
            .sum::<u128>()
    });
    writeln!(
        out,
        "],\"claim_totals\":[{},{},{},{}]}}",
        sums[0], sums[1], sums[2], sums[3]
    )?;
    out.flush()
}
