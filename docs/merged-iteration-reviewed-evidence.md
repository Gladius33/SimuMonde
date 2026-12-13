# Reviewed merge facts in the numbered iteration audit

By default, the audit classifies only explicit scope/range labels in GitHub
merge subjects and leaves other merges unclassified. If a separate reviewer
has checked the actual PR and exact integrated commit, provide its known
scope and whether it delivered functionality or only verification:

```sh
python3 -B scripts/audit-merged-iterations.py --repo . \
  --base "$baseline" --base-iteration "$baseline_iteration" --head "$head" --with-plan \
  --reviewed-lot "$integration:$pr:$first:$last:socle:verification"
```

A fact attaches to an exact merge, not a local branch, file name, test count
or PR title. The audit checks its first-parent lineage, verified contiguous
three-iteration range, PR number from the GitHub merge subject and whether
the stated module conflicts with an existing valid declaration. Duplicate
or unused pins and mismatches fail without partial output.

A reviewed kind is supplied by the caller, not established from code by this
tool. Unreviewed lots have no reviewed kind; do not subtract a known
verification count and assume the rest are functional. Metadata-only
integrations are never counted as numbered lots. Indexed qualification and
clinical readiness are independent of every number produced here.
