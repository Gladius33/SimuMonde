# Native neutral recovery and trace acceptance

This is a technical acceptance path for the standalone Rust scenario
runner, not a medical scenario or a claim that the historical World has
been fully ported. It needs no interface, service, or domain module.

Use a new private local directory and the executable from a verified
native package. The following POSIX shell example is strictly fictional.
The push/retry keys are distinct on purpose.

```sh
printf 'add 0 2\nset 1 77\n' > trial.plan
simumonde-scenario init live.chk 50 1 trial.plan
simumonde-scenario advance live.chk catalog-window-first01 200
cp live.chk before.chk
simumonde-scenario export-causal-window before.chk before.trace 804 2
simumonde-scenario advance live.chk catalog-window-next-01 100
simumonde-scenario export-causal-window live.chk after.trace 804 3
simumonde-scenario inspect-causal after.trace
simumonde-scenario verify-causal-window live.chk after.trace
simumonde-scenario resume-causal-window before.trace after.trace 4 set
```

The old window covers ticks 2–4 and the new one ticks 3–6. Resumption must
prove the shared consumed ticks 3–4, then return only the subscribed event
at tick 6 and report the new tail at tick 6. The new trace has local event
IDs starting at 1 even though its first absolute tick is 3. If an event
changed inside the consumed overlap, or tick 4 expired from either
publication, the command returns no partial result. The application must
apply consumer state and store its progress together. This does not prove
lineage or the expired prefix.

Other read-only checks serve different purposes:

- To resolve a lost acknowledgment without retrying the command, use
  `simumonde-clock receipt-check` or `receipt-check-list` on the
  committed standalone clock. An unknown-or-evicted receipt is not evidence
  that an operation never executed.
- Use `recovery-inspect` for a native scenario or `recovery-verify`
  for a standalone clock. Neither diagnostic searches for or promotes a
  staging file.
- The neutral SDK can validate and back up a composed clocked checkpoint,
  inspect a known stage, or rehearse an approved schema conversion without
  publishing it. Rehearsal does not certify access to a future destination.

Process interruption after native publication but before acknowledgment is
covered by a forced-termination test with separate writer and reader
processes. It is not a power-loss, concurrent-writer, or general archived
journal guarantee.

To resume from the current committed state without publishing an
intermediate trace, use this equivalent read-only path:

```sh
simumonde-scenario resume-causal-checkpoint live.chk before.trace 4 3 set
```

Here `4` is the consumed absolute tick and `3` is the first tick of the
newly rebuilt suffix. The command reconstructs the suffix from one
committed snapshot and returns nothing if the old consumed overlap does
not match. It reports no events at or before the cursor. A concurrent
writer can advance after that snapshot; the result is not a lease, a
proof of earlier lineage, or a new saved consumer cursor.
