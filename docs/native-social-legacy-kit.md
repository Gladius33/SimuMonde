# Optional standalone household review kit (Linux)

This kit contains the standalone social binary and five Python review tools.
It accepts a **bare, frozen v3 World JSON** in one of four bounded household
profiles. It is not a full World importer and ships neither an original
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
