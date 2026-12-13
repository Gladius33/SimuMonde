# Reset a physical admission capacity

The historical navigation command restores the configured place default, not the
last saved limit or a caller-provided number:

```sh
simumonde-historical-navigation admission-capacity-reset base SAVE REQUEST market EXPECTED_TICK
```

The owner commits the reset and its receipt together without advancing time or
removing occupants. A fresh request for a different simulation tick is refused.
This tick check does not order other controls performed at the same tick.
Repeating a retained key and the same request returns its **previous** reset
receipt, not the current limit; it does not reopen a place another command has
since closed. A numeric capacity write has a different operation and cannot
reuse the reset key. Typed checkpoint inspection validates the configured
default and exact tick encoded in a reset receipt. After a lost reply,
`admission-capacity-reset-check` with the same arguments reads the published
checkpoint without opening a writer. It distinguishes a retained match from
conflict and unknown/evicted and reports the recorded and current limits
separately. An unknown receipt does not prove that the reset never happened.

The pinned v0.4.126 archive test exercises cases 168–170 within the physical
admission scope: a closed Central market with two occupants admits no entrant
but permits exit. Three independently reopened native advances agree with the
archived trace: an existing resident actually leaves while entry stays
blocked. Both implementations retain the closed limit on reopen and restore
their original limit of 5700 without moving residents during the reset. A bare archive
without an override imports the same default. Seven invalid override shapes
are refused without creating or replacing a file. This is not equivalence for
historical employment consequences of closing a business, a claim of full
World migration, or a new qualified V1 criterion. The private archive is not
part of the source tree or installer.

## Verification boundaries for archived cases 168–170

* **168 remains partial.** The standalone owner proves the zero limit, entry
  refusal, free exit, and preservation of existing occupants. The original
  JavaScript constructor also directly rejects non-finite properties. The
  Rust command and JSON projection have typed input boundaries, not that
  JavaScript constructor surface.
* **169:** Use a frozen archive cut with all three market occupants inside.
  Fresh native processes see three occupants over a zero limit and an open
  exit. A native reset restores 5700, keeps the three occupants and positions,
  and removes the explicit override. The separate archive-derived walking
  trace proves that existing occupants can leave while a resident outside
  stays outside; the legacy no-override form imports the configured default.
* **170:** Exercise the original invalid values and duplicate saved limits.
  The native CLI rejects an omitted argument, negative or fractional limits,
  non-finite or overflowing text and an unknown place on the existing file.
  A string value where JSON requires a number and duplicated saved entries
  are refused by the typed migration. A digit string at the CLI is an
  argument encoding, not a string-valued JSON capacity. Every refusal
  leaves the observed publication unchanged and an absent destination absent.

The evidence is the pinned archived differential test named
`HistoricalCapacityReset.test_explicit_reset_reopens_original_capacity_and_never_reapplies_the_old_receipt`.
These are physical navigation and validation checks, not employment, market
operations, authority over the full historical World, or V1 qualification.

## Archive case 173: order through capacity changes

The pinned differential starts from the actual v3 serializer with an occupied
market and requests **3, then 1** at the same archive time. The zero-based
slots are compared in order, not sorted or inferred from the aggregate count.
An independent native process reopens the checkpoint at every step. Closing
the clinic leaves the market queue unchanged. Raising the market limit
without advancing time preserves both requests and both original timestamps.
Closing the market clears its queue; an archive with the queue field absent
imports no request. Capacity, occupancy, tick and time are compared to the
archive at all four steps. Read-only inspection leaves checkpoint bytes and
modification time untouched.

Run with the same pinned archive and standalone Linux navigation binary:
`PYTHONPATH=scripts/tests python3 -m unittest -v test_historical_capacity_fifo`.
The original Node case and the archive-to-native differential must both pass
without skips. This test neither authorizes a full World import nor counts
towards V1 qualification. It does not reclassify case 172's cancellation and
expiry behavior.

### Withdraw an observed wait without advancing navigation

`admission-wait-withdraw base|east FILE KEY PLACE RESIDENT FIRST_TIME TICK`
removes one indexed wait from the named place. Use the stable, one-based
resident ID and the existing queue row's exact initial time. The status
snapshot displays the queue slot as zero-based for this historical layout.
A different tick or missing/mismatched wait is refused without changing the
file. This does not move anyone, alter capacity or another venue, or stop
later movement from making a new request. Only the exact request and its
receipt are published together. The matching
`admission-wait-withdraw-check` reads one published snapshot without applying
the command and separates the recorded tick from the current tick. An unknown
receipt cannot distinguish never-applied from evicted.

The archived differential starts from the same exact historical FIFO cut,
then compares the original occupancy cancellation to the new native command.
The archive's global cancel and the native operation have different scope
when a resident waits at several places: the native operation deliberately
preserves the other venue. This test does not claim whole-World decision
parity or close the historical expiry case.

### Reopen an archived admission queue after a journal save and completed compaction

Historical case 176 is verified against the pinned archive's actual
persistence writer and the single native historical navigation owner.
The original test exercises one queued resident in the journal and the
nonmonotone FIFO [3, 1] after completed compaction. The independent
differential recreates those frontiers, reviews the exact saved base and
its journal, then checks the two native publications against separate
materialized controls. Queue order and timestamps survive the handoff,
and the next native command produces identical bytes from either owner
instance. Neither the old archive nor the captured files are changed.

A completed compaction can leave a zero-byte journal. For that specific
frontier the operator still supplies the exact sibling and its reviewed
pins, with zero records and no pending intent. The bare command refuses
that path rather than silently ignoring its sidecar. A pending
compaction with a missing chain is not treated as this completed case.
This evidence covers the physical queue only, not a reconstruction of
the historical World's service, decision or economic state.

## Archive cases 179 and 180: renewed waits

The pinned archived runner produces the head's renewal before capture. The
native cut preserves the original and last-contact times and FIFO. On matching
100 ms steps at the stored 5× rate, the unrenewed waiter expires first, the
renewed head is still present exactly 3,600 simulated seconds after last
contact, and the next step removes it. The comparisons reopen after each step.
The original queue-level test also verifies renewal; the native capture test
does not generate the renewal during movement. Case 179 remains partial.

Case 180 includes an actual archived round trip with distinct first and last
contact. Reversed, future and non-finite times are refused by the archived
queue without changing it. The equivalent JSON intake and direct native
projection are both checked: neither may replace the existing checkpoint or
publish a new one, and reads still return the exact original FIFO. The JSON
case represents the non-finite JS value as null, while the direct native
projection passes NaN separately. This verifies case 180, not world parity or
a new V1 criterion.
