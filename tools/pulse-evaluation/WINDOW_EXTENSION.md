# Recompute a longer fictional support window

The local study-router kit can check a pair of existing pinned Pulse window
receipts offline, or compute a longer observation series from its original
fictional initial state. This is not checkpoint restoration. The profile,
model coefficients, event timings, support/withdrawal and original sample
grid must stay byte-for-byte unchanged. Only additional samples after the old
frontier are accepted, within the original model horizon.

- `extend-p01-window-study.py check PRIOR EXTENDED --prior-sha256 … --extended-sha256 …`
  verifies the observations of all three independent arms without executing
  any provider.
- `extend-p01-window-study.py extend PRIOR --prior-sha256 … --request LONGER
  --output NEW_RECEIPT --rust … --rust-sha256 … --pulse … --pulse-sha256 …
  --data … --technical-manifest-sha256 …` runs the pinned inputs again.
  Linux operators may explicitly pass `--parallel-window`. It never uses a
  longer window to add or change a care setting or publish a partial receipt.

The receipt is written only if every prior observation still matches, the
extra tail is complete and the new destination does not exist. Hashes bind
observations and explicitly selected executables; they do not prove medical
validity, patient suitability or native state equivalence.
