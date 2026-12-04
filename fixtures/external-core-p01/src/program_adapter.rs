//! Trusted native adapter for an exact, bounded authored fictional program.

use simumonde_core::extension_checkpoint::{
    ExtensionDraft, ExtensionProcessor, ExtensionSchema, ExtensionSnapshot, ExtensionSpec,
    ExtensionStep,
};
use simumonde_medical::{
    authored_program::MAX_AUTHORED_PROGRAM_BYTES,
    authored_reciprocal_program::AuthoredReciprocalProgram,
    reciprocal_inert_checkpoint::RECIPROCAL_INERT_CHECKPOINT_LEN,
    reciprocal_inert_fixture::new_reciprocal_inert_fixture_trial,
    reciprocal_inert_trial::ReciprocalInertTrial,
};

const MAGIC: &[u8; 8] = b"SMCAIV01";
const HEADER_LEN: usize = MAGIC.len() + 4;
const MAX_PAYLOAD: usize =
    HEADER_LEN + MAX_AUTHORED_PROGRAM_BYTES + RECIPROCAL_INERT_CHECKPOINT_LEN;
const STEP_MS: u64 = 1000;

pub const PHASE: u32 = 8;
pub const SCHEMA: ExtensionSchema = ExtensionSchema {
    namespace: "p01-authored-inert",
    version: 1,
};
pub const SPECS: [ExtensionSpec; 1] = [ExtensionSpec {
    schema: SCHEMA,
    max_payload: MAX_PAYLOAD,
    validate: |raw| decode(raw).is_ok(),
}];
pub const PROCESSORS: [ExtensionProcessor<&'static str>; 1] = [ExtensionProcessor {
    schema: SCHEMA,
    process,
}];

/// Initialize a section from the exact authored source; no inputs are executed yet.
pub fn initial(source: &[u8]) -> Result<Vec<u8>, &'static str> {
    parse(source)?;
    let model = new_reciprocal_inert_fixture_trial().map_err(|_| "initial inert model")?;
    let mut result =
        Vec::with_capacity(HEADER_LEN + source.len() + RECIPROCAL_INERT_CHECKPOINT_LEN);
    result.extend_from_slice(MAGIC);
    let len = u32::try_from(source.len()).map_err(|_| "invalid authored length")?;
    result.extend_from_slice(&len.to_le_bytes());
    result.extend_from_slice(source);
    result.extend_from_slice(&model.encode_checkpoint());
    Ok(result)
}

/// Inspect the exact bound source, current typed state, and authored phase count.
pub fn inspect(raw: &[u8]) -> Result<(&[u8], ReciprocalInertTrial, usize), &'static str> {
    let (source, model, program) = decode(raw)?;
    Ok((source, model, program.steps().len()))
}

fn parse(source: &[u8]) -> Result<AuthoredReciprocalProgram, &'static str> {
    let program =
        AuthoredReciprocalProgram::parse(source).map_err(|_| "invalid authored program")?;
    if program
        .steps()
        .iter()
        .any(|phase| phase.duration.as_millis() != STEP_MS)
    {
        return Err("authored phases must be 1000ms");
    }
    Ok(program)
}

fn decode(
    raw: &[u8],
) -> Result<(&[u8], ReciprocalInertTrial, AuthoredReciprocalProgram), &'static str> {
    if !(HEADER_LEN..=MAX_PAYLOAD).contains(&raw.len()) || !raw.starts_with(MAGIC) {
        return Err("invalid authored section");
    }
    let declared = u32::from_le_bytes(
        raw[MAGIC.len()..HEADER_LEN]
            .try_into()
            .map_err(|_| "invalid authored length")?,
    );
    let len = usize::try_from(declared).map_err(|_| "invalid authored length")?;
    if len > MAX_AUTHORED_PROGRAM_BYTES
        || raw.len() != HEADER_LEN + len + RECIPROCAL_INERT_CHECKPOINT_LEN
    {
        return Err("invalid authored length");
    }
    let source_end = HEADER_LEN + len;
    let source = &raw[HEADER_LEN..source_end];
    let program = parse(source)?;
    let model = ReciprocalInertTrial::decode_checkpoint(&raw[source_end..])
        .map_err(|_| "invalid authored inert state")?;
    let elapsed = model.elapsed_ms();
    if !elapsed.is_multiple_of(STEP_MS) || elapsed > program.total_duration_ms() {
        return Err("invalid authored inert frontier");
    }
    Ok((source, model, program))
}

fn process(view: ExtensionSnapshot<'_>, output: &mut ExtensionDraft) -> Result<(), &'static str> {
    let step = view.step().ok_or("missing scheduler tick")?;
    let raw = view.get(SCHEMA).ok_or("missing authored inert section")?;
    let (_, model, program) = decode(raw)?;
    let model = next(model, &program, step)?;
    // The full validated header and source are preserved bit for bit.
    let prefix = &raw[..raw.len() - RECIPROCAL_INERT_CHECKPOINT_LEN];
    output.extend(prefix).map_err(|_| "authored inert draft")?;
    output
        .extend(&model.encode_checkpoint())
        .map_err(|_| "authored inert draft")
}

fn next(
    mut model: ReciprocalInertTrial,
    program: &AuthoredReciprocalProgram,
    step: ExtensionStep,
) -> Result<ReciprocalInertTrial, &'static str> {
    if step.delta_seconds != 1.0 {
        return Err("unsupported authored tick duration");
    }
    let index = step.tick.checked_sub(1).ok_or("invalid authored tick")?;
    if index.checked_mul(STEP_MS) != Some(model.elapsed_ms()) {
        return Err("authored scheduler frontier mismatch");
    }
    let phase = usize::try_from(index)
        .ok()
        .and_then(|i| program.steps().get(i))
        .ok_or("authored scenario is complete")?;
    model
        .advance(phase.duration, phase.held, phase.return_ml_per_s)
        .map_err(|_| "authored inert model step")?;
    if step.tick.checked_mul(STEP_MS) != Some(model.elapsed_ms()) {
        return Err("wrong authored step result time");
    }
    Ok(model)
}

#[cfg(test)]
mod tests {
    use super::*;
    use simumonde_medical::authored_reciprocal_inert::run_authored_reciprocal_inert;

    const SOURCE: &[u8] = b"p01-reciprocal-program-v1\r\nduration_ms\tairway_cmh2o\tmuscle_cmh2o\texternal_b_pa\treturn_ml_per_s\r\n1000\t0\t0\t0\t1\r\n1000\t1\t0\t0\t0";

    #[test]
    fn exact_source_and_tick_results_match_direct_p01_run() {
        let raw = initial(SOURCE).unwrap();
        let (source, start, count) = inspect(&raw).unwrap();
        assert_eq!(source, SOURCE);
        assert_eq!(count, 2);
        let program = parse(source).unwrap();
        let mut direct = start;
        run_authored_reciprocal_inert(&mut direct, &program).unwrap();
        let step = |tick| ExtensionStep {
            tick,
            delta_seconds: 1.0,
        };
        let one = next(start, &program, step(1)).unwrap();
        let two = next(one, &program, step(2)).unwrap();
        assert_eq!(two.encode_checkpoint(), direct.encode_checkpoint());
        assert_eq!(
            next(two, &program, step(3)).unwrap_err(),
            "authored scenario is complete"
        );
        assert!(next(start, &program, step(2)).is_err());
        assert!(
            next(
                start,
                &program,
                ExtensionStep {
                    tick: 1,
                    delta_seconds: 0.5
                }
            )
            .is_err()
        );
    }

    #[test]
    fn malformed_records_and_invalid_program_limits_are_rejected() {
        let raw = initial(SOURCE).unwrap();
        assert!(inspect(&raw[..raw.len() - 1]).is_err());
        let mut altered = raw.clone();
        altered.push(0);
        assert!(inspect(&altered).is_err());
        let mut altered = raw.clone();
        altered[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(inspect(&altered).is_err());
        let mut altered = raw;
        altered[HEADER_LEN + SOURCE.len()] ^= 1;
        assert!(inspect(&altered).is_err());
        let wrong_step = std::str::from_utf8(SOURCE)
            .unwrap()
            .replacen("1000", "999", 1);
        assert_eq!(
            initial(wrong_step.as_bytes()).unwrap_err(),
            "authored phases must be 1000ms"
        );
        assert!(initial(&vec![b'a'; MAX_AUTHORED_PROGRAM_BYTES + 1]).is_err());
    }
}
