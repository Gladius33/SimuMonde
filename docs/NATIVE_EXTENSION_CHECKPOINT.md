# Native extension checkpoints

`simumonde_core::extension_checkpoint` stores a complete, explicitly
registered set of extension sections. This is a library boundary, not
a plug-in loader, dynamic executable format, or legacy save migration.
Each extension supplies a stable lowercase ASCII namespace, a nonzero
schema version, a payload bound, and a pure validator. If an incompatible
schema changes, register a new version and perform any migration outside
this boundary; reading a checkpoint does not silently migrate it.

Namespaces are dot-separated, with each segment starting with a
lowercase letter and containing only lowercase ASCII letters, digits
and hyphens. A manifest and the committed section set must name each
extension exactly once. Unknown or absent sections, mismatched versions,
bad format and noncanonical order are errors. Input order is not
meaningful; native serialization sorts by namespace. Limits: 32
sections, 63 bytes per namespace, 256 KiB for one section and 1 MiB
including all section framing. Each spec can impose a smaller bound.

The existing V2 CRC envelope contains one `SMEXTN01` state payload.
It starts with a little-endian u16 row count. Each row has a u8
namespace length, little-endian u32 schema version and payload length,
then the namespace bytes and opaque payload. Payloads should define
their own portable encoding (e.g. explicitly little-endian integers).
No command receipts are accepted.

Fresh initialization is no-clobber. Replacement validates the complete
set and checks the published source before a single staged write.
The live owner changes only after success. This requires one serialized
writer in a private local directory. Checksums do not authenticate files,
and the boundary is not a concurrent compare-and-swap or a power-loss
recovery guarantee.

## Stage a multi-component phase

The host can register trusted native `ExtensionProcessor` functions for
selected sections. `ExtensionCheckpoint::process` verifies every selected
schema and the current owner before calling any processor, then runs the
processors once in ascending namespace order. All processors read the same
immutable pre-phase snapshot. Each can write only its own bounded draft.
A non-selected section stays byte-identical; a later error or oversized
draft rejects the entire phase. A successful changed phase publishes
one complete checkpoint. An unchanged phase does not write.

The moving-signal and counter regression uses two real child processes to
reopen and advance a file. Each component reads the other's old state;
reversing the supplied registration order does not change the result.
Callbacks must be trusted, deterministic code with no external side
effects. The checkpoint never discovers or executes user plug-ins or
serialized code; it is not a sandbox, and a phase is not a replay receipt.

## Explicit schema upgrade to a fresh destination

Open the known source using its old manifest and call
`ExtensionCheckpoint::upgrade_to` with the exact next manifest and one
trusted native `ExtensionConverter` per changed section. An approved
converter names its complete old and new identity, increases the schema
version, reads the immutable old snapshot, and writes only the section
it upgrades. Callbacks run in namespace order. Unchanged sections are
checked under the destination validator and copied byte-for-byte. Changing
the namespace set, downgrading, omitting a converter, or converting on
ordinary open is not supported.

The source is checked before conversion and again before publication and
is never written by the operation. Only after every bounded draft and
the complete target validate does the native writer create a fresh
destination without replacing an existing path. The source remains an
independent checkpoint; callers must explicitly select which owner they
will use afterward. This is not a two-file takeover or a user plug-in
execution mechanism.

## Retry a fixed phase without reapplying it

`ReceiptedExtensionCheckpoint` is an explicit opt-in native format. Open
it with the registered nonzero phase ID, manifest, and participating
processors. Register a new phase ID for changed semantics. An ordinary
extension checkpoint is not implicitly upgraded. A command has an
idempotency key, the bound phase ID and an expected revision; it carries
no other payload. A successful command advances the revision and commits
the receipt with the complete staged state in the same V2 publication.
Even a successful unchanged phase consumes a revision.

Retained identical commands return their original revision/change receipt
without running a processor or writing a file. A conflicting retained key
or an old revision is an error. The native receipt window retains 1,024
results; after eviction, an old request remains stale, but its original
result is no longer available. A deliberately new request at the current
revision is a new transaction, not a way to recover an evicted response.
The request encoding is injective for its fixed fields, not a signature.
The contained receipt history is checked before resume; this is still a
single-writer native boundary, not a proof of authentication or power-loss
recovery.

## Clocked neutral phases

`ClockedExtensionCheckpoint` keeps the deterministic scheduler, all
registered sections and the native receipt window in one authoritative
checkpoint. Use the explicit clocked API; plain and unclocked receipted
files are never implicitly converted. Each accepted command supplies a
bounded scheduler interval, phase ID, expected revision, pause flag and
idempotency key. A trusted processor runs only for an emitted fixed step;
`snapshot.step()` supplies the exact tick number and delta in seconds.
Each step still uses a shared immutable snapshot, while the next emitted
step sees that step's staged results.

Paused intervals discard the elapsed time but keep prior accumulated debt.
An interval that emits no ticks still records its clock/receipt frontier
without running a component. An error on any tick discards the entire
interval, including previously staged ticks, clock counters and receipt.
The caller supplies elapsed time, not a host clock anchor; this is not a
general World runtime or a guarantee about crash/power-loss durability.

### Process interruption before publication

The core test runs a real clocked owner in a separate process, observes
the existing native writer after the staged file is synced and before
rename, then terminates that process. The previous checkpoint remains
authoritative, including its clock debt, both component states and
receipt history. The staged candidate can have a valid envelope and even
match the intended result byte-for-byte; it is not opened as an owner
or promoted. A fresh process can reopen the old committed path and retry
the original command to obtain the same bytes as an uninterrupted
execution. Subsequent replay leaves those bytes unchanged.

The synchronization observer is compiled only into unit tests. The
process test uses portable Rust process and filesystem APIs and was
exercised on GNU/Linux. It is not a power-loss qualification, automatic
orphan recovery, directory-sync guarantee, or proof about concurrent
writers.

### Explicit clocked schema migration

A clocked owner can `upgrade_to` a fresh approved profile using the same
static section converter checks as an unclocked owner. Namespaces must
match, unchanged sections are kept byte-for-byte, and every changed
schema needs its approved increasing conversion. The full native clock
is copied exactly, including tick count, last batch, elapsed debt and
configuration. The migrated format stores this clock as both the opening
clock and the origin of its new receipt history.

Migration requires a strictly higher phase ID and starts a new command
revision at zero with no inherited receipts. This fences retries from all
previous phase IDs in the migration chain. Serialized clock time does not
reset and the next step sees the original absolute tick sequence. Neither
the original owner nor an existing target is overwritten. A caller must
explicitly choose which file to use afterward; this is not a two-file
takeover or an implicit open-time migration.

### Cooperating clocked writers

A clocked extension submission holds the nonblocking private-directory
writer lease from the published-owner check through replacement. Contention
returns `WriterBusy` without reserving a receipt or invoking the extension.
A previously opened owner whose snapshot is no longer current still refuses
the command; reopen it from the published checkpoint before a new attempt.
Reads and previews do not acquire the writer lease. Leave the empty lock
file in place and use a private local directory with reliable advisory locks.
This does not serialize tools that bypass the lease or ensure power-loss
recovery.
