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
