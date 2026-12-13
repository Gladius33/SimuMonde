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
