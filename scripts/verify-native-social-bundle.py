#!/usr/bin/env python3
"""Verify the reduced social archive using processes started only after extraction."""
import argparse
import csv
from filecmp import cmp
import hashlib
import json
import os
from pathlib import Path
import re
import runpy
import struct
import sys
import subprocess
import tarfile
import tempfile

HERE = Path(__file__).resolve().parent
ARCHIVED_TESTS = frozenset((
    'test_archived_closed_road_home_detour_reopens_with_exact_rest_energy',
    'test_archived_base_closure_and_live_admission_reopen_on_one_clock',
    'test_archived_home_admission_renews_and_reopens_with_exact_rest',
    'test_base_routed_home_and_nearby_fifo_keep_one_archived_cut',
    'test_archived_paused_base_queue_resumes_at_saved_fractional_rate',
    'test_archived_nightfall_returns_to_own_home_across_reopened_native_checkpoints',
    'test_archived_routed_night_return_keeps_waypoints_and_rest_state',
    'test_both_households_resume_their_own_archived_journeys_from_one_checkpoint',
    'test_case_222_v3_native_household_column_matches_archived_preserve_default_and_refuse',
    'test_case_224_actual_elapsed_contact_and_departure_agree_after_native_reopen',
    'test_exact_v3_household_contact_and_separation_reopen_and_continue',
    'test_native_rest_energy_matches_saved_float_bits_and_the_strict_90_boundary',
    'test_persisted_playback_replays_three_archived_rates_after_new_processes',
    'test_pinned_paused_archived_visit_remains_frozen_until_an_explicit_native_resume',
    'test_pinned_social_triage_matches_native_review_and_writes_nothing',
    'test_routed_household_cuts_keep_positions_and_decisions_after_waypoint_restart',
    'test_v3_direct_household_trip_keeps_exact_direction_across_restarts',
    'test_v3_direct_trip_refuses_an_unbound_goal_a_block_or_a_waypoint',
    'test_v3_social_native_reader_refuses_malformed_projection_before_output',
    'test_v3_social_review_refuses_unselected_activity_shapes_and_changed_pins',
    'test_verify_existing_household_after_publication_acknowledgement_was_lost',
))


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def validate_archived_suite(suite):
    rows = re.findall(
        r"^(test_[a-z0-9_]+) \(test_migrate_pinned_legacy_social\.ExactSocialCut\.(test_[a-z0-9_]+)\) \.\.\. ok$",
        suite.stderr, re.M,
    )
    tally = re.findall(r"^Ran (\d+) tests in [0-9.]+s$", suite.stderr, re.M)
    require(suite.returncode == 0 and not suite.stdout and suite.stderr.endswith("\nOK\n")
            and all(a == b for a, b in rows)
            and len(rows) == len(ARCHIVED_TESTS) and {a for a, _ in rows} == ARCHIVED_TESTS
            and tally == [str(len(ARCHIVED_TESTS))],
            "extracted household tools did not pass the exact pinned archive suite")


def digest(path):
    with path.open("rb") as source:
        return hashlib.file_digest(source, "sha256").hexdigest()


def verify(args, root):
    tools = runpy.run_path(str(HERE / "package-native-social.py"))
    package = tools["package"]
    binary_name, sample = tools["NAME"], tools["REFERENCE"]
    legacy_review = args.reference_zip is not None
    archive = package(args.bin_dir, root / "one", args.target, legacy_review=legacy_review)
    duplicate = package(args.bin_dir, root / "two", args.target, legacy_review=legacy_review)
    sidecar = archive.with_suffix(".tar.sha256")
    sha = digest(archive)
    expected_checksum = f"{sha}  {archive.name}\n".encode("ascii")
    require(sidecar.read_bytes() == expected_checksum == duplicate.with_suffix(".tar.sha256").read_bytes()
            and cmp(archive, duplicate, shallow=False), "bundle or checksum was not reproducible")
    try:
        package(args.bin_dir, archive.parent, args.target, legacy_review=legacy_review)
    except FileExistsError:
        pass
    else:
        raise ValueError("packager replaced an existing archive")
    require(digest(archive) == sha and sidecar.read_bytes() == expected_checksum,
            "refused archive replacement did not preserve bytes")

    native_pin = digest(args.bin_dir / binary_name)
    recipient = [sys.executable, "-B", HERE / "install-native-social.py"]
    pins = ["--archive-sha256", sha, "--native-sha256", native_pin, "--target", args.target]
    profile = ["--legacy-review"] if legacy_review else []

    def recipient_run(archive_path, arguments, succeeds=True):
        result = subprocess.run([*recipient, archive_path, *arguments],
                                capture_output=True, timeout=15)
        if not succeeds:
            require((result.returncode, result.stdout) == (2, b""),
                    "invalid household kit recipient invocation did not fail cleanly")
            return None
        require(result.returncode == 0 and not result.stderr,
                "household kit recipient invocation failed")
        receipt = json.loads(result.stdout)
        require(receipt["executed"] is False and receipt["full_world_import"] is False,
                "recipient verification claimed execution or a World import")
        return receipt

    extracted = root / "extracted"
    before = recipient_run(archive, [*pins, *profile])
    expected_members = 4 + (1 + len(tools["REVIEW_SCRIPTS"]) if legacy_review else 0)
    require(before["member_count"] == expected_members, "household kit member count differs")
    require(before["installed"] is False and not extracted.exists(), "inspection installed files")
    wrong_native = pins.copy()
    wrong_native[3] = "0" * 64
    recipient_run(archive, [*wrong_native, *profile, "--install", extracted], False)
    recipient_run(archive, [*pins, *([] if profile else ["--legacy-review"]),
                            "--install", extracted], False)
    changed = root / "noncanonical.tar"
    changed.write_bytes(archive.read_bytes() + b"\0")
    repinned = pins.copy()
    repinned[1] = digest(changed)
    recipient_run(changed, [*repinned, *profile, "--install", extracted], False)
    require(not extracted.exists(), "refused archive left an installation")
    installed = recipient_run(archive, [*pins, *profile, "--install", extracted])
    require(installed["installed"] is True, "installation was not acknowledged")
    recipient_run(archive, [*pins, *profile, "--install", extracted], False)
    verified = recipient_run(archive, [*pins, *profile, "--verify-install", extracted])
    require(verified["installed"] is False and verified["existing_install_verified"] is True,
            "installed household kit did not verify")
    unexpected = extracted / "unexpected.txt"
    unexpected.write_bytes(b"fixture")
    recipient_run(archive, [*pins, *profile, "--verify-install", extracted], False)
    require(unexpected.read_bytes() == b"fixture", "verify-install modified the existing tree")
    unexpected.unlink()
    recipient_run(archive, [*pins, *profile, "--verify-install", extracted])
    cli = extracted / "bin" / binary_name
    require("reduced" in subprocess.check_output([cli, "--help"], cwd=extracted,
            text=True, timeout=8), "binary is not the reduced feature build")
    with (extracted / "samples" / sample).open(encoding="ascii", newline="") as stream:
        observations = {
            (row["scenario"], int(row["tick"])): row for row in csv.DictReader(stream, delimiter="\t")
        }

    def run(*values):
        return subprocess.check_output([cli, *values], cwd=extracted, text=True, timeout=8)

    def reject(*values):
        result = subprocess.run([cli, *values], cwd=extracted, capture_output=True, timeout=8)
        require(result.returncode != 0 and not result.stdout,
                "invalid native social command did not fail cleanly")

    def verify_rows(status, scenario, tick):
        reference = observations[(scenario, tick)]
        rows = list(csv.DictReader(status.splitlines(), delimiter="\t"))
        require(len(rows) == 2, "wrong number of social residents")
        for slot, row in enumerate(rows):
            require(all(row[key] == reference[key] for key in ("tick", "time", "bond", "seed"))
                    and row["id"] == str(slot + 1),
                    "wrong social time, identity, RNG or household bond")
            for key in ("x", "goal_x"):
                require(struct.pack("<f", float(row[key])) ==
                        struct.pack("<f", float(reference[f"{key}{slot}"])),
                        "position or goal differs from the public observation")
            require(all(row[key] == reference[f"{key}{slot}"]
                        for key in ("activity", "social", "social_bits", "deadline")),
                    "actual social decision or exact progress differs")
        return {"bond": int(rows[1]["bond"]), "partner_goal_x": float(rows[1]["goal_x"])}

    report = {}
    for scenario in ("meeting", "absent"):
        split = root / (scenario + " split")
        direct = root / (scenario + " uninterrupted")
        archive_status = run("init", split, scenario)
        require(archive_status == run("init", direct, scenario), "independent initialization differs")
        verify_rows(archive_status, scenario, 0)
        for tick in range(1, 7):
            archive_status = run("advance", split, "1")
            observation = verify_rows(archive_status, scenario, tick)
            if tick == 1:
                report[scenario] = observation
            saved = split.read_bytes()
            require(run("status", split) == archive_status
                    and split.read_bytes() == saved, "status did not reopen read-only")
        require(run("advance", direct, "6") == archive_status and cmp(split, direct, shallow=False),
                "partitioned and single-process runs have different bytes")
        reject("init", split, scenario)
        reject("advance", split, "241")
        require(split.read_bytes() == saved, "invalid invocation modified social checkpoint")
        wrong = root / (scenario + " wrong")
        wrong.write_bytes(b"not a social checkpoint")
        corrupted = root / (scenario + " corrupt")
        damage = bytearray(saved)
        damage[-1] ^= 1
        corrupted.write_bytes(damage)
        for bad in wrong, corrupted:
            before = bad.read_bytes()
            reject("status", bad)
            reject("advance", bad, "1")
            reject("init", bad, scenario)
            require(bad.read_bytes() == before, "invalid format was overwritten")
    require(report["meeting"] == {"bond": 75, "partner_goal_x": 100.0}
            and report["absent"]["bond"] == 74 and report["absent"]["partner_goal_x"] > 950,
            "early social meeting/absent decision did not differ")
    original = root / "singleton committed"
    clone = root / "singleton backup"
    stage = root / ".simumonde-stage-17-1"
    absent = root / "singleton missing"
    run("init", original, "singleton")
    saved = original.read_bytes()
    require(run("backup", original, clone).splitlines() ==
            ["scope\toutcome", "standalone-household-visit\tbacked-up"]
            and clone.read_bytes() == saved, "validated backup differs from published bytes")
    reject("backup", original, clone)
    run("advance", clone, "1")
    clone.rename(stage)
    future = stage.read_bytes()
    require(future != saved and json.loads(run("recovery-verify", absent, stage)) == {
        "scope": "standalone-household-recovery", "committed": "missing",
        "staging": "valid-household", "authority": "committed-path-only",
    } and not absent.exists() and stage.read_bytes() == future and original.read_bytes() == saved,
            "typed recovery promoted a stage or touched a source")
    speed_trial = root / "singleton clock trial"
    run("backup", original, speed_trial)

    def visit_clock(result):
        rows = list(csv.DictReader(result.splitlines(), delimiter="\t"))
        require(len(rows) == 3, "rate trial lost an independent resident")
        return float(rows[0]["time"])

    initial_time = visit_clock(run("status", speed_trial))
    explicit_time = visit_clock(run("advance-at-rate", speed_trial, "1", "1"))
    default_time = visit_clock(run("advance", speed_trial, "1"))
    require(explicit_time - initial_time == 6 and default_time - explicit_time == 48
            and original.read_bytes() == saved,
            "extracted explicit rate does not match the neutral clock or leaks into the default")
    reject("advance", stage, "1")
    require(stage.read_bytes() == future, "standalone CLI used a stage as a published save")
    upgraded = root / "single checked upgrade"
    unchecked = root / "single old native envelope"
    require(saved[:8] == b"SMCMIT02", "starter is not a checked native envelope")
    old_wire = b"SMCMIT01" + saved[8:-4]
    unchecked.write_bytes(old_wire)
    run("upgrade-native-v1", unchecked, upgraded)
    require(upgraded.read_bytes() == saved and unchecked.read_bytes() == old_wire,
            "typed upgrade did not recreate current checkpoint exactly")
    split = root / "single split experimental future"
    reject("fork-advance", original, split, "1", "9", "2")
    require(not split.exists(), "rejected fork left an output")
    require(run("fork-advance", original, split, "2", "1", "3,1") ==
            run("advance-at-rate", upgraded, "2", "1", "1,3")
            and split.read_bytes() == upgraded.read_bytes() and original.read_bytes() == saved,
            "fork continuation differs from the direct resumed copy or changed the source")
    receipt = {"archive": archive.name, "sha256": sha, "observations": len(observations),
               "verified_recipient_installation": True,
               "tick_one": report, "exact_household_backup": True, "stage_not_promoted": True,
               "explicit_rate_one_then_default_seconds": [6, 48], "native_v1_upgrade_exact": True,
               "fork_publishes_only_success": True}
    if legacy_review:
        suite = subprocess.run(
            [sys.executable, "-B", "-m", "unittest", "discover", "-s", HERE / "tests",
             "-p", "test_migrate_pinned_legacy_social.py", "-v"],
            cwd=extracted,
            env={**os.environ, "SIMUMONDE_REFERENCE_ZIP": str(args.reference_zip.resolve()),
                 "SIMUMONDE_SOCIAL_BIN": str(cli),
                 "SIMUMONDE_SOCIAL_TOOLS_DIR": str(extracted / "review")},
            capture_output=True, text=True, timeout=180,
        )
        validate_archived_suite(suite)
        receipt.update(pinned_archive_tests=len(ARCHIVED_TESTS), extracted_legacy_review=True,
                       review_members_verified=expected_members - 1, full_world_import=False,
                       verified_closed_road_home=True, verified_base_home_admission=True,
                       verified_base_paused_saved_rate=True, verified_exact_existing_base_fork=True,
                       verified_drained_base_capacity=True,
                       verified_simultaneous_base_routes_and_admission=True,
                       verified_simultaneous_base_closure_and_admission=True)
    return receipt


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin-dir", required=True, type=Path)
    parser.add_argument("--target", required=True)
    parser.add_argument("--reference-zip", type=Path,
                        help="also verify the optional kit from extracted files and the pinned archive")
    args = parser.parse_args()
    try:
        with tempfile.TemporaryDirectory(prefix="simumonde-social-bundle-") as directory:
            result = verify(args, Path(directory))
    except (OSError, ValueError, KeyError, tarfile.TarError, subprocess.SubprocessError) as error:
        parser.exit(1, f"social bundle verification failed: {error}\n")
    print(json.dumps(result, sort_keys=True))


if __name__ == "__main__":
    main()
