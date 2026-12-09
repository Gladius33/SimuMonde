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

The separate clocked-upgrade acceptance checks the combined boundary:
schema V1 → V2 with an explicit newer phase retains tick 2 and the exact
450 ms debt, but changes the observation from old revision 1 to new
revision 0. A fresh producer independently emits the same migrated bytes;
its subsequent continuation reaches tick 4 with 250 ms debt and new
revision 1. A separate reader in a directory containing only observation
files checks all three records against explicit little-endian wire values
and refuses both a wrong phase and a truncated record. The original owner
is unchanged; a converter that rejects after staging emits no destination.
This does not extend single-writer interruption tests to power loss,
concurrent writers, or any complete simulation domain.

## Resume a receiver only from its retained baseline

The observer's original `resume` command streams a new snapshot and may
recover from a missing revision by returning a complete frame. If preserving
lineage matters, keep the original snapshot and an authoritative archive.
The following commands refuse an evicted or unrelated baseline instead of
silently replacing it:

```sh
simumonde-observer check-resume current.history receiver.before
simumonde-observer resume-new current.history receiver.before receiver.after
simumonde-observer verify-resume current.history receiver.before receiver.after
```

The check reports the expected cursor and whether the update is unchanged,
sparse or a complete dense update from an exact retained baseline. The new
snapshot is staged and published without replacing an existing path, and the
verifier recomputes and compares its exact bytes without writing. Use a
trusted local directory on a filesystem with hard-link support. The
original archive and baseline are never rewritten. An observation does not
restore the simulation or authenticate a producer. No power-loss guarantee
or historical browser protocol parity is claimed.

## Produce observations from a standalone neutral scenario

The scenario CLI can project its exact published V2 checkpoint into the same
clocked wire record; no browser, agents, or domain module is loaded:

```sh
simumonde-scenario check-observation scenario.bin 9
simumonde-scenario export-observation scenario.bin 9 observation.bin
simumonde-scenario verify-observation scenario.bin 9 observation.bin
simumonde-observer archive-clocked 1 9 4 3 observation.bin > history.bin
simumonde-observer resume history.bin > receiver.before
```

Append observations from later committed ticks with the same explicit
generation and phase; retain the consumed revision to use strict resume.
Export does not overwrite an existing destination. Verification checks the
current checkpoint and its retained receipts again, reads one bounded
record, and refuses a different phase, time, or register content. Preserve
the old checkpoint separately if an older observation must be verified.

The four stable row IDs are the four scenario registers, not physical
coordinates. The x field is the exact integer register value (restricted to
±2²⁴ for this projection), y and flags are zero. Revision is the committed
tick; debt-only commands and receipt replay produce no new observation.
The observer's retained cursor uses revision + 1. Time is binary64 seconds
from tick × configured milliseconds in a bounded window. A fork needs a
different operator-chosen generation to represent a different history;
the identifiers are not proof of authenticity. This does not change the
checkpoint format or its exact registers, and no UI or historical browser
compatibility is needed.
