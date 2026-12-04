#!/usr/bin/env python3
"""Read only the economic projection of a legacy World.serialize() v3 JSON."""
import argparse
from contextlib import contextmanager
import hashlib
import json
import math
import os
from pathlib import Path
import re
import runpy
import stat
import struct
import subprocess
import sys

MAX_JSON = 16 * 1024 * 1024
MAX_JOURNAL_RECORDS = 63
MAX_PREDECESSOR_RECORDS = 64
MAX_AGENTS = 100_000
MAX_SAFE = 9_007_199_254_740_991
MAX_JOINED_TIME = MAX_SAFE / 8  # exact native MobilityWorld/fiscal alignment bound
MAGIC = b"SMEV3P01"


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
    return (info.st_dev, info.st_ino, info.st_size, info.st_mtime_ns, info.st_ctime_ns)


def regular_input(path, label, *, limit=MAX_JSON):
    before = path.lstat()
    if not stat.S_ISREG(before.st_mode):
        raise LegacyJournalError(f"{label} must be a regular, non-symlink file")
    flags = os.O_RDONLY | getattr(os, "O_NOFOLLOW", 0) | getattr(os, "O_NONBLOCK", 0)
    flags |= getattr(os, "O_BINARY", 0)
    with os.fdopen(os.open(path, flags), "rb") as stream:
        current = os.fstat(stream.fileno())
        if not stat.S_ISREG(current.st_mode) or file_identity(current) != file_identity(before):
            raise LegacyJournalError(f"{label} changed before reading")
        data = stream.read(limit + 1)
        if len(data) > limit:
            bound = "16 MiB" if limit == MAX_JSON else "its declared input bound"
            raise LegacyJournalError(f"{label} exceeds {bound}")
        if file_identity(os.fstat(stream.fileno())) != file_identity(before):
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


def capture_legacy_pair(source, journal, compaction, predecessor, verify_lock, *, evidence=None):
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


def classify_historical(source, browser_slot_value=False):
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
                        result(kind, "archived_reader_only",
                               "recognized historical reader version; no native legacy importer for this version")
                    elif sidecar_exists(journal):
                        result(kind, "requires_verified_replay",
                               "the selected base alone is not authoritative with a sibling journal")
                    elif receipt_count:
                        result(kind, "receipt_handoff_unsupported",
                               "native continuation cannot preserve retained historical command idempotency")
                    else:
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

    print(json.dumps(report, sort_keys=True, ensure_ascii=True, separators=(",", ":")))
    return code


def projection(doc):
    version = uint(doc["v"], "v")
    count = uint(doc["capacity"], "capacity")
    if version != 3 or not 1 <= count <= MAX_AGENTS:
        raise ValueError("expected legacy save version 3 and supported capacity")
    business = sequence(doc["businessCash"], "businessCash", 4)
    if len(business) != 4:
        raise ValueError("businessCash must contain exactly four balances")
    base = [version, count, uint(doc["treasury"], "treasury")]
    base += [uint(value, "businessCash") for value in business]
    for key in ("food", "foodPrice", "farmStock", "sales", "wagesPaid", "ledgerSeq"):
        base.append(uint(doc[key], key))
    out = bytearray(MAGIC)
    out.extend(struct.pack("<13Q", *base))

    extra = sequence(doc.get("extraMarketAccounts", []), "extraMarketAccounts", 1)
    out.append(len(extra))
    if extra:
        east = obj(extra[0], "extraMarketAccounts[0]")
        if east["id"] != "market-east":
            raise ValueError("unsupported extra market identity")
        out.extend(struct.pack("<3Q", *(uint(east[k], f"market-east.{k}")
                                        for k in ("stock", "cash", "price"))))

    legacy = sequence(doc["legacyWageArrears"], "legacyWageArrears", 3 * count)
    eastern = sequence(doc["eastWageArrears"], "eastWageArrears", count)
    wallets = sequence(obj(doc["arrays"], "arrays")["wallet"], "arrays.wallet", count)
    if len(wallets) != count:
        raise ValueError("arrays.wallet length differs from capacity")
    out.extend(struct.pack("<2I", len(legacy), len(eastern)))
    for field, claims in (("legacyWageArrears", legacy), ("eastWageArrears", eastern)):
        for pair in claims:
            if len(sequence(pair, field, 2)) != 2:
                raise ValueError(f"{field} row must contain exactly a key and an amount")
            out.extend(struct.pack("<2Q", uint(pair[0], field), uint(pair[1], field)))
    for wallet in wallets:
        out.extend(struct.pack("<Q", uint(wallet, "arrays.wallet")))
    return out


PAIRED_WORLD_FIELDS = set((
    "activeMod admissionWaiting arrays businessCash capacity capacityOverrides causalEvents causalSeq "
    "centralDistressCycles centralSuspended closedRoads commandReceipts dissolvedFirms "
    "eastDistressCycles eastSuspended eastWageArrears eastWageCursor essentialAidSpent events "
    "externalRevenue extraMarketAccounts farmStock farmYield food foodAidSpent foodPrice foodRescueSpent "
    "householdTransfers householdTrust lastEconomyAt ledger ledgerSeq legacyWageArrears legacyWageCursor "
    "liquidatingFirms liquidationLosses medicine modName paused playerX playerY production publicBudgetDay "
    "routesBuilt runningCosts sales seed serviceWaiting speed supplyBlockedPeriods supplyCause "
    "taxDay taxRevenue temperature tickCount time treasury treated v wageRemainders wagesPaid weather"
).split())


# Audited archived row aliases, not guesses from account names or the
# resident's current job. Codes carry both branch and posting type.
PAIRED_LEDGER_CODES = {
    ("achat alimentaire", "habitant", "marché"): 1,
    ("achat alimentaire", "habitant", "market-east"): 2,
    ("salaire", "entreprise:3", "habitant"): 3,
    ("salaire", "market-east", "habitant"): 4,
    ("approvisionnement alimentaire", "marché", "ferme"): 5,
    ("approvisionnement alimentaire", "market-east", "ferme"): 6,
}


def paired_ledger_rows(doc, time, count, *, spent_aid=False):
    """Project only a complete, unambiguous archived two-market ledger."""
    rows = sequence(doc["ledger"], "paired historical ledger", 96)
    if uint(doc["ledgerSeq"], "historical ledger sequence") != len(rows):
        raise ValueError("paired cash seed requires the full retained historical ledger from sequence 1")
    proof = []
    previous_time = -1
    sales = wages = aid_total = 0
    pending_aid = None
    for sequence_number, value in enumerate(rows, 1):
        row = obj(value, "historical paired ledger row")
        if set(row) != {"seq", "t", "from", "to", "amount", "reason", "agent"}:
            raise ValueError("paired cash seed refuses an unknown historical ledger row shape")
        if uint(row["seq"], "historical row sequence") != sequence_number:
            raise ValueError("paired historical ledger sequence is missing, duplicated or reordered")
        instant = uint(row["t"], "historical row time")
        if not previous_time <= instant <= time:
            raise ValueError("paired historical ledger times are not ordered within the saved world")
        previous_time = instant
        owner = tuple(row[field] for field in ("reason", "from", "to"))
        code = PAIRED_LEDGER_CODES.get(owner) if all(type(field) is str for field in owner) else None
        amount = uint(row["amount"], "historical row amount")
        agent = uint(row["agent"], "historical row agent")
        if spent_aid and owner == ("aide alimentaire", "trésor", f"habitant:{agent}"):
            code = 7
        if pending_aid is not None:
            if code not in (1, 2) or (instant, agent) != pending_aid[:2] or amount < pending_aid[2]:
                raise ValueError("historical food aid must immediately fund a matching outlet sale")
            pending_aid = None
        if code is None:
            raise ValueError("paired cash seed refuses an ambiguous or unsupported historical ledger posting")
        if code == 7 and 1 <= amount <= 4 and 1 <= agent <= count:
            pending_aid = (instant, agent, amount)
            aid_total += amount
        elif code in (1, 2) and 2 <= amount <= 4 and 1 <= agent <= count:
            sales += 1
        elif code in (3, 4) and 1 <= amount <= 65535 and 1 <= agent <= count:
            wages += amount
        elif not (code in (5, 6) and 1 <= amount <= 20_000 and agent == 0):
            raise ValueError("paired historical ledger amount or agent does not fit its posting type")
        proof.append((sequence_number, instant, amount, agent, code))
    if pending_aid is not None:
        raise ValueError("historical food aid lacks a matching outlet sale")
    if spent_aid and (not 1 <= aid_total <= 120 or aid_total != doc["foodAidSpent"]):
        raise ValueError("historical food-aid spending does not reconcile with the complete paired ledger")
    if sales != uint(doc["sales"], "historical global sales"):
        raise ValueError("historical global sales do not reconcile with the complete paired ledger")
    if wages != uint(doc["wagesPaid"], "historical global wages"):
        raise ValueError("historical global wages do not reconcile with the complete paired ledger")
    return proof


def paired_cash_frame(doc, base, *, public_aid=False, households=False, required_closed=None, waiting=False, spent_aid=False, production=False):
    require_native_seed_receipt_handoff(doc)
    known_world_shape(doc, 3)
    if not doc.keys() <= PAIRED_WORLD_FIELDS:
        raise ValueError("paired cash seed refuses unknown World fields")
    extra = sequence(doc.get("extraMarketAccounts", []), "extraMarketAccounts", 1)
    if len(extra) != 1 or set(obj(extra[0], "East market")) != {"id", "cash", "stock", "price"}:
        raise ValueError("paired cash seed needs the exact Central and East market account shapes")
    if extra[0]["id"] != "market-east":
        raise ValueError("paired cash seed needs an explicit East market account")

    for field in ("treasury", "externalRevenue", "runningCosts",
                  "taxRevenue", "taxDay", "publicBudgetDay", "householdTransfers", "foodAidSpent",
                  "foodRescueSpent", "centralDistressCycles", "eastDistressCycles", "production", "treated"):
        recorded = uint(doc[field], field)
        if recorded and not (public_aid and field == "treasury" or spent_aid and field == "foodAidSpent"
                             or production and field == "production"):
            raise ValueError(f"paired seed cannot reconstruct nonzero historical {field}")
    aid = sequence(doc["essentialAidSpent"], "essentialAidSpent", 2)
    if (len(aid) != 2 or any(uint(amount, "essential aid amount") for amount in aid)
            or doc["businessCash"][2] != 0):
        raise ValueError("paired cash seed cannot carry public aid or Clinic cash")
    for field in ("liquidatingFirms", "dissolvedFirms", "liquidationLosses",
                  "wageRemainders", "admissionWaiting") + (() if waiting else ("serviceWaiting",)):
        if doc[field] != []:
            raise ValueError(f"paired cash seed cannot carry historical {field}")
    if (doc["centralSuspended"] is not False or doc["eastSuspended"] is not False
            or (not production and (doc["modName"] != "" or doc["activeMod"] is not None))
            or doc["paused"] is not False or type(doc["speed"]) is not int or doc["speed"] != 1):
        raise ValueError("paired cash seed refuses suspension, mods, pause or nondefault playback")
    if not production and (type(doc["farmYield"]) not in (int, float) or doc["farmYield"] != 1):
        raise ValueError("paired cash seed cannot carry a modified farm yield")

    count = uint(doc["capacity"], "capacity")
    time = uint(doc["time"], "time")
    last = uint(doc["lastEconomyAt"], "lastEconomyAt")
    if not 0 <= time - last < 300 or time >= 86_400:
        raise ValueError("paired cash seed needs an integral first-day market phase with no missed period")
    blocked = uint(doc["supplyBlockedPeriods"], "supplyBlockedPeriods")
    raw_cursors = sequence(doc["legacyWageCursor"], "legacyWageCursor", 4)
    if len(raw_cursors) != 4:
        raise ValueError("paired cash seed requires the complete historical wage cursor row")
    cursors = [uint(x, "legacy wage cursor") for x in raw_cursors]
    east_cursor = uint(doc["eastWageCursor"], "eastWageCursor")
    if cursors[:3] != [0, 0, 0] or cursors[3] >= count or east_cursor >= count:
        raise ValueError("paired cash seed cannot carry unowned or out-of-range wage cursors")
    for key, _ in doc["legacyWageArrears"]:
        if uint(key, "legacy wage claim key") // count != 3:
            raise ValueError("paired cash seed refuses claims owned by a nonmarket debtor")

    place_bits = {"farm": 1, "market": 2, "market-east": 4}
    open_bits = 7
    for row in sequence(doc["capacityOverrides"], "capacityOverrides", 3):
        if not isinstance(row, list) or len(row) != 2 or type(row[0]) is not str:
            raise ValueError("invalid paired cash capacity override row")
        bit = place_bits.get(row[0])
        if bit is None or not open_bits & bit or uint(row[1], "closure capacity") != 0:
            raise ValueError("paired cash seed only supports unique administrative zero-capacity closures")
        open_bits &= ~bit
    if required_closed is not None and open_bits & place_bits[required_closed]:
        raise ValueError(f"paired seed requires administrative zero capacity for {required_closed}")

    cols = doc["arrays"]
    assignments = bytearray()
    allowed = {(0, 0): 0, (1, 1): 1, (4, 4): 1, (2, 2): 2, (3, 3): 3, (3, 5): 5}
    for slot, (person, job, employer, work, activity) in enumerate(zip(
            cols["agentIds"], cols["jobs"], cols["employer"], cols["workSeconds"], cols["activity"])):
        if uint(person, "paired resident ID") != slot + 1:
            raise ValueError("paired cash seed requires stable ordered historical resident IDs")
        if work != 0 or uint(activity, "resident activity") not in (0, 2, 3, 4, 5, 6):
            raise ValueError("paired cash seed cannot carry active or unposted work")
        payer = allowed.get((uint(job, "resident job"), uint(employer, "resident employer")))
        if payer is None:
            raise ValueError("paired cash seed refuses a mismatched job and debtor")
        assignments.append(payer)

    roads = [uint(key, "closed road key") for key in sequence(doc["closedRoads"], "closedRoads", 15)]
    if len(set(roads)) != len(roads) or any(key >= 14 * 14 for key in roads):
        raise ValueError("paired cash seed refuses an invalid or duplicate closed road key")
    history = paired_ledger_rows(doc, time, count, spent_aid=spent_aid)
    if production:
        total = uint(doc["production"], "historical farm production")
        freight = sum(row[2] for row in history if row[4] in (5, 6))
        if (total != uint(doc["farmStock"], "historical farm stock") + freight
                or uint(doc["businessCash"][1], "historical farm cash") < freight
                or last < 28_800 or (last - 28_800) % 300):
            raise ValueError("historical farm production, freight or due phase does not reconcile")
    aid_extension = bytearray()
    if public_aid or households:
        if count % 2:
            raise ValueError("paired service seed needs complete historical household pairs")
        trust = sequence(doc["householdTrust"], "historical household trust", count // 2)
        if len(trust) != count // 2:
            raise ValueError("paired service seed needs the exact historical household trust column")
        trust = [uint(x, "household trust") for x in trust]
        hunger = [uint(x, "resident hunger") for x in cols["hunger"]]
        if any(x > 100 for x in trust + hunger):
            raise ValueError("paired service seed refuses hunger or trust above 100")
        aid_extension.extend(struct.pack("<Q", uint(doc["tickCount"], "saved tick")))
        if public_aid:
            aid_extension.extend(struct.pack("<4Q", doc["taxDay"], doc["taxRevenue"],
                                             doc["publicBudgetDay"], doc["foodAidSpent"]))
        aid_extension.extend(hunger)
        aid_extension.extend(trust)
    magic = (b"SMEV3D06" if spent_aid else b"SMEV3D03" if public_aid else b"SMEV3D04" if households
             else b"SMEV3D02" if history else b"SMEV3D01")
    frame = bytearray(magic)
    frame.extend(struct.pack("<I", len(base)))
    frame.extend(base)
    frame.extend(struct.pack("<5QBB", last, time, blocked, cursors[3], east_cursor, open_bits, len(roads)))
    if history or public_aid or households:
        frame.append(len(history))
    for road in roads:
        frame.extend(struct.pack("<H", road))
    frame.extend(assignments)
    for row in history:
        frame.extend(struct.pack("<QQQIB", *row))
    frame.extend(aid_extension)
    return frame


def paired_production_frame(doc, base, *, required_closed):
    cash = paired_cash_frame(doc, base, required_closed=required_closed, production=True)
    factor = doc["farmYield"]
    if not finite_number(factor) or not 0.5 <= factor <= 2:
        raise ValueError("unsupported historical farm yield")
    mod = doc["activeMod"]
    if mod is None:
        if doc["modName"] != "" or factor != 1:
            raise ValueError("historical farm yield lacks matching declarative metadata")
    else:
        def bounded_text(value, lo, hi):
            return type(value) is str and lo <= len(value.encode("utf-16-le")) // 2 <= hi

        mod = obj(mod, "historical farm mod")
        if (set(mod) != {"api", "id", "name", "version", "description", "economy"}
                or type(mod["api"]) is not int or mod["api"] != 1
                or not bounded_text(mod["id"], 1, 96)
                or re.fullmatch(r"[a-z][a-z0-9]*(?:[._-][a-z0-9]+)*", mod["id"]) is None
                or not bounded_text(mod["version"], 5, 32)
                or re.fullmatch(r"(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)", mod["version"]) is None
                or not bounded_text(mod["name"], 1, 64) or not mod["name"].strip()
                or mod["name"] != doc["modName"]
                or not bounded_text(mod["description"], 0, 512)):
            raise ValueError("unsupported historical farm mod identity or shape")
        economy = obj(mod["economy"], "historical farm mod economy")
        if (set(economy) != {"farm_yield_multiplier"}
                or not finite_number(economy["farm_yield_multiplier"])
                or economy["farm_yield_multiplier"] != factor):
            raise ValueError("historical farm mod does not prove only the saved yield")
    return b"SMEV3D07" + struct.pack("<Qd", doc["production"], factor) + cash


def paired_waiting_frame(doc, base, *, required_closed):
    cash = paired_cash_frame(doc, base, households=True,
                             required_closed=required_closed, waiting=True)
    count = uint(doc["capacity"], "capacity")
    if not 0 < count <= 256:
        raise ValueError("paired waiting seed requires 1 to 256 residents")
    now = doc["time"]
    cols = doc["arrays"]

    def measured(value, lower, upper, exact32=False):
        if not finite_number(value) or not lower <= value <= upper:
            raise ValueError("invalid paired waiting geometry or time")
        if exact32 and struct.unpack("<f", struct.pack("<f", value))[0] != value:
            raise ValueError("paired waiting seed cannot round historical coordinates")
        return value

    waiting = sequence(doc["serviceWaiting"], "serviceWaiting", count)
    if not waiting:
        raise ValueError("paired waiting seed requires an actual historical food wait")
    frame = bytearray(b"SMEV3D05")
    frame.extend(struct.pack("<I", len(cash)))
    frame.extend(cash)
    frame.extend(struct.pack("<2dH", measured(doc["playerX"], 0, 2400),
                             measured(doc["playerY"], 0, 1600), len(waiting)))
    for slot in range(count):
        geometry = [measured(cols[field][slot], 0, upper, exact32=True)
                    for field, upper in (("x", 2400), ("y", 1600), ("goalX", 2400), ("goalY", 1600))]
        updated = measured(cols["lastUpdate"][slot], 0, now)
        route = [uint(x, "route node") for x in cols["routeNodes"][slot * 12:(slot + 1) * 12]]
        flags = [uint(cols[field][slot], field) for field in ("state", "activity", "routeCount", "routeCursor")]
        if len(route) != 12 or any(x > 255 for x in flags + route) or flags[0] > 1:
            raise ValueError("unsupported paired waiting route or movement state")
        frame.extend(struct.pack("<4fd16B", *geometry, updated, *flags, *route))
    seen = set()
    for entry in waiting:
        if len(sequence(entry, "food waiting row", 2)) != 2:
            raise ValueError("paired waiting seed requires a historical key and timestamp")
        slot, channel = divmod(uint(entry[0], "waiting key"), 2)
        if channel != 1 or slot >= count or slot in seen:
            raise ValueError("paired waiting seed refuses duplicate or non-food waiting keys")
        seen.add(slot)
        frame.extend(struct.pack("<Hd", slot, measured(entry[1], 0, now)))
    return frame


def joined_saved_time(doc):
    value = doc["time"]
    if type(value) not in (int, float) or not 0 <= value <= MAX_JOINED_TIME:
        raise ValueError("joined legacy time must be finite and within the receiving clock range")
    # JSON.stringify spells negative zero as 0. Never publish a negative-zero wire time.
    return float(value) if value != 0 else 0.0


def continuation(doc, base, *, regional=False, joined=False):
    require_native_seed_receipt_handoff(doc)
    count = uint(doc["capacity"], "capacity")
    if len(doc.get("extraMarketAccounts", [])) != (0 if regional else 1):
        raise ValueError("regional seed requires Central only; East seed requires explicit East")
    regional_cursors = None
    if regional:
        regional_cursors = sequence(doc["legacyWageCursor"], "legacyWageCursor", 4)
        if len(regional_cursors) != 4:
            raise ValueError("legacyWageCursor must contain four cursors")
        regional_cursors = [uint(x, "legacyWageCursor") for x in regional_cursors]
        if any(c >= count for c in regional_cursors):
            raise ValueError("legacyWageCursor outside population")
    # The fiscal owner observes completed whole seconds, while the
    # joined movement clock owns the exact historical binary64 instant.
    saved_time = int(joined_saved_time(doc)) if joined else uint(doc["time"], "time")
    last = uint(doc["lastEconomyAt"], "lastEconomyAt")
    if not 0 <= saved_time - last < 300:
        raise ValueError("seed requires a time within one economy period")
    cursor = regional_cursors[3] if regional else uint(doc["eastWageCursor"], "eastWageCursor")
    if cursor >= count:
        raise ValueError("eastWageCursor outside population")

    for key in ("centralSuspended", "eastSuspended"):
        if type(doc[key]) is not bool or doc[key]:
            raise ValueError(f"{key} must be false for the open-market seed")
    closing = set()
    for key in ("liquidatingFirms", "dissolvedFirms"):
        firms = sequence(doc[key], key, 4)
        seen = set()
        for raw in firms:
            firm = uint(raw, key)
            if firm not in (1, 2, 3, 5) or firm in seen:
                raise ValueError("invalid or duplicate lifecycle firm")
            seen.add(firm)
            closing.add(firm)
    if ({1, 2, 3, 5} if regional else {3, 5}) & closing:
        raise ValueError("seed does not support liquidating or dissolved participant firms")
    overrides = set()
    for pair in sequence(doc["capacityOverrides"], "capacityOverrides", 6):
        if len(sequence(pair, "capacityOverrides row", 2)) != 2:
            raise ValueError("invalid capacity override row")
        place, limit = pair
        if not isinstance(place, str) or not place or place in overrides:
            raise ValueError("invalid or duplicate capacity override")
        overrides.add(place)
        limit = uint(limit, "capacity override")
        if regional and place in ("farm", "clinic", "market", "market-east"):
            if not (joined and place == "market" and limit <= 0xffffffff):
                raise ValueError("capacityOverrides only supports a Central override for the joined seed")
        if not regional and limit == 0 and place in ("market", "market-east"):
            raise ValueError("East seed requires both markets open")

    arrays = obj(doc["arrays"], "arrays")
    columns = []
    for field in ("jobs", "employer", "activity", "workSeconds"):
        column = sequence(arrays[field], f"arrays.{field}", count)
        if len(column) != count:
            raise ValueError(f"arrays.{field} length differs from capacity")
        columns.append(column)

    selected_remainders = {}
    seen = set()
    for pair in sequence(doc["wageRemainders"], "wageRemainders", 4 * count):
        if len(sequence(pair, "wageRemainders row", 2)) != 2:
            raise ValueError("invalid wageRemainders row")
        key = uint(pair[0], "wageRemainders key")
        value = pair[1]
        firm, slot = divmod(key, count)
        if (firm not in (1, 2, 3, 5) or key in seen or
                type(value) not in (int, float) or not 0 < value < 400):
            raise ValueError("invalid or duplicate wage remainder")
        seen.add(key)
        if firm == (3 if regional else 5):
            selected_remainders[slot] = value
        elif regional:
            raise ValueError("regional seed cannot carry another debtor's work remainder")

    out = bytearray(b"SMEV3C01")
    out.extend(struct.pack("<I", len(base)))
    out.extend(base)
    out.extend(struct.pack("<3Q", last, saved_time, cursor))
    for slot, (job, employer, activity, seconds) in enumerate(zip(*columns)):
        job = uint(job, "arrays.jobs")
        employer = uint(employer, "arrays.employer")
        activity = uint(activity, "arrays.activity")
        if job > 4 or employer > 5 or activity > 6:
            raise ValueError("invalid job, employer or activity code")
        if type(seconds) not in (int, float) or not 0 <= seconds <= 87_600:
            raise ValueError("invalid workSeconds")
        if struct.unpack("<f", struct.pack("<f", seconds))[0] != seconds:
            raise ValueError("workSeconds is not an exact legacy Float32 value")
        if regional and employer != 3 and seconds != 0:
            raise ValueError("regional seed cannot carry another debtor's accrued work")
        out.extend(struct.pack("<BBBfd", job, employer, activity, seconds,
                               selected_remainders.get(slot, 0)))
    if not regional:
        return out

    fiscal = [regional_cursors[1], regional_cursors[2]]
    for key in ("taxDay", "taxRevenue", "publicBudgetDay", "supplyBlockedPeriods"):
        fiscal.append(uint(doc[key], key))
    spent = sequence(doc["essentialAidSpent"], "essentialAidSpent", 2)
    if len(spent) != 2 or any(uint(x, "essentialAidSpent") > 120 for x in spent):
        raise ValueError("invalid Farm/Clinic aid envelopes")
    roads = [uint(x, "closedRoads key") for x in sequence(doc["closedRoads"], "closedRoads", 15)]
    if len(set(roads)) != len(roads) or any(x >= 14 * 14 for x in roads):
        raise ValueError("invalid or duplicate closed road key")
    return (b"SMEV3R01" + struct.pack("<I", len(out)) + out
            + struct.pack("<8QB", *fiscal, *spent, len(roads))
            + b"".join(struct.pack("<H", key) for key in roads))



def joined_playback_settings(doc):
    # Archived World.deserialize defaults each absent setting independently.
    rate = doc.get("speed", 1)
    paused = doc.get("paused", False)
    if type(rate) not in (int, float) or not 0.25 <= rate <= 8.0:
        raise ValueError("joined legacy playback speed must be within 0.25–8")
    if type(paused) is not bool:
        raise ValueError("invalid legacy weather or pause flag")
    return rate, paused


def joined_town(doc, regional):
    # Only the historical Central building overlaps the joined layout.
    # Preserve its admission ordering; no other place or service queues.
    if doc["modName"] != "" or doc["activeMod"] is not None:
        raise ValueError("joined import requires the unmodified v0.4.126 layout")
    rate, paused = joined_playback_settings(doc)
    arrays = obj(doc["arrays"], "arrays")
    if any(value != 0 for value in arrays["workSeconds"]):
        raise ValueError("joined native file cannot carry live ordinary work residuals")
    count = uint(doc["capacity"], "capacity")

    def column(name, length=count):
        values = sequence(arrays[name], f"arrays.{name}", length)
        if len(values) != length:
            raise ValueError(f"arrays.{name} length differs from the roster")
        return values

    def finite(value, lower, upper, field, exact32=False):
        if type(value) not in (int, float) or not lower <= value <= upper:
            raise ValueError(f"invalid {field}")
        if exact32 and struct.unpack("<f", struct.pack("<f", value))[0] != value:
            raise ValueError(f"{field} is not an exact legacy Float32")
        return value

    limit = 0  # older frames: marker for the unmodified Central default
    closed = False
    overrides = sequence(doc["capacityOverrides"], "capacityOverrides", 1)
    if overrides:
        row = sequence(overrides[0], "capacityOverrides row", 2)
        if len(row) != 2 or row[0] != "market":
            raise ValueError("only the Central market capacity override is supported")
        limit = uint(row[1], "Central capacity")
        if limit > 0xffffffff:
            raise ValueError("Central capacity must fit u32")
        closed = limit == 0
    waiting = []
    queues = sequence(doc["admissionWaiting"], "admissionWaiting", 1)
    saved_time = joined_saved_time(doc)
    if queues:
        queue = sequence(queues[0], "admissionWaiting row", 2)
        if len(queue) != 2 or queue[0] != "market":
            raise ValueError("only the Central market admission queue is supported")
        seen = set()
        for row in sequence(queue[1], "Central admission requests", count):
            request = sequence(row, "admission request", 3)
            if len(request) not in (2, 3):
                raise ValueError("admission request must contain a slot, first and optional last time")
            slot = uint(request[0], "admission slot")
            if slot >= count or slot in seen:
                raise ValueError("invalid or duplicate admission slot")
            seen.add(slot)
            first = finite(request[1], 0, saved_time, "admission first time")
            last = finite(request[2], first, saved_time, "admission last time") if len(request) == 3 else first
            waiting.append((slot, first, last))

    food_waiting = []
    seen_food = set()
    for row in sequence(doc["serviceWaiting"], "serviceWaiting", count):
        pair = sequence(row, "serviceWaiting row", 2)
        if len(pair) != 2:
            raise ValueError("food service row must contain a key and timestamp")
        key = uint(pair[0], "serviceWaiting key")
        slot, channel = divmod(key, 2)
        # Within this Central-only import, the odd shared food channel can
        # only be Central; the even channel belongs to another service.
        if channel != 1 or slot >= count or slot in seen_food:
            raise ValueError("unsupported service channel or duplicate/out-of-range food slot")
        since = finite(pair[1], 0, saved_time, "food service wait time")
        seen_food.add(slot)
        food_waiting.append((slot, since))

    weather = {"clair": 0, "nuageux": 1, "pluie": 2}
    if doc["weather"] not in weather:
        raise ValueError("invalid legacy weather or pause flag")
    seed = uint(doc["seed"], "seed")
    if not 0 < seed <= 0xffffffff:
        raise ValueError("invalid legacy RNG state")
    bonds = sequence(doc["householdTrust"], "householdTrust", (count + 1) // 2)
    if len(bonds) != (count + 1) // 2 or any(uint(x, "householdTrust") > 100 for x in bonds):
        raise ValueError("invalid legacy household bonds")
    spent = uint(doc["foodAidSpent"], "foodAidSpent")
    if spent > 120:
        raise ValueError("invalid legacy food aid envelope")
    if closed and (waiting or food_waiting):
        raise ValueError("administratively closed Central requires no pending admission or food queue")
    with_rate = rate != 1.0 or closed
    integral = saved_time.is_integer() and not with_rate
    magic = b"SMEV3T03" if integral else b"SMEV3T04"
    if with_rate:
        magic = b"SMEV3T06" if closed else b"SMEV3T05"
    out = bytearray(magic)
    out.extend(struct.pack("<I", len(regional)))
    out.extend(regional)
    out.extend(struct.pack("<Q" if integral else "<d", int(saved_time) if integral else saved_time))
    out.extend(struct.pack("<QIddBBQQ",
        uint(doc["tickCount"], "tickCount"), seed,
        finite(doc["playerX"], 0, 2400, "playerX"),
        finite(doc["playerY"], 0, 1600, "playerY"),
        weather[doc["weather"]], paused, spent,
        uint(doc["householdTransfers"], "householdTransfers")))
    if with_rate:
        out.extend(struct.pack("<d", rate))
    out.extend(struct.pack("<3I", limit, len(waiting), len(food_waiting)))
    out.extend(bonds)
    geometry = [column(name) for name in ("x", "y", "goalX", "goalY", "homeX", "homeY")]
    accrual = [column(name) for name in ("hungerAcc", "energyAcc", "socialAcc")]
    clock = [column(name) for name in ("lastUpdate", "nextDecision")]
    small = [column(name) for name in
             ("jobs", "health", "energy", "hunger", "social", "activity", "state", "routeCount", "routeCursor")]
    ids = column("agentIds")
    nodes = column("routeNodes", 12 * count)
    for slot in range(count):
        person = uint(ids[slot], "arrays.agentIds")
        if person != slot + 1:
            raise ValueError("resident IDs must match the native receiving roster")
        axes = [finite(col[slot], 0, 2400 if i % 2 == 0 else 1600, "geometry", True)
                for i, col in enumerate(geometry)]
        residuals = [finite(col[slot], -1, 1, "resident remainder", True) for col in accrual]
        times = [finite(col[slot], 0, MAX_SAFE, "resident time") for col in clock]
        flags = [uint(col[slot], "resident field") for col in small]
        if (flags[0] > 4 or any(value > 100 for value in flags[1:5])
                or flags[5] not in (0, 1, 3, 4, 5, 6) or flags[6] > 1
                or any(value > 255 for value in flags[7:])):
            raise ValueError("unsupported resident meter, activity or route code")
        path = [uint(node, "routeNodes") for node in nodes[12 * slot:12 * (slot + 1)]]
        if any(node > 255 for node in path):
            raise ValueError("invalid route node")
        out.extend(struct.pack("<I9f2d9B12B", person, *axes, *residuals, *times, *flags, *path))
    for request in waiting:
        out.extend(struct.pack("<Idd", *request))
    for request in food_waiting:
        out.extend(struct.pack("<Id", *request))
    return out



def joined_frame(document, base):
    return joined_town(document, continuation(document, base, regional=True, joined=True))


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


def captured_native_source(source, journal, compaction, predecessor, *, capture_pins=None, base_pin=None):
    if base_pin is not None and (
            not digest(base_pin) or any(value is not None for value in (journal, compaction, predecessor, capture_pins))):
        raise LegacyCapturePinError("required bare checkpoint pin is invalid for this source")
    observed = {} if capture_pins is not None else None
    data, records = historical_source(source, journal, compaction, predecessor, evidence=observed)
    if capture_pins is not None:
        require_observed_pins(capture_pins, observed)
    if base_pin is not None and hashlib.sha256(data).hexdigest() != base_pin:
        raise LegacyCapturePinError("required bare checkpoint pin did not verify")
    # This is the verified in-memory buffer; callers must not reopen paths.
    return data, records


def diagnose_joined(source, engine, journal=None, compaction=None, predecessor=None,
                    *, capture_pins=None, base_pin=None):
    stage = "source"
    result = {
        "schema": "simumonde-legacy-compat-v1",
        "scope": "v0.4.126-central-joined",
        "status": "incompatible",
        "fresh_local_counters": True,
        "preserves": ["regional_economy", "resident_routes", "central_admission",
                      "central_food_fifo", "subsecond_motion_clock", "released_legacy_roster",
                      "bounded_playback_rate", "central_closed_empty_queues"],
        "omits": ["historical_ledger_rows", "global_counter_split", "unmapped_world_state"],
    }
    code = 2
    try:
        if journal is not None:
            stage = "journal_validation"
        data, records = captured_native_source(source, journal, compaction, predecessor,
                                               capture_pins=capture_pins, base_pin=base_pin)
        if capture_pins is not None:
            result["capture_pins_matched"] = True
        if base_pin is not None:
            result["base_pin_matched"] = True
        if records is not None:
            result["journal_records"] = records
        if compaction is not None:
            result["compaction_proof"] = ("verified_published_successor" if predecessor is not None
                                          else "verified_predecessor_materialization")
        stage = "json"
        document = parse_save(data)
        stage = "receipt_handoff"
        require_native_seed_receipt_handoff(document)
        stage = "economic_projection"
        base = projection(document)
        stage = "joined_projection"
        frame = joined_frame(document, base)
        stage = "native_validation"
        native = subprocess.run([engine, "check-regional-town"], input=frame,
                                stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                                check=False, timeout=30)
        if native.returncode == 0 and native.stdout == b"SMEV3-CHECK-JOINED-01\n":
            result["status"] = "compatible"
            code = 0
        elif native.returncode != 1:
            result["status"] = "unavailable"
            result["reason"] = "native validator did not complete successfully"
        else:
            reason = native.stderr[:512].decode("utf-8", errors="replace").strip()
            result["reason"] = reason.removeprefix("legacy economy import: ") or "native validation failed"
            if result["reason"] in ("joined town import requires legacy-full",
                                    "simumonde-legacy-economy-import requires the economy feature"):
                result["status"] = "unavailable"
    except LegacyCapturePinError as error:
        stage = "capture_pins"
        result["reason"] = str(error)
    except LegacyReceiptError as error:
        stage = "receipt_handoff"
        result["reason"] = str(error)
        if error.retained is not None:
            result["retained_receipt_count"] = error.retained
    except LegacyJournalError as error:
        stage = "journal_validation"
        result["reason"] = str(error)
    except (OSError, subprocess.TimeoutExpired):
        result["status"] = "unavailable"
        result["reason"] = {
            "source": "could not read source",
            "journal_validation": "could not read the journal pair or run the bounded Node.js decoder",
        }.get(stage, "could not run native validator")
    except (ValueError, KeyError, TypeError, RecursionError, struct.error) as error:
        # Accidental invalid field shape must remain a bounded diagnostic,
        # not a traceback. Do not copy entire source rows to stdout.
        result["reason"] = str(error)[:256]
    result["stage"] = stage
    print(json.dumps(result, sort_keys=True, ensure_ascii=True, separators=(",", ":")))
    return code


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


def main():
    parser = argparse.ArgumentParser(
        description="Read a v3 JSON save and print its validated Rust economy projection; "
                    "not a World migration. The input is never modified.",
        epilog="Build the engine with: cargo build --locked -p simumonde-agents "
               "--features legacy-full --bin simumonde-legacy-economy-import",
    )
    parser.add_argument("save", type=Path, help="legacy JSON (≤16 MiB), or native input for --advance-east")
    parser.add_argument("--engine", type=Path, help="path to the compiled Rust importer (not needed for classification)")
    modes = parser.add_mutually_exclusive_group()
    modes.add_argument("--classify-legacy-source", action="store_true",
                       help="classify a historical file and its local recovery disposition without replay")
    modes.add_argument("--audit-legacy-journal", action="store_true",
                       help="verify a frozen historical journal in memory; report metadata without native import")
    pin_modes = parser.add_mutually_exclusive_group()
    pin_modes.add_argument("--emit-audit-pins", action="store_true",
                           help="include private content fingerprints in a successful journal audit")
    pin_modes.add_argument("--expect-audit-pins", type=Path, metavar="TRUSTED_PINS",
                           help="require the exact privately retained journal fingerprint record")
    parser.add_argument("--expect-materialized", type=Path, metavar="COPIED_RESULT",
                        help="require its exact bytes to match replay in --audit-legacy-journal")
    native_pins = parser.add_mutually_exclusive_group()
    native_pins.add_argument("--require-capture-pins", type=Path, metavar="TRUSTED_PINS",
                             help="require the validated frozen pair to match trusted pins before native checks")
    native_pins.add_argument("--require-base-sha256", metavar="TRUSTED_SHA256",
                             help="require a trusted digest of the complete bare checkpoint before native checks")
    parser.add_argument("--browser-slot-value", action="store_true",
                        help="declare that the selected file is the raw historical browser slot value")
    modes.add_argument("--seed-paired-production", type=Path, metavar="NEW",
                       help="seed exact archived paired farm production and post future due crops once")
    modes.add_argument("--seed-paired-cash", type=Path, metavar="NEW",
                       help="seed the native Central and East cash stage, not World")
    modes.add_argument("--seed-paired-waiting", type=Path, metavar="NEW",
                       help="seed exactly observed historical paired food waits and no other service queue")
    modes.add_argument("--seed-paired-households", type=Path, metavar="NEW",
                       help="seed paired household food service without a public treasury")
    modes.add_argument("--seed-paired-spent-aid", type=Path, metavar="NEW",
                       help="seed proven first-day public food-aid spending without reposting it")
    modes.add_argument("--seed-paired-aid", type=Path, metavar="NEW",
                       help="seed the paired owner and a clean, explicitly verified public food-aid ledger")
    modes.add_argument("--seed-east", type=Path, metavar="NEW", help="create a fresh East native checkpoint")
    modes.add_argument("--advance-east", type=Path, metavar="NEW", help="advance an East checkpoint into a new file")
    modes.add_argument("--seed-regional-town", type=Path, metavar="NEW",
                       help="seed a joined historical Central town checkpoint")
    modes.add_argument("--check-regional-town", action="store_true",
                       help="emit read-only scoped migration compatibility JSON")
    parser.add_argument("--legacy-journal", type=Path, metavar="BASE.journal",
                        help="verify and replay a frozen v0.4.126 sibling journal in memory before joined import")
    parser.add_argument("--legacy-compaction-intent", type=Path, metavar="BASE.compact",
                        help="explicitly verify a known pending-compaction phase")
    parser.add_argument("--legacy-compaction-predecessor", type=Path, metavar="COPIED_BASE",
                        help="verify the already published successor using an exact retained predecessor copy")
    parser.add_argument("--require-closed-outlet", choices=("market", "market-east"),
                        help="require the selected paired source outlet to have an administrative capacity of zero")
    parser.add_argument("--known-layout", choices=("v0.4.126-central", "v0.4.126-paired-cash",
                                                   "v0.4.126-paired-aid", "v0.4.126-paired-households",
                                                   "v0.4.126-paired-waiting", "v0.4.126-paired-spent-aid",
                                                   "v0.4.126-paired-production"),
                        help="confirm the original layout for the selected native seed")
    modes.add_argument("--seed-regional", type=Path, metavar="NEW", help="create a joined Central regional fiscal checkpoint")
    modes.add_argument("--advance-regional", type=Path, metavar="NEW", help="advance a joined regional fiscal checkpoint into a new file")
    parser.add_argument("--fresh-local-counters", action="store_true",
                        help="required for --seed-regional; historic global wages and sales cannot be split")
    parser.add_argument("--clinic", choices=("open", "closed"), help="explicit future regional Clinic availability")
    parser.add_argument("--at", type=int, help="integral simulated seconds")
    parser.add_argument("--route", choices=("connected", "blocked"), help="explicit future supplier policy")
    parser.add_argument("--east", choices=("open", "closed"), help="explicit future East availability")
    parser.add_argument("--central", choices=("open", "closed"), help="explicit future Central availability")
    parser.add_argument("--close-slot", type=int, action="append", default=[], help="selected East work slot for a closed period")
    options = parser.parse_args()
    advance_options = (options.at, options.route, options.east, options.central)
    seed_modes = (
        options.seed_east, options.seed_regional, options.seed_regional_town,
        options.seed_paired_cash, options.seed_paired_aid, options.seed_paired_households,
        options.seed_paired_waiting, options.seed_paired_spent_aid, options.seed_paired_production,
    )
    native_seed = any(destination is not None for destination in seed_modes)
    if options.require_capture_pins is not None and (
            not (options.check_regional_town or options.seed_regional_town) or options.legacy_journal is None):
        parser.error("--require-capture-pins requires a joined Central diagnostic or seed and explicit journal")
    if options.require_base_sha256 is not None and (
            not digest(options.require_base_sha256) or not (options.check_regional_town or native_seed)
            or any(value is not None for value in (options.legacy_journal, options.legacy_compaction_intent,
                                                    options.legacy_compaction_predecessor))):
        parser.error("--require-base-sha256 needs a lowercase SHA-256 and a bare native seed or joined diagnostic")
    if options.audit_legacy_journal:
        if (options.engine is not None or options.legacy_journal is None or options.browser_slot_value
                or options.known_layout is not None or options.fresh_local_counters
                or options.require_closed_outlet is not None or options.clinic is not None
                or options.close_slot or any(value is not None for value in advance_options)):
            parser.error("--audit-legacy-journal requires an explicit journal and no native options")
        if options.legacy_compaction_predecessor is not None and options.legacy_compaction_intent is None:
            parser.error("--legacy-compaction-predecessor requires --legacy-compaction-intent")
        return audit_legacy_journal(options.save, options.legacy_journal,
                                    options.legacy_compaction_intent, options.legacy_compaction_predecessor,
                                    options.expect_materialized, emit_pins=options.emit_audit_pins,
                                    pins_path=options.expect_audit_pins)
    if options.expect_materialized is not None:
        parser.error("--expect-materialized requires --audit-legacy-journal")
    if options.emit_audit_pins or options.expect_audit_pins is not None:
        parser.error("journal audit pins require --audit-legacy-journal")
    if options.classify_legacy_source:
        if (options.engine is not None or options.legacy_journal is not None
                or options.legacy_compaction_intent is not None
                or options.legacy_compaction_predecessor is not None
                or options.known_layout is not None or options.fresh_local_counters
                or options.clinic is not None or options.close_slot
                or any(value is not None for value in advance_options)):
            parser.error("--classify-legacy-source does not run the importer, replay or advance")
        return classify_historical(options.save, options.browser_slot_value)
    if options.browser_slot_value:
        parser.error("--browser-slot-value requires --classify-legacy-source")
    if options.engine is None:
        parser.error("--engine is required for native importer modes")
    if bool(options.seed_regional or options.seed_regional_town or options.check_regional_town) != options.fresh_local_counters:
        parser.error("--fresh-local-counters is required for regional seed or joined diagnostic")
    if options.require_closed_outlet and not (options.seed_paired_cash or options.seed_paired_aid
                                              or options.seed_paired_households or options.seed_paired_waiting
                                              or options.seed_paired_spent_aid or options.seed_paired_production):
        parser.error("--require-closed-outlet requires a paired seed mode")
    if options.seed_paired_production:
        if options.known_layout != "v0.4.126-paired-production":
            parser.error("--seed-paired-production requires --known-layout v0.4.126-paired-production")
    elif options.seed_paired_waiting:
        if options.known_layout != "v0.4.126-paired-waiting":
            parser.error("--seed-paired-waiting requires --known-layout v0.4.126-paired-waiting")
    elif options.seed_paired_households:
        if options.known_layout != "v0.4.126-paired-households":
            parser.error("--seed-paired-households requires --known-layout v0.4.126-paired-households")
    elif options.seed_paired_spent_aid:
        if options.known_layout != "v0.4.126-paired-spent-aid":
            parser.error("--seed-paired-spent-aid requires --known-layout v0.4.126-paired-spent-aid")
    elif options.seed_paired_aid:
        if options.known_layout != "v0.4.126-paired-aid":
            parser.error("--seed-paired-aid requires --known-layout v0.4.126-paired-aid")
    elif options.seed_paired_cash:
        if options.known_layout != "v0.4.126-paired-cash":
            parser.error("--seed-paired-cash requires --known-layout v0.4.126-paired-cash")
    elif options.seed_regional_town or options.check_regional_town:
        if options.known_layout != "v0.4.126-central":
            parser.error("joined seed or diagnostic requires --known-layout v0.4.126-central")
    elif options.known_layout is not None:
        parser.error("--known-layout requires a supported seed or diagnostic mode")
    if options.legacy_compaction_predecessor is not None and options.legacy_compaction_intent is None:
        parser.error("--legacy-compaction-predecessor requires --legacy-compaction-intent")
    if options.legacy_compaction_intent is not None and options.legacy_journal is None:
        parser.error("--legacy-compaction-intent requires --legacy-journal")
    if options.legacy_journal is not None and not (options.seed_regional_town or options.check_regional_town):
        parser.error("--legacy-journal requires a joined Central seed or diagnostic")
    if options.advance_regional:
        if (options.at is None or not 0 <= options.at <= MAX_SAFE or options.clinic is None
                or options.central != "open" or options.route or options.east or options.close_slot):
            parser.error("--advance-regional requires --at, --central open and --clinic; routing follows the checkpoint")
    elif options.clinic is not None:
        parser.error("--clinic requires --advance-regional")
    elif options.advance_east:
        if any(value is None for value in advance_options) or not 0 <= options.at <= MAX_SAFE:
            parser.error("--advance-east needs --at, --route, --east and --central")
        if options.close_slot and (options.east != "closed" or
                                   any(not 0 <= n < MAX_AGENTS for n in options.close_slot)):
            parser.error("--close-slot needs a closed East and bounded population slots")
    elif any(value is not None for value in advance_options) or options.close_slot:
        parser.error("future policy options require --advance-east")
    try:
        engine = str(options.engine.resolve())
        if options.check_regional_town:
            return diagnose_joined(options.save, engine, options.legacy_journal,
                                   options.legacy_compaction_intent, options.legacy_compaction_predecessor,
                                   capture_pins=options.require_capture_pins,
                                   base_pin=options.require_base_sha256)
        if options.advance_regional:
            return subprocess.run(
                [engine, "advance-regional", str(options.save), str(options.advance_regional),
                 str(options.at), options.central, options.clinic], check=False,
            ).returncode
        if options.advance_east:
            return subprocess.run(
                [engine, "advance-east", str(options.save), str(options.advance_east),
                 str(options.at), options.route, options.east, options.central,
                 *map(str, options.close_slot)], check=False,
            ).returncode
        data, _ = captured_native_source(options.save, options.legacy_journal,
                                         options.legacy_compaction_intent, options.legacy_compaction_predecessor,
                                         capture_pins=options.require_capture_pins,
                                         base_pin=options.require_base_sha256)
        document = parse_save(data)
        if native_seed:
            require_native_seed_receipt_handoff(document)
        frame = projection(document)
        if options.seed_paired_production:
            args = [engine, "seed-paired-production", str(options.seed_paired_production)]
            if options.require_closed_outlet:
                args.extend(("--require-closed-outlet", options.require_closed_outlet))
            observed = paired_production_frame(document, frame, required_closed=options.require_closed_outlet)
            return subprocess.run(args, input=observed, check=False).returncode
        if options.seed_paired_waiting:
            args = [engine, "seed-paired-waiting", str(options.seed_paired_waiting)]
            if options.require_closed_outlet:
                args.extend(("--require-closed-outlet", options.require_closed_outlet))
            observed = paired_waiting_frame(document, frame, required_closed=options.require_closed_outlet)
            return subprocess.run(args, input=observed, check=False).returncode
        for mode, destination in (("seed-paired-households", options.seed_paired_households),
                                  ("seed-paired-aid", options.seed_paired_aid),
                                  ("seed-paired-spent-aid", options.seed_paired_spent_aid),
                                  ("seed-paired-cash", options.seed_paired_cash)):
            if destination:
                required = options.require_closed_outlet
                args = [engine, mode, str(destination)]
                if required is not None:
                    args.extend(("--require-closed-outlet", required))
                paired = paired_cash_frame(document, frame, public_aid=mode in ("seed-paired-aid", "seed-paired-spent-aid"),
                                           spent_aid=mode == "seed-paired-spent-aid", households=mode == "seed-paired-households", required_closed=required)
                return subprocess.run(args, input=paired, check=False).returncode
        if options.seed_east:
            return subprocess.run([engine, "seed-east", str(options.seed_east)],
                                  input=continuation(document, frame), check=False).returncode
        if options.seed_regional_town:
            return subprocess.run([engine, "seed-regional-town", str(options.seed_regional_town)],
                                  input=joined_frame(document, frame),
                                  check=False).returncode
        if options.seed_regional:
            return subprocess.run([engine, "seed-regional", str(options.seed_regional)],
                                  input=continuation(document, frame, regional=True), check=False).returncode
        return subprocess.run([engine], input=frame, check=False).returncode
    except (OSError, ValueError, KeyError, RecursionError, subprocess.TimeoutExpired) as error:
        print(f"legacy economy import: {error}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
