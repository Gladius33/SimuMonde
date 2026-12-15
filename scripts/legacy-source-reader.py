#!/usr/bin/env python3
"""Neutral read-only capture, pin checking and metadata for frozen historical World sources."""
from contextlib import contextmanager
import hashlib
import hmac
import json
import math
import os
from pathlib import Path
import re
import runpy
import stat
import struct
import subprocess

MAX_JSON = 16 * 1024 * 1024
MAX_JOURNAL_RECORDS = 63
MAX_PREDECESSOR_RECORDS = 64
MAX_AGENTS = 100_000
MAX_SAFE = 9_007_199_254_740_991
_WINDOWS = os.name == "nt"


def unique_object(pairs):
    result = {}
    for key, value in pairs:
        if key in result:
            raise ValueError("duplicate JSON key")
        result[key] = value
    return result


def nonstandard_constant(token):
    raise ValueError(f"non-JSON constant {token}")


def obj(value, field):
    if not isinstance(value, dict):
        raise ValueError(f"{field} must be an object")
    return value


def sequence(value, field, limit):
    if not isinstance(value, list) or len(value) > limit:
        raise ValueError(f"{field} must be an array of at most {limit} elements")
    return value


def uint(value, field):
    # Reject bool, exponents and decimal tokens even if numerically integral.
    if type(value) is not int or not 0 <= value <= MAX_SAFE:
        raise ValueError(f"{field} must be a nonnegative safe integer")
    return value


def parse_save(data):
    return obj(
        json.loads(data.decode("utf-8"), object_pairs_hook=unique_object,
                   parse_constant=nonstandard_constant),
        "save",
    )


class LegacyJournalError(ValueError):
    """The selected historical files cannot establish a supported state."""


def file_identity(info):
    # On Windows, path stat may expose creation time as ctime while fstat
    # exposes metadata change time. Use their shared birth time for an
    # identity comparison across APIs, not two incomparable ctime values.
    timestamp = getattr(info, "st_birthtime_ns", info.st_ctime_ns) if _WINDOWS else info.st_ctime_ns
    return (info.st_dev, info.st_ino, info.st_size, info.st_mtime_ns, timestamp)


def regular_unredirected(info):
    attributes = getattr(info, "st_file_attributes", 0)
    reparse = getattr(stat, "FILE_ATTRIBUTE_REPARSE_POINT", 0)
    return stat.S_ISREG(info.st_mode) and not attributes & reparse


def regular_input(path, label, *, limit=MAX_JSON):
    before = path.lstat()
    if not regular_unredirected(before):
        raise LegacyJournalError(f"{label} must be a regular, non-symlink file")
    flags = os.O_RDONLY | getattr(os, "O_NOFOLLOW", 0) | getattr(os, "O_NONBLOCK", 0)
    flags |= getattr(os, "O_BINARY", 0)
    with os.fdopen(os.open(path, flags), "rb") as stream:
        current = os.fstat(stream.fileno())
        if not regular_unredirected(current) or file_identity(current) != file_identity(before):
            raise LegacyJournalError(f"{label} changed before reading")
        data = stream.read(limit + 1)
        if len(data) > limit:
            bound = "16 MiB" if limit == MAX_JSON else "its declared input bound"
            raise LegacyJournalError(f"{label} exceeds {bound}")
        # Comparing the descriptor to itself preserves the change-time
        # guard, including a metadata-only change on Windows.
        final = os.fstat(stream.fileno())
        if (not regular_unredirected(final) or file_identity(final) != file_identity(current)
                or final.st_ctime_ns != current.st_ctime_ns):
            raise LegacyJournalError(f"{label} changed during reading")
    return data, file_identity(before)


def sidecar_exists(path):
    try:
        path.lstat()
        return True
    except FileNotFoundError:
        return False


@contextmanager
def frozen_legacy_marker(lock, require_lease=False):
    # The archived backend uses an exclusive advisory flock and leaves its
    # marker after clean shutdown. Never create it or acquire a writer lock.
    try:
        before = lock.lstat()
    except FileNotFoundError:
        if require_lease:
            raise LegacyJournalError("legacy compaction verification requires the original save lock marker") from None

        def verify_absent():
            if sidecar_exists(lock):
                raise LegacyJournalError("legacy save lock appeared during capture")
        yield verify_absent
        return
    if not stat.S_ISREG(before.st_mode):
        raise LegacyJournalError("legacy save lock is not a regular file")
    try:
        import fcntl
    except ImportError:
        if require_lease:
            raise LegacyJournalError("legacy compaction verification requires an advisory shared lease") from None
        raise LegacyJournalError("legacy save lock present; use frozen copies without the lock marker") from None
    flags = os.O_RDONLY | getattr(os, "O_NOFOLLOW", 0) | getattr(os, "O_NONBLOCK", 0)
    with os.fdopen(os.open(lock, flags), "rb") as stream:
        if file_identity(os.fstat(stream.fileno())) != file_identity(before):
            raise LegacyJournalError("legacy save lock changed before capture")
        try:
            fcntl.flock(stream.fileno(), fcntl.LOCK_SH | fcntl.LOCK_NB)
        except BlockingIOError:
            raise LegacyJournalError("legacy save is locked by an active writer") from None

        def verify_lock():
            if file_identity(lock.lstat()) != file_identity(before):
                raise LegacyJournalError("legacy save lock changed during capture")

        yield verify_lock


def historical_source(source, journal=None, compaction=None, predecessor=None, *, evidence=None):
    if re.search(r"(?:\.journal|\.compact|\.lock|\.new-[0-9]+)$", source.name):
        raise LegacyJournalError("legacy base must not be a journal, lock, intent or staged file")
    if predecessor is not None and compaction is None:
        raise LegacyJournalError("legacy predecessor evidence requires explicit compaction verification")
    lock = source.with_name(source.name + ".lock")
    with frozen_legacy_marker(lock, require_lease=compaction is not None) as verify_lock:
        return capture_legacy_pair(source, journal, compaction, predecessor, verify_lock, evidence=evidence)


def capture_legacy_pair(source, journal, compaction, predecessor, verify_lock, *, evidence=None, forward_clock=False):
    if forward_clock and (journal is None or compaction is not None or predecessor is not None):
        raise LegacyJournalError("forward clock verification requires a finalized journal pair")
    sidecar = source.with_name(source.name + ".journal")
    compact = source.with_name(source.name + ".compact")

    def guard_pair():
        verify_lock()
        if compaction is None and sidecar_exists(compact):
            raise LegacyJournalError("legacy compaction intent pending; import refused")
        if journal is None and sidecar_exists(sidecar):
            raise LegacyJournalError("legacy journal present; supply its sibling path with --legacy-journal")

    guard_pair()
    if journal is not None and os.path.abspath(journal) != os.path.abspath(sidecar):
        raise LegacyJournalError("--legacy-journal must name the exact sibling BASE.journal")
    if compaction is not None and (journal is None or os.path.abspath(compaction) != os.path.abspath(compact)):
        raise LegacyJournalError("--legacy-compaction-intent must name the exact sibling BASE.compact and its journal")
    data, identity = regular_input(source, "legacy JSON")
    replay_base = data
    if journal is None:
        guard_pair()
        if file_identity(source.lstat()) != identity:
            raise LegacyJournalError("legacy JSON changed during input capture")
        return data, None

    raw, journal_identity = regular_input(sidecar, "legacy journal")
    if raw and not raw.endswith(b"\n"):
        raise LegacyJournalError("legacy journal has an incomplete line; original left intact")
    records = raw.count(b"\n")
    record_limit = MAX_PREDECESSOR_RECORDS if compaction is not None else MAX_JOURNAL_RECORDS
    if records > record_limit:
        raise LegacyJournalError("legacy journal has too many uncompacted records")
    marker = None
    if compaction is not None:
        marker_bytes, marker_identity = regular_input(compact, "legacy compaction intent")
        try:
            marker = observed_compaction_marker(marker_bytes)
        except (ValueError, KeyError, TypeError, RecursionError):
            raise LegacyJournalError("legacy compaction intent is malformed") from None
        if marker["previous"] == marker["next"]:
            raise LegacyJournalError("legacy compaction intent has ambiguous equal base digests")
        base_digest = hashlib.sha256(data).hexdigest()
        if predecessor is None:
            if base_digest == marker["next"]:
                raise LegacyJournalError("legacy compaction successor published; predecessor chain cannot be verified")
            if base_digest != marker["previous"]:
                raise LegacyJournalError("legacy compaction base does not match the recorded predecessor")
        else:
            if base_digest != marker["next"]:
                raise LegacyJournalError("explicit predecessor evidence requires the recorded published successor")
            if re.search(r"(?:\.journal|\.compact|\.lock|\.new-[0-9]+)$", predecessor.name):
                raise LegacyJournalError("legacy predecessor evidence must be a retained World checkpoint copy")
            replay_base, predecessor_identity = regular_input(predecessor, "legacy predecessor evidence")
            if hashlib.sha256(replay_base).hexdigest() != marker["previous"]:
                raise LegacyJournalError("legacy predecessor evidence does not match the recorded predecessor")
        if records == 0 or hashlib.sha256(raw).hexdigest() != marker["journal"]:
            raise LegacyJournalError("legacy compaction journal does not match the complete recorded chain")
    try:
        parse_save(replay_base)
        for line in raw.split(b"\n")[:-1]:
            parse_save(line)  # strict UTF-8, no duplicate JSON object keys
    except (ValueError, RecursionError):
        raise LegacyJournalError("legacy base or journal contains invalid or duplicate JSON") from None

    decoder = Path(__file__).resolve().with_name("replay-legacy-v3-journal.mjs")
    command = ["node", "--max-old-space-size=256", str(decoder)]
    if marker is not None:
        command.append("--compaction-predecessor-record-limit")
    elif forward_clock:
        command.append("--resumed-forward-clock")
    decoded = subprocess.run(
        command,
        input=struct.pack("<I", len(replay_base)) + replay_base + raw,
        capture_output=True, check=False, timeout=20,
        env={key: value for key, value in os.environ.items()
             if not key.upper().startswith("NODE_")},
    )
    if decoded.returncode or not 0 < len(decoded.stdout) <= MAX_JSON:
        reason = decoded.stderr.decode("utf-8", errors="replace").strip()
        if re.fullmatch(r"legacy journal [a-zA-Z0-9 ,;-]{1,125}", reason):
            raise LegacyJournalError(reason)
        raise LegacyJournalError("legacy journal decoder did not complete successfully")
    guard_pair()
    if file_identity(source.lstat()) != identity or file_identity(sidecar.lstat()) != journal_identity:
        raise LegacyJournalError("legacy base or journal changed during replay")
    if marker is not None:
        if file_identity(compact.lstat()) != marker_identity:
            raise LegacyJournalError("legacy compaction intent changed during replay")
        if hashlib.sha256(decoded.stdout).hexdigest() != marker["next"]:
            raise LegacyJournalError("legacy compaction replay does not match the recorded successor")
        if predecessor is not None:
            if file_identity(predecessor.lstat()) != predecessor_identity:
                raise LegacyJournalError("legacy predecessor evidence changed during replay")
            if decoded.stdout != data:
                raise LegacyJournalError("legacy compaction replay does not reproduce the published successor")
    if evidence is not None:
        # Fingerprint exactly the buffers used in the verified operation,
        # without reopening inputs or allowing paths to become pin labels.
        contents = {"base": data, "journal": raw, "materialized": decoded.stdout}
        mode = "verified_frozen_pair"
        if marker is not None:
            contents["intent"] = marker_bytes
            mode = "verified_predecessor_materialization"
        if predecessor is not None:
            contents["predecessor"] = replay_base
            mode = "verified_published_successor"
        evidence.update(schema="simumonde-legacy-journal-pins-v1", evidence=mode, records=records,
                        sha256={key: hashlib.sha256(value).hexdigest() for key,value in contents.items()})
    return decoded.stdout, records


class LegacySourceClassificationError(ValueError):
    """The selected historical envelope cannot be classified safely."""


CLASSIC_COLUMNS = set("x y goalX goalY health energy hunger jobs state agentIds wallet".split())
SOCIAL_COLUMNS = set("homeX homeY social activity nextDecision lastUpdate employer hungerAcc energyAcc socialAcc".split())
ROUTE_COLUMNS = set("routeCount routeCursor routeNodes workSeconds".split())
ALL_COLUMNS = CLASSIC_COLUMNS | SOCIAL_COLUMNS | ROUTE_COLUMNS
DIGEST = re.compile(r"[a-f0-9]{64}")


def digest(value):
    return type(value) is str and DIGEST.fullmatch(value) is not None


def finite_number(value):
    return ((type(value) is int and -MAX_SAFE <= value <= MAX_SAFE)
            or (type(value) is float and math.isfinite(value)))


class LegacyReceiptError(ValueError):
    """Receipt handoff is not supported by the native seed command owners."""

    def __init__(self, message, retained=None):
        super().__init__(message)
        self.retained = retained


def legacy_receipt_count(document):
    if "commandReceipts" not in document:
        return 0
    receipts = document["commandReceipts"]
    if not isinstance(receipts, list) or len(receipts) > 1024:
        raise LegacyReceiptError("historical command receipt envelope is malformed or exceeds 1024 records")
    seen = set()
    for row in receipts:
        if (not isinstance(row, list) or len(row) != 3 or type(row[0]) is not str
                or re.fullmatch(r"[a-zA-Z0-9_-]{16,128}", row[0]) is None
                or row[0] in seen or not digest(row[1])
                or not isinstance(row[2], dict) or row[2].get("ok") is not True):
            raise LegacyReceiptError("historical command receipt envelope is malformed")
        seen.add(row[0])
    return len(receipts)


def require_native_seed_receipt_handoff(document):
    retained = legacy_receipt_count(document)
    if retained:
        raise LegacyReceiptError(
            "historical command receipts retained; native continuation cannot preserve their idempotency",
            retained=retained,
        )


def known_world_shape(document, version):
    count = uint(document["capacity"], "capacity")
    if not 1 <= count <= MAX_AGENTS:
        raise LegacySourceClassificationError("legacy population is outside the classifier bound")
    core_fields = ("time", "tickCount", "playerX", "playerY", "treasury", "food",
                   "medicine", "production", "treated", "farmYield")
    if not all(finite_number(document.get(field)) for field in core_fields):
        raise LegacySourceClassificationError("legacy World is missing bounded numeric core fields")
    columns = obj(document["arrays"], "arrays")
    needed = CLASSIC_COLUMNS | (SOCIAL_COLUMNS if version >= 2 else set())
    if version >= 3:
        needed |= ROUTE_COLUMNS
    if not needed <= columns.keys() <= ALL_COLUMNS:
        raise LegacySourceClassificationError("resident columns do not match the declared legacy version")
    for field in columns:
        values = columns[field]
        length = 12 * count if field == "routeNodes" else count
        if not isinstance(values, list) or len(values) != length or not all(map(finite_number, values)):
            raise LegacySourceClassificationError("resident column lengths or numeric values are invalid")
    return legacy_receipt_count(document)


# Top-level World keys observed in the pinned v0.4.126 serializer.
# Keep this set in sync with the archive-backed catalog; these are known
# input keys, not a list of fields preserved by the neutral cut.
NEUTRAL_V3_WORLD_KEYS = frozenset("""
activeMod admissionWaiting arrays businessCash capacity capacityOverrides causalEvents
causalSeq centralDistressCycles centralSuspended closedRoads dissolvedFirms
eastDistressCycles eastSuspended eastWageArrears eastWageCursor essentialAidSpent events
externalRevenue extraMarketAccounts farmStock farmYield food foodAidSpent foodPrice
foodRescueSpent householdTransfers householdTrust lastEconomyAt ledger ledgerSeq
legacyWageArrears legacyWageCursor liquidatingFirms liquidationLosses medicine modName
paused playerX playerY production publicBudgetDay routesBuilt runningCosts sales seed
serviceWaiting speed supplyBlockedPeriods supplyCause taxDay taxRevenue temperature
tickCount time treasury treated v wageRemainders wagesPaid weather
""".split())
NEUTRAL_V3_WORLD_KEYS |= {"commandReceipts"}


def neutral_projection_blockers(document):
    """Report only fixed labels, not mod contents or purported executable code."""
    blockers = []
    if document.get("v") == 3 and not document.keys() <= NEUTRAL_V3_WORLD_KEYS:
        # Never echo an unreviewed name or its values in an operator report.
        blockers.append("unrecognized-historical-world-field")
    if document.get("activeMod") is not None or document.get("modName", "") != "":
        blockers.append("declared-historical-mod")
    # Some archived saves preserve a non-default effect without activeMod.
    # A neutral projection cannot promise to resume that state.
    if not finite_number(document.get("farmYield")) or document["farmYield"] != 1:
        blockers.append("nondefault-historical-domain-effect")
    return blockers


NAVIGATION_ROAD_NODES = 14
NAVIGATION_ROAD_EDGES = frozenset(((0, 1), (1, 2), (2, 3), (3, 4), (5, 6), (6, 7),
                                   (7, 8), (8, 9), (1, 6), (2, 7), (3, 8),
                                   (1, 10), (6, 11), (3, 12), (8, 13)))


def navigation_closure_pairs(raw):
    if (type(raw) is not list or len(raw) > len(NAVIGATION_ROAD_EDGES)
            or any(type(key) is not int or not 0 <= key < NAVIGATION_ROAD_NODES**2 for key in raw)):
        raise ValueError("invalid bounded closure list")
    pairs = [divmod(key, NAVIGATION_ROAD_NODES) for key in raw]
    if len(set(pairs)) != len(pairs) or any(pair not in NAVIGATION_ROAD_EDGES for pair in pairs):
        raise ValueError("unsupported closed road")
    return sorted(pairs)


def stationary_early_navigation_blockers(document, version, *, reader_motion=False,
                                         reader_road_cut=False, reader_road_admission_cut=False):
    """Fixed scope labels for the narrow early-navigation handoff."""
    if type(document.get("v")) is not int or document["v"] != version or version not in (1, 2):
        return ["version-mismatch"]
    if sum((reader_motion, reader_road_cut, reader_road_admission_cut)) > 1:
        return ["ambiguous-early-profile"]
    if (reader_motion or reader_road_cut or reader_road_admission_cut) and version != 2:
        return ["motion-requires-v2-reader"]
    known_world_shape(document, version)
    arrays = document["arrays"]
    expected = CLASSIC_COLUMNS | (SOCIAL_COLUMNS if version == 2 else set())
    labels = neutral_projection_blockers(document)
    if "commandReceipts" in document:
        labels.append("backend-receipt-envelope")
    if arrays.keys() != expected:
        labels.append("ambiguous-resident-columns")
    if any((state != 0 or x != gx or y != gy) and not (
            (reader_motion or reader_road_cut or reader_road_admission_cut) and state == 1 and (x != gx or y != gy))
            for state, x, y, gx, gy in zip(
            arrays["state"], arrays["x"], arrays["y"], arrays["goalX"], arrays["goalY"], strict=True)):
        labels.append("nonstationary-resident")
    if (document.get("extraMarketAccounts", []) != []
            or any(document.get(key, False) is not False for key in ("centralSuspended", "eastSuspended"))
            or any(key in document for key in ("places", "occupancyPlaces", "layout", "layoutId"))):
        labels.append("unsupported-base-geometry")
    if reader_motion and any(document.get(key, []) != [] for key in (
            "closedRoads", "capacityOverrides", "admissionWaiting")):
        labels.append("alternate-topology-or-admission")
    if reader_road_cut or reader_road_admission_cut:
        if not any(state == 1 for state in arrays["state"]):
            labels.append("missing-moving-resident")
        if reader_road_admission_cut:
            if not document.keys() <= NEUTRAL_V3_WORLD_KEYS:
                labels.append("unrecognized-historical-world-field")
            if document.get("serviceWaiting", []) != []:
                labels.append("unsupported-service-queue")
            limits = document.get("capacityOverrides")
            queues = document.get("admissionWaiting")
            if (type(limits) is not list or not limits or type(queues) is not list
                    or not any(type(row) is list and len(row) == 2 and type(row[1]) is list
                               and row[1] for row in queues)):
                labels.append("missing-capacity-and-waiting-state")
        elif any(document.get(key, []) != [] for key in ("capacityOverrides", "admissionWaiting")):
            labels.append("unsupported-admission-state")
        try:
            if not navigation_closure_pairs(document.get("closedRoads", [])):
                labels.append("missing-closed-road")
        except ValueError:
            labels.append("unsupported-closed-road")
    return labels


def observed_compaction_marker(info):
    if len(info) > 1024:
        raise LegacySourceClassificationError("legacy compaction marker exceeds its shape bound")
    marker = parse_save(info)
    if set(marker) != {"previous", "next", "journal"} or not all(map(digest, marker.values())):
        raise LegacySourceClassificationError("legacy compaction marker shape is invalid")
    return marker


def observed_journal_fragment(raw):
    """Observe adjacent record links only; do not hash, replay or trust a base."""
    if raw and not raw.endswith(b"\n"):
        raise LegacySourceClassificationError("journal fragment has an incomplete line")
    count = raw.count(b"\n")
    if count > MAX_JOURNAL_RECORDS:
        raise LegacySourceClassificationError("journal fragment exceeds the bounded record limit")
    coverage = "empty"
    prior = None
    for line in raw.split(b"\n")[:-1]:
        item = parse_save(line)
        if (set(item) != {"seq", "prev", "delta", "hash"}
                or not digest(item["prev"]) or not digest(item["hash"])
                or not isinstance(item["delta"], dict)):
            raise LegacySourceClassificationError("journal fragment has an invalid record envelope")
        seq = item["seq"]
        # The historical producer stores sequence as a JS Number. Reject
        # booleans, floats and outside its exact integer range.
        if type(seq) is not int or not 1 <= seq <= 2**53 - 1:
            raise LegacySourceClassificationError("journal fragment sequence is not a positive safe integer")
        if prior is None:
            coverage = "starts-at-one" if seq == 1 else "retained-suffix"
        else:
            prior_seq, prior_hash = prior
            if seq != prior_seq + 1:
                raise LegacySourceClassificationError("journal fragment has noncontiguous record sequence")
            if item["prev"] != prior_hash:
                raise LegacySourceClassificationError("journal fragment has an adjacent predecessor mismatch")
        prior = (seq, item["hash"])
    return count, coverage


def historical_classification(source, browser_slot_value=False, *, expect_input_sha256=None):
    """Classify an envelope only. Do not execute it, replay records or migrate state."""
    report = {"schema": "simumonde-legacy-source-classification-v1",
              "proof": "envelope_and_local_sidecars_only"}
    code = 2

    def result(kind, disposition, reason, **observed):
        report.update(format=kind, disposition=disposition, reason=reason, **observed)

    try:
        # This command reads the selected regular file and, for a known
        # World envelope only, its exact standard companions. It never
        # trusts a path recorded by input JSON or touches a live browser.
        raw, identity = regular_input(source, "legacy classification input")
        if file_identity(source.lstat()) != identity:
            raise LegacySourceClassificationError("classification input changed during reading")
        if expect_input_sha256 is not None:
            if not digest(expect_input_sha256) or not hmac.compare_digest(
                    hashlib.sha256(raw).hexdigest(), expect_input_sha256):
                raise LegacySourceClassificationError("input does not match the expected SHA-256")
            report["input_sha256_matched"] = True
        if browser_slot_value:
            report["declared_browser_slot"] = "simumonde-save-v1"

        if source.name.endswith(".compact"):
            observed_compaction_marker(raw)
            result("legacy_compaction_intent", "pending_compaction",
                   "intent is not a checkpoint; classify the frozen base with its original companions")
        elif source.name.endswith(".lock"):
            result("legacy_writer_lock_marker", "not_a_save",
                   "an advisory lock marker is not a save or proof that a writer is active")
        elif re.search(r"\.new-[0-9]+$", source.name):
            result("legacy_unpublished_stage", "not_a_published_save",
                   "staged names are never promoted by the classifier")
        elif source.name.endswith(".journal"):
            count, coverage = observed_journal_fragment(raw)
            result("legacy_journal_fragment", "requires_base_and_verified_replay",
                   "only internal sequence and adjacent digest labels checked; no base or record digests verified",
                   records=count, coverage=coverage)
        elif raw[:8] in (b"SMCMIT01", b"SMCMIT02"):
            result("native_command_checkpoint", "use_native_owner",
                   "magic only; the native owning CLI must check payload, version and integrity",
                   envelope_version=int(raw[6:8]))
        else:
            document = parse_save(raw)
            if set(document) == {"simumonde-save-v1"}:
                if type(document["simumonde-save-v1"]) is not str:
                    raise LegacySourceClassificationError("browser export wrapper must hold a text slot value")
                result("browser_storage_export_wrapper", "extract_slot_value",
                       "the outer key is a browser export wrapper, not World JSON")
            else:
                version = document.get("v")
                if type(version) is not int or version not in (1, 2, 3):
                    raise LegacySourceClassificationError("unknown or absent World save version")
                receipt_count = known_world_shape(document, version)
                kind = f"legacy_world_v{version}"
                if browser_slot_value and "commandReceipts" in document:
                    raise LegacySourceClassificationError("declared browser slot value carries backend-only receipts")
                if "commandReceipts" in document:
                    report["backend_receipts_present"] = True
                    report["retained_receipt_count"] = receipt_count

                base = source.name
                journal = source.with_name(base + ".journal")
                intent = source.with_name(base + ".compact")
                lock = source.with_name(base + ".lock")
                with frozen_legacy_marker(lock) as verify_lock:
                    if sidecar_exists(intent):
                        intent_bytes, intent_id = regular_input(intent, "legacy compaction intent")
                        marker = observed_compaction_marker(intent_bytes)
                        base_hash = hashlib.sha256(raw).hexdigest()
                        matching = [key for key in ("previous", "next") if base_hash == marker[key]]
                        base_relation = "and_".join(matching) or "unknown"
                        journal_relation = "absent"
                        if sidecar_exists(journal):
                            journal_bytes, journal_id = regular_input(journal, "legacy journal")
                            journal_relation = ("matches" if hashlib.sha256(journal_bytes).hexdigest()
                                                == marker["journal"] else "not_matched")
                            if file_identity(journal.lstat()) != journal_id:
                                raise LegacySourceClassificationError("legacy journal changed during classification")
                        if file_identity(intent.lstat()) != intent_id:
                            raise LegacySourceClassificationError("compaction marker changed during classification")
                        result(kind, "pending_compaction", "the classifier never repairs or selects a compaction owner",
                               raw_base_matches=base_relation, raw_journal_matches=journal_relation)
                    elif version < 3:
                        blockers = stationary_early_navigation_blockers(document, version)
                        if browser_slot_value:
                            blockers.append("declared-browser-slot")
                        if sidecar_exists(journal):
                            blockers.append("sibling-journal-present")
                        if (blockers == ["nonstationary-resident"] and version == 2
                                and not stationary_early_navigation_blockers(document, version, reader_motion=True)):
                            result(kind, "candidate_v2_reader_motion_check",
                                   "only an exact-source native preflight can verify this narrow projection",
                                   early_navigation_version=2, next_check="exact-source-preflight",
                                   full_world_import=False)
                            code = 0
                        elif (blockers == ["nonstationary-resident"] and version == 2
                              and not stationary_early_navigation_blockers(document, version, reader_road_cut=True)):
                            result(kind, "candidate_v2_reader_road_cut",
                                   "only an exact-source native preflight can verify the retained closure cut",
                                   early_navigation_version=2, next_check="exact-source-preflight",
                                   full_world_import=False)
                            code = 0
                        elif (blockers == ["nonstationary-resident"] and version == 2
                              and not stationary_early_navigation_blockers(document, version,
                                                                           reader_road_admission_cut=True)):
                            result(kind, "candidate_v2_reader_road_admission_cut",
                                   "only an exact-source native preflight can verify the retained closure and admission cut",
                                   early_navigation_version=2, next_check="exact-source-preflight",
                                   full_world_import=False)
                            code = 0
                        elif blockers:
                            result(kind, "archived_reader_only",
                                   "outside the supported stationary early-navigation check",
                                   early_navigation_blockers=blockers,
                                   full_world_import=False)
                        else:
                            result(kind, "candidate_stationary_navigation_check",
                                   "only an exact-source native preflight can verify this narrow projection",
                                   early_navigation_version=version,
                                   next_check="exact-source-preflight",
                                   full_world_import=False)
                            code = 0
                    elif sidecar_exists(journal):
                        result(kind, "requires_verified_replay",
                               "the selected base alone is not authoritative with a sibling journal")
                    elif receipt_count:
                        result(kind, "receipt_handoff_unsupported",
                               "native continuation cannot preserve retained historical command idempotency")
                    else:
                        blockers = neutral_projection_blockers(document)
                        if blockers:
                            report["neutral_projection_blockers"] = blockers
                        result(kind, "candidate_typed_compatibility_check",
                               "no companion observed; envelope shape does not prove provenance or typed compatibility")
                        code = 0
                    verify_lock()
                    if file_identity(source.lstat()) != identity:
                        raise LegacySourceClassificationError("legacy base changed during classification")
                    if code == 0 and (sidecar_exists(intent) or sidecar_exists(journal)):
                        raise LegacySourceClassificationError("legacy sidecar appeared during classification")
    except (LegacyJournalError, LegacyReceiptError, LegacySourceClassificationError) as error:
        # Only fixed diagnostic vocabulary, never paths, identifiers or saved values.
        result(report.get("format", "unclassified"), "refused", str(error))
        code = 2
    except (OSError, ValueError, KeyError, TypeError, RecursionError):
        result("unclassified", "refused", "input is unavailable, malformed or outside the bounded envelope")
        code = 2

    return code, report


def classify_historical(source, browser_slot_value=False):
    code, report = historical_classification(source, browser_slot_value)
    print(json.dumps(report, sort_keys=True, ensure_ascii=True, separators=(",", ":")))
    return code


class LegacyCapturePinError(ValueError):
    """Caller-supplied evidence does not bind this capture."""


def require_observed_pins(pins_path, captured):
    try:
        helper = runpy.run_path(str(Path(__file__).resolve().with_name("legacy-journal-pins.py")))
        raw, identity = regular_input(pins_path, "trusted journal pins", limit=helper["MAX_PIN_BYTES"])
        if file_identity(pins_path.lstat()) == identity and helper["match_pins"](raw, captured):
            return
    except (OSError, ValueError, KeyError, TypeError, RecursionError):
        pass
    raise LegacyCapturePinError("required capture pins did not verify")


def captured_native_source(source, journal, compaction, predecessor, *, capture_pins=None, base_pin=None,
                           evidence_out=None):
    if evidence_out is not None and (type(evidence_out) is not dict or evidence_out
                                     or (capture_pins is None and base_pin is None)):
        raise LegacyCapturePinError("source binding requires separately verified pins")
    if base_pin is not None and (
            not digest(base_pin) or any(value is not None for value in (journal, compaction, predecessor, capture_pins))):
        raise LegacyCapturePinError("required bare checkpoint pin is invalid for this source")
    observed = {} if capture_pins is not None else None
    data, records = historical_source(source, journal, compaction, predecessor, evidence=observed)
    if capture_pins is not None:
        require_observed_pins(capture_pins, observed)
    if base_pin is not None and hashlib.sha256(data).hexdigest() != base_pin:
        raise LegacyCapturePinError("required bare checkpoint pin did not verify")
    if evidence_out is not None:
        # Never populate on failure, or reopen a source after its pin was verified.
        if observed is not None:
            evidence_out.update(observed)
        else:
            evidence_out.update(schema="simumonde-legacy-bare-source-v1", evidence="verified_bare",
                                sha256={"base": base_pin, "materialized": base_pin})
    # This is the verified in-memory buffer; callers must not reopen paths.
    return data, records


def audit_legacy_journal(source, journal, compaction=None, predecessor=None, expected=None,
                         *, emit_pins=False, pins_path=None):
    """Report one frozen historical verification with no native import or writes."""
    report = {
        "schema": "simumonde-legacy-journal-audit-v1",
        "scope": "v0.4.126-frozen-journal",
        "status": "refused",
        "native_compatibility": "not-assessed",
        "publishes_state": False,
    }
    code = 2
    stage = "capture_and_replay"
    try:
        # Keep the existing capture/compaction authority and bounds. The
        # replayed World is deliberately kept in memory and never emitted.
        pins = {} if emit_pins or pins_path is not None else None
        data, records = historical_source(source, journal, compaction, predecessor, evidence=pins)
        stage = "result_shape"
        document = parse_save(data)
        if type(document.get("v")) is not int or document["v"] != 3 or records is None:
            raise LegacyJournalError("verified replay did not provide a supported v3 envelope")
        receipt_count = known_world_shape(document, 3)
        if expected is not None:
            stage = "expected_bytes"
            snapshot, identity = regular_input(expected, "expected materialized checkpoint")
            if file_identity(expected.lstat()) != identity or snapshot != data:
                raise LegacyJournalError("expected materialized checkpoint does not match replayed bytes")
        if pins_path is not None:
            stage = "expected_pins"
            require_observed_pins(pins_path, pins)
        mode = "verified_frozen_pair"
        if compaction is not None:
            mode = "verified_published_successor" if predecessor is not None else "verified_predecessor_materialization"
        report.update(status="verified", evidence=mode, records=records,
                      retained_receipt_count=receipt_count, expected_bytes_matched=expected is not None)
        if emit_pins:
            report["pins"] = pins
        if pins_path is not None:
            report["expected_pins_matched"] = True
        code = 0
    except (OSError, subprocess.TimeoutExpired):
        report.update(status="unavailable", reason=stage)
    except (ValueError, KeyError, TypeError, RecursionError, struct.error):
        # Error text from Node, parser, and path exceptions is intentionally
        # not returned; diagnostics do not disclose input values or names.
        report.update(reason=stage)
    print(json.dumps(report, sort_keys=True, ensure_ascii=True, separators=(",", ":")))
    return code


__all__ = (
    "MAX_JSON",
    "MAX_JOURNAL_RECORDS",
    "MAX_PREDECESSOR_RECORDS",
    "MAX_AGENTS",
    "MAX_SAFE",
    "unique_object",
    "nonstandard_constant",
    "obj",
    "sequence",
    "uint",
    "parse_save",
    "LegacyJournalError",
    "file_identity",
    "regular_input",
    "sidecar_exists",
    "frozen_legacy_marker",
    "historical_source",
    "capture_legacy_pair",
    "LegacySourceClassificationError",
    "CLASSIC_COLUMNS",
    "SOCIAL_COLUMNS",
    "ROUTE_COLUMNS",
    "ALL_COLUMNS",
    "DIGEST",
    "digest",
    "finite_number",
    "LegacyReceiptError",
    "legacy_receipt_count",
    "require_native_seed_receipt_handoff",
    "known_world_shape",
    "observed_compaction_marker",
    "observed_journal_fragment",
    "classify_historical",
    "historical_classification",
    "LegacyCapturePinError",
    "require_observed_pins",
    "captured_native_source",
    "audit_legacy_journal",
)
