# Neutral successor kit v5: one reviewed East capacity fork

This is a portable Linux operator kit, not a simulator release. It contains
the v4 successor commands and adds the `fork-neutral-world-capacity.py`
operator. It contains no archive, input World state, clinical model or market
data. Start with a separately delivered **reviewed v0.4.126 East cut without
a frozen suspension**. Obtain the cut, review and operator digests from the
trusted handoff, not from an unverified copy.

After validating the kit and installing it with the accompanying
`install-native-neutral-successor.py`, enter its root and verify the
installation manifest with `sha256sum -c SHA256SUMS`. For an East venue with
prior capacity 2, the following example previews and applies a closure:

```bash
nav="$PWD/bin/simumonde-historical-navigation"
adm="$PWD/bin/simumonde-admission-map"
python="$PWD/scripts/fork-neutral-world-capacity.py"
# Supply cut_sha, review_sha, nav_sha and adm_sha from the trusted handoff.
inputs=(east.cut --parent-sha256 "$cut_sha" --review-sha256 "$review_sha"
        --navigation-sha256 "$nav_sha" --admission-sha256 "$adm_sha"
        --previous-capacity 2 --capacity 0)
python3 -I -B "$python" "${inputs[@]}" > east-plan.json
plan_sha=$(sha256sum east-plan.json | cut -d' ' -f1)
approved=("${inputs[@]}" --expect-plan-sha256 "$plan_sha"
          --navigation-bin "$nav" --admission-bin "$adm")
python3 -I -B "$python" "${approved[@]}" --publish east-policy.cut
```

The plan does not run either operator; publication requires approval of its
exact bytes. One capacity change is applied in both native members in private
staging. The command publishes one immutable envelope only after checking both
receipts and unchanged clock frontiers. It will not overwrite a destination.
On uncertain publication, compare the reported expected digest to the final
file rather than retrying or deleting it.

To receive each native member without rerunning the capacity change, pass
the trusted successor digest printed by the accepted publication:

```bash
for role in navigation admission; do
  python3 -I -B "$python" "${approved[@]}" --successor east-policy.cut \
    --successor-sha256 "$successor_sha" --receive-component "$role" \
    --publish "east-${role}.checkpoint"
done
"$nav" status east-navigation.checkpoint
"$adm" bundle-catalogue-json east-admission.checkpoint
```

Both receipts are checked before either selected member is written. Each can
then be handled by its own Rust executable. The two clocks remain separate.
The historic label `market-east` is a neutral venue identifier, not a market
or medical simulation. This kit does not migrate a complete World, resume a
frozen suspension, or qualify another operating system.

## Continue the pair directly after the capacity change

To carry the edited policy into the ordinary paired successor format,
preview a specifically authorized first elapsed-time step:

```bash
resume=("${inputs[@]}" --advance-after-capacity --successor east-policy.cut
        --successor-sha256 "$successor_sha")
python3 -I -B "$python" "${resume[@]}" > east-next-plan.json
next_plan_sha=$(sha256sum east-next-plan.json | cut -d' ' -f1)
python3 -I -B "$python" "${resume[@]}" \
  --navigation-bin "$nav" --admission-bin "$adm" \
  --expect-plan-sha256 "$next_plan_sha" --publish east-policy-advanced.cut
```

This rechecks the exact parent and its two capacity-edit receipts before
staging a single ordinary interval (100 ms input for navigation, 1000 ms
for admission). Both new publications must report unchanged venue
capacities. The result can feed the installed
`scripts/continue-neutral-world-cut.py` for later ordinary paired steps.
Use the normal elapsed-time mode; the two owners still have independent
clocks. The preview does not accept a mismatched parent pin and the commit
does not overwrite either input. It will not resume a paused navigation owner.

### Explicit Base or East place

A new preview can select a place by passing both `--geometry base`
(or `east`) and `--venue clinic` (or another named, capacity-limited
place in that approved cut). The geometry must match the pinned parent;
a place from another geometry, the unmetered park, only one of the two selectors,
or a frozen effective-capacity snapshot is not promoted into a fork.
For example, the preserved archived Base test starts with market at 3
and clinic at 2; applying `--geometry base --venue clinic
--previous-capacity 2 --capacity 1` changes the clinic while preserving
the market. The original preview/publish/receive workflow and exact
approval digest still apply. The verified Base example can continue into
the normal paired successor from the published fork; it is not a full
historical World migration.

Explicit selectors produce the v2 plan and fork schemas even on East.
To access the original v1 East-market contract, omit **both** selectors.
Pass the original selectors when reopening or generating a continuation;
a v1 approval is not interchangeable with a v2 approval.
