# Next candidate — bounded route cache

Independent M03 candidate prepared while coordinated mobility is being qualified. Preserve strict relaxation and ascending-node tie breaking; cache predecessor-tree paths lazily per source with OnceLock and invalidate on actual closure changes. Candidate search borrows cached paths rather than allocating a vector for each pair. The cache is bounded by the existing 14-node graph; no third-party dependency or license. Two new Rust regression tests, CI pending. No measured performance or new historical parity claim. Final iteration number and shared coverage records must be reconciled with main before merge.

## Candidate 145 — bounded deterministic road cache

Reconciled with iteration 144. Cache all destination paths for a source on first use; invalidate only when the closure state changes. Reuse borrowed cached paths in route search. Two regression tests, no new dependency, no benchmark or historical parity claim. Official iteration remains 144 until verified merge. Historical inventory unchanged.
