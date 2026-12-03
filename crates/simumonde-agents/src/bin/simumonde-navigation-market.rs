//! Native joined navigation and payroll checkpoint demo, not a general World.
#[cfg(all(feature = "navigation", feature = "economy"))]
fn main() -> std::process::ExitCode {
    use std::io::Write;
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if let Err(error) = demo::run(&args).and_then(|output| {
        writeln!(std::io::stdout().lock(), "{output}").map_err(|error| error.to_string())
    }) {
        let _ = writeln!(std::io::stderr().lock(), "{error}");
        return std::process::ExitCode::FAILURE;
    }
    std::process::ExitCode::SUCCESS
}

#[cfg(not(all(feature = "navigation", feature = "economy")))]
fn main() -> std::process::ExitCode {
    eprintln!("simumonde-navigation-market requires navigation and economy");
    std::process::ExitCode::FAILURE
}

#[cfg(all(feature = "navigation", feature = "economy"))]
mod demo {
    use simumonde_agents::LegacyPopulation;
    use simumonde_agents::food_queue::{
        EastMarketStaffCycle, FoodMarket, MarketAvailability, MarketBranch, MarketCashCycle,
        MarketOperatingState, MarketPeriodCheckpoint, MarketPeriodPolicy, MarketPeriodRuntime,
        MarketPeriodState, WholesaleSupplier,
    };
    use simumonde_agents::mobility::MobilityWorld;
    use simumonde_agents::navigation_market::{
        MarketAdvance, NavigationMarket, NavigationMarketCheckpoint, NavigationMarketSession,
        NavigationMarketStep,
    };
    use simumonde_agents::navigation_session::NavigationSetup;
    use simumonde_agents::road::RoadNetwork;
    use simumonde_agents::wage::{
        ArrearsAccount, Firm,
        claim_index::{IndexedClaim, PayrollSettlement},
    };
    use simumonde_core::command_checkpoint;
    use simumonde_core::command_receipts::RECEIPT_LIMIT;
    use simumonde_core::command_transaction::CommandOutcome;
    use std::ffi::OsString;
    use std::path::Path;

    const USAGE: &str = "Usage:\n  simumonde-navigation-market init <checkpoint>\n  simumonde-navigation-market status <checkpoint>\n  simumonde-navigation-market advance <checkpoint> <simulation-second> [--close-slot <slot>]\n  simumonde-navigation-market session-init <checkpoint>\n  simumonde-navigation-market session-status <checkpoint>\n  simumonde-navigation-market session-advance <checkpoint> <receipt-key> <simulation-second> [--close-slot <slot>]\n\nSingle local writer. The fixture starts at 29099, one second before payroll. Successful commands return JSON.";
    const POLICY: MarketPeriodPolicy = MarketPeriodPolicy {
        cash: MarketCashCycle {
            branch: MarketBranch::Central,
            open: true,
            connected: true,
        },
        staffing: MarketOperatingState {
            east: MarketAvailability::Absent,
            central: MarketAvailability::Open,
        },
    };

    pub fn run(args: &[OsString]) -> Result<String, String> {
        match args {
            [help] if help == "-h" || help == "--help" => Ok(USAGE.to_owned()),
            [mode, path] if mode == "init" => {
                let path = Path::new(path);
                match path.symlink_metadata() {
                    Ok(_) => return Err("destination already exists".to_owned()),
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                    Err(error) => return Err(fail(error)),
                }
                let world = fixture()?;
                world.save_file(path).map_err(fail)?;
                Ok(status(&world))
            }
            [mode, path] if mode == "status" => {
                let world = NavigationMarket::open_file(Path::new(path), setup()).map_err(fail)?;
                Ok(status(&world))
            }
            [mode, path, time] if mode == "advance" => advance(path, time, &[]),
            [mode, path, time, option, slot] if mode == "advance" && option == "--close-slot" => {
                let slot = parse(slot).ok_or("invalid closure slot")?;
                advance(path, time, &[slot])
            }
            [mode, path] if mode == "session-init" => {
                let world = fixture()?;
                NavigationMarketSession::create(Path::new(path), &world).map_err(fail)?;
                Ok(format!(
                    r#"{{"retained_receipts":0,"world":{}}}"#,
                    status(&world)
                ))
            }
            [mode, path] if mode == "session-status" => {
                let path = Path::new(path);
                let owner = NavigationMarketSession::open(path, setup()).map_err(fail)?;
                let state = owner.checkpoint().map_err(fail)?;
                let count = receipt_count(path)?;
                Ok(format!(
                    r#"{{"retained_receipts":{count},"world":{}}}"#,
                    status_of(&state)
                ))
            }
            [mode, path, key, time] if mode == "session-advance" => {
                session_advance(path, key, time, &[])
            }
            [mode, path, key, time, option, slot]
                if mode == "session-advance" && option == "--close-slot" =>
            {
                let slot = parse(slot).ok_or("invalid closure slot")?;
                session_advance(path, key, time, &[slot])
            }
            _ => Err(USAGE.to_owned()),
        }
    }

    fn parse<T: std::str::FromStr>(input: &OsString) -> Option<T> {
        let text = input.to_str()?;
        if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        text.parse().ok()
    }

    fn setup() -> NavigationSetup {
        NavigationSetup {
            population: 3,
            seed: 1,
            places: vec![],
        }
    }

    fn fixture() -> Result<NavigationMarket, String> {
        let setup = setup();
        let p = LegacyPopulation::new(3, 1).map_err(fail)?;
        let start = [p.x()[0], p.y()[0]];
        let mut world = MobilityWorld::new(3, 1, RoadNetwork::default(), &[]).map_err(fail)?;
        world
            .set_goal(0, [start[0] + 30.0, start[1]])
            .map_err(fail)?;
        world.set_observer(start.map(f64::from)).map_err(fail)?;
        let mut navigation = world.navigation_checkpoint();
        // Pin the fixture one second before the first due 300-second
        // market boundary, without simulating unrelated setup time.
        navigation.time = 29_099.0;
        for row in &mut navigation.agents {
            row.last_update = navigation.time;
        }
        let mut market = MarketPeriodRuntime::from_checkpoint(MarketPeriodCheckpoint {
            state: MarketPeriodState {
                branch: MarketBranch::Central,
                clock: EastMarketStaffCycle::new(28_800),
                market: FoodMarket {
                    cash: 30,
                    stock: 10,
                    price: 4,
                    ledger_seq: 0,
                    sales: 0,
                },
                supplier: WholesaleSupplier {
                    stock: 100,
                    cash: 0,
                },
                debtor: PayrollSettlement {
                    firm: Firm::Market,
                    account: ArrearsAccount {
                        cash: 30,
                        wages_paid: 0,
                        ledger_seq: 0,
                        cursor: 0,
                    },
                    liquidating: false,
                },
                wallets: vec![0; 3],
                assignments: vec![Some(Firm::Market), None, None],
                east_work_seconds: vec![0.0; 3],
                east_working: vec![false; 3],
                credits: vec![0.0; 3],
                remainders: vec![0.0; 3],
            },
            claims: vec![IndexedClaim {
                firm: Firm::Market,
                slot: 1,
                due: 7,
            }],
        })
        .map_err(fail)?;
        if market.advance(29_099, POLICY, &[]).map_err(fail)?.is_some() {
            return Err("invalid opening phase".to_owned());
        }
        NavigationMarket::from_checkpoint(
            setup,
            NavigationMarketCheckpoint {
                navigation,
                market: market.checkpoint(),
            },
        )
        .map_err(fail)
    }

    fn advance(path: &OsString, time: &OsString, slots: &[usize]) -> Result<String, String> {
        let time: u64 = parse(time).ok_or("simulation-second must be an integer")?;
        let path = Path::new(path);
        let mut world = NavigationMarket::open_file(path, setup()).map_err(fail)?;
        let result = world.advance_to(time, POLICY, slots).map_err(fail)?;
        if result.is_some() {
            world.save_file(path).map_err(fail)?;
        }
        Ok(report(&world, result))
    }

    fn receipt_count(path: &Path) -> Result<usize, String> {
        Ok(command_checkpoint::load(path).map_err(fail)?.receipts.len())
    }

    fn session_advance(
        path: &OsString,
        key: &OsString,
        time: &OsString,
        slots: &[usize],
    ) -> Result<String, String> {
        let path = Path::new(path);
        let key = key.to_str().ok_or("receipt key must be ASCII")?;
        let now_seconds = parse(time).ok_or("simulation-second must be an integer")?;
        let mut session = NavigationMarketSession::open(path, setup()).map_err(fail)?;
        // Read the prior count before submission. An applied command adds
        // exactly one entry up to the FIFO window, so no fallible inspection
        // is needed after a checkpoint commits. One local writer is required.
        let prior = receipt_count(path)?;
        let command = MarketAdvance {
            now_seconds,
            policy: POLICY,
            closing_slots: slots,
        };
        let (mode, retained, result) = match session.submit(key, command).map_err(fail)? {
            CommandOutcome::Applied(result) => ("applied", (prior + 1).min(RECEIPT_LIMIT), result),
            CommandOutcome::Replayed(result) => ("replayed", prior, result),
        };
        let optional_number =
            |value: Option<u64>| value.map_or_else(|| "null".to_owned(), |v| v.to_string());
        Ok(format!(
            concat!(
                r#"{{"outcome":"{mode}","retained_receipts":{retained},"receipt":{{"advanced":{},"#,
                r#""simulation_second":{},"navigation_tick":{},"payroll_wages":{},"procurement_quantity":{}}}}}"#,
            ),
            result.advanced,
            result.simulation_second,
            result.navigation_tick,
            optional_number(result.payroll_wages),
            optional_number(result.procurement_quantity),
            mode = mode,
            retained = retained,
        ))
    }

    fn status(world: &NavigationMarket) -> String {
        status_of(&world.checkpoint())
    }

    fn status_of(c: &NavigationMarketCheckpoint) -> String {
        let nav = &c.navigation;
        let agent = nav.agents[0];
        let state = &c.market.state;
        let remaining_debt = c.market.claims.iter().map(|claim| claim.due).sum::<u64>();
        format!(
            concat!(
                r#"{{"simulation_second":{},"tick":{},"agent":{{"id":{},"x":{},"y":{},"moving":{}}},"#,
                r#""market":{{"period":{},"cash":{},"stock":{},"supplier_cash":{},"wallets":{:?},"wages_paid":{},"remaining_claims":{}}}}}"#,
            ),
            nav.time as u64,
            nav.tick,
            agent.id,
            agent.position[0],
            agent.position[1],
            agent.moving,
            state.clock.last_period(),
            state.market.cash,
            state.market.stock,
            state.supplier.cash,
            state.wallets,
            state.debtor.account.wages_paid,
            remaining_debt,
        )
    }

    fn report(world: &NavigationMarket, step: Option<NavigationMarketStep>) -> String {
        let result = match step {
            None => r#""outcome":"already-observed","wages_this_step":0"#.to_owned(),
            Some(step) => format!(
                r#""outcome":"advanced","wages_this_step":{}"#,
                step.market.map_or(0, |period| period.market.cash.wages)
            ),
        };
        format!(r#"{{{result},"world":{}}}"#, status(world))
    }

    fn fail(error: impl std::fmt::Debug) -> String {
        format!("navigation-market demo: {error:?}")
    }
}
