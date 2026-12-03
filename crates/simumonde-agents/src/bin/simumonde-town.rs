//! Runnable fixture for the actual household/workplace/two-market town file.
#[cfg(feature = "legacy-full")]
fn main() -> std::process::ExitCode {
    if let Err(error) = town::run() {
        eprintln!("{error}");
        return std::process::ExitCode::FAILURE;
    }
    std::process::ExitCode::SUCCESS
}

#[cfg(not(feature = "legacy-full"))]
fn main() -> std::process::ExitCode {
    eprintln!("simumonde-town requires the legacy-full feature");
    std::process::ExitCode::FAILURE
}

#[cfg(feature = "legacy-full")]
mod town {
    use simumonde_agents::decision::Activity;
    use simumonde_agents::decision_transaction::{DecisionPlaces, Place};
    use simumonde_agents::food_queue::{FoodAid, FoodMarket, FoodQueue};
    use simumonde_agents::mobility::{
        DecisionFrame, HouseholdEmploymentRow, HouseholdJobAssignment,
        HouseholdJobAssignmentEffect, HouseholdJobRelease, HouseholdMarketOutlet,
        HouseholdTownCapacityReport, HouseholdTownFunding, MobilityWorld,
    };
    use simumonde_agents::occupancy::{CapacityChange, Rectangle};
    use simumonde_agents::road::RoadNetwork;
    use simumonde_agents::wage::claim_index::{ClaimIndex, PayrollSettlement};
    use simumonde_agents::wage::{ArrearsAccount, Firm};
    use simumonde_core::command_checkpoint::{self, CommandSession};
    use simumonde_core::command_receipts::CommandReceipts;
    use simumonde_core::command_transaction::CommandOutcome;
    use std::fs;
    use std::io::{self, Write};
    use std::path::{Path, PathBuf};

    const USAGE: &str = "Usage: simumonde-town init|status <checkpoint>\n       simumonde-town workplace <checkpoint> <open|close>\n       simumonde-town capacity <checkpoint> [<building>=<close|open|reset> ...]\n       simumonde-town advance <checkpoint> <steps:1..64>\n       simumonde-town paid-init|paid-status <paid-checkpoint>\n       simumonde-town paid-capacity <paid-checkpoint> [<building>=<close|open|reset> ...]\n       simumonde-town paid-advance <paid-checkpoint> <steps:1..64>\n       simumonde-town paid-receipt-init <new-session> <paid-checkpoint>\n       simumonde-town paid-receipt-status <session>\n       simumonde-town paid-receipt-advance <session> <receipt-key> <steps:1..64>\n       simumonde-town migrate-v1|paid-migrate-v1 <source> <new-destination> <resident-id>=<employer> <resident-id>=<employer>\n       simumonde-town assign-job <checkpoint> <resident-id> <role> <building>\n       simumonde-town release-job|job-status <checkpoint> <resident-id>\n       simumonde-town paid-worker-init|paid-worker-status <worker-checkpoint>\n       simumonde-town paid-worker-advance <worker-checkpoint> <steps:1..64>";
    const PARK: Place = Place {
        x: 950.0,
        y: 265.0,
        width: 205.0,
        height: 160.0,
    };
    const FRAME: DecisionFrame = DecisionFrame {
        places: DecisionPlaces {
            workplace: None,
            clinic: None,
            food: None,
            park: PARK,
            has_admission_request: false,
            alternative_market_exists: false,
            selected_market_changed: false,
        },
        current_market: PARK,
        market_open: false,
        market_has_stock: false,
        market_accessible: false,
        food_waiting: false,
    };
    const BUILDINGS: [(Rectangle, u32); 3] = [
        (
            Rectangle {
                x: 420.0,
                y: 340.0,
                width: 200.0,
                height: 130.0,
            },
            20,
        ),
        (
            Rectangle {
                x: 830.0,
                y: 850.0,
                width: 190.0,
                height: 120.0,
            },
            20,
        ),
        (
            Rectangle {
                x: 1800.0,
                y: 780.0,
                width: 190.0,
                height: 120.0,
            },
            20,
        ),
    ];

    struct Town {
        world: MobilityWorld,
        workplaces: Vec<Option<usize>>,
        markets: [FoodMarket; 2],
        queues: [FoodQueue; 2],
        aid: FoodAid,
    }

    fn fail(error: impl std::fmt::Debug) -> String {
        format!("{error:?}")
    }

    fn outlets<'a>(
        markets: &'a mut [FoodMarket; 2],
        queues: &'a mut [FoodQueue; 2],
    ) -> [HouseholdMarketOutlet<'a>; 2] {
        let [primary, alternate] = markets;
        let [first, second] = queues;
        [
            HouseholdMarketOutlet {
                building: 1,
                market: primary,
                queue: first,
            },
            HouseholdMarketOutlet {
                building: 2,
                market: alternate,
                queue: second,
            },
        ]
    }

    impl Town {
        fn empty() -> Result<Self, String> {
            Ok(Self {
                world: MobilityWorld::new(2, 1, RoadNetwork::default(), &BUILDINGS)
                    .map_err(fail)?,
                workplaces: vec![Some(0), Some(1)],
                markets: [FoodMarket {
                    stock: 1,
                    price: 3,
                    cash: 0,
                    sales: 0,
                    ledger_seq: 0,
                }; 2],
                queues: [FoodQueue::default(), FoodQueue::default()],
                aid: FoodAid {
                    treasury: 0,
                    spent: 0,
                    household_transfers: 0,
                },
            })
        }

        fn initial() -> Result<Self, String> {
            Self::initial_fixture(false)
        }

        fn initial_fixture(paid: bool) -> Result<Self, String> {
            let mut town = Self::empty()?;
            town.world.set_observer([1790.0, 840.0]).map_err(fail)?;
            // The fixed scenario uses the public typed owner to validate and
            // stage setup, never raw checkpoint bytes or private component columns.
            let mut snapshot = town
                .world
                .household_town_checkpoint(
                    &town.workplaces,
                    &outlets(&mut town.markets, &mut town.queues),
                    &town.aid,
                )
                .map_err(fail)?;
            let employment = snapshot
                .employment
                .as_mut()
                .ok_or("missing fixture employer rows")?;
            let primary = &mut snapshot.markets.primary;
            for (slot, (resident, visit)) in primary
                .residents
                .iter_mut()
                .zip(&mut primary.visits.visits)
                .enumerate()
            {
                let row = &mut primary.visits.navigation.agents[slot];
                row.position = [[1790.0, 840.0], [900.0, 910.0]][slot];
                row.goal = [[500.0, 400.0], [900.0, 910.0]][slot];
                row.route_count = 0;
                row.route_cursor = 0;
                row.moving = false;
                resident.job = if paid { [1, 0][slot] } else { [1, 3][slot] };
                employment[slot].employer = resident.job;
                resident.hunger = if paid { [86, 0][slot] } else { [80, 52][slot] };
                resident.health = 100;
                resident.energy = 60;
                resident.wallet = if paid { 0 } else { [0, 8][slot] };
                visit.activity = if paid {
                    [Activity::Work as u8, Activity::Rest as u8][slot]
                } else {
                    [Activity::Work as u8, Activity::Food as u8][slot]
                };
                visit.social = 20;
                visit.next_decision = 29_800.0;
            }
            town.workplaces = town
                .world
                .restore_household_town_checkpoint(
                    outlets(&mut town.markets, &mut town.queues),
                    &mut town.aid,
                    &snapshot,
                )
                .map_err(fail)?;
            town.step(0.0)?;
            Ok(town)
        }

        fn worker_fixture() -> Result<Self, String> {
            let mut town = Self::empty()?;
            town.workplaces.fill(None);
            let start = [[620.5, 450.0], [500.0, 420.0]];
            town.world
                .set_observer(start[0].map(f64::from))
                .map_err(fail)?;
            let mut snapshot = town
                .world
                .household_town_checkpoint(
                    &town.workplaces,
                    &outlets(&mut town.markets, &mut town.queues),
                    &town.aid,
                )
                .map_err(fail)?;
            let employment = snapshot
                .employment
                .as_mut()
                .ok_or("missing fixture employer rows")?;
            let primary = &mut snapshot.markets.primary;
            for (slot, (resident, visit)) in primary
                .residents
                .iter_mut()
                .zip(&mut primary.visits.visits)
                .enumerate()
            {
                let row = &mut primary.visits.navigation.agents[slot];
                row.position = start[slot];
                row.goal = start[slot];
                row.route_count = 0;
                row.route_cursor = 0;
                row.moving = false;
                resident.job = 0;
                resident.hunger = 0;
                resident.health = 100;
                resident.energy = 60;
                resident.wallet = 0;
                employment[slot].employer = 0;
                visit.home = start[slot];
                visit.activity = Activity::Rest as u8;
                visit.social = 35;
                visit.next_decision = 29_800.0;
            }
            town.workplaces = town
                .world
                .restore_household_town_checkpoint(
                    outlets(&mut town.markets, &mut town.queues),
                    &mut town.aid,
                    &snapshot,
                )
                .map_err(fail)?;
            let role = HouseholdJobAssignment {
                job: 1,
                employer: 1,
                building: 0,
            };
            town.world
                .assign_household_job(0, role, &mut town.workplaces, [1, 2])
                .map_err(fail)?;
            Ok(town)
        }

        fn load(path: &Path) -> Result<Self, String> {
            Self::load_with_employment(path, None)
        }

        fn load_with_employment(
            path: &Path,
            rows: Option<&[HouseholdEmploymentRow]>,
        ) -> Result<Self, String> {
            let mut town = Self::empty()?;
            let markets = outlets(&mut town.markets, &mut town.queues);
            town.workplaces = if let Some(rows) = rows {
                town.world
                    .recover_legacy_household_town_file(path, markets, &mut town.aid, rows)
            } else {
                town.world
                    .recover_household_town_file(path, markets, &mut town.aid)
            }
            .map_err(fail)?;
            Ok(town)
        }

        fn save(&mut self, path: &Path) -> Result<(), String> {
            self.world
                .save_household_town_file(
                    path,
                    &self.workplaces,
                    &outlets(&mut self.markets, &mut self.queues),
                    &self.aid,
                )
                .map_err(fail)
        }

        fn capacity(
            &mut self,
            edits: &[CapacityChange],
        ) -> Result<HouseholdTownCapacityReport, String> {
            self.world
                .edit_household_town_capacities(
                    &self.workplaces,
                    outlets(&mut self.markets, &mut self.queues),
                    edits,
                )
                .map_err(fail)
        }

        fn output_capacity(&self, report: &HouseholdTownCapacityReport) -> Result<(), String> {
            let mobility = self.world.mobility();
            let limits = (0..BUILDINGS.len())
                .map(|building| {
                    mobility
                        .occupancy()
                        .building_load(building)
                        .map(|load| load.capacity)
                        .ok_or("missing configured building")
                })
                .collect::<Result<Vec<_>, _>>()?;
            let ids = mobility.population().agent_ids();
            let released = report
                .released_workers
                .iter()
                .map(|&slot| ids.get(slot).copied().ok_or("unknown released resident"))
                .collect::<Result<Vec<_>, _>>()?;
            let mut output = io::stdout().lock();
            writeln!(
                output,
                r#"{{"tick":{},"sim_time_s":{},"capacity":{{"workplace":{},"central-market":{},"east-market":{}}},"released_workers":{:?},"cancelled_waiters":{{"central-market":{},"east-market":{}}}}}"#,
                self.world.tick(), self.world.time(), limits[0], limits[1], limits[2],
                released, report.cancelled_waiters[0], report.cancelled_waiters[1],
            ).and_then(|()| output.flush()).map_err(fail)
        }

        fn resident_slot(&self, id: u32) -> Result<usize, String> {
            self.world
                .mobility()
                .population()
                .agent_ids()
                .iter()
                .position(|&candidate| candidate == id)
                .ok_or_else(|| format!("unknown resident ID: {id}"))
        }

        fn output_job(&self, slot: usize, outcome: &str) -> Result<(), String> {
            let p = self.world.mobility().population();
            let building = match self.workplaces[slot] {
                Some(0) => "\"workplace\"",
                Some(1) => "\"central-market\"",
                Some(2) => "\"east-market\"",
                None => "null",
                _ => return Err("unsupported workplace binding".into()),
            };
            output_line(format!(
                r#"{{"outcome":"{outcome}","tick":{},"id":{},"job":{},"employer":{},"building":{building},"activity":{},"position":[{},{}],"goal":[{},{}]}}"#,
                self.world.tick(),
                p.agent_ids()[slot],
                p.jobs()[slot],
                p.employer()[slot],
                p.activity()[slot],
                p.x()[slot],
                p.y()[slot],
                p.goal_x()[slot],
                p.goal_y()[slot],
            ))
        }

        fn step(&mut self, elapsed: f64) -> Result<(), String> {
            self.world
                .step_household_town(
                    elapsed,
                    1.0,
                    &[FRAME; 2],
                    &self.workplaces,
                    outlets(&mut self.markets, &mut self.queues),
                    &mut self.aid,
                )
                .map(|_| ())
                .map_err(fail)
        }

        fn summary(&self) -> Result<String, String> {
            let world = &self.world;
            let source = world.mobility().population();
            let [central, east] = &self.markets;
            let mut line = format!(
                r#"{{"tick":{},"sim_time_s":{},"workplace_capacity":{},"central":{{"stock":{},"sales":{},"cash":{},"waiting":{}}},"east":{{"stock":{},"sales":{},"cash":{},"waiting":{}}},"household_transfers":{},"residents":["#,
                world.tick(),
                world.time(),
                world
                    .mobility()
                    .occupancy()
                    .building_load(0)
                    .ok_or("missing workplace")?
                    .capacity,
                central.stock,
                central.sales,
                central.cash,
                self.queues[0].waiting().len(),
                east.stock,
                east.sales,
                east.cash,
                self.queues[1].waiting().len(),
                self.aid.household_transfers,
            );
            use std::fmt::Write as _;
            for (slot, id) in source.agent_ids().iter().enumerate() {
                if slot != 0 {
                    line.push(',');
                }
                let workplace =
                    self.workplaces[slot].map_or_else(|| "null".to_owned(), |id| id.to_string());
                write!(line, r#"{{"id":{id},"workplace":{workplace},"activity":{},"x":{},"y":{},"hunger":{},"wallet":{}}}"#,
                    source.activity()[slot], source.x()[slot], source.y()[slot], source.hunger()[slot], source.wallet()[slot],
                ).map_err(fail)?;
            }
            line.push(']');
            Ok(line)
        }

        fn output(&self) -> Result<(), String> {
            output_line(format!("{}}}", self.summary()?))
        }
    }

    fn output_line(line: String) -> Result<(), String> {
        let mut output = io::stdout().lock();
        writeln!(output, "{line}")
            .and_then(|()| output.flush())
            .map_err(fail)
    }

    struct PaidTown {
        town: Town,
        claims: ClaimIndex,
        debtors: [PayrollSettlement; 2],
    }

    impl PaidTown {
        fn new(town: Town) -> Result<Self, String> {
            let mut paid = Self::without_claims(town, [2, 1])?;
            // Resident 2 is the household partner. Farm starts one unit
            // short, so a genuine unpaid balance persists after the purchase.
            paid.claims.set(Firm::Farm, 1, 3).map_err(fail)?;
            paid.claims.set(Firm::Clinic, 1, 1).map_err(fail)?;
            Ok(paid)
        }

        fn without_claims(town: Town, cash: [u64; 2]) -> Result<Self, String> {
            let debtor = |firm, cash| PayrollSettlement {
                firm,
                account: ArrearsAccount {
                    cash,
                    wages_paid: 0,
                    ledger_seq: 0,
                    cursor: 0,
                },
                liquidating: false,
            };
            Ok(Self {
                town,
                claims: ClaimIndex::new(2).map_err(fail)?,
                debtors: [debtor(Firm::Farm, cash[0]), debtor(Firm::Clinic, cash[1])],
            })
        }

        fn load(path: &Path) -> Result<Self, String> {
            Self::load_with_employment(path, None)
        }

        fn load_with_employment(
            path: &Path,
            rows: Option<&[HouseholdEmploymentRow]>,
        ) -> Result<Self, String> {
            let mut this = Self::new(Town::empty()?)?;
            let Town {
                world,
                workplaces,
                markets,
                queues,
                aid,
            } = &mut this.town;
            let funding = HouseholdTownFunding {
                claims: &mut this.claims,
                debtors: &mut this.debtors,
                outlets: outlets(markets, queues),
                aid,
            };
            *workplaces = if let Some(rows) = rows {
                world.recover_legacy_household_town_payroll_file(path, funding, rows)
            } else {
                world.recover_household_town_payroll_file(path, funding)
            }
            .map_err(fail)?;
            Ok(this)
        }

        fn save(&mut self, path: &Path) -> Result<(), String> {
            let Town {
                world,
                workplaces,
                markets,
                queues,
                aid,
            } = &mut self.town;
            world
                .save_household_town_payroll_file(
                    path,
                    workplaces,
                    &HouseholdTownFunding {
                        claims: &mut self.claims,
                        debtors: &mut self.debtors,
                        outlets: outlets(markets, queues),
                        aid,
                    },
                )
                .map_err(fail)
        }

        fn step(&mut self) -> Result<(), String> {
            let Town {
                world,
                workplaces,
                markets,
                queues,
                aid,
            } = &mut self.town;
            world
                .step_household_town_with_payroll(
                    0.2,
                    1.0,
                    &[FRAME; 2],
                    workplaces,
                    HouseholdTownFunding {
                        claims: &mut self.claims,
                        debtors: &mut self.debtors,
                        outlets: outlets(markets, queues),
                        aid,
                    },
                )
                .map(|_| ())
                .map_err(fail)
        }

        fn step_paid_work(&mut self) -> Result<(), String> {
            let Town {
                world,
                workplaces,
                markets,
                queues,
                aid,
            } = &mut self.town;
            world
                .step_household_town_with_paid_work(
                    0.5,
                    1.0,
                    &[FRAME; 2],
                    workplaces,
                    HouseholdTownFunding {
                        claims: &mut self.claims,
                        debtors: &mut self.debtors,
                        outlets: outlets(markets, queues),
                        aid,
                    },
                )
                .map(|_| ())
                .map_err(fail)
        }

        fn output_worker(&self) -> Result<(), String> {
            let mut response = self.summary()?;
            response.pop(); // The fixed paid-state summary ends in one closing object brace.
            let p = self.town.world.mobility().population();
            let due = self.claims.claim(Firm::Farm, 0).unwrap_or_default();
            use std::fmt::Write as _;
            write!(response, r#","worker":{{"id":{},"employer":{},"residual_seconds":{},"farm_due":{due},"goal":[{},{}]}}}}"#,
                p.agent_ids()[0], p.employer()[0], p.work_seconds()[0], p.goal_x()[0], p.goal_y()[0],
            ).map_err(fail)?;
            output_line(response)
        }

        fn summary(&self) -> Result<String, String> {
            let account = |firm| {
                let debtor = self
                    .debtors
                    .iter()
                    .find(|debtor| debtor.firm == firm)
                    .ok_or("missing payroll debtor")?;
                let due = self.claims.claim(firm, 1).unwrap_or_default();
                Ok::<_, String>(format!(
                    r#"{{"cash":{},"paid":{},"resident_2_due":{due}}}"#,
                    debtor.account.cash, debtor.account.wages_paid
                ))
            };
            let farm = account(Firm::Farm)?;
            let clinic = account(Firm::Clinic)?;
            Ok(format!(
                r#"{},"payroll":{{"farm":{farm},"clinic":{clinic}}}}}"#,
                self.town.summary()?
            ))
        }

        fn output(&self) -> Result<(), String> {
            output_line(self.summary()?)
        }
    }

    // Stage under a private same-filesystem name, then publish the owner file
    // without replacing anything. Existing opaque/invalid paths are protected.
    struct Stage(PathBuf);

    impl Drop for Stage {
        fn drop(&mut self) {
            let _ = fs::remove_file(self.0.join("town"));
            let _ = fs::remove_dir(&self.0);
        }
    }

    fn allocate_stage(path: &Path) -> Result<Stage, String> {
        let parent = path.parent().unwrap_or_else(|| Path::new(""));
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        // Keep the builder usable without platform-specific APIs on Windows.
        builder.recursive(false);
        for slot in 0..64 {
            let dir = parent.join(format!(
                ".simumonde-town-stage-{}-{slot}",
                std::process::id()
            ));
            match builder.create(&dir) {
                Ok(()) => return Ok(Stage(dir)),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(fail(error)),
            }
        }
        Err("cannot allocate a town staging directory".into())
    }

    fn create(path: &Path, save: impl FnOnce(&Path) -> Result<(), String>) -> Result<(), String> {
        let stage = allocate_stage(path)?;
        let file = stage.0.join("town");
        save(&file)?;
        fs::hard_link(file, path).map_err(fail)
    }

    /// The v1 receipt session owns a nested ordinary paid-town payload plus
    /// the core checkpoint receipts. Only the outer path is authoritative.
    const PAID_SESSION: &[u8; 8] = b"SMTPRC01";
    const PAID_ADVANCE: &[u8; 8] = b"SMTPAD01";
    const PAID_WORKER: &[u8; 8] = b"SMTPWK01";

    fn unwrap_paid(state: &[u8]) -> Result<&[u8], String> {
        state
            .strip_prefix(PAID_SESSION)
            .filter(|payload| !payload.is_empty())
            .ok_or_else(|| "not a paid-town receipt session".into())
    }

    fn wrap_paid(paid_file: &Path, magic: &[u8; 8]) -> Result<Vec<u8>, String> {
        let nested = command_checkpoint::load(paid_file).map_err(fail)?;
        if !nested.receipts.is_empty()
            || nested.state.len() > command_checkpoint::STATE_LIMIT - magic.len()
        {
            return Err("unsupported paid-town payload".into());
        }
        let mut state = Vec::with_capacity(magic.len() + nested.state.len());
        state.extend_from_slice(magic);
        state.extend_from_slice(&nested.state);
        Ok(state)
    }

    // The payroll owner exposes a path codec. Give it a bounded disposable
    // checkpoint in a private staging directory, never a second live file.
    fn stage_paid(destination: &Path, state: &[u8]) -> Result<(Stage, PaidTown), String> {
        restore_paid_payload(destination, unwrap_paid(state)?)
    }

    fn restore_paid_payload(
        destination: &Path,
        payload: &[u8],
    ) -> Result<(Stage, PaidTown), String> {
        let stage = allocate_stage(destination)?;
        let staged_file = stage.0.join("town");
        command_checkpoint::save(&staged_file, payload, &CommandReceipts::default())
            .map_err(fail)?;
        let town = PaidTown::load(&staged_file)?;
        Ok((stage, town))
    }

    fn receipt_init(destination: &Path, source: &Path) -> Result<(), String> {
        let mut town = PaidTown::load(source)?;
        let stage = allocate_stage(destination)?;
        let file = stage.0.join("town");
        town.save(&file)?;
        CommandSession::create(destination, wrap_paid(&file, PAID_SESSION)?).map_err(fail)?;
        town.output()
    }

    fn receipt_advance(destination: &Path, key: &str, steps: u8) -> Result<(), String> {
        let mut session = CommandSession::open(destination).map_err(fail)?;
        unwrap_paid(session.state())?;
        let mut digest = [0; 32];
        digest[..8].copy_from_slice(PAID_ADVANCE);
        digest[8] = steps;
        let result = session
            .submit(key, digest, |candidate| {
                let (stage, mut town) = stage_paid(destination, candidate)?;
                for _ in 0..steps {
                    town.step()?;
                }
                let file = stage.0.join("town");
                town.save(&file)?;
                let response = town.summary()?;
                *candidate = wrap_paid(&file, PAID_SESSION)?;
                Ok::<_, String>(response.into_bytes())
            })
            .map_err(fail)?;
        let (outcome, payload) = match result {
            CommandOutcome::Applied(payload) => ("applied", payload),
            CommandOutcome::Replayed(payload) => ("replayed", payload),
        };
        let state = std::str::from_utf8(&payload).map_err(fail)?;
        output_line(format!(r#"{{"outcome":"{outcome}","state":{state}}}"#))
    }

    fn worker_command(path: &Path, mode: &str, steps: u8) -> Result<(), String> {
        if mode == "paid-worker-init" {
            // The new fixture has a small funded farm account, but no claims
            // of any kind. Debt must be earned by the actual work engine.
            let mut town = PaidTown::without_claims(Town::worker_fixture()?, [2, 0])?;
            let stage = allocate_stage(path)?;
            let file = stage.0.join("town");
            town.save(&file)?;
            CommandSession::create(path, wrap_paid(&file, PAID_WORKER)?).map_err(fail)?;
            return town.output_worker();
        }

        let saved = command_checkpoint::load(path).map_err(fail)?;
        if !saved.receipts.is_empty() {
            return Err("paid-worker checkpoints do not carry receipts".into());
        }
        let payload = saved
            .state
            .strip_prefix(PAID_WORKER)
            .ok_or("not a paid-worker checkpoint")?;
        let (stage, mut town) = restore_paid_payload(path, payload)?;
        if mode == "paid-worker-advance" {
            for _ in 0..steps {
                town.step_paid_work()?;
            }
            let file = stage.0.join("town");
            town.save(&file)?;
            command_checkpoint::save(
                path,
                &wrap_paid(&file, PAID_WORKER)?,
                &CommandReceipts::default(),
            )
            .map_err(fail)?;
        }
        town.output_worker()
    }

    fn employment_row(value: &std::ffi::OsStr) -> Result<HouseholdEmploymentRow, String> {
        let (id, employer) = value
            .to_str()
            .and_then(|value| value.split_once('='))
            .ok_or("use <resident-id>=<employer>")?;
        let id = match id {
            "1" => 1,
            "2" => 2,
            _ => return Err("resident ID must be 1 or 2 in this fixed town".into()),
        };
        let employer = match employer {
            "none" => 0,
            "farm" => 1,
            "clinic" => 2,
            "central-market" => 3,
            "admin" => 4,
            "east-market" => 5,
            _ => return Err(
                "unknown employer (use none, farm, clinic, central-market, admin or east-market)"
                    .into(),
            ),
        };
        Ok(HouseholdEmploymentRow { id, employer })
    }

    fn migrate(
        source: &Path,
        destination: &Path,
        paid: bool,
        rows: &[HouseholdEmploymentRow; 2],
    ) -> Result<(), String> {
        let snapshot = command_checkpoint::load(source).map_err(fail)?;
        if !snapshot.receipts.is_empty() {
            return Err("V1 migration does not accept a session with receipts".into());
        }
        let bytes = snapshot.state.as_slice();
        // This is a version gate only. All nested rows, framing and bindings
        // still validate in the owning migration decoder below.
        let town_header = if paid {
            if !bytes.starts_with(b"SMTPAY01") {
                return Err("not a legacy paid-town checkpoint".into());
            }
            bytes.get(17..27)
        } else {
            bytes.get(..10)
        };
        if town_header != Some(b"SMTOWN01\x01\x00") {
            return Err("migration requires an ordinary or paid SMTOWN01 V1 payload".into());
        }
        // Decode the exact bounded source inspected above, not a second read
        // of a possibly replaced source. This staging file is not published.
        let stage = allocate_stage(destination)?;
        let file = stage.0.join("town");
        command_checkpoint::save(&file, bytes, &CommandReceipts::default()).map_err(fail)?;
        if paid {
            let mut town = PaidTown::load_with_employment(&file, Some(rows))?;
            create(destination, |path| town.save(path))?;
            town.output()
        } else {
            let mut town = Town::load_with_employment(&file, Some(rows))?;
            create(destination, |path| town.save(path))?;
            town.output()
        }
    }

    fn resident_id(value: &std::ffi::OsStr) -> Result<u32, &'static str> {
        value
            .to_str()
            .filter(|text| {
                !text.is_empty() && text.len() <= 10 && text.bytes().all(|b| b.is_ascii_digit())
            })
            .and_then(|text| text.parse::<u32>().ok())
            .filter(|&id| id > 0)
            .ok_or("resident ID must be a positive numeric stable ID")
    }

    fn job_role(
        role: &std::ffi::OsStr,
        building: &std::ffi::OsStr,
    ) -> Result<HouseholdJobAssignment, &'static str> {
        let (job, employer) = match role.to_str() {
            Some("farm") => (1, 1),
            Some("central-market") => (3, 3),
            Some("east-market") => (3, 5),
            _ => return Err("role must be farm, central-market or east-market"),
        };
        let building = match building.to_str() {
            Some("workplace") => 0,
            Some("central-market") => 1,
            Some("east-market") => 2,
            _ => return Err("building must be workplace, central-market or east-market"),
        };
        Ok(HouseholdJobAssignment {
            job,
            employer,
            building,
        })
    }

    fn capacity_change(value: &std::ffi::OsStr) -> Result<CapacityChange, String> {
        let (building, action) = value
            .to_str()
            .and_then(|value| value.split_once('='))
            .ok_or("use <building>=<close|open|reset>")?;
        let place = match building {
            "workplace" => 0,
            "central-market" => 1,
            "east-market" => 2,
            _ => return Err(format!("unknown capacity target: {building}")),
        };
        match action {
            "close" => Ok(CapacityChange::Set { place, limit: 0 }),
            "open" => Ok(CapacityChange::Set {
                place,
                limit: BUILDINGS[place].1,
            }),
            "reset" => Ok(CapacityChange::Reset { place }),
            _ => Err("capacity action must be close, open or reset".into()),
        }
    }

    fn parse_steps(steps: &std::ffi::OsStr) -> Result<u8, &'static str> {
        steps
            .to_str()
            .filter(|value| {
                !value.is_empty() && value.len() <= 2 && value.bytes().all(|b| b.is_ascii_digit())
            })
            .and_then(|value| value.parse::<u8>().ok())
            .filter(|n| (1..=64).contains(n))
            .ok_or("steps must be an integer in 1..=64")
    }

    fn parse_capacity(edits: &[std::ffi::OsString]) -> Result<Vec<CapacityChange>, String> {
        if edits.len() > BUILDINGS.len() {
            return Err("at most three distinct capacity targets are allowed".into());
        }
        edits.iter().map(|value| capacity_change(value)).collect()
    }

    pub fn run() -> Result<(), String> {
        let args: Vec<_> = std::env::args_os().skip(1).collect();
        match args.as_slice() {
            [flag] if flag == "--help" || flag == "-h" => {
                println!("{USAGE}");
                Ok(())
            }
            [command, file] if command == "init" => {
                let mut town = Town::initial()?;
                create(Path::new(file), |path| town.save(path))?;
                town.output()
            }
            [command, file] if command == "status" => Town::load(Path::new(file))?.output(),
            [command, file, edits @ ..] if command == "capacity" => {
                let changes = parse_capacity(edits)?;
                let path = Path::new(file);
                let mut town = Town::load(path)?;
                let report = if changes.is_empty() {
                    HouseholdTownCapacityReport::default()
                } else {
                    let updated = town.capacity(&changes)?;
                    town.save(path)?;
                    updated
                };
                town.output_capacity(&report)
            }
            [command, file, action] if command == "workplace" => {
                let capacity = match action.to_str() {
                    Some("open") => 20,
                    Some("close") => 0,
                    _ => return Err("workplace action must be open or close".into()),
                };
                let path = Path::new(file);
                let mut town = Town::load(path)?;
                town.world
                    .set_workplace_capacity(0, capacity, &town.workplaces)
                    .map_err(fail)?;
                town.save(path)?;
                town.output()
            }
            [command, file, steps] if command == "advance" => {
                let steps = parse_steps(steps)?;
                let path = Path::new(file);
                let mut town = Town::load(path)?;
                for _ in 0..steps {
                    town.step(0.2)?;
                }
                town.save(path)?;
                town.output()
            }
            [command, file] if command == "paid-init" => {
                let mut town = PaidTown::new(Town::initial_fixture(true)?)?;
                create(Path::new(file), |path| town.save(path))?;
                town.output()
            }
            [command, file] if command == "paid-status" => {
                PaidTown::load(Path::new(file))?.output()
            }
            [command, file, edits @ ..] if command == "paid-capacity" => {
                let changes = parse_capacity(edits)?;
                let path = Path::new(file);
                let mut town = PaidTown::load(path)?;
                let report = if changes.is_empty() {
                    HouseholdTownCapacityReport::default()
                } else {
                    let report = town.town.capacity(&changes)?;
                    town.save(path)?;
                    report
                };
                town.town.output_capacity(&report)
            }
            [command, file, steps] if command == "paid-advance" => {
                let steps = parse_steps(steps)?;
                let path = Path::new(file);
                let mut town = PaidTown::load(path)?;
                for _ in 0..steps {
                    town.step()?;
                }
                town.save(path)?;
                town.output()
            }
            [command, session, source] if command == "paid-receipt-init" => {
                receipt_init(Path::new(session), Path::new(source))
            }
            [command, session] if command == "paid-receipt-status" => {
                let path = Path::new(session);
                let session = CommandSession::open(path).map_err(fail)?;
                let (_stage, town) = stage_paid(path, session.state())?;
                town.output()
            }
            [command, session, key, steps] if command == "paid-receipt-advance" => {
                let key = key.to_str().ok_or("receipt key must be ASCII")?;
                receipt_advance(Path::new(session), key, parse_steps(steps)?)
            }
            [command, source, destination, first, second]
                if command == "migrate-v1" || command == "paid-migrate-v1" =>
            {
                let mut rows = [employment_row(first)?, employment_row(second)?];
                if rows[0].id == rows[1].id {
                    return Err("duplicate resident ID".into());
                }
                rows.sort_by_key(|row| row.id);
                migrate(
                    Path::new(source),
                    Path::new(destination),
                    command == "paid-migrate-v1",
                    &rows,
                )
            }
            [command, file, id, role, building] if command == "assign-job" => {
                let id = resident_id(id)?;
                let role = job_role(role, building)?;
                let path = Path::new(file);
                let mut town = Town::load(path)?;
                let slot = town.resident_slot(id)?;
                let outcome = match town
                    .world
                    .assign_household_job(slot, role, &mut town.workplaces, [1, 2])
                    .map_err(fail)?
                {
                    HouseholdJobAssignmentEffect::Assigned => {
                        town.save(path)?;
                        "assigned"
                    }
                    HouseholdJobAssignmentEffect::Unchanged => "unchanged",
                };
                town.output_job(slot, outcome)
            }
            [command, file, id] if command == "release-job" || command == "job-status" => {
                let id = resident_id(id)?;
                let path = Path::new(file);
                let mut town = Town::load(path)?;
                let slot = town.resident_slot(id)?;
                let outcome = if command == "release-job" {
                    match town
                        .world
                        .release_household_job(slot, &mut town.workplaces)
                        .map_err(fail)?
                    {
                        HouseholdJobRelease::Released => {
                            town.save(path)?;
                            "released"
                        }
                        HouseholdJobRelease::AlreadyUnemployed => "already-unemployed",
                    }
                } else {
                    "read-only"
                };
                town.output_job(slot, outcome)
            }
            [command, file] if command == "paid-worker-init" || command == "paid-worker-status" => {
                worker_command(Path::new(file), command.to_str().ok_or(USAGE)?, 0)
            }
            [command, file, steps] if command == "paid-worker-advance" => {
                worker_command(Path::new(file), "paid-worker-advance", parse_steps(steps)?)
            }
            _ => Err(USAGE.to_owned()),
        }
    }
}
