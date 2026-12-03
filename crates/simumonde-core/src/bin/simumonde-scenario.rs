//! An independent deterministic core workload, with no World or module model.
#[path = "support/scenario_causal.rs"]
mod causal;

use simumonde_core::command_checkpoint::{self, CommandSession};
use simumonde_core::command_transaction::{self, CommandOutcome};
use simumonde_core::rng::LegacyRng;
use simumonde_core::scheduler::{Config, Counters, Scheduler};
use std::collections::BTreeSet;
use std::convert::Infallible;
use std::ffi::OsStr;
use std::fmt::Write as _;
use std::fs::File;
use std::io::{self, Read, Write};
use std::path::Path;
use std::process::ExitCode;

const MAGIC: &[u8; 8] = b"SMSCEN01";
const COMMAND: &[u8; 8] = b"SMSCMD01";
const REGISTERS: usize = 4;
const MAX_OPS: usize = 128;
const MAX_PLAN_BYTES: usize = 16 * 1024;
const MAX_WORKLOAD_ROWS: usize = 32;
const USAGE: &str = "Usage: simumonde-scenario init <checkpoint> <tick-ms:1..1000> <seed:u32> <plan-file>\n       simumonde-scenario status|trace <checkpoint>\n       simumonde-scenario advance <checkpoint> <receipt-key> <elapsed-ms:0..1000>\n       simumonde-scenario advance-workload <checkpoint> <workload-file>\n       simumonde-scenario export-causal <checkpoint> <new-trace> <stream-id>\n       simumonde-scenario replay-causal <trace> [set|add|mul|draw|require]\n       simumonde-scenario verify-causal <checkpoint> <trace>";

#[derive(Clone, Copy)]
enum Operation {
    Set,
    Add,
    Multiply,
    Draw,
    Require,
}

impl Operation {
    fn code(self) -> u8 {
        match self {
            Self::Set => 1,
            Self::Add => 2,
            Self::Multiply => 3,
            Self::Draw => 4,
            Self::Require => 5,
        }
    }

    fn from_code(code: u8) -> Option<Self> {
        match code {
            1 => Some(Self::Set),
            2 => Some(Self::Add),
            3 => Some(Self::Multiply),
            4 => Some(Self::Draw),
            5 => Some(Self::Require),
            _ => None,
        }
    }

    fn from_name(name: &str) -> Option<Self> {
        match name {
            "set" => Some(Self::Set),
            "add" => Some(Self::Add),
            "mul" => Some(Self::Multiply),
            "draw" => Some(Self::Draw),
            "require" => Some(Self::Require),
            _ => None,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Set => "set",
            Self::Add => "add",
            Self::Multiply => "mul",
            Self::Draw => "draw",
            Self::Require => "require",
        }
    }
}

#[derive(Clone, Copy)]
struct Instruction {
    op: Operation,
    reg: u8,
    operand: i64,
}

impl Instruction {
    fn new(op: Operation, reg: u8, operand: i64) -> Option<Self> {
        if usize::from(reg) >= REGISTERS
            || (matches!(op, Operation::Draw) && !(1..=i64::from(u32::MAX)).contains(&operand))
        {
            return None;
        }
        Some(Self { op, reg, operand })
    }
}

#[derive(Clone)]
struct Registers {
    tick: u64,
    values: [i64; REGISTERS],
    rng: LegacyRng,
}

impl Registers {
    fn step(&mut self, plan: &[Instruction], events: &mut Vec<String>) -> Result<(), String> {
        let index = plan_index(self.tick, plan.len());
        let tick = self.tick.checked_add(1).ok_or("simulation tick overflow")?;
        let instruction = plan[index];
        let value = &mut self.values[usize::from(instruction.reg)];
        let operand = instruction.operand;
        *value = match instruction.op {
            Operation::Set => operand,
            Operation::Add => value
                .checked_add(operand)
                .ok_or_else(|| format!("arithmetic overflow at tick {tick}"))?,
            Operation::Multiply => value
                .checked_mul(operand)
                .ok_or_else(|| format!("arithmetic overflow at tick {tick}"))?,
            Operation::Draw => i64::from(self.rng.next_u32()) % operand,
            Operation::Require if *value == operand => *value,
            Operation::Require => {
                return Err(format!(
                    "require failed at tick {tick}: register {} is {value}, expected {operand}",
                    instruction.reg
                ));
            }
        };
        self.tick = tick;
        events.push(
            causal::StepEvent {
                tick,
                index: index as u8,
                op: instruction.op,
                register: instruction.reg,
                value: *value,
                rng_state: self.rng.state(),
            }
            .json(),
        );
        Ok(())
    }
}

struct Scenario {
    tick_ms: u16,
    plan: Vec<Instruction>,
    registers: Registers,
    counters: Counters,
}

fn plan_index(tick: u64, length: usize) -> usize {
    (tick % length as u64) as usize
}

fn fail(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}

fn field<const N: usize>(input: &mut &[u8]) -> Result<[u8; N], String> {
    let (value, rest) = input
        .split_first_chunk()
        .ok_or("truncated scenario state")?;
    *input = rest;
    Ok(*value)
}

impl Scenario {
    fn new(tick_ms: u16, seed: u32, plan: Vec<Instruction>) -> Self {
        Self {
            tick_ms,
            plan,
            registers: Registers {
                tick: 0,
                values: [0; REGISTERS],
                rng: LegacyRng::new(seed),
            },
            counters: Counters::default(),
        }
    }

    fn scheduler(&self) -> Result<Scheduler, String> {
        let mut clock = Scheduler::new(Config {
            tick_ms: f64::from(self.tick_ms),
            ..Config::default()
        })
        .map_err(fail)?;
        clock.restore_checkpoint(self.counters, 0.0).map_err(fail)?;
        Ok(clock)
    }

    fn encode(&self) -> Vec<u8> {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(MAGIC);
        bytes.extend_from_slice(&self.tick_ms.to_le_bytes());
        bytes.extend_from_slice(&(self.plan.len() as u16).to_le_bytes());
        let counters = self.counters;
        bytes.extend_from_slice(&counters.ticks.to_le_bytes());
        bytes.extend_from_slice(&counters.last_batch.to_le_bytes());
        bytes.extend_from_slice(&counters.debt_ms.to_le_bytes());
        bytes.extend_from_slice(&counters.dropped_ms.to_le_bytes());
        bytes.extend_from_slice(&counters.gap_events.to_le_bytes());
        bytes.extend_from_slice(&counters.catch_up_events.to_le_bytes());
        bytes.extend_from_slice(&self.registers.rng.state().to_le_bytes());
        for value in self.registers.values {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        for item in &self.plan {
            bytes.extend_from_slice(&[item.op.code(), item.reg]);
            bytes.extend_from_slice(&item.operand.to_le_bytes());
        }
        bytes
    }

    fn decode(bytes: &[u8]) -> Result<Self, String> {
        let mut bytes = bytes
            .strip_prefix(MAGIC)
            .ok_or("not a native scenario checkpoint")?;
        let tick_ms = u16::from_le_bytes(field(&mut bytes)?);
        let count = usize::from(u16::from_le_bytes(field(&mut bytes)?));
        if !(1..=1000).contains(&tick_ms) || !(1..=MAX_OPS).contains(&count) {
            return Err("invalid scenario configuration".into());
        }
        let counters = Counters {
            ticks: u64::from_le_bytes(field(&mut bytes)?),
            last_batch: u32::from_le_bytes(field(&mut bytes)?),
            debt_ms: f64::from_le_bytes(field(&mut bytes)?),
            dropped_ms: f64::from_le_bytes(field(&mut bytes)?),
            gap_events: u64::from_le_bytes(field(&mut bytes)?),
            catch_up_events: u64::from_le_bytes(field(&mut bytes)?),
        };
        let seed = u32::from_le_bytes(field(&mut bytes)?);
        if seed == 0 {
            return Err("invalid saved RNG state".into());
        }
        let mut values = [0; REGISTERS];
        for value in &mut values {
            *value = i64::from_le_bytes(field(&mut bytes)?);
        }
        if bytes.len() != count * 10 {
            return Err("invalid stored step-plan length".into());
        }
        let mut plan = Vec::with_capacity(count);
        for _ in 0..count {
            let [op, reg] = field(&mut bytes)?;
            let operand = i64::from_le_bytes(field(&mut bytes)?);
            let op = Operation::from_code(op).ok_or("invalid stored operation")?;
            plan.push(Instruction::new(op, reg, operand).ok_or("invalid stored operand")?);
        }
        let scenario = Self {
            tick_ms,
            plan,
            counters,
            registers: Registers {
                tick: counters.ticks,
                values,
                rng: LegacyRng::from_state(seed),
            },
        };
        scenario.scheduler()?;
        Ok(scenario)
    }

    fn state_json(&self) -> String {
        let [a, b, c, d] = self.registers.values;
        format!(
            r#"{{"tick_ms":{},"tick":{},"debt_ms":{},"dropped_ms":{},"plan_length":{},"next_instruction":{},"registers":["{a}","{b}","{c}","{d}"],"rng_state":{}}}"#,
            self.tick_ms,
            self.counters.ticks,
            self.counters.debt_ms,
            self.counters.dropped_ms,
            self.plan.len(),
            plan_index(self.counters.ticks, self.plan.len()),
            self.registers.rng.state(),
        )
    }

    fn advance(&mut self, elapsed: u16) -> Result<Vec<u8>, String> {
        let mut scheduler = self.scheduler()?;
        let mut events = Vec::new();
        scheduler
            .advance_transactional(
                f64::from(elapsed),
                false,
                &mut self.registers,
                |candidate, _| candidate.step(&self.plan, &mut events),
            )
            .map_err(|error| match error {
                simumonde_core::scheduler::AdvanceTransactionError::Step(error) => error,
                simumonde_core::scheduler::AdvanceTransactionError::Scheduler(error) => fail(error),
            })?;
        self.counters = scheduler.checkpoint();
        Ok(format!(
            r#"{{"elapsed_ms":{elapsed},"state":{},"events":[{}]}}"#,
            self.state_json(),
            events.join(","),
        )
        .into_bytes())
    }
}

fn read_plan(path: &Path) -> Result<Vec<Instruction>, String> {
    let mut buffer = Vec::new();
    File::open(path)
        .map_err(fail)?
        .take((MAX_PLAN_BYTES + 1) as u64)
        .read_to_end(&mut buffer)
        .map_err(fail)?;
    if buffer.len() > MAX_PLAN_BYTES {
        return Err("step plan exceeds 16 KiB".into());
    }
    let text = std::str::from_utf8(&buffer).map_err(fail)?;
    let mut plan = Vec::new();
    for (number, raw) in text.lines().enumerate() {
        let code = raw.split('#').next().unwrap_or("").trim();
        if code.is_empty() {
            continue;
        }
        let mut fields = code.split_ascii_whitespace();
        let op = fields.next().and_then(Operation::from_name);
        let reg = fields.next().and_then(|v| v.parse::<u8>().ok());
        let value = fields.next().and_then(|v| v.parse::<i64>().ok());
        let (Some(op), Some(reg), Some(value), None) = (op, reg, value, fields.next()) else {
            return Err(format!("invalid plan syntax on line {}", number + 1));
        };
        plan.push(
            Instruction::new(op, reg, value)
                .ok_or_else(|| format!("invalid plan operand on line {}", number + 1))?,
        );
        if plan.len() > MAX_OPS {
            return Err("step plan exceeds 128 instructions".into());
        }
    }
    if plan.is_empty() {
        return Err("step plan is empty".into());
    }
    Ok(plan)
}

fn unsigned<T: std::str::FromStr>(input: &OsStr) -> Option<T> {
    let value = input.to_str()?;
    if value.is_empty() || value.len() > 10 || !value.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    value.parse().ok()
}

fn advance_digest(elapsed: u16) -> [u8; 32] {
    let mut digest = [0; 32];
    digest[..8].copy_from_slice(COMMAND);
    digest[8..10].copy_from_slice(&elapsed.to_le_bytes());
    digest
}

fn apply_advance(bytes: &mut Vec<u8>, elapsed: u16) -> Result<Vec<u8>, String> {
    let mut scenario = Scenario::decode(bytes)?;
    let response = scenario.advance(elapsed)?;
    *bytes = scenario.encode();
    Ok(response)
}

fn read_workload(path: &Path) -> Result<Vec<(String, u16)>, String> {
    let mut buffer = Vec::new();
    if !std::fs::metadata(path).map_err(fail)?.is_file() {
        return Err("workload must be a regular file".into());
    }
    File::open(path)
        .map_err(fail)?
        .take((MAX_PLAN_BYTES + 1) as u64)
        .read_to_end(&mut buffer)
        .map_err(fail)?;
    if buffer.len() > MAX_PLAN_BYTES {
        return Err("workload exceeds 16 KiB".into());
    }
    let text = std::str::from_utf8(&buffer).map_err(fail)?;
    let mut seen = BTreeSet::new();
    let mut rows = Vec::new();
    for (number, raw) in text.lines().enumerate() {
        let code = raw.split('#').next().unwrap_or("").trim();
        if code.is_empty() {
            continue;
        }
        let mut fields = code.split_ascii_whitespace();
        let key = fields.next();
        let elapsed = fields
            .next()
            .and_then(|value| unsigned::<u16>(OsStr::new(value)))
            .filter(|&value| value <= 1000);
        let (Some(key), Some(elapsed), None) = (key, elapsed, fields.next()) else {
            return Err(format!("invalid workload input on line {}", number + 1));
        };
        if !seen.insert(key) {
            return Err(format!(
                "duplicate workload receipt key on line {}",
                number + 1
            ));
        }
        rows.push((key.to_owned(), elapsed));
        if rows.len() > MAX_WORKLOAD_ROWS {
            return Err("workload exceeds 32 intervals".into());
        }
    }
    if rows.is_empty() {
        return Err("workload is empty".into());
    }
    Ok(rows)
}

fn advance_workload(path: &Path, workload: &Path) -> Result<String, String> {
    let rows = read_workload(workload)?;
    let mut checkpoint = command_checkpoint::load(path).map_err(fail)?;
    Scenario::decode(&checkpoint.state)?;

    // Check the whole retained window before advancing even one interval.
    // Refuse ambiguous partially applied workloads rather than reapplying a
    // potentially evicted step or skipping part of a fresh transaction.
    let mut retained = 0;
    for (index, (key, elapsed)) in rows.iter().enumerate() {
        if checkpoint
            .receipts
            .lookup(key, advance_digest(*elapsed))
            .map_err(|error| format!("workload interval {}: {error:?}", index + 1))?
            .is_some()
        {
            retained += 1;
        }
    }
    if retained != 0 && retained != rows.len() {
        return Err("workload mixes fresh and retained receipt keys".into());
    }
    let mut output = format!(
        r#"{{"applied":{},"replayed":{},"results":["#,
        rows.len() - retained,
        retained
    );
    for (index, (key, elapsed)) in rows.iter().enumerate() {
        let receipt = command_transaction::execute(
            &mut checkpoint.state,
            &mut checkpoint.receipts,
            key,
            advance_digest(*elapsed),
            |bytes| apply_advance(bytes, *elapsed),
            // These are private staged mutations. Publish only once, below.
            |_, _| Ok::<(), Infallible>(()),
        )
        .map_err(|error| format!("workload interval {}: {error:?}", index + 1))?;
        let response = match &receipt {
            CommandOutcome::Applied(response) | CommandOutcome::Replayed(response) => response,
        };
        let response = std::str::from_utf8(response).map_err(fail)?;
        if index != 0 {
            output.push(',');
        }
        write!(output, r#"{{"key":"{key}","result":{response}}}"#).map_err(fail)?;
    }
    output.push_str("]}");
    if retained == 0 {
        command_checkpoint::save(path, &checkpoint.state, &checkpoint.receipts).map_err(fail)?;
    }
    Ok(output)
}

fn run(args: &[std::ffi::OsString]) -> Result<String, String> {
    match args {
        [help] if help == "-h" || help == "--help" => Ok(USAGE.to_owned()),
        [op, path, tick, seed, plan] if op == "init" => {
            let tick = unsigned::<u16>(tick)
                .filter(|n| (1..=1000).contains(n))
                .ok_or("tick-ms must be an integer in 1..=1000")?;
            let seed = unsigned::<u32>(seed).ok_or("seed must be an unsigned 32-bit integer")?;
            let scenario = Scenario::new(tick, seed, read_plan(Path::new(plan))?);
            CommandSession::create(Path::new(path), scenario.encode()).map_err(fail)?;
            Ok(scenario.state_json())
        }
        [op, path] if op == "status" => {
            let session = CommandSession::open(Path::new(path)).map_err(fail)?;
            Ok(Scenario::decode(session.state())?.state_json())
        }
        [op, path] if op == "trace" => {
            let checkpoint = command_checkpoint::load(Path::new(path)).map_err(fail)?;
            Scenario::decode(&checkpoint.state)?;
            let mut output = String::from("[");
            for (index, item) in checkpoint.receipts.snapshot().into_iter().enumerate() {
                if index != 0 {
                    output.push(',');
                }
                if !item.digest.starts_with(COMMAND) {
                    return Err("invalid scenario receipt".into());
                }
                let response = std::str::from_utf8(&item.response).map_err(fail)?;
                write!(output, r#"{{"key":"{}","result":{response}}}"#, item.key).map_err(fail)?;
            }
            output.push(']');
            Ok(output)
        }
        [op, path, key, elapsed] if op == "advance" => {
            let key = key.to_str().ok_or("receipt key must be ASCII")?;
            let elapsed = unsigned::<u16>(elapsed)
                .filter(|n| *n <= 1000)
                .ok_or("elapsed-ms must be an integer in 0..=1000")?;
            let mut session = CommandSession::open(Path::new(path)).map_err(fail)?;
            Scenario::decode(session.state())?;
            let receipt = session
                .submit(key, advance_digest(elapsed), |bytes| {
                    apply_advance(bytes, elapsed)
                })
                .map_err(fail)?;
            let (outcome, response) = match receipt {
                CommandOutcome::Applied(response) => ("applied", response),
                CommandOutcome::Replayed(response) => ("replayed", response),
            };
            let response = std::str::from_utf8(&response).map_err(fail)?;
            Ok(format!(r#"{{"outcome":"{outcome}","result":{response}}}"#))
        }
        [op, path, workload] if op == "advance-workload" => {
            advance_workload(Path::new(path), Path::new(workload))
        }
        [op, checkpoint, new_trace, stream] if op == "export-causal" => {
            let stream = stream
                .to_str()
                .filter(|value| {
                    !value.is_empty()
                        && value.len() <= 20
                        && value.bytes().all(|b| b.is_ascii_digit())
                })
                .and_then(|value| value.parse::<u64>().ok())
                .filter(|&value| value != 0)
                .ok_or("stream ID must be a positive unsigned 64-bit integer")?;
            causal::export(Path::new(checkpoint), Path::new(new_trace), stream)
        }
        [op, path] if op == "replay-causal" => causal::replay(Path::new(path), None),
        [op, path, subscription] if op == "replay-causal" => {
            let subscription = subscription
                .to_str()
                .and_then(Operation::from_name)
                .ok_or("incompatible scenario capability")?;
            causal::replay(Path::new(path), Some(subscription))
        }
        [op, checkpoint, trace] if op == "verify-causal" => {
            causal::verify(Path::new(checkpoint), Path::new(trace))
        }
        _ => Err(USAGE.to_owned()),
    }
}

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    match run(&args) {
        Ok(response) => {
            if let Err(error) = writeln!(io::stdout().lock(), "{response}") {
                eprintln!("cannot write result: {error}");
                ExitCode::FAILURE
            } else {
                ExitCode::SUCCESS
            }
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
