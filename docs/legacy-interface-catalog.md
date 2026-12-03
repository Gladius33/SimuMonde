# Historical interface catalog (M01-03)

This is the decision catalog for the bounded authority surface of the private
v0.4.126 release. It complements the 320-test and 24-browser-case inventories.
It is not a test of native acceptance or a claim that the M01-03 gate is closed.

```sh
python3 scripts/verify-legacy-interface-catalog.py /path/to/SimuMonde-v0.4.126.zip
SIMUMONDE_REFERENCE_ZIP=/path/to/SimuMonde-v0.4.126.zip \
  python3 -m unittest discover -s scripts/tests -p test_verify_legacy_interface_catalog.py
```

Use Node.js 24 and Python 3, with local loopback. The verifier hashes bounded
archive bytes **before** invoking Node or extracting flat `src/` and `outils/`
modules. It runs only the pinned archive in an isolated temporary directory on
an ephemeral loopback port, ticks disabled, four synthetic agents and one
locally generated test save. It prints only counts on success and exact
missing/extra inventory identifiers on drift. It never needs a real user save
or copies historical source, save values, tokens or HTTP bodies into the repo.
Do not place the reference ZIP in Git.

## Observations

- Inventory literal `url.pathname` HTTP API branches from the pinned archive
  and probe them on the live backend; 15 representative GET responses and
  both POST paths' missing-token rejection. An authenticated synthetic pause
  and save exercise the local checkpoint and first JSON-lines journal delta.
  This is not a sweep of query validation, HTTP status codes or every payload.
- Discover the 22 accepted command names and the 9-command receipt subset
  from live `GET /api/v1/schema`. Apart from the synthetic pause and save,
  command effects and replay are **not** exercised here.
- Enumerate the live v3 World envelope (61 fields, including optional East
  account), its 25 array names and the backend-only receipt field; separately
  inventory the first journal entry and its delta envelope. No nested shape
  coverage beyond these named levels is implied.
- Every observed row in [the TSV](legacy-interface-catalog.tsv) has an explicit
  migration disposition. `projected` means a bounded Rust pipeline reads that
  field along at least one supported path, not that every value or behavior is
  implemented; `different` means a narrowed/replaced contract; `unsupported`
  means no compatibility is promised by this adapter.

## File and protocol decisions

| Historical surface | Migration disposition |
|---|---|
| Standalone `World.serialize()` JSON v3 | Explicit bounded projections only. Use the [compatibility check](legacy-v3-compatibility.md) against the receiving layout. Treat other state as unmigrated. Neither re-export nor historical file equivalence is promised. |
| Backend base checkpoint JSON v3 | Same World field inventory plus `commandReceipts`. Backend receipt history is not migrated. Resolving a snapshot and reconciling outstanding commands is separate from checking a JSON projection. |
| v1 / v2 World JSON read branches | Present in archived deserializer; no Rust native import or compatibility promise. Not exercised by this probe. |
| `.journal` JSON-lines delta chain | Not a standalone native import. An old base alone may omit still-authoritative deltas. Explicit [bounded pair replay](legacy-v3-compatibility.md#historical-base-plus-journal) can verify an uncompacted frozen v3 base and journal before the typed Central projection; do not treat records alone as a save. |
| `.compact` compaction intent and save lock / temporary sidecars | Old recovery and coordination artifacts, not saves. Do not feed them to a native importer; no crash-recovery or compaction compatibility promise. Their behavior is not exercised by this probe. |
| HTTP v1 and its browser/module consumers | The native HTTP, rendering, command and receipt contracts are separate. Do not connect a historical client or serve a historical mod by assuming endpoints, payloads, and semantics match. Browser flow evidence lives in the [browser case map](historical-browser-case-map.md). |

The remaining checks include response and request schema mapping per endpoint,
nested JSON-state representations and unexercised historical modes/recovery
cases. No permission to drop a historical requirement is inferred from a TSV
status; an explicitly approved scope change belongs in the V1 acceptance
record, not in this verifier.
