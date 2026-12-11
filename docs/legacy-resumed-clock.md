# Verify forward clock lineage after finalized legacy rotation

Partial verification for M01-04 and M06-02. It does not reclassify any historic
test and is not a World or native clock state migration.

When a retained, independently pinned pre-clear handoff identifies the exact
published successor, a stopped legacy writer may have finalized that
rotation and written a new journal from that successor. Verify this only
if the exact second capture pins are available from an independent trusted
record and the original advisory lock marker is present:

```sh
python3 scripts/legacy-resumed-clock.py BASE.json \
  --preclear-handoff retained.bin --preclear-handoff-sha256 EXPECTED_SHA256 \
  --before-pins trusted-successor.json --after-pins trusted-resumed-cut.json
```

The reader never runs the old writer or changes the input store. It checks
for an absent pending-intent marker under the shared lease, replays the
new exact bounded journal in memory, and confirms that both the tick and
actual binary64 time are strictly later. Wrong pins, a reused old chain,
a pending intent, and an unavailable shared lease cause refusal. Matching
pins are evidence of that exact capture, not authentication if the same
source supplied both the data and the trusted pins.

At the published base and after each verified journal entry, the clock
must be at 1x and unpaused; neither tick nor time may move backwards. A
stationary entry is allowed, but both measurements must increase over the
whole chain. This does not infer what happened between persisted entries. It produces only a clock lineage report. It neither recovers
an incomplete journal nor grants support for data or receipts outside that
scope. It does not advance, initialize, or modify any Rust runtime.

You can add `--export-clock-origin NEW` to save a neutral clock handoff
after the entire resumed chain passes. It records the exact materialized
origin and includes the same fresh, zero-counter checkpoint as
`legacy-clock-origin.py`. It does not initialize a clock at the historical
tick, move original files, or export World state. It refuses to overwrite.

A receiver with the same independently pinned inputs can use
`--verify-clock-origin RECEIVED` instead. This recomputes the handoff and
checks the entire file without writing. Matching clock readings alone are
not sufficient: another accepted chain can reach the same tick and time
with different materialized bytes. The earlier origin tool can extract
the fresh native clock from an independently trusted handoff digest.
Neither command proves power-loss durability or whole-World compatibility.

Use `--export-clock-transfer NEW` to bind a transfer to the exact resumed
chain, not just its materialized origin. This envelope commits to the
journal, base, retained pre-clear handoff and both pin documents, without
embedding those inputs. Two journals that materialize the same bytes
produce the same bare origin but distinct chain-bound transfers.

The receiver with the same independently pinned inputs can use
`--verify-clock-transfer RECEIVED`. Optional
`--materialize-verified-clock NEW_CLOCK` publishes a fresh neutral checkpoint
only after byte-for-byte verification and only to a new destination.
Historical time and receipts are not loaded into the native clock.
The transfer does not authenticate whoever supplied the trusted evidence.

### Witness with the original archived writer

On Linux with Node.js 24 and `flock`, run
`python3 scripts/verify-archived-resumed-clock.py ORIGINAL_ARCHIVE`. Only the
pinned archive is accepted. Its real writer stops at the post-checkpoint
boundary and reopens, then emits two journals that reach the same complete
state in different numbers of saves. The replay must match the writer's
bytes and the alternate journal must not pass the first transfer's check.

Adding `--native-clock /path/to/locally-built/simumonde-clock` verifies that
a transfer from the real writer produces a neutral clock at tick 0 and
that it advances once, without touching any captured inputs. The archived
runs use disposable generated Worlds, no real save, no external service,
and no copied simulation code in the repository. This is not a migration
of World state or historical receipts.

### Independent RNG frontier from a retained compaction

The RNG-only projection and Linux seeding tool also accept
`--legacy-compaction-intent` and, for an already published successor,
`--legacy-compaction-predecessor`. This requires the exact sibling journal
and an independently reviewed audit pin file. Old sources stay read-only.
Pending and already-published captures can recover the same RNG state but
remain distinct evidence; their review hashes cannot be substituted even
if the derived native state is identical. A cleared journal, absent retained
predecessor, stale intent or mismatched digest cannot be treated as a proved
frontier. This does not transfer historical clock, entities or pending actions.

A joint neutral cut can now be reviewed from one pinned journal capture.
Navigation and admission use the same materialized bytes, and the optional
independent RNG overlay requires the very same source evidence. A bare
checkpoint with identical bytes is not a substitute for the reviewed
journal. Operators still reopen each member separately; no shared running
clock, clinical engine or full historical World is claimed.

Use `--same-elapsed` on both the triple successor producer and recipient
to send a 100 ms input to each of the three isolated native owners. This
is a common **input interval**, not a shared clock or equal world time.
Admission keeps each 100 ms remainder across restarts and commits its own
one-second tick on the tenth interval. The older execution mode remains
unchanged and cannot consume an equal-input successor. A recipient still
replays from genesis before releasing an individual checkpoint.

The original East geometry can be selected explicitly with
`review-neutral-world-cut.py --known-layout v0.4.126-east`. The joint
cut binds the separate East admission slot to native navigation and can
carry a separate RNG seed. No account balances, trading or other
business rules are imported. The receiver verifies the declared geometry
when reopening components. Joint continuation and verified recipient
replay retain the East identity, its separate admission slot and the
reviewed input mode. Re-pinning a successor cannot substitute it for
another region in the exact replay. The native clocks remain independent.
