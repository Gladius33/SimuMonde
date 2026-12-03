# Clocked extension observation V1

A neutral host can call `ClockedExtensionCheckpoint::observe` on its current
published owner. It validates that the complete native checkpoint is still
current, then projects only rows selected by trusted host code from committed
sections. No scheduler advance, extension processor, checkpoint rewrite,
automatic exposure of section payloads, or causal side effects occurs.
Phase and revision identify the owner's command frontier; tick and simulated
seconds come from the fixed-step clock (binary64 tick × step seconds).
A pause may advance the revision without moving the tick or any projected row.
Reopening the same valid owner and applying the same deterministic projection
produces the same observation bytes. As with the owner, this is a single-writer
contract, not concurrent snapshot coordination or authentication.

One record encodes eight ASCII magic bytes `SMCFRM01`, then a little-endian
nonzero u32 phase and u64 revision, followed by exactly one existing
`SMRFRM01` frame. The old frame and checkpoint formats are unchanged.
The reader requires an explicit expected phase and EOF after the embedded
frame, retains its 100,000-row cap and validity checks, and rejects truncated,
wrong-version, wrong-phase, malformed or trailing records. For streamed
transport, framing and deadlines are a caller concern. Observations are
not checkpoints and cannot restore or execute a command. Phase/revision are
not globally unique checkpoint identities and this is not event history.

The core acceptance test advances and pauses a real checkpoint, exports
matching bytes from a fresh process, and reads those bytes in a second
process without the checkpoint, asserting the actual projected rows.
