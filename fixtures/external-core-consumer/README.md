# External neutral signal example

From a repository checkout, run:

```sh
python3 scripts/verify-external-core-consumer.py
```

The verifier stages this workspace and a separate minimal SDK workspace in
a temporary directory. The sole dependency is the exact staged Rust core
with default features disabled. Cargo builds locked and offline, and only
the example executable is retained for the runtime checks.
Neither staging workspace is needed to run the executable or restart from
its checkpoint. The checked-in Cargo lock belongs to this example, not
to the production workspace.

The signal observes the preceding accumulator sum. The accumulator
observes the preceding signal value. At a phase both only see the last
committed snapshot and can write only their own section.

| Phase | Signal | Sum | Observations |
| --- | ---: | ---: | ---: |
| Initial | 5 | 10 | 0 |
| First | 2 | 15 | 1 |
| Second | 7 | 17 | 2 |

The verifier compares two separate process invocations with an uninterrupted
two-phase run, and checks that rejected payloads, wrong schemas, attempted
overwrites and status reads preserve the published checkpoint's bytes.
This example is not a loader, plug-in sandbox or domain asset.

The same independent executable also opts into the core's typed receipted
phase. The verifier discards the first successful subprocess reply, reopens
the saved state, and submits the identical key and expected revision. It
compares that reply with the original from a separate uninterrupted run.
After the second phase commits, the first receipt still reports revision 1
while both components remain at revision 2. Repeat requests, conflicting
keys and stale revisions must leave the complete checkpoint byte-identical.
This simulates a lost acknowledgement (not a crash during publication)
and tests local single-writer use only.

The separate clocked profile uses the public clocked extension owner with
100 ms fixed steps and at most two steps per submitted interval. Both neutral
callbacks validate the shared delta; the signal is derived from the native
tick and the accumulator uses that same tick and the previous signal.

| Submitted interval | Revision | Ticks | Remaining debt | Signal | Sum |
| --- | ---: | ---: | ---: | ---: | ---: |
| 650 ms | 1 | 2 | 450 ms | -2 | 15 |
| 777 ms paused | 2 | 2 | 450 ms | -2 | 15 |
| 0 ms resume | 3 | 4 | 250 ms | 0 | 19 |

The paused interval does not change either section or burn the prior debt.
Independent process restarts at every revision must produce the exact same
checkpoint as one uninterrupted process. An old pause retry yields only its
original receipt; it cannot rewind the components or clock. The unclocked,
receipted and clocked formats are not silently converted.

The verifier now repeats the entire consumer test against the independently
exported SDK tar of the checked-out Git commit. It verifies the SDK and its
checksum first, then builds from those exact archive bytes without borrowing
sources from the checkout. The fixture keeps its own lockfile and the archive
keeps its library-only lockfile. Both builds must have the same direct
consumer → core dependency, and their plain, receipted and clocked checkpoint
digests must agree. Neither build's source, archive nor target directory is
present when its copied executable runs.

Both builds also migrate an actual paused clocked checkpoint through the
public approved-schema API. The approved converter widens only the signal
from a 32-bit to a 64-bit section; both components and the prior tick-2,
450-ms clock frontier must survive without touching the old file. The
destination starts at revision zero, refuses the old phase's request and
can reuse its key in the new phase. A fresh process resumes to tick 4 with
250 ms remaining, then an exact retry returns the new receipt without a
write. Source, migrated and resumed checkpoint digests are compared between
the source-tree build and the extracted-SDK build.

The external consumer also exercises two stopped-writer operations with its
declared phase, schemas and processors. `clock-recovery COMMITTED STAGE`
observes the typed states and retained clock receipts in one explicitly
named stage and the committed file. It never writes either or promotes a
complete stage, even when the committed path is missing.
`clock-backup SOURCE DESTINATION` makes a new exact verified copy of the
committed profile, including debt and old receipts, without replacing an
existing destination. This is not a lineage, concurrent writer, or
power-loss guarantee.

`clock-preview-upgrade SOURCE` runs the same trusted schema validation and
conversion plan used by the fixture's approved migration, without supplying
a destination or writing a file. It reports the new phase, revision zero,
unchanged clock frontier and which registered sections are kept or converted.
It does not certify that a future destination is free or authorize writing it.

`clock-first-receipt SOURCE` reads the typed outcome of the fixture's first
clocked request without resubmitting it. The original revision, tick, and
batch are returned when its exact command is retained, even after later
commands or an exact backup. An unknown-or-evicted result is not proof
that a command never ran.
