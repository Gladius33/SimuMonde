# Verify and publish a reviewed workload as a new branch

For stopped writers in a trusted, quiescent local directory:

```sh
"$cli" fork live.chk reference.chk
"$cli" prepare-workload-candidate live.chk timing.plan candidate.chk
"$cli" verify-workload-candidate reference.chk timing.plan candidate.chk
"$cli" publish-reviewed-workload live.chk reference.chk timing.plan candidate.chk new-branch.chk
```

Keep the reference copy independently; prepare uses the exact checkpoint it
reads, not a reservation. The candidate is a regular V2 checkpoint in a
separate file. Preparation requires fresh receipt keys and publishes nothing
if any interval fails; it never advances the source. Verification executes the
same typed workload again from the reference and compares every candidate
byte, including receipt keys and saved responses. Equivalent comments and
whitespace in a plan are not bound, but changes to a typed action or receipt
are. Equal visible numeric state is not enough.

Publication additionally requires the stopped live source to match the
reference byte-for-byte, including zero-tick receipts. It creates only the
new branch; if that name already exists, nothing is replaced. The verified
new branch starts with its workload already recorded, so retrying the same
workload replays its receipts. The old source, reference, plan and candidate
stay unchanged. This sequence does not choose an authoritative branch,
authenticate its lineage, handle concurrent writers, use an external module
or guarantee power-loss recovery.
