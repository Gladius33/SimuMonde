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
