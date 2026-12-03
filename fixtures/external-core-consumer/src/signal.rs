use crate::accumulator;
use simumonde_core::extension_checkpoint::{
    ExtensionDraft, ExtensionProcessor, ExtensionSchema, ExtensionSnapshot, ExtensionSpec,
};

pub(super) const SCHEMA: ExtensionSchema = ExtensionSchema {
    namespace: "external.signal",
    version: 1,
};
pub(super) const INITIAL: [u8; 4] = 5i32.to_le_bytes();

pub(super) fn decode(bytes: &[u8]) -> Option<i32> {
    let value = i32::from_le_bytes(bytes.try_into().ok()?);
    (-8..=8).contains(&value).then_some(value)
}

pub(super) const SPEC: ExtensionSpec = ExtensionSpec {
    schema: SCHEMA,
    max_payload: 4,
    validate: |bytes| decode(bytes).is_some(),
};

pub(super) const PROCESSOR: ExtensionProcessor<&'static str> = ExtensionProcessor {
    schema: SCHEMA,
    process,
};

fn process(
    snapshot: ExtensionSnapshot<'_>,
    draft: &mut ExtensionDraft,
) -> Result<(), &'static str> {
    // Observe the previous phase's sum, not the accumulator's staged result.
    let (sum, _) = snapshot
        .get(accumulator::SCHEMA)
        .and_then(accumulator::decode)
        .ok_or("missing accumulator")?;
    let sample = (sum.rem_euclid(17) - 8) as i32;
    draft
        .extend(&sample.to_le_bytes())
        .map_err(|_| "signal draft")
}
