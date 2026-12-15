#!/usr/bin/env python3
"""Exclusive Linux publication through a known, exact native consumer."""
from contextlib import contextmanager
import hashlib
import json
import os
from pathlib import Path
import runpy
import stat
import struct
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
MAX_NATIVE_BYTES = 64 * 1024 * 1024
MAX_NAVIGATION_POPULATION = 2048
_PROFILES = {
    "legacy-gameplay-service-queue": "migrate-wait",
    "neutral-admission-venue": "seed",
    "neutral-admission-map": "seed",
    "legacy-base-navigation-cut": "seed",
    "legacy-east-navigation-cut": "seed",
}


class PublicationUncertain(OSError):
    """The final name may exist; do not retry or remove it automatically."""


def publish_exact_neutral_file(path, body, *, staging_prefix):
    path = path.absolute()
    if os.path.lexists(path):
        raise ValueError("neutral destination already exists")
    linked = False
    parent_fd = None
    try:
        # Keep the existing no-clobber behavior on other hosts. The Linux
        # producer additionally requires successful directory sync.
        if sys.platform == "linux":
            parent_fd = os.open(path.parent, os.O_RDONLY | os.O_DIRECTORY)
            os.fsync(parent_fd)
        with tempfile.TemporaryDirectory(prefix=staging_prefix, dir=path.parent) as tmp:
            staged = Path(tmp) / "complete"
            with staged.open("xb") as file:
                if hasattr(os, "fchmod"):
                    os.fchmod(file.fileno(), 0o600)
                else:
                    staged.chmod(0o600)
                file.write(body)
                file.flush()
                os.fsync(file.fileno())
            if parent_fd is None:
                os.link(staged, path)
            else:
                os.link(staged, path.name, dst_dir_fd=parent_fd)
            linked = True
        if parent_fd is not None:
            os.fsync(parent_fd)
    except OSError as error:
        if linked:
            raise PublicationUncertain("neutral publication linked but not confirmed") from error
        raise
    finally:
        if parent_fd is not None:
            os.close(parent_fd)


@contextmanager
def verified_linux_runner(native_bin, native_sha):
    if not sys.platform.startswith("linux"):
        raise ValueError("the verified native receiver expects Linux")
    importer = runpy.run_path(str(HERE / "legacy-source-reader.py"))
    if not importer["digest"](native_sha):
        raise ValueError("invalid native SHA-256 pin")
    raw, identity = importer["regular_input"](
        native_bin, "trusted native executable", limit=MAX_NATIVE_BYTES,
    )
    if (importer["file_identity"](native_bin.lstat()) != identity or not raw.startswith(b"\x7fELF")
            or hashlib.sha256(raw).hexdigest() != native_sha):
        raise ValueError("native executable did not match trusted pin")
    with tempfile.TemporaryDirectory(prefix="simumonde-verified-runner-") as directory:
        runner = Path(directory) / "verified-native-runner"
        with runner.open("xb") as file:
            file.write(raw)
        runner.chmod(0o700)

        def run(*options, input_bytes=None, cwd=directory):
            return subprocess.run([runner, *options], cwd=cwd, env={"PATH": ""},
                                  input=input_bytes, capture_output=True, check=False, timeout=30)

        yield run


def navigation_preflight_result(run, projection, profile, native_sha, *, source_evidence=None):
    geometry = {"legacy-base-navigation-cut": "base", "legacy-east-navigation-cut": "east"}.get(profile)
    if geometry is None:
        raise ValueError("typed navigation preflight requires an explicit historical navigation profile")
    checked = run("preflight", input_bytes=projection)
    if checked.returncode != 0 or checked.stderr or len(checked.stdout) > 2048:
        raise ValueError("typed navigation preflight refused")
    body = json.loads(checked.stdout.decode("ascii"))
    fields = {"scope", "geometry", "population", "ticks", "closed_roads", "waiting_requests", "published"}
    if (type(body) is not dict or set(body) != fields
            or body["scope"] != "historical-navigation-native-preflight-v1"
            or body["geometry"] != geometry or body["published"] is not False):
        raise ValueError("native verifier returned an unexpected navigation preflight")
    for field, minimum, maximum in (
        ("population", 1, MAX_NAVIGATION_POPULATION), ("ticks", 0, (1 << 53) - 1),
        ("closed_roads", 0, 15), ("waiting_requests", 0, MAX_NAVIGATION_POPULATION * 6),
    ):
        if type(body[field]) is not int or not minimum <= body[field] <= maximum:
            raise ValueError("unexpected navigation preflight counters")
    if body["waiting_requests"] > body["population"] * 6:
        raise ValueError("waiting requests exceed the roster bound")
    body.update(projection_sha256=hashlib.sha256(projection).hexdigest(),
                native_sha256=native_sha)
    if source_evidence is not None:
        if not source_evidence:
            raise ValueError("reviewed source evidence must not be empty")
        body.update(plan_schema="simumonde-source-bound-navigation-plan-v1", source=source_evidence)
    return (json.dumps(body, sort_keys=True, separators=(",", ":"), ensure_ascii=True) + "\n").encode("ascii")


def preflight_navigation(projection, native_bin, native_sha, *, profile, source_evidence=None):
    with verified_linux_runner(native_bin, native_sha) as run:
        return navigation_preflight_result(run, projection, profile, native_sha, source_evidence=source_evidence)


def reviewed_navigation_travel(run, projection, profile, native_sha, *, plan_sha,
                               source_evidence, resident, elapsed):
    importer = runpy.run_path(str(HERE / "legacy-source-reader.py"))
    if not importer["digest"](plan_sha) or not source_evidence:
        raise ValueError("reviewed travel requires an exact source plan")
    if (type(resident) is not int or not 1 <= resident <= MAX_NAVIGATION_POPULATION
            or not 1 <= len(elapsed) <= 64
            or any(type(ms) is not int or not 0 <= ms <= 1000 for ms in elapsed)
            or sum(elapsed) > 16000):
        raise ValueError("unsupported travel inputs")
    planned = navigation_preflight_result(run, projection, profile, native_sha,
                                         source_evidence=source_evidence)
    if hashlib.sha256(planned).hexdigest() != plan_sha:
        raise ValueError("typed navigation plan does not match the reviewed bytes")
    args = (str(resident), ",".join(map(str, elapsed)))
    result = run("preview-projected-travel", *args, input_bytes=projection)
    if result.returncode or result.stderr or not 0 < len(result.stdout) <= 32768:
        raise ValueError("typed projected travel refused")
    return result.stdout, args


def preview_reviewed_navigation(projection, native_bin, native_sha, *, profile, plan_sha,
                                source_evidence, resident, elapsed):
    with verified_linux_runner(native_bin, native_sha) as run:
        result, _ = reviewed_navigation_travel(
            run, projection, profile, native_sha, plan_sha=plan_sha,
            source_evidence=source_evidence, resident=resident, elapsed=elapsed,
        )
        return result


def navigation_travel_review_bytes(trace, resident, elapsed, profile, plan_sha, native_sha):
    lines = trace.decode("ascii").splitlines()
    if (len(lines) != len(elapsed) + 2 or not trace.endswith(b"\n")
            or lines[0] not in ("scope\tneutral-historical-travel-preview-v1\tpaused\t0",
                                "scope\tneutral-historical-travel-preview-v1\tpaused\t1")):
        raise ValueError("unexpected projected travel preview shape")
    for index, line in enumerate(lines[1:]):
        fields = line.split("\t")
        if (len(fields) != 26 or fields[:2] != ["sample", str(index)]
                or fields[5] != str(resident)):
            raise ValueError("unexpected projected travel preview identity")
    body = {"schema": "simumonde-source-bound-navigation-travel-review-v1",
            "source_plan_sha256": plan_sha, "native_sha256": native_sha,
            "profile": profile, "resident_id": resident, "elapsed_ms": list(elapsed),
            "samples": len(lines) - 1, "preview_sha256": hashlib.sha256(trace).hexdigest(),
            "published": False}
    return (json.dumps(body, sort_keys=True, separators=(",", ":"), ensure_ascii=True) + "\n").encode("ascii")


def review_projected_navigation(projection, native_bin, native_sha, *, profile, plan_sha,
                                source_evidence, resident, elapsed):
    with verified_linux_runner(native_bin, native_sha) as run:
        result, _ = reviewed_navigation_travel(
            run, projection, profile, native_sha, plan_sha=plan_sha,
            source_evidence=source_evidence, resident=resident, elapsed=elapsed,
        )
        return navigation_travel_review_bytes(result, resident, elapsed, profile, plan_sha, native_sha)


def verify_reviewed_navigation_travel(projection, native_bin, native_sha, candidate, *,
                                      profile, plan_sha, source_evidence, resident, elapsed,
                                      travel_sha):
    importer = runpy.run_path(str(HERE / "legacy-source-reader.py"))
    if not importer["digest"](travel_sha):
        raise ValueError("expected an exact travel review")
    with verified_linux_runner(native_bin, native_sha) as run:
        result, args = reviewed_navigation_travel(
            run, projection, profile, native_sha, plan_sha=plan_sha,
            source_evidence=source_evidence, resident=resident, elapsed=elapsed,
        )
        review = navigation_travel_review_bytes(result, resident, elapsed, profile, plan_sha, native_sha)
        if hashlib.sha256(review).hexdigest() != travel_sha:
            raise ValueError("travel preview does not match the reviewed bytes")
        checked = run("verify-projected-travel", *args, Path(os.path.abspath(candidate)),
                      input_bytes=projection)
    if (checked.returncode or checked.stderr or
            checked.stdout != b"scope\tneutral-historical-travel-preview-verification-v1\tmatched\n"):
        raise ValueError("candidate navigation state differs from the reviewed travel")
    body = {"schema": "simumonde-source-bound-navigation-travel-verification-v1",
            "travel_review_sha256": travel_sha, "source_plan_sha256": plan_sha,
            "matched": True, "written": False}
    return (json.dumps(body, sort_keys=True, separators=(",", ":"), ensure_ascii=True) + "\n").encode("ascii")


def verify_navigation_seed(projection, native_bin, native_sha, checkpoint, *, profile, plan_sha=None,
                           source_evidence=None):
    geometry = {"legacy-base-navigation-cut": "base", "legacy-east-navigation-cut": "east"}.get(profile)
    if geometry is None:
        raise ValueError("unsupported exact navigation seed verification")
    if source_evidence is not None and plan_sha is None:
        raise ValueError("source evidence must be used with a reviewed navigation plan")
    with verified_linux_runner(native_bin, native_sha) as run:
        if plan_sha is not None:
            planned = navigation_preflight_result(run, projection, profile, native_sha,
                                                  source_evidence=source_evidence)
            if hashlib.sha256(planned).hexdigest() != plan_sha:
                raise ValueError("typed navigation plan does not match the reviewed bytes")
        checked = run("verify-seed", Path(os.path.abspath(checkpoint)), input_bytes=projection)
    if checked.returncode != 0 or checked.stderr or len(checked.stdout) > 1024:
        raise ValueError("native navigation seed did not match the pinned projection")
    body = json.loads(checked.stdout.decode("ascii"))
    bound = {"population": (1, MAX_NAVIGATION_POPULATION), "ticks": (0, (1 << 53) - 1),
             "checkpoint_bytes": (1, 16 * 1024 * 1024)}
    if (type(body) is not dict or set(body) != set(bound) | {"scope", "geometry", "exact", "written"}
            or body["scope"] != "historical-navigation-native-seed-verification-v1"
            or body["geometry"] != geometry or body["exact"] is not True or body["written"] is not False
            or any(type(body[key]) is not int or not low <= body[key] <= high
                   for key, (low, high) in bound.items())):
        raise ValueError("unexpected exact navigation seed verification report")
    body.update(projection_sha256=hashlib.sha256(projection).hexdigest(), native_sha256=native_sha)
    return (json.dumps(body, sort_keys=True, separators=(",", ":"), ensure_ascii=True) + "\n").encode("ascii")


def admission_preflight_result(run, projection, profile, native_sha):
    scopes = {
        "neutral-admission-venue": ("neutral-admission-venue-preflight-v1", 1),
        "neutral-admission-map": ("neutral-admission-map-preflight-v1", 2),
    }
    if profile not in scopes:
        raise ValueError("invalid neutral admission preflight profile")
    scope, places = scopes[profile]
    result = run("preflight", input_bytes=projection)
    if result.returncode != 0 or result.stderr or len(result.stdout) > 1024:
        raise ValueError("typed admission preflight refused")
    body = json.loads(result.stdout.decode("ascii"))
    if (type(body) is not dict
            or set(body) != {"scope", "residents", "places", "waiting", "payload_bytes", "published"}
            or body["scope"] != scope or body["published"] is not False
            or type(body["places"]) is not int or body["places"] != places
            or type(body["residents"]) is not int or not 1 <= body["residents"] <= 4096
            or type(body["waiting"]) is not int or not 0 <= body["waiting"] <= places * body["residents"]
            or type(body["payload_bytes"]) is not int or not 1 <= body["payload_bytes"] <= 2 * 1024 * 1024):
        raise ValueError("native verifier returned an unexpected admission preflight")
    body.update(projection_sha256=hashlib.sha256(projection).hexdigest(),
                native_sha256=native_sha)
    return (json.dumps(body, sort_keys=True, separators=(",", ":"), ensure_ascii=True) + "\n").encode("ascii")


def preflight_admission(projection, native_bin, native_sha, *, profile):
    with verified_linux_runner(native_bin, native_sha) as run:
        return admission_preflight_result(run, projection, profile, native_sha)


def clock_admission_preflight_result(run, projection, native_sha, ttl, places, source_evidence=None,
                                     clock_registry=None):
    if type(ttl) is not int or not 0 <= ttl <= 86_400:
        raise ValueError("clocked admission requires an explicit bounded TTL")
    if type(places) is not int or places not in (2, 5, 6) or (places == 6 and clock_registry is None):
        raise ValueError("clocked admission requires a declared complete profile")
    result = run("clock-preflight", str(ttl), input_bytes=projection)
    if result.returncode != 0 or result.stderr or len(result.stdout) > 1024:
        raise ValueError("typed clocked admission preflight refused")
    body = json.loads(result.stdout.decode("ascii"))
    if type(body) is not dict:
        raise ValueError("unexpected typed clocked admission preflight")
    counts = {"ttl_seconds": (ttl, ttl), "residents": (1, 4096), "places": (places, places),
              "waiting": (0, 4096 * places), "phase_payload_bytes": (1, 2 * 1024 * 1024)}
    header = projection.split(b"\n", 2)
    if (len(header) != 3 or header[0] != b"SM-NEUTRAL-ADMISSION-MAP-V1"
            or not header[1].startswith(b"time\t")):
        raise ValueError("invalid clock projection header")
    expected = float(header[1][5:])
    keys = set(counts) | {"scope", "advanced", "published", "origin_seconds"}
    origin = body.get("origin_seconds")
    if expected.is_integer():
        exact = (body.get("scope") == "neutral-clocked-admission-preflight-v1"
                 and type(origin) is int and origin == expected and 0 <= origin < (1 << 53))
    else:
        keys.add("origin_seconds_f64_be")
        bits = struct.pack(">d", expected).hex()
        exact = (body.get("scope") == "neutral-clocked-admission-preflight-v2"
                 and type(origin) is float and 0 < origin < (1 << 40)
                 and struct.pack(">d", origin).hex() == bits == body.get("origin_seconds_f64_be"))
    if (set(body) != keys or not exact or body["advanced"] is not False or body["published"] is not False
            or any(type(body[key]) is not int or not low <= body[key] <= high
                   for key, (low, high) in counts.items())
            or body["waiting"] > places * body["residents"]):
        raise ValueError("unexpected typed clocked admission preflight")
    body.update(projection_sha256=hashlib.sha256(projection).hexdigest(),
                native_sha256=native_sha)
    if source_evidence is not None:
        if not source_evidence:
            raise ValueError("reviewed clock source evidence must not be empty")
        body.update(plan_schema="simumonde-source-bound-clocked-admission-v1", source=source_evidence)
    if clock_registry is not None:
        if places not in (5, 6) or source_evidence is None or not 1 <= len(clock_registry) <= 16_384:
            raise ValueError("reviewed registry requires the full source-bound clock profile")
        body.update(plan_schema="simumonde-source-bound-clocked-admission-registry-v1",
                    registry_sha256=hashlib.sha256(clock_registry).hexdigest())
    return (json.dumps(body, sort_keys=True, separators=(",", ":"), ensure_ascii=True) + "\n").encode("ascii")


def preflight_clock_admission(projection, native_bin, native_sha, ttl, *, places, source_evidence=None,
                              clock_registry=None):
    with verified_linux_runner(native_bin, native_sha) as run:
        return clock_admission_preflight_result(run, projection, native_sha, ttl, places, source_evidence,
                                               clock_registry)


def verify_clock_admission_seed(projection, native_bin, native_sha, checkpoint, *, ttl, places,
                                plan_sha, source_evidence=None, clock_registry=None):
    importer = runpy.run_path(str(HERE / "legacy-source-reader.py"))
    limit = 16 * 1024 * 1024
    received, identity = importer["regular_input"](checkpoint, "received native clocked map", limit=limit)
    with tempfile.TemporaryDirectory(prefix="simumonde-clocked-exact-review-") as directory:
        expected = Path(directory) / "expected.bin"
        publish_projection(projection, native_bin, native_sha, expected, profile="neutral-admission-map",
                           clock_ttl=ttl, clock_places=places, clock_plan_sha256=plan_sha,
                           clock_source_evidence=source_evidence, clock_registry=clock_registry)
        reference, _ = importer["regular_input"](expected, "locally generated exact clocked map", limit=limit)
    if reference != received or importer["file_identity"](checkpoint.lstat()) != identity:
        raise ValueError("the receiving bytes are not the reviewed initial clocked map")
    body = {"schema": "simumonde-exact-clocked-admission-seed-v1", "exact": True,
            "written": False, "checkpoint_sha256": hashlib.sha256(received).hexdigest(),
            "clock_plan_sha256": plan_sha, "places": places, "ttl_seconds": ttl}
    if clock_registry is not None:
        body.update(schema="simumonde-exact-clocked-admission-registry-bundle-v1",
                    bundle_sha256=body.pop("checkpoint_sha256"),
                    registry_sha256=hashlib.sha256(clock_registry).hexdigest())
    return (json.dumps(body, sort_keys=True, separators=(",", ":"), ensure_ascii=True) + "\n").encode("ascii")


def publish_projection(projection, native_bin, native_sha, destination, *, profile, clock_ttl=None,
                       navigation_plan_sha256=None, admission_plan_sha256=None, clock_plan_sha256=None,
                       navigation_source_evidence=None, clock_places=None, clock_source_evidence=None,
                       clock_registry=None):
    if navigation_source_evidence is not None and navigation_plan_sha256 is None:
        raise ValueError("source evidence must be used with a reviewed navigation plan")
    if clock_source_evidence is not None and clock_plan_sha256 is None:
        raise ValueError("clock source evidence requires a reviewed clock plan")
    if profile not in _PROFILES:
        raise ValueError("the verified native publication expects a supported Linux profile")
    if clock_ttl is not None and (profile != "neutral-admission-map"
                                  or type(clock_ttl) is not int or not 0 <= clock_ttl <= 86_400
                                  or type(clock_places) is not int or clock_places not in (2, 5, 6)):
        raise ValueError("the clock continuation requires a supported admission map and integer TTL")
    if admission_plan_sha256 is not None and (
            profile not in ("neutral-admission-venue", "neutral-admission-map")
            or clock_ttl is not None or navigation_plan_sha256 is not None):
        raise ValueError("reviewed admission applies only to an unclocked neutral admission seed")
    if clock_plan_sha256 is not None and (
            profile != "neutral-admission-map" or clock_ttl is None
            or admission_plan_sha256 is not None or navigation_plan_sha256 is not None):
        raise ValueError("reviewed clock plan requires a clocked neutral admission publication")
    if ((clock_places == 6 and clock_registry is None)
            or (clock_registry is not None and (clock_plan_sha256 is None or clock_source_evidence is None
                                                 or clock_places not in (5, 6)))):
        raise ValueError("registry bundle requires the reviewed full clocked map")
    seed_command = _PROFILES[profile]
    scope_line = f"scope\t{profile}\n".encode("ascii")
    destination = Path(os.path.abspath(destination))
    if destination.name.lower().startswith(".simumonde-stage-"):
        raise ValueError("reserved publication path")
    # Candidate and destination are on the same filesystem so publication
    # is exclusive. A timeout/rejection has at most a private temporary file.
    with verified_linux_runner(native_bin, native_sha) as checked_run:
        if navigation_plan_sha256 is not None:
            importer = runpy.run_path(str(HERE / "legacy-source-reader.py"))
            if not importer["digest"](navigation_plan_sha256):
                raise ValueError("invalid expected navigation plan SHA-256")
            planned = navigation_preflight_result(checked_run, projection, profile, native_sha,
                                                  source_evidence=navigation_source_evidence)
            if hashlib.sha256(planned).hexdigest() != navigation_plan_sha256:
                raise ValueError("typed navigation plan does not match the reviewed bytes")

        if admission_plan_sha256 is not None:
            importer = runpy.run_path(str(HERE / "legacy-source-reader.py"))
            if not importer["digest"](admission_plan_sha256):
                raise ValueError("invalid expected admission plan SHA-256")
            planned = admission_preflight_result(checked_run, projection, profile, native_sha)
            if hashlib.sha256(planned).hexdigest() != admission_plan_sha256:
                raise ValueError("typed admission plan does not match the reviewed bytes")

        if clock_plan_sha256 is not None:
            importer = runpy.run_path(str(HERE / "legacy-source-reader.py"))
            if not importer["digest"](clock_plan_sha256):
                raise ValueError("invalid expected clocked admission plan SHA-256")
            planned = clock_admission_preflight_result(checked_run, projection, native_sha, clock_ttl,
                                                       clock_places, clock_source_evidence, clock_registry)
            if hashlib.sha256(planned).hexdigest() != clock_plan_sha256:
                raise ValueError("typed clocked admission plan does not match the reviewed bytes")

        with tempfile.TemporaryDirectory(prefix=".simumonde-handoff-", dir=destination.parent) as stage_tmp:
            stage = Path(stage_tmp) / "candidate.bin"

            def run(*options, input_bytes=None):
                return checked_run(*options, input_bytes=input_bytes, cwd=stage_tmp)

            migrated = run(seed_command, stage, input_bytes=projection)
            if migrated.returncode != 0 or migrated.stderr or not stat.S_ISREG(stage.lstat().st_mode):
                raise ValueError("staged migration refused")
            inspected = run("status", stage)
            if (inspected.returncode != 0 or inspected.stderr or inspected.stdout != migrated.stdout
                    or not inspected.stdout.startswith(scope_line)):
                raise ValueError("staged checkpoint failed readback")
            published, readback = stage, inspected.stdout
            if clock_ttl is not None:
                timed = Path(stage_tmp) / "clocked-candidate.bin"
                created = run("clock-seed", stage, timed, str(clock_ttl))
                if created.returncode != 0 or created.stderr or not stat.S_ISREG(timed.lstat().st_mode):
                    raise ValueError("the staged map could not enter a clocked publication")
                checkout = run("clock-status", timed)
                expected = (b"scope\tneutral-clocked-admission-map\n"
                            + f"clock\t0\t0\t0\t{clock_ttl}\n".encode("ascii") + inspected.stdout)
                if (checkout.returncode != 0 or checkout.stderr or checkout.stdout != created.stdout
                        or checkout.stdout != expected):
                    raise ValueError("staged clock and exact map could not be verified together")
                published, readback = timed, checkout.stdout
            if clock_registry is not None:
                registry = Path(stage_tmp) / "registry.bin"
                bundle = Path(stage_tmp) / "clocked-registry.bin"
                restored = Path(stage_tmp) / "restored.bin"
                stored = run("registry-create", stage, registry, input_bytes=clock_registry)
                if stored.returncode or stored.stderr or not stat.S_ISREG(registry.lstat().st_mode):
                    raise ValueError("registry did not bind the reviewed map")
                captured = run("registry-backup", registry, published, "0", bundle)
                if captured.returncode or captured.stderr or not stat.S_ISREG(bundle.lstat().st_mode):
                    raise ValueError("could not capture the reviewed registry and clock")
                direct = run("clock-registry-catalogue", registry, published, "0")
                bundled = run("bundle-catalogue", bundle)
                unpacked = run("bundle-restore-clock", bundle, restored)
                if (any(r.returncode or r.stderr for r in (direct, bundled, unpacked))
                        or not direct.stdout.startswith(b"SM-NEUTRAL-CLOCKED-REGISTRY-CATALOGUE-V1\n")
                        or direct.stdout != bundled.stdout or restored.read_bytes() != published.read_bytes()):
                    raise ValueError("bundle readback differs from the reviewed registry and clock")
                published, readback = bundle, bundled.stdout
            published.chmod(0o600)
            os.link(published, destination, follow_symlinks=False)
            return readback

