use simumonde_agents::{
    food_queue::{
        EastMarketStaffCycle, FoodMarket, MarketAvailability, MarketBranch, MarketOperatingState,
        MarketPeriodCheckpoint, MarketPeriodState, WholesaleSupplier,
        fiscal::{
            EssentialAidBudget, EssentialPayrollPeriod, FiscalLedger, RegionalEssentialAdvance,
            RegionalEssentialCheckpoint, RegionalEssentialFile,
        },
        regional_supply::{RegionalPayrollPolicy, RegionalSupplyCheckpoint},
    },
    road::RoadNetwork,
    wage::{
        ArrearsAccount, Firm,
        claim_index::{IndexedClaim, PayrollSettlement},
    },
};
use std::fs;
use std::io::{self, Write};
use std::path::Path;

const HELP: &str = "\
simumonde-regional-fiscal init NEW_FILE
simumonde-regional-fiscal status FILE
simumonde-regional-fiscal advance FILE SIMULATED_SECONDS
simumonde-regional-fiscal split SOURCE NEW_FILE SIMULATED_SECONDS

The fixed offline scenario starts at second 86100, with Farm, Clinic and
Central Market open. At 86400 it renews the essential budget, pays wages,
procures food, and assesses the levy. Advance at most one period per call.
Split advances a copy without changing the source or clobbering an output.
This is a native checkpoint, not a legacy World save.\n";

type CliResult<T> = Result<T, String>;

const OPEN: RegionalPayrollPolicy = RegionalPayrollPolicy {
    market_open: true,
    staffing: MarketOperatingState {
        central: MarketAvailability::Open,
        east: MarketAvailability::Absent,
    },
};

pub(super) fn run() -> CliResult<()> {
    let args: Vec<_> = std::env::args_os().skip(1).take(5).collect();
    if args.is_empty() || (args.len() == 1 && args[0] == "--help") {
        print!("{HELP}");
        return Ok(());
    }
    match (args[0].to_str(), args.len()) {
        (Some("init"), 2) => {
            let path = Path::new(&args[1]);
            let state = initial()?;
            publish_new(path, |temp| state.save_file(temp).map_err(checkpoint_error))?;
            emit("init", &state, "seeded")
        }
        (Some("status"), 2) => emit("status", &open(Path::new(&args[1]))?, "read-only"),
        (Some("advance"), 3) => {
            let seconds = parse_time(&args[2])?;
            let path = Path::new(&args[1]);
            let mut state = open(path)?;
            let outcome = advance(&mut state, path, seconds)?;
            emit("advance", &state, outcome)
        }
        (Some("split"), 4) => {
            let seconds = parse_time(&args[3])?;
            let mut state = open(Path::new(&args[1]))?;
            let outcome = publish_new(Path::new(&args[2]), |temp| {
                let outcome = advance(&mut state, temp, seconds)?;
                // A same-time observation does not need to be written in
                // place, but splitting it must still create an exact copy.
                if !temp.exists() {
                    state.save_file(temp).map_err(checkpoint_error)?;
                }
                Ok(outcome)
            })?;
            emit("split", &state, outcome)
        }
        _ => Err("invalid arguments; use --help".to_owned()),
    }
}

fn parse_time(raw: &std::ffi::OsStr) -> CliResult<u64> {
    let text = raw.to_str().ok_or("time must be ASCII decimal seconds")?;
    if text.is_empty() || text.len() > 16 || !text.bytes().all(|b| b.is_ascii_digit()) {
        return Err("time must be bounded ASCII decimal seconds".into());
    }
    let time: u64 = text.parse().map_err(|_| "invalid time")?;
    if time > 9_007_199_254_740_991 {
        return Err("time exceeds the supported range".into());
    }
    Ok(time)
}

fn checkpoint_error(error: impl std::fmt::Debug) -> String {
    format!("checkpoint operation failed: {error:?}")
}

fn open(path: &Path) -> CliResult<RegionalEssentialFile> {
    let state = RegionalEssentialFile::open_file(path).map_err(checkpoint_error)?;
    let saved = state.checkpoint();
    if saved.supply.branch != MarketBranch::Central
        || saved.market.state.wallets.len() != 2
        || saved.other_market.is_some()
    {
        return Err("checkpoint is outside this fixed Central regional scenario".into());
    }
    Ok(state)
}

fn advance(state: &mut RegionalEssentialFile, path: &Path, time: u64) -> CliResult<&'static str> {
    match state
        .advance_and_save(path, time, OPEN, true, &[])
        .map_err(checkpoint_error)?
    {
        RegionalEssentialAdvance::ObservedOnly => Ok("observed"),
        RegionalEssentialAdvance::Committed(_) => Ok("committed"),
        RegionalEssentialAdvance::Deferred { period_end } => Err(format!(
            "accounting deferred at {period_end}; nothing published"
        )),
    }
}

/// Save under a private staging name and publish by hard-link in the same
/// parent, so even a racing initializer cannot overwrite an existing file.
fn publish_new<T>(path: &Path, stage: impl FnOnce(&Path) -> CliResult<T>) -> CliResult<T> {
    let name = path.file_name().ok_or("missing output file name")?;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    for attempt in 0..64 {
        let folder = format!(".simumonde-regional-{}-{attempt}", std::process::id());
        if name.to_string_lossy().eq_ignore_ascii_case(&folder) {
            continue;
        }
        let private = parent.join(folder);
        match fs::create_dir(&private) {
            Ok(()) => {
                let staged = private.join("checkpoint");
                let result = stage(&staged).and_then(|value| {
                    fs::hard_link(&staged, path)
                        .map_err(|error| format!("cannot create destination: {error}"))?;
                    Ok(value)
                });
                let _ = fs::remove_file(staged);
                let _ = fs::remove_dir(private);
                return result;
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(format!("cannot stage destination: {error}")),
        }
    }
    Err("could not create staging directory".into())
}

fn emit(action: &str, state: &RegionalEssentialFile, outcome: &str) -> CliResult<()> {
    let s = state.checkpoint();
    let (day, budget) = s.essential.snapshot();
    let [farm_spent, clinic_spent] = budget.spent();
    let wallets = s.market.state.wallets;
    let [farm_due, clinic_due, market_due] = [Firm::Farm, Firm::Clinic, Firm::Market].map(|firm| {
        s.market
            .claims
            .iter()
            .filter(|claim| claim.firm == firm)
            .map(|c| u128::from(c.due))
            .sum::<u128>()
    });
    let mut out = io::BufWriter::new(io::stdout().lock());
    let write = || -> io::Result<()> {
        write!(
            out,
            concat!(
                "{{\"scope\":\"native-regional-fiscal\",\"action\":\"{}\",\"outcome\":\"{}\",",
                "\"last_period\":{},\"essential_day\":{},\"spent\":[{},{}],",
                "\"treasury\":{},\"tax_revenue\":{},\"public_sequence\":{},",
                "\"farm\":[{},{}],\"clinic_cash\":{},\"market\":[{},{}],",
                "\"wallets\":[{},{}],\"claims\":[{},{},{}],\"wages_paid\":[{},{},{}],\"latest_public\":"
            ),
            action,
            outcome,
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
            wallets[0],
            wallets[1],
            farm_due,
            clinic_due,
            market_due,
            s.farm.account.wages_paid,
            s.clinic.account.wages_paid,
            s.market.state.debtor.account.wages_paid
        )?;
        if let Some(posting) = s.last_posting {
            let funded: u64 = posting.funding.iter().map(|entry| entry.amount).sum();
            let levy: u64 = posting.levy.iter().map(|entry| entry.amount).sum();
            write!(
                out,
                "{{\"period\":{},\"funded\":{funded},\"levy\":{levy}}}",
                posting.period_end
            )?;
        } else {
            write!(out, "null")?;
        }
        writeln!(out, "}}")?;
        out.flush()
    };
    write().map_err(|error| format!("cannot write status: {error}"))
}

fn account(firm: Firm, cash: u64) -> PayrollSettlement {
    PayrollSettlement {
        firm,
        liquidating: false,
        account: ArrearsAccount {
            cash,
            wages_paid: 0,
            ledger_seq: 0,
            cursor: 0,
        },
    }
}

fn initial() -> CliResult<RegionalEssentialFile> {
    let market = FoodMarket {
        cash: 200,
        stock: 0,
        price: 4,
        ledger_seq: 0,
        sales: 0,
    };
    let farm = WholesaleSupplier { cash: 0, stock: 10 };
    let supply = RegionalSupplyCheckpoint {
        branch: MarketBranch::Central,
        closures: RoadNetwork::default().closure_checkpoint(),
        market,
        farm,
        blocked_periods: 0,
    };
    let claims = [
        (Firm::Farm, 0, 4),
        (Firm::Clinic, 0, 5),
        (Firm::Market, 0, 9),
        (Firm::Market, 1, 4),
    ]
    .map(|(firm, slot, due)| IndexedClaim { firm, slot, due })
    .to_vec();
    let market = MarketPeriodCheckpoint {
        state: MarketPeriodState {
            branch: MarketBranch::Central,
            clock: EastMarketStaffCycle::new(86_100),
            market,
            supplier: farm,
            debtor: account(Firm::Market, 200),
            wallets: vec![u16::MAX - 4, 100],
            assignments: vec![None; 2],
            east_work_seconds: vec![0.0; 2],
            east_working: vec![false; 2],
            credits: vec![0.0; 2],
            remainders: vec![0.0; 2],
        },
        claims,
    };
    RegionalEssentialFile::from_checkpoint(RegionalEssentialCheckpoint {
        market,
        supply,
        public: FiscalLedger::from_legacy_without_tax(130, 0, 86_100)
            .unwrap()
            .checkpoint(),
        essential: EssentialPayrollPeriod::from_snapshot(
            0,
            EssentialAidBudget::from_spent(120, 120).unwrap(),
            86_100,
        )
        .unwrap(),
        farm: account(Firm::Farm, 0),
        clinic: account(Firm::Clinic, 0),
        other_market: None,
        last_posting: None,
    })
    .map_err(checkpoint_error)
}
