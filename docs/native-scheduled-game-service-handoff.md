# Optional scheduled game service handoff

The historical `legacy-full` adapter can capture `ClinicWorld::service_cut`
at a completed mobility tick and reattach it to its venue and the same ordered
roster and clock. The service cut preserves stock, the cumulative count, closure
and original waiting timestamps. The adapter can transfer ownership of the
unchanged mobility object with `into_mobility`; it does not reconstruct movement,
decision state or a full historical World from the service cut. The existing
native queue CLI and its file format are not changed.

Named Rust tests cover a single arrived game agent through two service passes,
with its decision deadline reached between passes: the destination and decision
stream stay the same after the in-process handoff. A second test restores a
non-empty wait, checks its age on subsequent service, and refuses wrong venues,
ticks and rosters and a future wait timestamp without installing partial state.
These are fixed historical game counters, not physiology or treatment
simulation. Case 271 remains partial: the archived complete on-disk World
restoration and byte-for-byte world continuation are not established.

## Native single-file continuation

With the optional historical adapter, `create_service_continuation` writes
one new file and refuses to replace an existing publication.
`recover_service_continuation` reopens it into an independently configured
receiver. The file groups the typed household/navigation state, game decision
columns, stock, closure, count and original waiting timestamps under one
bounded envelope. The receiver validates late queue rows before applying
either component; a format error leaves both unchanged. The configured
venue, native navigation layout and stable population must match.

Tests reopen on a fresh owner after discarding the producer, replay the next
service pass and compare the resulting native files byte for byte. A second
test keeps the original age of a nonempty wait and rejects a future wait in a
correctly checksummed envelope without changing the saved receiver. These
tests do not prove resistance to tampering, sudden power loss or a complete
historical World import. External decision inputs are still supplied by the
caller. Case 271 remains partial at the historical World boundary.
