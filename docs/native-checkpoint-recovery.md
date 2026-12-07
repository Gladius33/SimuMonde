# Inspecting an interrupted native checkpoint write

After the writer has stopped, inspect the committed destination and one
explicit candidate from the same **private, local** checkpoint directory:

```sh
simumonde-clock recovery-check clock.chk .simumonde-stage-1234-0
```

This reports the two checkpoint envelopes independently as `valid-envelope`,
`invalid-envelope`, `missing`, `not-regular-file`, or `unreadable`. The output
does not include state bytes or receipt contents. An inspection report is not
a grant to resume: use normal `simumonde-clock status clock.chk` to validate
the committed file as a clock, then resume only that file. A missing or
invalid destination stays missing or invalid even if the staged envelope
looks complete. The command never searches directories, removes or promotes
files, or resets a clock. Staging names do not prove which destination a file
was intended for; the operator supplies the candidate.

The inspection validates framing and receipt structure, including the CRC of
V2 envelopes; older V1 envelopes have no checksum. It cannot confirm
application-specific contents, detect tampering by a cooperating writer, or
qualify failures during power loss. The exercised interruption case is a
writer process killed after writing the new header and before publication.

## Verify actual clock state and receipts

```sh
simumonde-clock recovery-verify clock.chk .simumonde-stage-1234-0
```

This separate read-only command also runs the published clock backup's
clock-state and clock-native receipt validation on each intact V2 envelope.
The JSON scope is `typed-clock-v2-recovery`: `valid-clock-v2` means both
checks passed; `incompatible-clock-v2` means the envelope was intact but
the state or receipts did not meet the clock contract. An intact legacy V1
envelope is `unsupported-unchecked-v1`. I/O, missing-path, non-regular-file
and invalid-envelope outcomes remain distinct. The report never prints
state or receipt contents. It does not validate checkpoint ancestry,
promote any candidate, scan files, or change which path is authoritative.
Use private, quiescent directories; this is not a concurrent inspection
or power-loss guarantee.

## Check a receipt without retrying the command

```sh
simumonde-clock receipt-check clock.chk advance command-receipt-01 300
```

With the writer stopped, query the exact prior mode (`advance` or `pause`),
key, and duration against the published V2 clock. `matched` returns the
historical command's batch size, not the current tick counter. `conflict`
means that a retained key identifies a different mode or duration.
`unknown-or-evicted` is not proof that the command was never applied.
This command never retries, writes, or opens a staging file as authority.

For several uncertain commands, use `simumonde-clock receipt-check-list
clock.chk` with one `advance|pause <key> <elapsed-ms>` row per line on stdin.
The tool validates the whole list before reading one shared published
snapshot, then returns ordered, zero-based results without echoing keys.
The list must contain 1 to 128 commands in at most 32 KiB; blank rows are
invalid. A malformed request or invalid checkpoint produces no partial
result. Like the individual check, it never submits a command.

A native process test stops the command after its state and receipt have
been published, but before the call can acknowledge success. It forcibly
terminates that process. An independent process then verifies the original
receipt without retrying, checks that the query leaves the file unchanged,
and successfully submits a new command. The stop point exists only in
the test build. This covers process interruption, not power loss, filesystem
durability, writer locking, or recovery of an archived World journal.

## Export the committed V2 clock

```sh
simumonde-clock backup clock.chk clock-backup.chk
```

With the writer stopped, supply the known committed path in a private local
directory and a new unused output path. The command reads the source once,
checks its V2 CRC, clock and receipt structure, then publishes those exact
bytes using a synced temporary file and an atomic no-clobber hard link. The
backup can be reopened independently, preserving receipt replay and subsequent
clock continuation. The source and existing outputs are never overwritten.
Source symlinks, invalid data, unchecked V1 files and reserved staging names
are refused. This does not authenticate provenance of bytes renamed outside
the application and is not qualified for loss of power.

## Compare two verified, published clocks

```sh
simumonde-clock compare clock.chk clock-backup.chk
```

This read-only command verifies both inputs under the backup rules. It reports
exact byte equality, equality of encoded clock state, tick counters, and the
counts of matching, conflicting and unique receipt keys (without displaying
keys, digests or results). Two copies at the same tick and with the same
state can disagree on what a receipt key represents. Neither matching state
nor a subset of receipts proves lineage: old receipts can be evicted, and
two clocks can advance independently. A higher tick does not make a file
authoritative. Named stages are never accepted, even when fully written and
synced before an interrupted rename. No path is modified or chosen for you.

## Export a joined regional town with its expected layout

```sh
simumonde-regional-town backup regional-town.chk regional-town-backup.chk
# For an imported, supported v0.4.126 Central layout with 4 residents:
simumonde-regional-town --legacy-central 4 backup imported.chk backup.chk
```

This applies the same no-clobber export rules to the native joined regional
checkpoint. Use the same layout selector on backup and on subsequent
`status` or `advance`. An isolated receiving world must accept the full typed
restore, not just the envelope CRC. That includes the resident roster, layout
and clock, and the linked regional economy, wallets, work credits, and service
queues. Any unsupported branch/layout or malformed state stops publication.
The CLI checks Central only; the Rust API requires the expected branch and
receiver explicitly. This does not validate or export a historical World save.

## Compare two verified joined regional snapshots

```sh
simumonde-regional-town compare regional-town.chk regional-town-backup.chk
# For two snapshots of the same supported imported layout:
simumonde-regional-town --legacy-central 4 compare imported.chk backup.chk
```

Both operands need to pass the same typed layout, roster and branch checks.
The report gives exact byte equality, clock and period frontiers, aggregate
wallet and queue counts, public ledger sequence, and flags for changed routes
or positions, road closures, admission capacities/orders/times, food waiting,
wallet distribution, work credits, regional accounts and wage claims.
No resident IDs, routes or individual account values are printed. Category
flags are not a complete state diff: exact byte inequality can also reflect
fields outside the summarized categories. A more advanced clock or ledger is
not proof of ancestry or authority. The command never writes or promotes files.

## Diagnose a stopped historical navigation owner

`simumonde-historical-navigation recovery-verify base FILE EXPLICIT_STAGE`
(or `east`, with the originally declared geometry) inspects two exact paths
in a private, quiescent directory. It validates the V2 envelope, canonical
navigation state, and retained navigation receipt shapes. A fully valid
stage, even beside a missing committed file, is never an authority. No stage
is searched for, changed, or promoted. The read-only report contains no
resident, route, or receipt data. Continue from `status FILE` only after
the operator has independently identified the published checkpoint.

After a lost acknowledgement, `receipt-check base FILE KEY ELAPSED_MS`
queries a previously submitted `advance` without retrying. For more than
one command, use `receipt-check-list base FILE`, with 1 to 128
newline-terminated ASCII rows, each `KEY<TAB>ELAPSED_MS` (maximum 32 KiB).
The list is checked against one published snapshot and returned in input
order without echoing keys. An invalid command rejects the whole list.
`unknown-or-evicted` is not proof of nonexecution. The tested real
interruption stops a writer after commit and before the full CLI reply,
then verifies the original command independently. A synthetic truncated
stage checks envelope refusal. Neither qualifies filesystem durability
after loss of power, concurrent writers, rendering parity, or full World
restoration; only the declared historical navigation projection is covered.

### Renderer-independent readout from a published navigation cut

The headless `render-frame`, `render-frame-verify` and `render-trace`
commands reuse the existing versioned `SMRFRM01` byte contract, with
no viewer or browser involved. Recovery inspection does not choose
which snapshot to render: each renderer input is an explicit typed
published path. A stage cannot be rendered as an authoritative cut.
After a restart with the same published state and view selection the
frame bytes are identical; a frame from the older frontier is refused
when verified against the later one. Neither the frame nor the equality
test authenticates history, or qualifies browser parity or power loss.
See [the native kit procedure](native-historical-navigation-kit.md).

## Commit a portable clock script as one transaction

```sh
simumonde-clock script-atomic clock.chk < intervals.txt
```

A script accepts up to 128 distinct `advance KEY ELAPSED_MS` or
`pause KEY ELAPSED_MS` rows. The command opens a published V2 clock, owns
one cooperative lease through validation and writes the new checkpoint and
receipts once only if all rows are new and succeed. A mixed history,
conflict, invalid row or unavailable lease publishes no prefix and emits
no result rows. If every receipt is already retained and matches exactly,
the results are replayed without rewriting. Such a reread does not prove
that the older commands were originally submitted in one batch.

All writers must cooperate in the same private local directory. Leave the
empty `.simumonde-writer-lock` in place. The older `script` command still
commits successful prefixes and does not participate in this lock.

Use `simumonde-clock script-atomic-preview clock.chk < intervals.txt`
to see the predicted counters and receipts before committing. Preview
reads one published checkpoint and does not create the lock file or
claim a key. Its `published` field is always false and
`would_publish` indicates whether this snapshot needs a write.
The checkpoint can change between preview and apply.
