#!/usr/bin/env python3
"""Build a private, reproducible P01 offline kit from exact tracked helper sources."""
import argparse
import hashlib
import hmac
import importlib.util
import io
import json
import os
from pathlib import Path
import re
import shutil
import stat
import subprocess
import sys
import tempfile
import zipfile

sys.dont_write_bytecode = True
SCHEMA = "simumonde-p01-offline-kit-v1"
OSP_SCHEMA = "simumonde-p01-osp-offline-kit-v1"
TRANSPORT_SCHEMA = "simumonde-p01-osp-transport-offline-kit-v1"
ROUTER_SCHEMA = "simumonde-p01-local-study-router-kit-v1"
ROUTER_RECEIPT_SCHEMA = "simumonde-p01-local-study-router-kit-v2"
PROVIDER_STUDY = "scripts/compare-local-study-providers.py"
PROVIDER_READOUT = (
    "scripts/read-paired-study-observations.py",
    "tools/pulse-evaluation/exercise_pair_contract.py",
    "tools/pulse-evaluation/quiet_pair_contract.py",
)
RECEIPT_VERIFIER = "scripts/verify-local-conditioned-receipt.py"
PBPK_REFERENCE_SCHEMA = "simumonde-p01-published-pbpk-kit-v1"
CROSS_INERT_SCHEMA = "simumonde-p01-cross-inert-kit-v1"
UNIT_LEDGER_SCHEMA = "simumonde-p01-unitless-ledger-kit-v1"
WINDKESSEL_SCHEMA = "simumonde-p01-windkessel-kit-v1"
REPLAY_SCHEMA = "simumonde-p01-sampled-replay-kit-v1"
PAIR_SCHEMA = "simumonde-p01-independent-physiology-kit-v1"
ARCHIVE = "simumonde-p01-local-api-linux-x86_64-gnu.tar"
MANIFEST = "KIT.json"
DIGEST = re.compile(r"[0-9a-f]{64}")
REVISION = re.compile(r"[0-9a-f]{40}|[0-9a-f]{64}")
RUNTIME_LIMIT = 128 * 1024 * 1024
HELPER_LIMIT = 128 * 1024
KIT_LIMIT = RUNTIME_LIMIT + 24 * HELPER_LIMIT + 16384
HELPERS = (
    "scripts/install-p01-api-runtime.py",
    "scripts/install-p01-runtime.py",
    "scripts/package-p01-api-runtime.py",
    "scripts/verify-p01-api-runtime.py",
    "tools/pulse-evaluation/p01-study.py",
    "tools/pulse-evaluation/receipt_traces.py",
    "tools/pulse-evaluation/study_inputs.py",
)
OSP_HELPERS = (
    "scripts/run-osp-offline-reference.py",
    "tools/osp-evaluation/README.md",
    "tools/osp-evaluation/bridge_inert_stdio.py",
    "tools/osp-evaluation/compare_inert_decay.py",
    "tools/osp-evaluation/native_decay_worker.py",
    "tools/osp-evaluation/private_osp_runtime.py",
    "tools/osp-evaluation/run_inert_decay.py",
    "tools/osp-evaluation/verify_osp_offline_receipt.py",
)


TRANSPORT_HELPERS = (
    "scripts/run-osp-transport-kit.py",
    "tools/osp-evaluation/README.md",
    "tools/osp-evaluation/private_osp_runtime.py",
    "tools/osp-evaluation/native_transport_worker.py",
    "tools/osp-evaluation/transport_reference.py",
    "tools/osp-evaluation/verify_transport_reference.py",
    "tools/osp-evaluation/bridge_transport_stdio.py",
)


ROUTER_HELPERS = (
    "tools/pulse-evaluation/extend-p01-window-study.py",
    "tools/pulse-evaluation/window_prefix.py",
    "tools/pulse-evaluation/WINDOW_EXTENSION.md",
    "scripts/p01-offline-kit.py",
    "tools/pulse-evaluation/biogears_assets.py",
    "scripts/run-local-study-kit.py",
    "scripts/compare-local-study-receipts.py",
    "scripts/audit-p01-local-replay.py",
    "scripts/reproduce-local-study-receipt.py",
    "scripts/local-experiment-json.py",
    "scripts/read-local-panel-views.py",
    "scripts/topp-reference-json.py",
    "scripts/topp-reconstruction-json.py",
    "scripts/topp-contrast-json.py",
    "tools/osp-evaluation/private_osp_runtime.py",
    "tools/osp-evaluation/native_transport_worker.py",
    "tools/osp-evaluation/transport_reference.py",
    "tools/osp-evaluation/verify_transport_reference.py",
    "tools/osp-evaluation/bridge_transport_stdio.py",
    "tools/physicell-evaluation/README.md",
    "tools/physicell-evaluation/fixture_runtime.py",
    "tools/physicell-evaluation/sample_observations.py",
    "tools/physicell-evaluation/authored_tissue.py",
    "tools/physicell-evaluation/verify_fixture.py",
    "tools/physicell-evaluation/verify_authored_tissue.py",
    "tools/physicell-evaluation/bridge_tissue_stdio.py",
    "tools/roadrunner-evaluation/inert_exchange.py",
    "tools/roadrunner-evaluation/worker_inert_stdio.py",
    "tools/roadrunner-evaluation/worker_topp_stdio.py",
)


CROSS_INERT_HELPERS = (
    "scripts/run-cross-inert-kit.py",
    "tools/osp-evaluation/README.md",
    "tools/osp-evaluation/bridge_inert_stdio.py",
    "tools/osp-evaluation/compare_inert_decay.py",
    "tools/osp-evaluation/cross_solver_decay.py",
    "tools/osp-evaluation/cross_solver_decay_contract.py",
    "tools/osp-evaluation/cross_solver_decay_verify.py",
    "tools/osp-evaluation/native_decay_worker.py",
    "tools/osp-evaluation/private_osp_runtime.py",
    "tools/osp-evaluation/run_inert_decay.py",
    "tools/roadrunner-evaluation/inert_exchange.py",
    "tools/roadrunner-evaluation/worker_inert_stdio.py",
)


UNIT_LEDGER_HELPERS = (
    "scripts/run-unitless-ledger-kit.py",
    "tools/physicell-evaluation/README.md",
    "tools/physicell-evaluation/fixture_runtime.py",
    "tools/physicell-evaluation/inert_field_ledger_probe.cpp",
    "tools/physicell-evaluation/inert_field_ledger_verify.py",
    "tools/physicell-evaluation/inert_field_ledger.py",
    "tools/physicell-evaluation/inert_field_checkpoint.py",
    "tools/physicell-evaluation/resume_inert_field.py",
    "tools/roadrunner-evaluation/inert_exchange.py",
    "tools/roadrunner-evaluation/worker_inert_stdio.py",
)


WINDKESSEL_HELPERS = (
    "scripts/run-windkessel-kit.py",
    "tools/physiolibrary-evaluation/README.md",
    "tools/physiolibrary-evaluation/build_native_component.py",
    "tools/physiolibrary-evaluation/check-trace.py",
    "tools/physiolibrary-evaluation/compare-component.py",
    "tools/physiolibrary-evaluation/diagnose_projection.py",
    "tools/physiolibrary-evaluation/phase_schedule.py",
    "tools/physiolibrary-evaluation/pinned_build_inputs.py",
    "tools/physiolibrary-evaluation/project_trace.py",
    "tools/physiolibrary-evaluation/run-component.py",
    "tools/physiolibrary-evaluation/sample-cs-grid.py",
    "tools/physiolibrary-evaluation/verify_native_build.py",
    "tools/physiolibrary-evaluation/windkessel-direct-wire.py",
    "tools/physiolibrary-evaluation/windkessel-local-worker.py",
)


REPLAY_HELPERS = (
    "scripts/p01-offline-kit.py",
    "scripts/run-sampled-replay-kit.py",
    "tools/pulse-evaluation/verify-oxygen-cycle-experiment.py",
    "tools/pulse-evaluation/oxygen_cycle_matrix.py",
    "tools/pulse-evaluation/support_window_audit.py",
    "tools/pulse-evaluation/fixtures/oxygen-cycle-fictional-matrix.tsv",
)


PAIR_HELPERS = (
    "tools/pulse-evaluation/biogears_assets.py",
    "scripts/p01-offline-kit.py",
    "scripts/run-independent-pair-kit.py",
    "tools/pulse-evaluation/pair_preflight.py",
    "tools/pulse-evaluation/p01-quiet-pair.py",
    "tools/pulse-evaluation/p01-exercise-pair.py",
    "tools/pulse-evaluation/quiet_pair_contract.py",
    "tools/pulse-evaluation/exercise_pair_contract.py",
)


PBPK_REFERENCE_HELPERS = (
    "scripts/p01-offline-kit.py",
    "scripts/run-pbpk-reference-kit.py",
    "scripts/verify-pbpk-reference-receipt.py",
    "tools/roadrunner-evaluation/worker_pbpk_reference_stdio.py",
)


def helper_paths(with_osp, with_transport=False, with_router=False, with_cross_inert=False, with_unitless_ledger=False, with_windkessel=False, with_replay=False, with_pair=False, with_pbpk=False, *, with_receipt=False, with_provider_study=False, with_provider_readout=False):
    require(sum((bool(with_osp),bool(with_transport),bool(with_router),bool(with_cross_inert),bool(with_unitless_ledger),bool(with_windkessel),bool(with_replay),bool(with_pair),bool(with_pbpk)))<=1,
            "select one optional reference kit kind")
    optional = (PBPK_REFERENCE_HELPERS if with_pbpk else PAIR_HELPERS if with_pair else REPLAY_HELPERS if with_replay else WINDKESSEL_HELPERS if with_windkessel else UNIT_LEDGER_HELPERS if with_unitless_ledger else CROSS_INERT_HELPERS if with_cross_inert else ROUTER_HELPERS if with_router else TRANSPORT_HELPERS if with_transport else
                OSP_HELPERS if with_osp else ())
    require(not with_receipt or with_router, "receipt verifier requires the study router kit")
    require(not with_provider_study or with_router, "provider study helper requires the study router kit")
    require(not with_provider_readout or with_provider_study, "readout requires the paired provider helper")
    return (*HELPERS,*optional,*((RECEIPT_VERIFIER,) if with_receipt else ()),
            *((PROVIDER_STUDY,) if with_provider_study else ()),
            *(PROVIDER_READOUT if with_provider_readout else ()))


def require(ok, message):
    if not ok:
        raise ValueError(message)


def sha(body):
    return hashlib.sha256(body).hexdigest()


def read_regular(path, limit):
    details = path.lstat()
    require(stat.S_ISREG(details.st_mode) and 0 < details.st_size <= limit,
            "not a bounded regular input file")
    with path.open("rb") as stream:
        raw = stream.read(limit + 1)
    require(0 < len(raw) <= limit, "empty or oversized input file")
    return raw


def canonical(obj):
    return (json.dumps(obj, separators=(",", ":"), sort_keys=True, ensure_ascii=True) + "\n").encode("ascii")


def metadata(files, revision, with_osp=False, with_transport=False, with_router=False, with_cross_inert=False, with_unitless_ledger=False, with_windkessel=False, with_replay=False, with_pair=False, with_pbpk=False, *, with_receipt=False, with_provider_study=False, with_provider_readout=False):
    require(not with_receipt or with_router, "receipt verifier requires the study router kit")
    require(not with_provider_study or with_router, "provider study helper requires the study router kit")
    require(not with_provider_readout or with_provider_study, "readout requires the paired provider helper")
    manifest = {
        "schema": (PBPK_REFERENCE_SCHEMA if with_pbpk else PAIR_SCHEMA if with_pair else REPLAY_SCHEMA if with_replay else WINDKESSEL_SCHEMA if with_windkessel else UNIT_LEDGER_SCHEMA if with_unitless_ledger else CROSS_INERT_SCHEMA if with_cross_inert else ROUTER_RECEIPT_SCHEMA if with_receipt else ROUTER_SCHEMA if with_router else TRANSPORT_SCHEMA if with_transport else
                   OSP_SCHEMA if with_osp else SCHEMA), "revision": revision, "target": "x86_64-unknown-linux-gnu",
        "scope": "fictional-training-only", "includes_native_provider": False,
        "members": {path: {"size": len(raw), "sha256": sha(raw)}
                    for path, raw in sorted(files.items())},
    }
    if with_osp:
        manifest["osp_reference_helpers"] = "source-only-no-runtime-no-fixtures"
    if with_transport:
        manifest["osp_transport_helpers"] = "source-only-no-runtime-no-fixtures"
    if with_router:
        manifest["study_router_helpers"] = "source-only-no-runtime-no-fixtures"
    if with_provider_readout:
        manifest["paired_provider_readout"] = "source-only-separate-observations"
    if with_provider_study:
        manifest["paired_provider_study_helper"] = "source-only-no-provider-runtime-or-data"
    if with_receipt:
        manifest["conditioned_receipt_verifier"] = "source-only-no-provider-execution"
    if with_cross_inert:
        manifest["cross_inert_helpers"] = "source-only-no-runtime-no-fixtures"
    if with_unitless_ledger:
        manifest["unitless_ledger_helpers"] = "source-only-no-runtime-no-fixtures"
    if with_windkessel:
        manifest["windkessel_helpers"] = "source-only-no-runtime-no-fixtures"
    if with_replay:
        manifest["sampled_replay_helpers"] = "source-and-fictional-matrix-only-no-native-binaries-or-state"
    if with_pbpk:
        manifest["pbpk_reference_helpers"] = "source-only-no-runtime-no-models"
    if with_pair:
        manifest["independent_study_helpers"] = "source-only-no-provider-state-no-clinical-data"
    return manifest


def encode(files):
    stream = io.BytesIO()
    with zipfile.ZipFile(stream, "w", compression=zipfile.ZIP_STORED) as archive:
        for path, raw in sorted(files.items()):
            item = zipfile.ZipInfo(path, date_time=(1980, 1, 1, 0, 0, 0))
            item.create_system = 3
            item.external_attr = (stat.S_IFREG | 0o644) << 16
            archive.writestr(item, raw)
    return stream.getvalue()


def tracked_helpers(repo, revision, with_osp=False, with_transport=False, with_router=False, with_cross_inert=False, with_unitless_ledger=False, with_windkessel=False, with_replay=False, with_pair=False, with_pbpk=False, *, with_receipt=False, with_provider_study=False, with_provider_readout=False):
    def git(*args):
        return subprocess.check_output(["git", "-C", repo, *args], timeout=20)

    require(git("rev-parse", "--verify", revision + "^{commit}").decode().strip() == revision,
            "expected one exact source commit")
    files = {}
    for path in helper_paths(with_osp,with_transport,with_router,with_cross_inert,with_unitless_ledger,with_windkessel,with_replay,with_pair,with_pbpk,with_receipt=with_receipt, with_provider_study=with_provider_study, with_provider_readout=with_provider_readout):
        selector = revision + ":" + path
        require(git("cat-file", "-t", selector) == b"blob\n", "expected tracked helper blob")
        size = int(git("cat-file", "-s", selector))
        require(0 < size <= HELPER_LIMIT, "tracked helper size is out of bounds")
        raw = git("cat-file", "blob", selector)
        require(len(raw) == size, "tracked helper bytes changed")
        files[path] = raw
    return files


def publish_new(path, raw):
    require(not os.path.lexists(path), "output already exists")
    temp = None
    try:
        with tempfile.NamedTemporaryFile(dir=path.parent, delete=False) as handle:
            temp = Path(handle.name)
            handle.write(raw)
            handle.flush()
            os.fsync(handle.fileno())
        os.link(temp, path)
    finally:
        if temp is not None:
            temp.unlink(missing_ok=True)


def build(args):
    require(DIGEST.fullmatch(args.runtime_sha256), "expected trusted runtime SHA-256")
    runtime = read_regular(args.runtime, RUNTIME_LIMIT)
    require(sha(runtime) == args.runtime_sha256, "runtime does not match the trusted digest")
    source = Path(__file__).with_name("verify-p01-api-runtime.py")
    spec = importlib.util.spec_from_file_location("_p01_kit_builder_verify", source)
    verifier = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(verifier)
    # Verify the exact bytes that will be packaged, not a second read of the input.
    files = verifier.FORMAT.archive_members(runtime, verifier.PACKAGE.PROGRAM)
    require(runtime == verifier.FORMAT.canonical_archive(files, verifier.PACKAGE.PROGRAM),
            "runtime archive is not canonical")
    verifier.verify_files(files, args.expect_revision, verifier.host_libc())

    with_osp = getattr(args,"with_osp_reference",False)
    with_transport = getattr(args,"with_osp_transport",False)
    with_router = getattr(args,"with_study_router",False)
    with_cross_inert = getattr(args,"with_cross_inert",False)
    with_unitless_ledger = getattr(args,"with_unitless_ledger",False)
    with_windkessel = getattr(args,"with_windkessel",False)
    with_replay = getattr(args,"with_sampled_replay",False)
    with_pair = getattr(args,"with_independent_pair",False)
    with_pbpk = getattr(args,"with_pbpk_reference",False)
    with_receipt = getattr(args,"with_receipt_verifier",False)
    with_provider_study = getattr(args,"with_provider_study",False)
    with_provider_readout = getattr(args,"with_provider_readout",False)
    files = tracked_helpers(args.repo, args.expect_revision, with_osp, with_transport, with_router, with_cross_inert, with_unitless_ledger, with_windkessel, with_replay, with_pair, with_pbpk, with_receipt=with_receipt, with_provider_study=with_provider_study, with_provider_readout=with_provider_readout)
    files[ARCHIVE] = runtime
    manifest = metadata(files, args.expect_revision, with_osp, with_transport, with_router, with_cross_inert, with_unitless_ledger, with_windkessel, with_replay, with_pair, with_pbpk, with_receipt=with_receipt, with_provider_study=with_provider_study, with_provider_readout=with_provider_readout)
    files[MANIFEST] = canonical(manifest)
    raw = encode(files)
    require(len(raw) <= KIT_LIMIT, "kit size is out of bounds")
    publish_new(args.output, raw)
    result = {"kit_sha256": sha(raw), "revision": args.expect_revision, "includes_native_provider": False}
    if with_osp:
        result["osp_reference_helpers"] = manifest["osp_reference_helpers"]
    if with_transport:
        result["osp_transport_helpers"] = manifest["osp_transport_helpers"]
    if with_router:
        result["study_router_helpers"] = manifest["study_router_helpers"]
    if with_provider_readout:
        result["paired_provider_readout"] = manifest["paired_provider_readout"]
    if with_provider_study:
        result["paired_provider_study_helper"] = manifest["paired_provider_study_helper"]
    if with_receipt:
        result["conditioned_receipt_verifier"] = manifest["conditioned_receipt_verifier"]
    if with_cross_inert:
        result["cross_inert_helpers"] = manifest["cross_inert_helpers"]
    if with_unitless_ledger:
        result["unitless_ledger_helpers"] = manifest["unitless_ledger_helpers"]
    if with_windkessel:
        result["windkessel_helpers"] = manifest["windkessel_helpers"]
    if with_replay:
        result["sampled_replay_helpers"] = manifest["sampled_replay_helpers"]
    if with_pbpk:
        result["pbpk_reference_helpers"] = manifest["pbpk_reference_helpers"]
    if with_pair:
        result["independent_study_helpers"] = manifest["independent_study_helpers"]
    return result


def check_kit(path, expected, revision, with_osp=False, with_transport=False, with_router=False, with_cross_inert=False, with_unitless_ledger=False, with_windkessel=False, with_replay=False, with_pair=False, with_pbpk=False):
    """Recognize only the canonical byte format without importing archive content."""
    require(DIGEST.fullmatch(expected) and REVISION.fullmatch(revision),
            "expected trusted kit digest and full revision")
    raw = read_regular(path, KIT_LIMIT)
    require(hmac.compare_digest(sha(raw), expected), "kit does not match the trusted digest")
    limits = {path: HELPER_LIMIT for path in helper_paths(with_osp,with_transport,with_router,with_cross_inert,with_unitless_ledger, with_windkessel, with_replay, with_pair, with_pbpk)}
    limits[MANIFEST], limits[ARCHIVE] = 8192, RUNTIME_LIMIT
    blobs = {}
    with_receipt = with_provider_study = with_provider_readout = False
    with zipfile.ZipFile(io.BytesIO(raw)) as archive:
        members = archive.infolist()
        names = [item.filename for item in members]
        if with_router and RECEIPT_VERIFIER in names:
            limits[RECEIPT_VERIFIER] = HELPER_LIMIT
            with_receipt = True
        if with_router and PROVIDER_STUDY in names:
            limits[PROVIDER_STUDY] = HELPER_LIMIT
            with_provider_study = True
        if with_provider_study and any(name in names for name in PROVIDER_READOUT):
            limits.update({name: HELPER_LIMIT for name in PROVIDER_READOUT})
            with_provider_readout = True
        require(names == sorted(limits),
                "unexpected, missing or duplicate kit members")
        for item in members:
            require(item.orig_filename == item.filename and item.flag_bits == 0
                    and item.compress_type == zipfile.ZIP_STORED
                    and item.compress_size == item.file_size
                    and 0 < item.file_size <= limits[item.filename],
                    "invalid or oversized kit member")
            with archive.open(item) as stream:
                body = stream.read(limits[item.filename] + 1)
            require(len(body) == item.file_size, "incorrect kit member size")
            blobs[item.filename] = body
    require(encode(blobs) == raw, "kit is not the expected canonical archive")
    stored = blobs.pop(MANIFEST)
    manifest = metadata(blobs, revision, with_osp, with_transport, with_router, with_cross_inert, with_unitless_ledger, with_windkessel, with_replay, with_pair, with_pbpk, with_receipt=with_receipt, with_provider_study=with_provider_study, with_provider_readout=with_provider_readout)
    require(stored == canonical(manifest), "kit manifest does not match trusted revision and contents")
    blobs[MANIFEST] = stored
    return manifest, blobs


def check_arguments(parser):
    parser.add_argument("kit", type=Path)
    parser.add_argument("--kit-sha256", required=True, help="known trusted SHA-256, not an adjacent sidecar")
    parser.add_argument("--expect-revision", required=True)
    variants = parser.add_mutually_exclusive_group()
    variants.add_argument("--with-osp-reference", action="store_true")
    variants.add_argument("--with-osp-transport", action="store_true")
    variants.add_argument("--with-study-router", action="store_true")
    variants.add_argument("--with-cross-inert", action="store_true")
    variants.add_argument("--with-unitless-ledger", action="store_true")
    variants.add_argument("--with-windkessel", action="store_true")
    variants.add_argument("--with-sampled-replay", action="store_true")
    variants.add_argument("--with-independent-pair", action="store_true")
    variants.add_argument("--with-pbpk-reference", action="store_true")


def report(manifest, digest, written):
    result = {"kit_sha256": digest, "revision": manifest["revision"],
              "runtime_sha256": manifest["members"][ARCHIVE]["sha256"],
              "includes_native_provider": False, "extracted": written, "executed": False}
    if manifest["schema"] == OSP_SCHEMA:
        result["osp_reference_helpers"] = manifest["osp_reference_helpers"]
    if manifest["schema"] == TRANSPORT_SCHEMA:
        result["osp_transport_helpers"] = manifest["osp_transport_helpers"]
    if "paired_provider_readout" in manifest:
        result["paired_provider_readout"] = manifest["paired_provider_readout"]
    if "paired_provider_study_helper" in manifest:
        result["paired_provider_study_helper"] = manifest["paired_provider_study_helper"]
    if manifest["schema"] in (ROUTER_SCHEMA, ROUTER_RECEIPT_SCHEMA):
        result["study_router_helpers"] = manifest["study_router_helpers"]
    if manifest["schema"] == ROUTER_RECEIPT_SCHEMA:
        result["conditioned_receipt_verifier"] = manifest["conditioned_receipt_verifier"]
    if manifest["schema"] == CROSS_INERT_SCHEMA:
        result["cross_inert_helpers"] = manifest["cross_inert_helpers"]
    if manifest["schema"] == UNIT_LEDGER_SCHEMA:
        result["unitless_ledger_helpers"] = manifest["unitless_ledger_helpers"]
    if manifest["schema"] == WINDKESSEL_SCHEMA:
        result["windkessel_helpers"] = manifest["windkessel_helpers"]
    if manifest["schema"] == REPLAY_SCHEMA:
        result["sampled_replay_helpers"] = manifest["sampled_replay_helpers"]
    if manifest["schema"] == PBPK_REFERENCE_SCHEMA:
        result["pbpk_reference_helpers"] = manifest["pbpk_reference_helpers"]
    if manifest["schema"] == PAIR_SCHEMA:
        result["independent_study_helpers"] = manifest["independent_study_helpers"]
    return result


def extract_fresh(destination, blobs):
    """Extract the checked byte map, never member-supplied paths or permissions."""
    require(stat.S_ISDIR(destination.parent.lstat().st_mode),
            "output parent must be an existing real directory")
    destination.mkdir(mode=0o700)
    try:
        for path, data in blobs.items():
            output = destination / path
            output.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
            with output.open("xb") as handle:
                handle.write(data)
    except BaseException:
        shutil.rmtree(destination)
        raise


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    modes = parser.add_subparsers(dest="action", required=True)
    pack = modes.add_parser("build")
    pack.add_argument("--repo", type=Path, default=Path(__file__).resolve().parents[1])
    pack.add_argument("--runtime", required=True, type=Path)
    pack.add_argument("--runtime-sha256", required=True)
    pack.add_argument("--expect-revision", required=True)
    pack.add_argument("--output", required=True, type=Path)
    variants = pack.add_mutually_exclusive_group()
    variants.add_argument("--with-osp-reference", action="store_true")
    variants.add_argument("--with-osp-transport", action="store_true")
    variants.add_argument("--with-study-router", action="store_true")
    variants.add_argument("--with-cross-inert", action="store_true")
    variants.add_argument("--with-unitless-ledger", action="store_true")
    variants.add_argument("--with-windkessel", action="store_true")
    variants.add_argument("--with-sampled-replay", action="store_true")
    variants.add_argument("--with-independent-pair", action="store_true")
    variants.add_argument("--with-pbpk-reference", action="store_true")
    pack.add_argument("--with-receipt-verifier", action="store_true",
                      help="export the offline receipt verifier with --with-study-router")
    pack.add_argument("--with-provider-study", action="store_true",
                      help="export the paired provider study helper with --with-study-router")
    pack.add_argument("--with-provider-readout", action="store_true",
                      help="export the separate observation reader with --with-provider-study")
    check_arguments(modes.add_parser("verify"))
    extract = modes.add_parser("extract")
    check_arguments(extract)
    extract.add_argument("--output-dir", required=True, type=Path)
    args = parser.parse_args()
    try:
        require(REVISION.fullmatch(args.expect_revision), "expected a full source revision")
        if args.action == "build":
            result = build(args)
        else:
            manifest, blobs = check_kit(args.kit, args.kit_sha256, args.expect_revision, args.with_osp_reference, args.with_osp_transport, args.with_study_router, args.with_cross_inert, args.with_unitless_ledger, args.with_windkessel, args.with_sampled_replay, args.with_independent_pair, args.with_pbpk_reference)
            if args.action == "extract":
                extract_fresh(args.output_dir, blobs)
            result = report(manifest, args.kit_sha256, args.action == "extract")
    except (OSError, ValueError, KeyError, TypeError, zipfile.BadZipFile, subprocess.SubprocessError) as error:
        parser.exit(1, f"offline kit refused: {error}\n")
    print(canonical(result).decode("ascii").strip())


if __name__ == "__main__":
    main()
