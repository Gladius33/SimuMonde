# Historical occupancy boundary witnesses (162–167)

Status: scoped differential verification for the neutral Rust navigation library,
not a new product feature, full World migration or a completed V1 criterion.
No economic rules or application/renderer dependency is involved.

The archived fixture source is the unchanged `SimuMonde-v0.4.126.zip`,
SHA-256 `0374af4cd519e4f7ca418e4195db2d2531a28514716848392260219ad1cf23ab`.
Verify this pin before extracting the archive in an external temporary directory.
With `REF` pointing to the extracted original project root:

```sh
node --test --test-name-pattern='incremental occupancy|saturation index|empty occupancy|swept crossing|swept admission|capacity depends' "$REF/tests/occupancy.test.mjs"
node scripts/generate-occupancy-boundary-witness.mjs "$REF" |
  cmp - fixtures/occupancy-boundaries-v0.4.126.tsv
cargo test --locked --offline -p simumonde-agents --no-default-features \
  --features navigation --test reference_occupancy_boundaries
```

The six original tests and six independent Rust tests must run without skips.
The fixture is small deterministic text, not the reference archive or copied
World state. Rust tests check every intermediate move in 162, overlapping
saturation and rebuild in 163, empty/exterior cases in 164, seven segment
classes (including boundary touches and inside-to-outside egress) in 165,
immediate reopening of both overlapped gates in 166 and historical default
densities and explicit override in 167. The 165 queries also leave the native
checkpoint and derived count unchanged. The source archive is not bundled.

### Archived rectangle count (case 161)

The standalone navigation test `archived_161_exact_rectangle_count_and_order_after_move`
checks all six queries from the pinned v0.4.126 occupancy case. Independently
running the archived test and recording the candidate order gave counts
10, 5, 5, 12, 3 and 6. The last query follows a move from a clamped position
into an occupied interior cell. Both native candidate interfaces must match
the order, not merely the counts.

Consumers with fixed storage can call `SpatialGrid::rectangle_candidates_slice`.
`NeedCapacity` reports the exact required size without writing any output;
`Written` replaces only the returned prefix. It makes two bounded passes
over the same immutable query so it does not allocate or expose an incomplete
result. The existing allocation-free count retains its interior-cell shortcut.
As with other spatial queries, the caller owns coordinate/index synchronization.
This is isolated occupancy evidence, not World migration or V1 qualification.

Three additional archived cases use the same Rust integration suite:
257 checks an outside point which shares an indexed cell with an inside point,
then moves it into the rectangle; 287 pins the lower and upper clamped
keys; 291 pins all four density observations around two cross-cell moves.
These comparisons qualify those isolated historical cases only.

The separate archived spatial cases 283, 284 and 290 are verified against
their original assertions: no tunnelling with an allowed departure, removal
and reinsertion of the same blocker, and refusal precisely at the 513th
neighbour check with a budget stop rather than a geometric collision.
These tests operate on the native index without an historical World.
