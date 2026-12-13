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
