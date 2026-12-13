# Optional standalone household review kit (Linux)

This kit contains the standalone social binary and five Python review tools.
It accepts a **bare, frozen v3 World JSON** in an explicitly selected bounded household
profile. It is not a full World importer and ships neither an original
archive nor any user save. Do not copy browser stores or promote a backend
checkpoint with a journal, compaction intent, or command receipts.

Check the kit's outer SHA-256 using a digest obtained independently, extract
into a new directory, then run `sha256sum -c SHA256SUMS` inside it. Python
3 and a local Linux filesystem that supports hard links are required for
review and publication. There is no Git, Node.js or Rust dependency for
these commands on the receiving computer.

Use separately reviewed digests for the source and binary:

```sh
python3 -B review/inspect-neutral-legacy-source.py /path/to/world.json \
  --social-source-sha256 "$SOURCE_SHA"

python3 -B review/migrate-pinned-legacy-social.py /path/to/world.json \
  --source-sha256 "$SOURCE_SHA" \
  --native-bin bin/simumonde-social --native-sha256 "$NATIVE_SHA" \
  > social-review.json
sha256sum social-review.json
```

If the inspector reports `requires_direct_trip_opt_in: true`, add
`--allow-direct-social-trip` when reviewing and publishing. For
`requires_direct_home_return_opt_in: true`, use the separate
`--allow-direct-home-return` option instead. If
`requires_direct_home_rest_energy_opt_in` is true, the more complete
`--allow-direct-home-rest-energy` option also retains the abstract energy
meter and the historical rule that settled rest above 90 defers the
next decision. It does not import clinical physiology or the rest of the
needs system. The older home-only profile remains selectable and does
not reproduce energy-related deadline changes. The review
runs the pinned Linux binary and reopens its staged checkpoint but does not
publish it. Compare the source and projection digests and read the scope.
Repeat the review command with `--publish NEW_FILE --expect-review-sha256
REVIEW_SHA` to publish exactly the reviewed candidate. Supply a new path in
a private local directory. Use `bin/simumonde-social status NEW_FILE` or
`fork-advance NEW_FILE UNUSED_FUTURE 1 8 1` to inspect or continue the result.
Neither tool attests that the historical source is original or current.

If publication exits 3, a final filename may exist without confirmed
directory synchronization. Do not remove it or replay the conversion
automatically. Use the same reviewed plan and its pin to check the file:

```sh
python3 -B review/verify-pinned-social-review.py NEW_FILE \
  --review social-review.json --review-sha256 "$REVIEW_SHA" \
  --native-bin bin/simumonde-social --native-sha256 "$NATIVE_SHA"
```

This checks the file and reopens its exact bytes with the pinned native
binary. It will work without the original source present, does not advance
the simulation, and does not change the review or checkpoint. A verified
readback confirms the visible bytes, not durability across a power loss.
Stationary residents and opt-in direct travel to the saved partner home
are supported only within the reviewed off-duty profile. The original
game's scheduler, services, economy, rendered client and historical
journal are outside the kit.


### Reviewed Base home admission

The `requires_base_home_admission_opt_in` flag selects
`--allow-base-home-admission`. The open-road, closed-road detour and Base
home admission shapes are separate profiles; never reuse an approval from
another one. For Base, the source must have the known Base geometry, a
positive overridden `homes` capacity and either its nonempty FIFO or
the canonical empty vector after the wait drains. In the archived drained
case, once both residents are settled, independent migration produces the
same checkpoint bytes as advancing the earlier native cut, including the
capacity override. The one-tick arrival state with a moving flag at its
already reached goal is still refused. Arbitrary rectangles and service
queues are excluded. No economic or clinical rule is involved.

After publishing with the matching reviewed plan, useful commands are:

~~~sh
bin/simumonde-social base-status NEW_FILE
bin/simumonde-social base-home-waits NEW_FILE
bin/simumonde-social base-fork-advance NEW_FILE UNUSED_FUTURE 1 8
~~~

`base-rest-energy` reads the bounded abstract rest meter. The fork always
creates a fresh output and preserves the source. It does not import any
other profile implicitly. For a routed return with a known closure, the
separate `--allow-closed-road-home-rest-energy` flag retains the chosen
detour without recalculating it on import; the ordinary `status` and
`closed-roads` commands read that household file.

For a published Base household checkpoint, `base-backup SOURCE NEW_FILE`
checks the exact envelope and canonical geometry, then copies the same
bytes to a new name. The source and a verified copy produce identical
continuations. The ordinary `backup` command still refuses Base files.
`base-recovery-verify PUBLISHED_FILE EXPLICIT_STAGE` reads one explicit
same-directory stage and distinguishes missing, incompatible, invalid and
valid files. A valid stage is not publication authority, even when the
published path is missing. Neither command promotes or removes a stage;
neither proves durability after power loss. Keep the directory private and
quiescent while examining it or copying a checkpoint.

### Resuming a paused Base household

An archived pause or non-default rate still requires its own explicit
approval (`--preserve-saved-pause`, `--preserve-saved-playback-rate`),
alongside `--allow-base-home-admission`. The review and the independent
readback check use the Base-specific readers. `base-fork-advance` refuses
to advance a paused source, even with an explicit rate.

~~~sh
bin/simumonde-social base-pause-state PUBLISHED
bin/simumonde-social base-playback PUBLISHED
bin/simumonde-social base-fork-resume PUBLISHED UNUSED_RESUMED
bin/simumonde-social base-fork-advance UNUSED_RESUMED UNUSED_NEXT 1 saved
~~~

Resume publishes an unpaused copy without consuming a step, modifying the
published input or promoting a staged file. The pinned archived check
covers a real Base home wait reopened at 2.75×, with subsequent renewal
and admission, in the same native household file. It does not cover
other layouts, arbitrary rates in every historical subsystem, or full
World continuation.

If a Base fork acknowledgement was lost, verify only the known published
destination, with the same input, ticks, rate and optional resident
selection as the original request:

~~~sh
bin/simumonde-social base-verify-fork-advance ORIGINAL PUBLISHED 1 saved
~~~

This computes the expected continuation in memory and compares the entire
published envelope. It refuses a staging name, a missing path and a valid
but different fork. It produces no new file, performs no persistent
replay and cannot prove provenance or persistence after loss of power.
Use it only with the known committed source and destination on a
quiescent local filesystem.
