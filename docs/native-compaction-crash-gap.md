# Historical compaction boundaries: reference, native projection and gap

Cases 202–204 are **partial**. The private v0.4.126 archive contains the
original SIGKILL tests. Run only these three named tests via a pinned local
archive, Node.js 24 and a Unix runner:

```sh
python3 scripts/verify-archived-crash-cases.py /path/to/SimuMonde-v0.4.126.zip
```

The original tests actually kill an isolated child at each selected cut,
recover the archive's in-memory state, then persist and reopen a second
advance. They have not been copied into this repository. A successful
historical run proves those reference assertions, not a Rust match.
CI checks the audit's receipt parser without shipping the private archive.

| Case | Historical cut | Separate migration evidence | Remaining gap |
|---|---|---|---|
| 202 | intent synced as the old base remains published | The [explicit old-base proof](legacy-v3-compatibility.md#explicit-pending-compaction-predecessor-proof) can seed a supported typed subset from a frozen verified predecessor and exact journal. | Rust does not automatically reopen and finish the legacy writer's transaction. |
| 203 | successor checkpoint synced before clearing the old journal | The [explicit successor proof](legacy-v3-compatibility.md#published-successor-with-a-retained-predecessor-copy) accepts the bounded typed subset only against the exact saved predecessor and full chain. | An arbitrary legacy data directory is not an authoritative native restart. |
| 204 | successor published and old journal cleared, intent still present | The [cleared-cut check](../scripts/legacy-cleared-clock.py) needs independent prior proof and can initialize only an empty neutral clock. | No full native World, old state or command receipts are restored. |

These observations do not verify native compaction equivalence or close
M01-04, M06-02 or M07-01. No test category is removed.
