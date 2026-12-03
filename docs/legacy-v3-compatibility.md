# Compatibility diagnostic for a legacy v3 save

Build the actual validator and run the Python frontend against an original
`World.serialize()` JSON file:

```sh
cargo build --locked -p simumonde-agents --features legacy-full --bin simumonde-legacy-economy-import
python3 scripts/import-legacy-economy.py legacy.json \
  --engine target/debug/simumonde-legacy-economy-import \
  --check-regional-town --known-layout v0.4.126-central --fresh-local-counters
```

The check opens only the input. It never writes a checkpoint, even to a
temporary path. It runs the seed's actual frontend projection, native typed
restore and joined checkpoint payload encoding. It checks compatibility with
that target, not destination permissions, successful publication, or future
operations. `--seed-regional-town NEW` is a separate, no-clobber action.

The single JSON diagnostic uses schema `simumonde-legacy-compat-v1`. Its status
is `compatible` (exit 0), `incompatible` (exit 2, first failing stage and
bounded reason), or `unavailable` (exit 2 for source access or engine failure).
Stages are `source`, `json`, `economic_projection`, `joined_projection`,
and `native_validation`. The capability labels describe the target, not fields
accepted from an incompatible input. Invalid command-line usage follows normal
CLI error reporting. The untrusted input is bounded to 16 MiB.

| Category | Joined Central scope |
|---|---|
| Input and layout | UTF-8 v3 JSON, no duplicate JSON object keys; fixed vanilla Central layout and speed 1, same stable receiving IDs and employment roster |
| Regional economy | Central account, original wage debtors, Farm/Clinic balances and essential funding, treasury, ledger sequence and tax/period frontier; alternate market or unsupported lifecycle refused |
| Navigation | Integral world clock, exact legacy resident geometry, route cursor/waypoints, road closures; invalid remaining road legs refused |
| Admission | Central positive capacity override and bounded FIFO; other places and closed Central refused |
| Retail service | Active, eligible Central FIFO with exact wait times, not other service channels or unavailable/ambiguous outlets |
| Omitted or reinitialized | Full historical ledger rows, unsupported World state outside the projection, market-local counters not derivable from global history; declared fresh counters required |

Economy projection output and standalone East/regional seed paths are separate
capabilities. This command neither validates those targets nor promises full
legacy World migration.
