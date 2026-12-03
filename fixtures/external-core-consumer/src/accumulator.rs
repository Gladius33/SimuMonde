use crate::signal;
use simumonde_core::extension_checkpoint::{
    ExtensionDraft, ExtensionProcessor, ExtensionSchema, ExtensionSnapshot, ExtensionSpec,
};

pub(super) const SCHEMA: ExtensionSchema = ExtensionSchema {
    namespace: "external.accumulator",
    version: 1,
};
pub(super) const INITIAL: [u8; 16] = encode(10, 0);

pub(super) const fn encode(sum: i64, count: u64) -> [u8; 16] {
    let sum = sum.to_le_bytes();
    let count = count.to_le_bytes();
    [
        sum[0], sum[1], sum[2], sum[3], sum[4], sum[5], sum[6], sum[7], count[0], count[1],
        count[2], count[3], count[4], count[5], count[6], count[7],
    ]
}

pub(super) fn decode(bytes: &[u8]) -> Option<(i64, u64)> {
    let (sum, count) = bytes.split_at_checked(8)?;
    let sum = i64::from_le_bytes(sum.try_into().ok()?);
    let count = u64::from_le_bytes(count.try_into().ok()?);
    ((-1024..=1024).contains(&sum) && count <= 64).then_some((sum, count))
}

pub(super) const SPEC: ExtensionSpec = ExtensionSpec {
    schema: SCHEMA,
    max_payload: 16,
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
    let (sum, count) = snapshot
        .get(SCHEMA)
        .and_then(decode)
        .ok_or("missing accumulator")?;
    let sample = snapshot
        .get(signal::SCHEMA)
        .and_then(signal::decode)
        .ok_or("missing signal")?;
    let changed = sum.checked_add(i64::from(sample)).ok_or("sum overflow")?;
    let count = count.checked_add(1).ok_or("count overflow")?;
    draft
        .extend(&encode(changed, count))
        .map_err(|_| "accumulator draft")
}
