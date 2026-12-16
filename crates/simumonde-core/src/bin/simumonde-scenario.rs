//! An independent deterministic core workload, with no World or module model.
#[path = "support/scenario_causal.rs"]
mod causal;
#[path = "support/scenario_observation.rs"]
mod observation;
#[path = "support/scenario_reviewed.rs"]
mod reviewed;

use simumonde_core::command_checkpoint::{
    self, CheckpointChange, CheckpointUpdateError, CheckpointWriter, CommandSession,
    TypedRecoveryFile,
};
use simumonde_core::command_transaction::{self, CommandOutcome};
use simumonde_core::rng::LegacyRng;
use simumonde_core::scheduler::{Config, Counters, Scheduler};
use simumonde_core::telemetry::{BudgetObservation, TelemetryObservation};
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
const USAGE: &str = "Usage: simumonde-scenario init <checkpoint> <tick-ms:1..1000> <seed:u32> <plan-file>\n       simumonde-scenario init-rng-state <checkpoint> <tick-ms:1..1000> <persisted-nonzero-u32> <plan-file>\n       simumonde-scenario status|trace <checkpoint>\n       simumonde-scenario advance|advance-guarded <checkpoint> <receipt-key> <elapsed-ms:0..1000>\n       simumonde-scenario verify-advance-receipt <checkpoint> <receipt-key> <elapsed-ms:0..1000>\n       simumonde-scenario advance-workload|advance-workload-guarded|preview-workload <checkpoint> <workload-file>\n       simumonde-scenario preview-alternatives <checkpoint> <left-workload> <right-workload>\n       simumonde-scenario preview-paired-checkpoints <left-checkpoint> <right-checkpoint> <workload>\n       simumonde-scenario preview-reviewed-fork <source> <reviewed-source> <workload>\n       simumonde-scenario fork-reviewed-workload <source> <reviewed-source> <workload> <new-branch>\n       simumonde-scenario verify-reviewed-fork <reviewed-source> <workload> <branch>\n       simumonde-scenario check-reviewed-fork-plan <source> <reviewed-source> <workload> <reviewed-preview>\n       simumonde-scenario fork-reviewed-plan <source> <reviewed-source> <workload> <reviewed-preview> <new-branch>\n       simumonde-scenario verify-reviewed-plan <reviewed-source> <workload> <reviewed-preview> <branch>\n       simumonde-scenario fork <source-checkpoint> <new-destination>\n       simumonde-scenario verify <checkpoint> [exact-reference-checkpoint]\n       simumonde-scenario verify-journal <initial-checkpoint> <workload-file> <published-checkpoint>\n       simumonde-scenario verify-journal-prefix|resume-journal-prefix <initial-checkpoint> <workload-file> <older-checkpoint> <published-checkpoint> <consumed-intervals>\n       simumonde-scenario compare <left-checkpoint> <right-checkpoint>\n       simumonde-scenario verify-wakeup-equivalence <origin> <left-journal> <left-checkpoint> <right-journal> <right-checkpoint>\n       simumonde-scenario recovery-inspect <checkpoint> <explicit-staging-file>\n       simumonde-scenario profile-advance <checkpoint> <elapsed-ms:0..1000>\n       simumonde-scenario check-observation <checkpoint> <phase>\n       simumonde-scenario export-observation <checkpoint> <phase> <new-record>\n       simumonde-scenario verify-observation <checkpoint> <phase> <record>\n       simumonde-scenario export-causal <checkpoint> <new-trace> <stream-id>\n       simumonde-scenario replay-causal <trace> [set|add|mul|draw|require]\n       simumonde-scenario verify-causal <checkpoint> <trace>\n       simumonde-scenario compare-causal <left-trace> <right-trace>\n       simumonde-scenario resume-causal <previous-trace> <new-trace> <after-ordinal> [set|add|mul|draw|require]\n       simumonde-scenario page-causal <pinned-trace> <current-trace> <after-ordinal> <horizon-ordinal> <raw-budget> [set|add|mul|draw|require]\n       simumonde-scenario inspect-causal <trace>\n       simumonde-scenario export-causal-window <checkpoint> <new-trace> <stream-id> <from-tick>\n       simumonde-scenario verify-causal-window <checkpoint> <trace>\n       simumonde-scenario resume-causal-window <previous-trace> <new-trace> <through-tick> [set|add|mul|draw|require]\n       simumonde-scenario resume-causal-prefix-checkpoint <checkpoint> <previous-full-trace> <through-tick> [set|add|mul|draw|require]\n       simumonde-scenario resume-causal-paired-checkpoints <older-checkpoint> <current-checkpoint> <stream-id> <consumed-tick> [set|add|mul|draw|require]\n       simumonde-scenario resume-causal-checkpoint <checkpoint> <previous-trace> <through-tick> <from-tick> [set|add|mul|draw|require]";

#[derive(Clone, Copy, PartialEq, Eq)]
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

#[derive(Clone, Copy, PartialEq, Eq)]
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
        self.advance_inner(elapsed, false)
            .map(|(response, _)| response)
    }

    fn advance_inner(
        &mut self,
        elapsed: u16,
        profile: bool,
    ) -> Result<(Vec<u8>, Option<TelemetryObservation>), String> {
        let mut scheduler = self.scheduler()?;
        let mut events = Vec::new();
        let step = |candidate: &mut Registers, _| candidate.step(&self.plan, &mut events);
        let elapsed_ms = f64::from(elapsed);
        let advance = if profile {
            scheduler.advance_transactional_profiled(elapsed_ms, false, &mut self.registers, step)
        } else {
            scheduler.advance_transactional(elapsed_ms, false, &mut self.registers, step)
        };
        advance.map_err(|error| match error {
            simumonde_core::scheduler::AdvanceTransactionError::Step(error) => error,
            simumonde_core::scheduler::AdvanceTransactionError::Scheduler(error) => fail(error),
        })?;
        self.counters = scheduler.checkpoint();
        let response = format!(
            r#"{{"elapsed_ms":{elapsed},"state":{},"events":[{}]}}"#,
            self.state_json(),
            events.join(","),
        )
        .into_bytes();
        Ok((response, profile.then(|| scheduler.telemetry_observation())))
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
    parse_workload(&buffer)
}

fn parse_workload(buffer: &[u8]) -> Result<Vec<(String, u16)>, String> {
    if buffer.len() > MAX_PLAN_BYTES {
        return Err("workload exceeds 16 KiB".into());
    }
    let text = std::str::from_utf8(buffer).map_err(fail)?;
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

struct StagedWorkload {
    would_publish: bool,
    response: String,
}

fn stage_workload(
    checkpoint: &mut command_checkpoint::CommandCheckpoint,
    rows: &[(String, u16)],
) -> Result<StagedWorkload, String> {
    stage_workload_with(checkpoint, rows, |_, _| Ok(()))
}

fn stage_workload_with(
    checkpoint: &mut command_checkpoint::CommandCheckpoint,
    rows: &[(String, u16)],
    mut on_interval: impl FnMut(&[u8], u16) -> Result<(), String>,
) -> Result<StagedWorkload, String> {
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
        on_interval(&checkpoint.state, *elapsed)?;
    }
    output.push_str("]}");
    Ok(StagedWorkload {
        would_publish: retained == 0,
        response: output,
    })
}

fn advance_workload(path: &Path, workload: &Path) -> Result<String, String> {
    let rows = read_workload(workload)?;
    let writer = CheckpointWriter::acquire(path).map_err(fail)?;
    let mut checkpoint = command_checkpoint::load(writer.path()).map_err(fail)?;
    Scenario::decode(&checkpoint.state)?;
    let staged = stage_workload(&mut checkpoint, &rows)?;
    if staged.would_publish {
        command_checkpoint::save(writer.path(), &checkpoint.state, &checkpoint.receipts)
            .map_err(fail)?;
    }
    Ok(staged.response)
}

fn advance_workload_guarded(path: &Path, workload: &Path) -> Result<String, String> {
    let rows = read_workload(workload)?;
    let mut writer = CheckpointWriter::acquire(path).map_err(fail)?;
    writer
        .update(|checkpoint| {
            Scenario::decode(&checkpoint.state)?;
            let staged = stage_workload(checkpoint, &rows)?;
            if staged.would_publish {
                Ok(CheckpointChange::Replace(staged.response))
            } else {
                Ok(CheckpointChange::Keep(staged.response))
            }
        })
        .map_err(guarded_error)
}

fn guarded_error(error: CheckpointUpdateError<String>) -> String {
    match error {
        CheckpointUpdateError::Checkpoint(error) => fail(error),
        CheckpointUpdateError::Apply(error) => error,
    }
}

fn one_advance_result(receipt: CommandOutcome<Vec<u8>>) -> Result<String, String> {
    let (outcome, response) = match receipt {
        CommandOutcome::Applied(response) => ("applied", response),
        CommandOutcome::Replayed(response) => ("replayed", response),
    };
    let response = std::str::from_utf8(&response).map_err(fail)?;
    Ok(format!(r#"{{"outcome":"{outcome}","result":{response}}}"#))
}

fn guarded_advance(path: &Path, key: &str, elapsed: u16) -> Result<String, String> {
    let mut writer = CheckpointWriter::acquire(path).map_err(fail)?;
    writer
        .update(|checkpoint| {
            Scenario::decode(&checkpoint.state)?;
            let receipt = command_transaction::execute(
                &mut checkpoint.state,
                &mut checkpoint.receipts,
                key,
                advance_digest(elapsed),
                |bytes| apply_advance(bytes, elapsed),
                // The guarded writer publishes the V2 state and receipt together.
                |_, _| Ok::<(), Infallible>(()),
            )
            .map_err(fail)?;
            let applied = matches!(receipt, CommandOutcome::Applied(_));
            let result = one_advance_result(receipt)?;
            if applied {
                Ok(CheckpointChange::Replace(result))
            } else {
                Ok(CheckpointChange::Keep(result))
            }
        })
        .map_err(guarded_error)
}

fn preview_workload(path: &Path, workload: &Path) -> Result<String, String> {
    let rows = read_workload(workload)?;
    // Validate the same published candidate we stage. No CommandSession or
    // persistence callback ever receives these speculative mutations.
    let (_, mut checkpoint) = command_checkpoint::read_published_v2(path).map_err(fail)?;
    let source = validate_fork_source(&checkpoint)?;
    let before = checkpoint.receipts.len();
    let staged = stage_workload(&mut checkpoint, &rows)?;
    let predicted = Scenario::decode(&checkpoint.state)?.state_json();
    let after = checkpoint.receipts.len();
    let evicted = if staged.would_publish {
        before + rows.len() - after
    } else {
        0
    };
    Ok(format!(
        concat!(
            r#"{{"preview":true,"would_publish":{},"#,
            r#""retained_receipts_before":{},"retained_receipts_after":{},"#,
            r#""retained_receipts_evicted":{},"source_state":{},"predicted_state":{},"workload":{}}}"#
        ),
        staged.would_publish, before, after, evicted, source, predicted, staged.response,
    ))
}

#[derive(PartialEq, Eq)]
struct ObservedFrontier {
    tick_ms: u16,
    tick: u64,
    debt_bits: u64,
    registers: [i64; REGISTERS],
    rng: u32,
}

impl From<&Scenario> for ObservedFrontier {
    fn from(state: &Scenario) -> Self {
        Self {
            tick_ms: state.tick_ms,
            tick: state.counters.ticks,
            debt_bits: state.counters.debt_ms.to_bits(),
            registers: state.registers.values,
            rng: state.registers.rng.state(),
        }
    }
}

struct SampledFrontier {
    key: (u32, u32),
    observation: ObservedFrontier,
}

struct Alternative {
    end: Scenario,
    staged: StagedWorkload,
    sampled: Vec<SampledFrontier>,
}

fn stage_fresh_alternative(
    mut checkpoint: command_checkpoint::CommandCheckpoint,
    rows: &[(String, u16)],
) -> Result<Alternative, String> {
    let mut sampled: Vec<SampledFrontier> = Vec::with_capacity(rows.len());
    let mut total = 0;
    let staged = stage_workload_with(&mut checkpoint, rows, |state, elapsed| {
        total += u32::from(elapsed);
        let occurrence = sampled
            .last()
            .filter(|previous| previous.key.0 == total)
            .map_or(1, |previous| previous.key.1 + 1);
        sampled.push(SampledFrontier {
            key: (total, occurrence),
            observation: ObservedFrontier::from(&Scenario::decode(state)?),
        });
        Ok(())
    })?;
    if !staged.would_publish {
        return Err("alternatives require fresh receipt keys".into());
    }
    Ok(Alternative {
        end: Scenario::decode(&checkpoint.state)?,
        staged,
        sampled,
    })
}

fn same_execution_frontier(left: &Scenario, right: &Scenario) -> bool {
    left.plan == right.plan && ObservedFrontier::from(left) == ObservedFrontier::from(right)
}

// Match only actual, causal post-interval samples. In particular a zero-ms
// interval may repay debt, so repeated offsets are kept in occurrence order.
fn aligned_workload_samples(
    left: &[SampledFrontier],
    right: &[SampledFrontier],
) -> Result<String, String> {
    use std::cmp::Ordering;

    let mut output = String::from("[");
    let (mut li, mut ri) = (0, 0);
    while let (Some(a), Some(b)) = (left.get(li), right.get(ri)) {
        match a.key.cmp(&b.key) {
            Ordering::Less => li += 1,
            Ordering::Greater => ri += 1,
            Ordering::Equal => {
                if output.len() != 1 {
                    output.push(',');
                }
                write!(
                    output,
                    r#"{{"elapsed_ms":{},"occurrence":{},"left_interval":{},"right_interval":{},"same_observed_frontier":{}}}"#,
                    a.key.0,
                    a.key.1,
                    li + 1,
                    ri + 1,
                    a.observation == b.observation,
                )
                .map_err(fail)?;
                li += 1;
                ri += 1;
            }
        }
    }
    output.push(']');
    Ok(output)
}

fn preview_alternatives(path: &Path, left: &Path, right: &Path) -> Result<String, String> {
    let left_rows = read_workload(left).map_err(|error| format!("left workload: {error}"))?;
    let right_rows = read_workload(right).map_err(|error| format!("right workload: {error}"))?;
    let (_, checkpoint) = command_checkpoint::read_published_v2(path).map_err(fail)?;
    let source = validate_fork_source(&checkpoint)?;
    let shadow = command_checkpoint::CommandCheckpoint {
        state: checkpoint.state.clone(),
        receipts: checkpoint.receipts.clone(),
    };
    let first = stage_fresh_alternative(shadow, &left_rows)
        .map_err(|error| format!("left alternative: {error}"))?;
    let second = stage_fresh_alternative(checkpoint, &right_rows)
        .map_err(|error| format!("right alternative: {error}"))?;
    Ok(format!(
        concat!(
            r#"{{"scope":"neutral-paired-preview-v1","published":false,"same_final_execution_frontier":{},"#,
            r#""source_state":{},"aligned_samples":{},"left":{{"predicted_state":{},"workload":{}}},"#,
            r#""right":{{"predicted_state":{},"workload":{}}}}}"#
        ),
        same_execution_frontier(&first.end, &second.end),
        source,
        aligned_workload_samples(&first.sampled, &second.sampled)?,
        first.end.state_json(),
        first.staged.response,
        second.end.state_json(),
        second.staged.response,
    ))
}

fn preview_paired_checkpoints(
    left: &Path,
    right: &Path,
    workload: &Path,
) -> Result<String, String> {
    fn load(
        path: &Path,
        role: &str,
    ) -> Result<(command_checkpoint::CommandCheckpoint, Scenario, String), String> {
        let (_, cached) = command_checkpoint::read_published_v2(path)
            .map_err(|error| format!("{role} checkpoint: {error:?}"))?;
        let source =
            validate_fork_source(&cached).map_err(|error| format!("{role} checkpoint: {error}"))?;
        let state = Scenario::decode(&cached.state)
            .map_err(|error| format!("{role} checkpoint: {error}"))?;
        Ok((cached, state, source))
    }

    let rows = read_workload(workload)?;
    let (a, a_initial, a_source) = load(left, "left")?;
    let (b, b_initial, b_source) = load(right, "right")?;
    let a_start = ObservedFrontier::from(&a_initial);
    let b_start = ObservedFrontier::from(&b_initial);
    if (a_start.tick_ms, a_start.tick, a_start.debt_bits)
        != (b_start.tick_ms, b_start.tick, b_start.debt_bits)
    {
        return Err(
            "paired checkpoints require the same initial tick interval, tick and exact debt".into(),
        );
    }
    let first =
        stage_fresh_alternative(a, &rows).map_err(|error| format!("left alternative: {error}"))?;
    let second =
        stage_fresh_alternative(b, &rows).map_err(|error| format!("right alternative: {error}"))?;
    Ok(format!(
        concat!(
            r#"{{"scope":"neutral-paired-checkpoints-v1","published":false,"same_initial_observed_frontier":{},"#,
            r#""same_final_observed_frontier":{},"same_final_execution_frontier":{},"aligned_samples":{},"#,
            r#""left":{{"source_state":{},"predicted_state":{},"workload":{}}},"#,
            r#""right":{{"source_state":{},"predicted_state":{},"workload":{}}}}}"#
        ),
        a_start == b_start,
        ObservedFrontier::from(&first.end) == ObservedFrontier::from(&second.end),
        same_execution_frontier(&first.end, &second.end),
        aligned_workload_samples(&first.sampled, &second.sampled)?,
        a_source,
        first.end.state_json(),
        first.staged.response,
        b_source,
        second.end.state_json(),
        second.staged.response,
    ))
}

fn observation_number<T: std::str::FromStr>(
    tail: &mut &str,
    leader: &str,
    delimiter: &str,
) -> Result<T, String> {
    let bad = "invalid saved scenario observation";
    let (value, rest) = tail
        .strip_prefix(leader)
        .and_then(|part| part.split_once(delimiter))
        .ok_or(bad)?;
    *tail = rest;
    value.parse().map_err(|_| bad.to_owned())
}

fn restore_observation(template: &Scenario, state: &str) -> Result<Scenario, String> {
    let bad = "invalid saved scenario observation";
    let mut tail = state;
    let tick_ms = observation_number::<u16>(&mut tail, r#"{"tick_ms":"#, ",")?;
    let tick = observation_number::<u64>(&mut tail, r#""tick":"#, ",")?;
    let debt_ms = observation_number::<f64>(&mut tail, r#""debt_ms":"#, ",")?;
    let dropped_ms = observation_number::<f64>(&mut tail, r#""dropped_ms":"#, ",")?;
    let length = observation_number::<usize>(&mut tail, r#""plan_length":"#, ",")?;
    let index = observation_number::<usize>(&mut tail, r#""next_instruction":"#, ",")?;
    let (registers, rng) = tail
        .strip_prefix(r#""registers":[""#)
        .and_then(|part| part.split_once(r#""],"rng_state":"#))
        .ok_or(bad)?;
    let mut registers = registers.split(r#"",""#);
    let mut values = [0; REGISTERS];
    for slot in &mut values {
        *slot = registers
            .next()
            .and_then(|raw| raw.parse().ok())
            .ok_or(bad)?;
    }
    let seed = rng
        .strip_suffix('}')
        .and_then(|raw| raw.parse::<u32>().ok())
        .filter(|&value| value != 0)
        .ok_or(bad)?;
    if registers.next().is_some()
        || tick_ms != template.tick_ms
        || length != template.plan.len()
        || index != plan_index(tick, length)
    {
        return Err(bad.into());
    }
    let snapshot = Scenario {
        tick_ms,
        plan: template.plan.clone(),
        counters: Counters {
            ticks: tick,
            debt_ms,
            dropped_ms,
            ..Counters::default()
        },
        registers: Registers {
            tick,
            values,
            rng: LegacyRng::from_state(seed),
        },
    };
    snapshot.scheduler()?;
    if snapshot.state_json() != state {
        return Err(bad.into());
    }
    Ok(snapshot)
}

fn check_receipt_events(snapshot: &Scenario, mut events: &str) -> Result<u32, String> {
    let invalid = "invalid records in retained scenario receipt";
    let mut previous: Option<u64> = None;
    let mut last_rng = None;
    let mut last_values: [Option<i64>; REGISTERS] = [None; REGISTERS];
    let mut count = 0;
    while !events.is_empty() {
        let (raw, tail) = events
            .split_once("},")
            .map_or((events, None), |(raw, rest)| {
                (&events[..raw.len() + 1], Some(rest))
            });
        if tail == Some("") || count == Config::default().max_catch_up {
            return Err(invalid.into());
        }
        let event = causal::StepEvent::parse(raw)?;
        if previous.is_some_and(|prior| prior.checked_add(1) != Some(event.tick))
            || usize::from(event.index) != plan_index(event.tick - 1, snapshot.plan.len())
        {
            return Err(invalid.into());
        }
        let step = snapshot.plan[usize::from(event.index)];
        let slot = usize::from(event.register);
        if step.op.code() != event.op.code() || step.reg != event.register {
            return Err(invalid.into());
        }
        let expected = match step.op {
            Operation::Set | Operation::Require => Some(step.operand),
            Operation::Add => match last_values[slot] {
                Some(value) => Some(value.checked_add(step.operand).ok_or(invalid)?),
                None => None,
            },
            Operation::Multiply => match last_values[slot] {
                Some(value) => Some(value.checked_mul(step.operand).ok_or(invalid)?),
                None => None,
            },
            Operation::Draw => Some(i64::from(event.rng_state) % step.operand),
        };
        if expected.is_some_and(|value| value != event.value) {
            return Err(invalid.into());
        }
        if let Some(old_seed) = last_rng {
            let expected_rng = if matches!(step.op, Operation::Draw) {
                LegacyRng::from_state(old_seed).next_u32()
            } else {
                old_seed
            };
            if expected_rng != event.rng_state {
                return Err(invalid.into());
            }
        }
        previous = Some(event.tick);
        last_rng = Some(event.rng_state);
        last_values[slot] = Some(event.value);
        count += 1;
        events = tail.unwrap_or("");
    }
    if previous.is_some_and(|tick| tick != snapshot.counters.ticks)
        || last_rng.is_some_and(|seed| seed != snapshot.registers.rng.state())
        || last_values
            .into_iter()
            .zip(snapshot.registers.values)
            .any(|(value, saved)| value.is_some_and(|value| value != saved))
    {
        return Err(invalid.into());
    }
    Ok(count)
}

fn validate_fork_source(
    checkpoint: &command_checkpoint::CommandCheckpoint,
) -> Result<String, String> {
    let authority = Scenario::decode(&checkpoint.state)?;
    let mut prior = None::<Scenario>;
    let mut final_batch = 0;
    // A strict subset of the bounded window cannot have evicted a receipt:
    // recompute all clock counters from zero in that case, independently of
    // the initial random seed (which is not part of the receipt observations).
    let mut full_clock = (checkpoint.receipts.len()
        < simumonde_core::command_receipts::RECEIPT_LIMIT)
        .then(|| Scenario::new(authority.tick_ms, 1, authority.plan.clone()));
    for receipt in checkpoint.receipts.snapshot() {
        let elapsed = u16::from_le_bytes(receipt.digest[8..10].try_into().expect("fixed digest"));
        if elapsed > 1000 || receipt.digest != advance_digest(elapsed) {
            return Err("invalid retained scenario receipt digest".into());
        }
        let response = std::str::from_utf8(&receipt.response).map_err(fail)?;
        let header = format!(r#"{{"elapsed_ms":{elapsed},"state":"#);
        let (state, events) = response
            .strip_prefix(&header)
            .and_then(|tail| tail.rsplit_once(r#","events":["#))
            .and_then(|(state, tail)| Some((state, tail.strip_suffix("]}")?)))
            .ok_or("invalid retained scenario receipt response")?;
        let observed = restore_observation(&authority, state)?;
        final_batch = check_receipt_events(&observed, events)?;
        if let Some(clock) = &mut full_clock {
            let expected = clock
                .scheduler()?
                .preview(f64::from(elapsed), false)
                .map_err(fail)?;
            if expected.batch != final_batch
                || expected.counters.ticks != observed.counters.ticks
                || expected.counters.debt_ms != observed.counters.debt_ms
                || expected.counters.dropped_ms != observed.counters.dropped_ms
            {
                return Err("retained receipt is not a valid interval of the saved clock".into());
            }
            clock.counters = expected.counters;
        }
        if let Some(previous) = &mut prior {
            if previous.advance(elapsed)? != receipt.response {
                return Err("retained receipt is not a continuation of its predecessor".into());
            }
        } else if observed.counters.ticks < u64::from(final_batch) {
            return Err("first retained receipt has inconsistent tick count".into());
        }
        prior = Some(observed);
    }
    let status = authority.state_json();
    if full_clock.is_some_and(|clock| clock.counters != authority.counters) {
        return Err("retained receipts do not reproduce the saved clock counters".into());
    }
    if let Some(latest) = prior {
        if latest.state_json() != status || authority.counters.last_batch != final_batch {
            return Err("retained receipts do not reach the saved scenario state".into());
        }
    } else if authority.counters != Counters::default()
        || authority.registers.values != [0; REGISTERS]
    {
        return Err("noninitial scenario is missing its receipt history".into());
    }
    Ok(status)
}

struct ForkError(String);

impl From<command_checkpoint::CheckpointError> for ForkError {
    fn from(error: command_checkpoint::CheckpointError) -> Self {
        Self(fail(error))
    }
}

// Bind speculation to the exact reviewed publication, including receipts and
// clock diagnostics invisible in the tick count. The caller owns the reviewed
// reference and workload files, in a private, quiescent directory.
fn stage_reviewed_fork(
    source: &Path,
    reference: &Path,
    workload: &Path,
) -> Result<
    (
        command_checkpoint::CommandCheckpoint,
        String,
        String,
        StagedWorkload,
    ),
    String,
> {
    let (observed, mut candidate) = command_checkpoint::read_published_v2(source).map_err(fail)?;
    let (reviewed, _) = command_checkpoint::read_published_v2(reference)
        .map_err(|error| format!("invalid reviewed source: {error:?}"))?;
    if observed != reviewed {
        return Err("published source differs from the exact reviewed source".into());
    }
    let before = validate_fork_source(&candidate)?;
    let rows = read_workload(workload)?;
    let staged = stage_workload(&mut candidate, &rows)?;
    if !staged.would_publish {
        return Err("reviewed fork requires fresh receipt keys".into());
    }
    let after = validate_fork_source(&candidate)?;
    Ok((candidate, before, after, staged))
}

fn preview_reviewed_fork(
    source: &Path,
    reference: &Path,
    workload: &Path,
) -> Result<String, String> {
    let (_, before, after, staged) = stage_reviewed_fork(source, reference, workload)?;
    Ok(render_reviewed_fork_preview(&before, &after, &staged))
}

fn render_reviewed_fork_preview(before: &str, after: &str, staged: &StagedWorkload) -> String {
    format!(
        r#"{{"published":false,"exact_source_match":true,"source_state":{},"predicted_state":{},"workload":{}}}"#,
        before, after, staged.response
    )
}

// Compare literal preview stdout, not a parsed subset of visible fields. The
// preview names every new command and result. This checks execution semantics,
// not comments/whitespace in the workload nor the reviewer's identity.
fn check_reviewed_fork_plan(
    plan: &Path,
    before: &str,
    after: &str,
    staged: &StagedWorkload,
) -> Result<(), String> {
    // At most 32 bounded native responses plus bounded keys/JSON framing.
    const LIMIT: usize = 2 * 1024 * 1024 + 16 * 1024;
    let metadata = std::fs::symlink_metadata(plan).map_err(fail)?;
    if !metadata.is_file() || metadata.len() > LIMIT as u64 {
        return Err("reviewed fork plan must be a bounded ordinary file".into());
    }
    let file = File::open(plan).map_err(fail)?;
    if !file.metadata().map_err(fail)?.is_file() {
        return Err("reviewed fork plan must be a bounded ordinary file".into());
    }
    let mut supplied = Vec::new();
    file.take((LIMIT + 1) as u64)
        .read_to_end(&mut supplied)
        .map_err(fail)?;
    let expected = render_reviewed_fork_preview(before, after, staged);
    if supplied.len() > LIMIT || supplied.strip_suffix(b"\n") != Some(expected.as_bytes()) {
        return Err("workload does not reproduce the exact reviewed fork plan".into());
    }
    Ok(())
}

fn inspect_reviewed_fork_plan(
    source: &Path,
    reference: &Path,
    workload: &Path,
    plan: &Path,
) -> Result<String, String> {
    let (_, before, after, staged) = stage_reviewed_fork(source, reference, workload)?;
    check_reviewed_fork_plan(plan, &before, &after, &staged)?;
    Ok(format!(
        r#"{{"exact_plan_match":true,"published":false,"predicted_state":{after}}}"#
    ))
}

fn publish_reviewed_fork(
    source: &Path,
    reference: &Path,
    workload: &Path,
    destination: &Path,
    plan: Option<&Path>,
) -> Result<String, String> {
    let (candidate, before, after, staged) = stage_reviewed_fork(source, reference, workload)?;
    if let Some(plan) = plan {
        check_reviewed_fork_plan(plan, &before, &after, &staged)?;
    }
    let bytes = command_checkpoint::encode_v2(&candidate).map_err(fail)?;
    CommandSession::create_from_v2(destination, &bytes).map_err(fail)?;
    Ok(format!(
        r#"{{"published":true,"exact_source_match":true,"state":{},"workload":{}}}"#,
        after, staged.response
    ))
}

// After publication, verify against the immutable reviewed source, not a
// live source that may have independently advanced. No command is applied to
// either file: a private reconstruction must equal the candidate byte for byte.
fn verify_reviewed_fork(
    reference: &Path,
    workload: &Path,
    branch: &Path,
    plan: Option<&Path>,
) -> Result<String, String> {
    let (expected, before, state, staged) = stage_reviewed_fork(reference, reference, workload)?;
    if let Some(plan) = plan {
        check_reviewed_fork_plan(plan, &before, &state, &staged)?;
    }
    let (observed, saved) = command_checkpoint::read_published_v2(branch).map_err(fail)?;
    validate_fork_source(&saved)?;
    if observed != command_checkpoint::encode_v2(&expected).map_err(fail)? {
        return Err("branch does not match the reconstructed reviewed fork".into());
    }
    Ok(format!(
        r#"{{"verified":true,"exact_branch_match":true,"state":{state}}}"#
    ))
}

fn fork_scenario(source: &Path, destination: &Path) -> Result<String, String> {
    let mut output = None;
    command_checkpoint::backup_validated(source, destination, |checkpoint| {
        output = Some(validate_fork_source(checkpoint).map_err(ForkError)?);
        Ok::<(), ForkError>(())
    })
    .map_err(|error| error.0)?;
    output.ok_or_else(|| "scenario fork was not validated".into())
}

fn verify_scenario(path: &Path, reference: Option<&Path>) -> Result<String, String> {
    use simumonde_core::command_receipts::RECEIPT_LIMIT;

    let (bytes, checkpoint) = command_checkpoint::read_published_v2(path).map_err(fail)?;
    let state = validate_fork_source(&checkpoint)?;
    let retained = checkpoint.receipts.len();
    // At capacity, eviction is possible. Do not claim that replay from
    // initial clock zero is known even if this particular window is uncut.
    let complete_clock_history = retained < RECEIPT_LIMIT;
    let assurance = if complete_clock_history {
        "complete-clock-and-retained-chain"
    } else {
        "bounded-retained-chain"
    };
    let reference_match = if let Some(reference) = reference {
        let (expected, saved) = command_checkpoint::read_published_v2(reference)
            .map_err(|error| format!("invalid exact reference: {error:?}"))?;
        validate_fork_source(&saved)
            .map_err(|error| format!("invalid exact reference: {error}"))?;
        if expected != bytes {
            return Err(
                "verified checkpoint bytes differ from the verified exact reference".into(),
            );
        }
        "true"
    } else {
        "null"
    };
    Ok(format!(
        concat!(
            r#"{{"verified":true,"format":"scenario-checkpoint-envelope-v2","assurance":"{assurance}","#,
            r#""complete_clock_history":{complete_clock_history},"retained_receipts":{retained},"#,
            r#""retained_successor_transitions":{},"checkpoint_bytes":{},"exact_reference_match":{reference_match},"state":{state}}}"#
        ),
        retained.saturating_sub(1),
        bytes.len(),
        assurance = assurance,
        complete_clock_history = complete_clock_history,
        retained = retained,
        reference_match = reference_match,
        state = state
    ))
}

fn read_journal_start(initial: &Path) -> Result<command_checkpoint::CommandCheckpoint, String> {
    let (_, reconstructed) = command_checkpoint::read_published_v2(initial).map_err(fail)?;
    validate_fork_source(&reconstructed)?;
    if !reconstructed.receipts.is_empty() {
        return Err("journal origin must be an initial checkpoint".into());
    }
    Ok(reconstructed)
}

fn verify_journal_boundary(
    reconstructed: &command_checkpoint::CommandCheckpoint,
    bytes: &[u8],
    observed: &command_checkpoint::CommandCheckpoint,
) -> Result<(), String> {
    if observed.receipts.snapshot() != reconstructed.receipts.snapshot() {
        return Err("journal does not reproduce the ordered published receipts".into());
    }
    if bytes != command_checkpoint::encode_v2(reconstructed).map_err(fail)? {
        return Err("journal does not reproduce the published checkpoint bytes".into());
    }
    Ok(())
}

/// Reconstruct a neutral checkpoint from an independent origin and journal.
/// The staged reconstruction never writes to any of the input paths.
fn verify_scenario_journal(
    initial: &Path,
    workload: &Path,
    published: &Path,
) -> Result<String, String> {
    let mut reconstructed = read_journal_start(initial)?;
    let (bytes, observed) = command_checkpoint::read_published_v2(published).map_err(fail)?;
    let rows = read_workload(workload)?;
    if observed.receipts.len() != rows.len() {
        return Err("journal does not cover every published receipt".into());
    }
    stage_workload(&mut reconstructed, &rows)?;
    verify_journal_boundary(&reconstructed, &bytes, &observed)?;
    let state = Scenario::decode(&observed.state)?.state_json();
    Ok(format!(
        r#"{{"verified":true,"journal_intervals":{},"state":{state}}}"#,
        rows.len()
    ))
}

/// Verify the two independently retained journals before comparing the
/// native execution frontier. Receipt identity and batch diagnostics may
/// differ; given the same origin, no lost duration or clock gap is allowed.
fn verify_wakeup_equivalence(
    initial: &Path,
    left_journal: &Path,
    left_publication: &Path,
    right_journal: &Path,
    right_publication: &Path,
) -> Result<String, String> {
    let origin = read_journal_start(initial)?;
    let verify = |journal: &Path, publication: &Path| -> Result<_, String> {
        let intervals = read_workload(journal)?;
        let (bytes, observed) = command_checkpoint::read_published_v2(publication).map_err(fail)?;
        if observed.receipts.len() != intervals.len() {
            return Err("wakeup journal does not cover every published receipt".into());
        }
        let mut copy = command_checkpoint::CommandCheckpoint {
            state: origin.state.clone(),
            receipts: Default::default(),
        };
        stage_workload(&mut copy, &intervals)?;
        verify_journal_boundary(&copy, &bytes, &observed)?;
        let elapsed: u64 = intervals.iter().map(|(_, ms)| u64::from(*ms)).sum();
        Ok((Scenario::decode(&observed.state)?, intervals.len(), elapsed))
    };
    let (a, a_intervals, elapsed) =
        verify(left_journal, left_publication).map_err(|error| format!("left: {error}"))?;
    let (b, b_intervals, right_elapsed) =
        verify(right_journal, right_publication).map_err(|error| format!("right: {error}"))?;
    if [a.counters, b.counters]
        .iter()
        .any(|c| c.dropped_ms != 0.0 || c.gap_events != 0)
    {
        return Err(
            "wakeup comparison requires an uninterrupted clock without dropped time".into(),
        );
    }
    if elapsed != right_elapsed
        || a.tick_ms != b.tick_ms
        || a.counters.ticks != b.counters.ticks
        || a.counters.debt_ms.to_bits() != b.counters.debt_ms.to_bits()
        || a.plan != b.plan
        || a.registers.values != b.registers.values
        || a.registers.rng.state() != b.registers.rng.state()
    {
        return Err("verified wakeup histories differ in duration or execution state".into());
    }
    Ok(format!(
        r#"{{"scope":"neutral-verified-wakeup-equivalence-v1","left_intervals":{a_intervals},"right_intervals":{b_intervals},"elapsed_ms":{elapsed},"tick":{},"equivalent_execution_state":true,"same_receipts_required":false}}"#,
        a.counters.ticks
    ))
}

/// Verify independently retained prefix and full checkpoint against the
/// same journal; a common tick alone cannot establish command identity.
fn verify_scenario_journal_prefix(
    initial: &Path,
    workload: &Path,
    prefix: &Path,
    published: &Path,
    consumed: usize,
    include_results: bool,
) -> Result<String, String> {
    let mut reconstructed = read_journal_start(initial)?;
    let rows = read_workload(workload)?;
    let (prefix_bytes, before) = command_checkpoint::read_published_v2(prefix).map_err(fail)?;
    let (bytes, current) = command_checkpoint::read_published_v2(published).map_err(fail)?;
    let intervals = before.receipts.len();
    if !include_results
        && (intervals == 0 || intervals >= rows.len() || current.receipts.len() != rows.len())
    {
        return Err("expected a nonempty proper journal prefix and full publication".into());
    }
    if current.receipts.len() != rows.len() || intervals > rows.len() {
        return Err("journal must cover the full publication and its prefix".into());
    }
    if intervals != consumed {
        return Err("consumed interval count does not match the older checkpoint".into());
    }
    let (old, rest) = rows.split_at(consumed);
    if !old.is_empty() {
        stage_workload(&mut reconstructed, old)?;
    }
    verify_journal_boundary(&reconstructed, &prefix_bytes, &before)
        .map_err(|error| format!("prefix: {error}"))?;
    let cutoff = Scenario::decode(&reconstructed.state)?.counters.ticks;
    if !rest.is_empty() {
        stage_workload(&mut reconstructed, rest)?;
    }
    verify_journal_boundary(&reconstructed, &bytes, &current)
        .map_err(|error| format!("full publication: {error}"))?;
    let state = Scenario::decode(&reconstructed.state)?.state_json();
    let mut report = format!(
        r#"{{"verified":true,"prefix_intervals":{intervals},"prefix_tick":{cutoff},"remaining_intervals":{},"state":{state}"#,
        rest.len()
    );
    if include_results {
        report.push_str(r#","read_only":true,"results":["#);
        for (index, receipt) in current
            .receipts
            .snapshot()
            .iter()
            .skip(consumed)
            .enumerate()
        {
            if index != 0 {
                report.push(',');
            }
            // Key syntax and exact JSON response bytes were independently
            // reconstructed before exposing any row from the publication.
            let reply = std::str::from_utf8(&receipt.response).map_err(fail)?;
            write!(report, r#"{{"key":"{}","result":{reply}}}"#, receipt.key).map_err(fail)?;
        }
        report.push(']');
    }
    report.push('}');
    Ok(report)
}

// Compare stopped publications, not snapshot lineage or transport idempotency.
fn compare_scenario(left: &Path, right: &Path) -> Result<String, String> {
    fn load_operand(
        side: &str,
        path: &Path,
    ) -> Result<(Vec<u8>, command_checkpoint::CommandCheckpoint, Scenario), String> {
        let (bytes, checkpoint) = command_checkpoint::read_published_v2(path)
            .map_err(|error| format!("{side} checkpoint: {error:?}"))?;
        validate_fork_source(&checkpoint).map_err(|error| format!("{side} checkpoint: {error}"))?;
        let state = Scenario::decode(&checkpoint.state)
            .map_err(|error| format!("{side} checkpoint: {error}"))?;
        Ok((bytes, checkpoint, state))
    }

    let (left_bytes, left_saved, left) = load_operand("left", left)?;
    let (right_bytes, right_saved, right) = load_operand("right", right)?;
    let a = left.counters;
    let b = right.counters;
    let same_plan = left.plan == right.plan;
    let same_clock_frontier = left.tick_ms == right.tick_ms
        && a.ticks == b.ticks
        && a.debt_ms.to_bits() == b.debt_ms.to_bits();
    let same_scheduler_diagnostics = a.last_batch == b.last_batch
        && a.dropped_ms.to_bits() == b.dropped_ms.to_bits()
        && a.gap_events == b.gap_events
        && a.catch_up_events == b.catch_up_events;
    let same_registers = left.registers.values == right.registers.values;
    let same_rng_state = left.registers.rng.state() == right.registers.rng.state();
    let same_execution_state = same_plan && same_clock_frontier && same_registers && same_rng_state;
    let same_receipt_window = left_saved.receipts.snapshot() == right_saved.receipts.snapshot();

    Ok(format!(
        concat!(
            r#"{{"scope":"neutral-published-scenario-v2","exact_bytes":{},"same_execution_state":{},"same_plan":{},"same_clock_frontier":{},"same_registers":{},"same_rng_state":{},"#,
            r#""same_scheduler_diagnostics":{},"same_receipt_window":{},"left_ticks":{},"right_ticks":{},"left_retained_receipts":{},"right_retained_receipts":{}}}"#,
        ),
        left_bytes == right_bytes,
        same_execution_state,
        same_plan,
        same_clock_frontier,
        same_registers,
        same_rng_state,
        same_scheduler_diagnostics,
        same_receipt_window,
        a.ticks,
        b.ticks,
        left_saved.receipts.len(),
        right_saved.receipts.len(),
    ))
}

fn inspect_scenario_recovery(committed: &Path, staging: &Path) -> Result<String, String> {
    fn status(status: TypedRecoveryFile) -> &'static str {
        match status {
            TypedRecoveryFile::ValidState => "valid-scenario-state",
            TypedRecoveryFile::RejectedState => "rejected-scenario-state",
            TypedRecoveryFile::UnsupportedV1 => "unsupported-v1-envelope",
            TypedRecoveryFile::Missing => "missing",
            TypedRecoveryFile::InvalidEnvelope => "invalid-envelope",
            TypedRecoveryFile::NotRegularFile => "not-regular-file",
            TypedRecoveryFile::Unreadable => "unreadable",
        }
    }

    let report = command_checkpoint::inspect_typed_recovery(committed, staging, |bytes| {
        Scenario::decode(bytes).is_ok()
    })
    .map_err(|error| format!("cannot inspect scenario recovery paths: {error:?}"))?;
    Ok(format!(
        concat!(
            r#"{{"scope":"neutral-scenario-recovery-v1","committed":"{}","staging":"{}","#,
            r#""authority":"committed-path-only","retained_receipt_chain_checked":false}}"#,
        ),
        status(report.committed),
        status(report.staging)
    ))
}

fn profile_advance(path: &Path, elapsed: u16) -> Result<String, String> {
    let (_, committed) = command_checkpoint::read_published_v2(path).map_err(fail)?;
    validate_fork_source(&committed)?;
    let mut candidate = Scenario::decode(&committed.state)?;
    let (result, observed) = candidate.advance_inner(elapsed, true)?;
    let observation = observed.ok_or("profiling observation was not collected")?;
    let result = std::str::from_utf8(&result).map_err(fail)?;
    let (status, percent) = match observation.budget_pct_p95 {
        BudgetObservation::NoSamples => ("no-samples", "null".into()),
        BudgetObservation::InvalidTickDuration => ("invalid-tick-duration", "null".into()),
        BudgetObservation::NumericOverflow => ("numeric-overflow", "null".into()),
        BudgetObservation::FinitePercent(percent) => ("finite", percent.to_string()),
    };
    Ok(format!(
        concat!(
            r#"{{"scope":"neutral-scenario-profile-v1","published":false,"measurement":"callbacks-only","#,
            r#""count":{},"p50_ms":{},"p95_ms":{},"p99_ms":{},"avg_ms":{},"budget_status":"{}","budget_pct_p95":{},"predicted":{}}}"#,
        ),
        observation.count,
        observation.p50_ms,
        observation.p95_ms,
        observation.p99_ms,
        observation.avg_ms,
        status,
        percent,
        result,
    ))
}

fn usage() -> String {
    format!("{USAGE}{}", reviewed::USAGE)
}

fn run(args: &[std::ffi::OsString]) -> Result<String, String> {
    match args {
        [help] if help == "-h" || help == "--help" => Ok(usage()),
        [op, path, tick, seed, plan] if op == "init" => {
            let tick = unsigned::<u16>(tick)
                .filter(|n| (1..=1000).contains(n))
                .ok_or("tick-ms must be an integer in 1..=1000")?;
            let seed = unsigned::<u32>(seed).ok_or("seed must be an unsigned 32-bit integer")?;
            let scenario = Scenario::new(tick, seed, read_plan(Path::new(plan))?);
            CommandSession::create(Path::new(path), scenario.encode()).map_err(fail)?;
            Ok(scenario.state_json())
        }
        [op, path, tick, state, plan] if op == "init-rng-state" => {
            let tick = unsigned::<u16>(tick)
                .filter(|n| (1..=1000).contains(n))
                .ok_or("tick-ms must be an integer in 1..=1000")?;
            let rng_state = unsigned::<u32>(state)
                .filter(|value| state.to_str() == Some(value.to_string().as_str()))
                .and_then(std::num::NonZeroU32::new)
                .ok_or("persisted RNG state must be a canonical nonzero u32")?;
            let mut scenario = Scenario::new(tick, rng_state.get(), read_plan(Path::new(plan))?);
            scenario.registers.rng = LegacyRng::from_persisted_state(rng_state);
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
        [op, path, key, elapsed] if op == "verify-advance-receipt" => {
            let key = key.to_str().ok_or("receipt key must be ASCII")?;
            let elapsed = unsigned::<u16>(elapsed)
                .filter(|n| *n <= 1000)
                .ok_or("elapsed-ms must be an integer in 0..=1000")?;
            let (_, checkpoint) =
                command_checkpoint::read_published_v2(Path::new(path)).map_err(fail)?;
            Scenario::decode(&checkpoint.state)?;
            if checkpoint
                .receipts
                .lookup(key, advance_digest(elapsed))
                .map_err(fail)?
                .is_none()
            {
                return Err("exact advance receipt is not retained".into());
            }
            Ok(r#"{"schema":"simumonde-scenario-advance-receipt-v1","matched":true}"#.into())
        }
        [op, path, key, elapsed] if op == "advance" || op == "advance-guarded" => {
            let key = key.to_str().ok_or("receipt key must be ASCII")?;
            let elapsed = unsigned::<u16>(elapsed)
                .filter(|n| *n <= 1000)
                .ok_or("elapsed-ms must be an integer in 0..=1000")?;
            if op == "advance-guarded" {
                return guarded_advance(Path::new(path), key, elapsed);
            }
            // The default command accepts legacy V1 as before; hold the
            // same directory lease as strict V2 writers through publication.
            let writer = CheckpointWriter::acquire(Path::new(path)).map_err(fail)?;
            let mut session = CommandSession::open(writer.path()).map_err(fail)?;
            Scenario::decode(session.state())?;
            let receipt = session
                .submit(key, advance_digest(elapsed), |bytes| {
                    apply_advance(bytes, elapsed)
                })
                .map_err(fail)?;
            one_advance_result(receipt)
        }
        [op, path, workload] if op == "advance-workload" => {
            advance_workload(Path::new(path), Path::new(workload))
        }
        [op, path, workload] if op == "advance-workload-guarded" => {
            advance_workload_guarded(Path::new(path), Path::new(workload))
        }
        [op, path, workload] if op == "preview-workload" => {
            preview_workload(Path::new(path), Path::new(workload))
        }
        [op, path, left, right] if op == "preview-alternatives" => {
            preview_alternatives(Path::new(path), Path::new(left), Path::new(right))
        }
        [op, left, right, workload] if op == "preview-paired-checkpoints" => {
            preview_paired_checkpoints(Path::new(left), Path::new(right), Path::new(workload))
        }
        [op, source, reference, workload] if op == "preview-reviewed-fork" => {
            preview_reviewed_fork(Path::new(source), Path::new(reference), Path::new(workload))
        }
        [op, source, reference, workload, destination] if op == "fork-reviewed-workload" => {
            publish_reviewed_fork(
                Path::new(source),
                Path::new(reference),
                Path::new(workload),
                Path::new(destination),
                None,
            )
        }
        [op, reference, workload, branch] if op == "verify-reviewed-fork" => verify_reviewed_fork(
            Path::new(reference),
            Path::new(workload),
            Path::new(branch),
            None,
        ),
        [op, source, reference, workload, plan] if op == "check-reviewed-fork-plan" => {
            inspect_reviewed_fork_plan(
                Path::new(source),
                Path::new(reference),
                Path::new(workload),
                Path::new(plan),
            )
        }
        [op, source, reference, workload, plan, destination] if op == "fork-reviewed-plan" => {
            publish_reviewed_fork(
                Path::new(source),
                Path::new(reference),
                Path::new(workload),
                Path::new(destination),
                Some(Path::new(plan)),
            )
        }
        [op, reference, workload, plan, branch] if op == "verify-reviewed-plan" => {
            verify_reviewed_fork(
                Path::new(reference),
                Path::new(workload),
                Path::new(branch),
                Some(Path::new(plan)),
            )
        }
        [op, source, destination] if op == "fork" => {
            fork_scenario(Path::new(source), Path::new(destination))
        }
        [op, left, right] if op == "compare" => compare_scenario(Path::new(left), Path::new(right)),
        [op, committed, staging] if op == "recovery-inspect" => {
            inspect_scenario_recovery(Path::new(committed), Path::new(staging))
        }
        [op, path, phase] if op == "check-observation" => {
            observation::check(Path::new(path), observation::parse_phase(phase)?)
        }
        [op, path, phase, destination] if op == "export-observation" => observation::export(
            Path::new(path),
            observation::parse_phase(phase)?,
            Path::new(destination),
        ),
        [op, path, phase, record] if op == "verify-observation" => observation::verify(
            Path::new(path),
            observation::parse_phase(phase)?,
            Path::new(record),
        ),
        [op, path, elapsed] if op == "profile-advance" => {
            let elapsed = unsigned::<u16>(elapsed)
                .filter(|n| *n <= 1000)
                .ok_or("elapsed-ms must be an integer in 0..=1000")?;
            profile_advance(Path::new(path), elapsed)
        }
        [op, initial, workload, prefix, published, consumed]
            if op == "verify-journal-prefix" || op == "resume-journal-prefix" =>
        {
            let include_results = op == "resume-journal-prefix";
            let valid = if include_results {
                0..=MAX_WORKLOAD_ROWS
            } else {
                1..=MAX_WORKLOAD_ROWS - 1
            };
            let consumed = unsigned::<usize>(consumed)
                .filter(|value| valid.contains(value))
                .ok_or(if include_results {
                    "consumed interval count lies outside the supported journal boundary"
                } else {
                    "consumed interval count must be an integer in 1..32"
                })?;
            verify_scenario_journal_prefix(
                Path::new(initial),
                Path::new(workload),
                Path::new(prefix),
                Path::new(published),
                consumed,
                include_results,
            )
        }
        [op, initial, left_work, left, right_work, right] if op == "verify-wakeup-equivalence" => {
            verify_wakeup_equivalence(
                Path::new(initial),
                Path::new(left_work),
                Path::new(left),
                Path::new(right_work),
                Path::new(right),
            )
        }
        [op, initial, workload, published] if op == "verify-journal" => verify_scenario_journal(
            Path::new(initial),
            Path::new(workload),
            Path::new(published),
        ),
        [op, path] if op == "verify" => verify_scenario(Path::new(path), None),
        [op, path, reference] if op == "verify" => {
            verify_scenario(Path::new(path), Some(Path::new(reference)))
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
        [op, source, workload, target] if op == "export-reviewed-workload-bundle" => {
            reviewed::export_bundle(Path::new(source), Path::new(workload), Path::new(target))
        }
        [op, bundle] if op == "verify-reviewed-workload-bundle" => {
            reviewed::verify_bundle(Path::new(bundle))
        }
        [op, source, bundle] if op == "commit-reviewed-workload-bundle" => {
            reviewed::commit_bundle(Path::new(source), Path::new(bundle))
        }
        [op, source, bundle] if op == "retry-reviewed-workload-bundle" => {
            reviewed::retry_bundle(Path::new(source), Path::new(bundle))
        }
        [op, source, bundle] if op == "inspect-reviewed-workload-bundle" => {
            reviewed::inspect_bundle(Path::new(source), Path::new(bundle))
        }
        [op, source, workload, candidate] if op == "prepare-workload-candidate" => {
            reviewed::prepare(Path::new(source), Path::new(workload), Path::new(candidate))
        }
        [op, reference, workload, candidate] if op == "verify-workload-candidate" => {
            reviewed::verify(
                Path::new(reference),
                Path::new(workload),
                Path::new(candidate),
            )
        }
        [op, source, reference, workload, candidate] if op == "commit-reviewed-workload" => {
            reviewed::commit(
                Path::new(source),
                Path::new(reference),
                Path::new(workload),
                Path::new(candidate),
            )
        }
        [op, source, reference, workload, candidate] if op == "retry-reviewed-workload" => {
            reviewed::retry(
                Path::new(source),
                Path::new(reference),
                Path::new(workload),
                Path::new(candidate),
            )
        }
        [op, source, reference, workload, candidate] if op == "inspect-reviewed-workload" => {
            reviewed::inspect_commit(
                Path::new(source),
                Path::new(reference),
                Path::new(workload),
                Path::new(candidate),
            )
        }
        [op, source, reference, workload, candidate, branch]
            if op == "publish-reviewed-workload" =>
        {
            reviewed::publish(
                Path::new(source),
                Path::new(reference),
                Path::new(workload),
                Path::new(candidate),
                Path::new(branch),
            )
        }
        [op, path] if op == "inspect-causal" => causal::inspect(Path::new(path)),
        [op, checkpoint, new_trace, stream, from] if op == "export-causal-window" => {
            let stream = unsigned::<u64>(stream)
                .filter(|n| *n != 0)
                .ok_or("stream ID must be a positive unsigned 64-bit integer")?;
            let first = unsigned::<u64>(from)
                .filter(|n| *n != 0)
                .ok_or("from-tick must be a positive unsigned 64-bit integer")?;
            causal::export_window(Path::new(checkpoint), Path::new(new_trace), stream, first)
        }
        [op, checkpoint, trace] if op == "verify-causal-window" => {
            causal::verify_window(Path::new(checkpoint), Path::new(trace))
        }
        [op, checkpoint, previous, through, first, rest @ ..]
            if op == "resume-causal-checkpoint" =>
        {
            let through = unsigned::<u64>(through)
                .filter(|&value| value != 0)
                .ok_or("through-tick must be a positive absolute tick")?;
            let first = unsigned::<u64>(first)
                .filter(|&value| value != 0)
                .ok_or("from-tick must be a positive absolute tick")?;
            let subscription = match rest {
                [] => None,
                [operation] => Some(
                    operation
                        .to_str()
                        .and_then(Operation::from_name)
                        .ok_or("incompatible scenario capability")?,
                ),
                _ => return Err(usage()),
            };
            causal::resume_checkpoint_window(
                Path::new(checkpoint),
                Path::new(previous),
                through,
                first,
                subscription,
            )
        }
        [op, previous, current, through, rest @ ..] if op == "resume-causal-window" => {
            let through = unsigned::<u64>(through)
                .filter(|n| *n != 0)
                .ok_or("through-tick must be a positive absolute tick")?;
            let subscription = match rest {
                [] => None,
                [operation] => Some(
                    operation
                        .to_str()
                        .and_then(Operation::from_name)
                        .ok_or("incompatible scenario capability")?,
                ),
                _ => return Err(usage()),
            };
            causal::resume_window(
                Path::new(previous),
                Path::new(current),
                through,
                subscription,
            )
        }
        [op, path] if op == "replay-causal" => causal::replay(Path::new(path), None),
        [op, path, subscription] if op == "replay-causal" => {
            let subscription = subscription
                .to_str()
                .and_then(Operation::from_name)
                .ok_or("incompatible scenario capability")?;
            causal::replay(Path::new(path), Some(subscription))
        }
        [op, checkpoint, previous, through, rest @ ..]
            if op == "resume-causal-prefix-checkpoint" =>
        {
            let consumed = unsigned::<u64>(through)
                .filter(|&n| n != 0)
                .ok_or("through-tick must be a positive absolute tick")?;
            let subscription = match rest {
                [] => None,
                [operation] => Some(
                    operation
                        .to_str()
                        .and_then(Operation::from_name)
                        .ok_or("incompatible scenario capability")?,
                ),
                _ => return Err(usage()),
            };
            causal::resume_checkpoint_prefix(
                Path::new(checkpoint),
                Path::new(previous),
                consumed,
                subscription,
            )
        }
        [op, older, newer, stream, through, rest @ ..]
            if op == "resume-causal-paired-checkpoints" =>
        {
            let stream = unsigned::<u64>(stream)
                .filter(|&n| n != 0)
                .ok_or("stream ID must be a positive unsigned 64-bit integer")?;
            let consumed = unsigned::<u64>(through)
                .filter(|&n| n != 0)
                .ok_or("through-tick must be a positive absolute tick")?;
            let subscription = match rest {
                [] => None,
                [operation] => Some(
                    operation
                        .to_str()
                        .and_then(Operation::from_name)
                        .ok_or("incompatible scenario capability")?,
                ),
                _ => return Err(usage()),
            };
            causal::resume_paired_checkpoints(
                Path::new(older),
                Path::new(newer),
                stream,
                consumed,
                subscription,
            )
        }
        [op, previous, current, through, rest @ ..] if op == "resume-causal" => {
            let after = unsigned::<u64>(through)
                .ok_or("after-ordinal must be a nonnegative event ordinal")?;
            let subscription = match rest {
                [] => None,
                [operation] => Some(
                    operation
                        .to_str()
                        .and_then(Operation::from_name)
                        .ok_or("incompatible scenario capability")?,
                ),
                _ => return Err(usage()),
            };
            causal::resume(Path::new(previous), Path::new(current), after, subscription)
        }
        [op, pinned, current, after, horizon, budget, rest @ ..] if op == "page-causal" => {
            let after = unsigned::<u64>(after).ok_or("invalid after ordinal")?;
            let horizon = unsigned::<u64>(horizon).ok_or("invalid horizon ordinal")?;
            let budget = unsigned::<usize>(budget).ok_or("invalid raw budget")?;
            let subscription = match rest {
                [] => None,
                [operation] => Some(
                    operation
                        .to_str()
                        .and_then(Operation::from_name)
                        .ok_or("incompatible scenario capability")?,
                ),
                _ => return Err(usage()),
            };
            causal::page(
                Path::new(pinned),
                Path::new(current),
                after,
                horizon,
                budget,
                subscription,
            )
        }
        [op, left, right] if op == "compare-causal" => {
            causal::compare(Path::new(left), Path::new(right))
        }
        [op, checkpoint, trace] if op == "verify-causal" => {
            causal::verify(Path::new(checkpoint), Path::new(trace))
        }
        _ => Err(usage()),
    }
}

/// Emit a successful result only after the actual output accepts it.
/// Rust's default stdout may suppress a bad-descriptor write; use a native
/// file handle for redirected receipts so the OS write failure stays visible.
fn acknowledge(mut response: String) -> io::Result<()> {
    response.push('\n');
    #[cfg(unix)]
    {
        use std::os::fd::AsFd;
        let mut out = std::fs::File::from(io::stdout().as_fd().try_clone_to_owned()?);
        out.write_all(response.as_bytes())?;
        out.flush()
    }
    #[cfg(windows)]
    {
        use std::{io::IsTerminal, os::windows::io::AsHandle};
        let stdout = io::stdout();
        if stdout.is_terminal() {
            // Keep the standard Unicode console conversion.
            let mut out = stdout.lock();
            out.write_all(response.as_bytes())?;
            return out.flush();
        }
        let mut out = std::fs::File::from(stdout.as_handle().try_clone_to_owned()?);
        out.write_all(response.as_bytes())?;
        out.flush()
    }
    #[cfg(not(any(unix, windows)))]
    {
        let mut out = io::stdout().lock();
        out.write_all(response.as_bytes())?;
        out.flush()
    }
}

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    match run(&args) {
        Ok(response) => {
            if let Err(error) = acknowledge(response) {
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
