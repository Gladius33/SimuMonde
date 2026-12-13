#!/usr/bin/env python3
"""Compare numbered Git integrations with the static iteration register."""

import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess
import sys


SHA = re.compile(r"[0-9a-f]{40}|[0-9a-f]{64}")
NUMBERED = re.compile(r"Iteration ([1-9][0-9]{0,8}): .+")
MAX_INTEGRATIONS = 2000
MAX_COMPANIONS = 32
MAX_LOT_COMMITS = 64
SCOPES = ("socle", *(f"p{i:02}" for i in range(1, 10)), "audit", "unclassified")
LOT_KINDS = ("functional", "verification", "unclassified")
MAX_REVIEW_PINS = 128
GITHUB_INTEGRATION = re.compile(
    r"Merge pull request #([1-9][0-9]{0,8}) from [A-Za-z0-9_.-]+/oscar/[a-z0-9-]+"
)
DECLARED_LOT = re.compile(
    r"Merge pull request #([1-9][0-9]{0,8}) from [A-Za-z0-9_.-]+/oscar/"
    r"(socle|p0[1-9]|audit)-([1-9][0-9]{0,8})-([1-9][0-9]{0,8})(?:-[a-z0-9-]+)?"
)



class AuditError(ValueError):
    pass


def git(repo, *args):
    result = subprocess.run(
        ("git", "--no-replace-objects", "-C", str(repo), *args),
        stdin=subprocess.DEVNULL, capture_output=True, check=False,
        text=True, encoding="utf-8", errors="replace",
    )
    if result.returncode:
        raise AuditError("Git could not read the pinned history")
    return result.stdout


def revision(repo, value):
    if SHA.fullmatch(value) is None or git(repo, "rev-parse", value + "^{commit}").strip() != value:
        raise AuditError("an exact commit ID is required")
    return value


def numbered(subject):
    match = NUMBERED.fullmatch(subject)
    if match:
        return int(match[1])
    if subject.startswith("Iteration "):
        raise AuditError("malformed numbered commit")
    return None


def companion_pins(repo, raw):
    if len(raw) > MAX_COMPANIONS or len(set(raw)) != len(raw):
        raise AuditError("duplicate or excessive companion pins")
    result = set()
    for payload in raw:
        values = payload.split(":")
        if len(values) != 2:
            raise AuditError("companion requires INTEGRATION:COMMIT")
        integration, commit = (revision(repo, value) for value in values)
        if integration == commit:
            raise AuditError("companion cannot be its own integration")
        result.add((integration, commit))
    return result


def review_pins(repo, raw):
    if len(raw) > MAX_REVIEW_PINS:
        raise AuditError("too many reviewed lot pins")
    result = {}
    for entry in raw:
        values = entry.split(":")
        if len(values) != 6:
            raise AuditError("reviewed pin requires INTEGRATION:PR:FIRST:LAST:MODULE:KIND")
        commit, pr, first, last, module, kind = values
        commit = revision(repo, commit)
        if commit in result:
            raise AuditError("duplicate reviewed integration pin")
        if (any(re.fullmatch(r"[1-9][0-9]{0,8}", value) is None for value in (pr, first, last))
                or module not in SCOPES[:-1] or kind not in LOT_KINDS[:-1]):
            raise AuditError("invalid reviewed lot pin")
        if int(last) != int(first) + 2:
            raise AuditError("reviewed lot pin must cover exactly three iterations")
        result[commit] = int(pr), int(first), int(last), module, kind
    return result


def lot_scope(subject, first, last):
    declared = DECLARED_LOT.fullmatch(subject)
    if declared is None:
        return "unclassified", None
    pr, scope, declared_first, declared_last = declared.groups()
    if (int(declared_first), int(declared_last)) != (first, last):
        raise AuditError("declared module range does not match the integrated lot")
    return scope, int(pr)


PLAN_PATH = "docs/SUIVI_ITERATIONS.tsv"
PLAN_STATES = ("validee", "en_cours", "a_faire")
PLAN_MODULES = {
    "socle": tuple(f"M{module:02}-{number:02}" for module in range(1, 8) for number in range(1, 5)),
    **{f"p{module:02}": tuple(f"P{module:02}-{number:02}"
                               for number in range(1, 1 + (12 if module == 1 else 7 if module == 9 else 6)))
       for module in range(1, 10)},
}


def plan_summary(repo, head, register):
    source = git(repo, "show", f"{head}:{PLAN_PATH}")
    raw = source.encode("utf-8")
    if len(raw) > 1024 * 1024 or "\ufffd" in source or not source.endswith("\n"):
        raise AuditError("invalid indexed plan size or encoding")
    lines = source.splitlines()
    if not lines or lines[0] != "id\tchantier\tetat\tcritere\tdemonstration":
        raise AuditError("invalid indexed plan header")
    catalogue = {identity: module for module, identities in PLAN_MODULES.items() for identity in identities}
    groups = {module: dict.fromkeys(PLAN_STATES, 0) | {"total": len(identities)}
              for module, identities in PLAN_MODULES.items()}
    for line in lines[1:]:
        fields = line.split("\t")
        if len(fields) != 5:
            raise AuditError("invalid indexed plan row")
        identity, work, state, criterion, evidence = fields
        module = catalogue.pop(identity, None)
        if module is None or state not in PLAN_STATES or not all(v.strip() for v in (work, criterion, evidence)):
            raise AuditError("unknown or duplicate plan criterion or status")
        if state == "validee" and evidence.strip() == "-":
            raise AuditError("validated plan criterion lacks an evidence reference")
        groups[module][state] += 1
    if catalogue:
        raise AuditError("indexed plan is incomplete for its declared criterion set")
    flags = {name: register.get(name) for name in ("mvp_ready", "full_rust_parity")}
    if any(type(value) is not bool for value in flags.values()):
        raise AuditError("missing release or parity declaration in the static register")
    total = {field: sum(row[field] for row in groups.values()) for field in (*PLAN_STATES, "total")}
    return {
        "schema": "simumonde-declared-qualification-plan-v1",
        "source": PLAN_PATH,
        "source_sha256": hashlib.sha256(raw).hexdigest(),
        "scope": "indexed-criteria-not-numbered-iterations-or-independent-release-proof",
        "p01_scope": "technical-demonstrator-not-clinical",
        "criteria_by_module": groups,
        "criteria_total": total,
        "static_register_flags": flags,
    }


def audit(repo, base, base_iteration, head, *, companions=(), with_scopes=False, with_plan=False,
          reviewed_lots=()):
    base, head = revision(repo, base), revision(repo, head)
    if base_iteration <= 0 or base_iteration > 999999999:
        raise AuditError("base iteration outside supported bounds")
    first = git(repo, "log", "--first-parent", "--format=%H%x09%P%x09%s",
                "-n", str(MAX_INTEGRATIONS + 1), base + ".." + head).splitlines()
    if len(first) > MAX_INTEGRATIONS:
        raise AuditError("integration window too long")
    with_scopes = with_scopes or with_plan or bool(reviewed_lots)
    reviews = review_pins(repo, reviewed_lots)
    kinds = dict.fromkeys(LOT_KINDS, 0)
    unused = companion_pins(repo, companions)
    previous, expected, lots = base, base_iteration + 1, []
    scopes = dict.fromkeys(SCOPES, 0)
    for line in reversed(first):
        commit, parent_list, subject = line.split("\t", 2)
        parents = parent_list.split()
        if not parents or parents[0] != previous:
            raise AuditError("baseline is not on the audited first-parent path")
        previous = commit
        if numbered(subject) is not None or len(parents) > 2:
            raise AuditError("numbered work must use a two-parent integration")
        if len(parents) == 1:
            continue
        records = git(repo, "log", "--reverse", "--format=%H%x09%P%x09%s",
                      "-n", str(MAX_LOT_COMMITS + 1), parents[0] + ".." + parents[1]).splitlines()
        if len(records) > MAX_LOT_COMMITS:
            raise AuditError("integration contains too many commits")
        parsed = [record.split("\t", 2) for record in records]
        numbers = [numbered(record[2]) for record in parsed]
        if all(number is None for number in numbers):
            continue
        counted = [number for number in numbers if number is not None]
        if counted != list(range(expected, expected + 3)):
            raise AuditError("numbered lot has a gap, duplicate or unnumbered commit")
        excluded = []
        for index, (member, links, _) in enumerate(parsed):
            prior = parsed[index - 1][0] if index else links
            if len(links.split()) != 1 or links != prior:
                raise AuditError("numbered lot is not a linear series")
            if index == 0:
                git(repo, "merge-base", "--is-ancestor", links, parents[0])
            if numbers[index] is None:
                key = (commit, member)
                if key not in unused:
                    raise AuditError("unnumbered companion needs an exact integration:commit pin")
                unused.remove(key)
                excluded.append(member)
        lot = {"integration": commit, "first": expected, "last": expected + 2}
        if excluded:
            lot["excluded_companions"] = excluded
        if with_scopes:
            scope, pull_request = lot_scope(subject, expected, expected + 2)
            kind = "unclassified"
            evidence = reviews.pop(commit, None)
            if evidence is not None:
                pr, first_number, last_number, module, kind = evidence
                merge_subject = GITHUB_INTEGRATION.fullmatch(subject)
                if (merge_subject is None or int(merge_subject[1]) != pr
                        or (first_number, last_number) != (expected, expected + 2)):
                    raise AuditError("reviewed pin does not match the exact PR and numbered range")
                if scope != "unclassified" and module != scope:
                    raise AuditError("reviewed module conflicts with the declared merge scope")
                scope, pull_request = module, pr
            lot.update(scope=scope, pull_request=pull_request)
            scopes[scope] += 3
            if reviewed_lots:
                lot["reviewed_kind"] = kind
                kinds[kind] += 3
        lots.append(lot)
        expected += 3
    if previous != head:
        raise AuditError("audited path does not reach the requested head")
    if unused:
        raise AuditError("companion pin not used in a numbered integration")
    if reviews:
        raise AuditError("reviewed pin not used in a numbered integration")
    register = json.loads(git(repo, "show", head + ":ETAT_ITERATION.json"))
    static = register.get("iteration") if isinstance(register, dict) else None
    if type(static) is not int or static <= 0 or static > expected - 1:
        raise AuditError("static register is missing or ahead of the audited history")
    result = {"schema": "simumonde-merged-iteration-audit-v1", "baseline": base,
            "baseline_iteration": base_iteration, "head": head, "integrated_iteration": expected - 1,
            "integrated_numbered_iterations": expected - base_iteration - 1,
            "registered_iteration": static, "register_lag": expected - 1 - static, "lots": lots,
            "scope": "numbered-git-history-not-functional-or-release-qualification"}
    if with_scopes:
        result.update(
            module_attribution="declared-merge-branch-range-not-qualification",
            numbered_iterations_by_module=scopes,
        )
    if reviewed_lots:
        result["module_attribution"] = "declared-merge-branch-or-explicit-reviewed-pin-not-qualification"
        result["numbered_iterations_by_reviewed_kind"] = kinds
    if with_plan:
        result["qualification_plan"] = plan_summary(repo, head, register)
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repo", type=Path, default=Path("."))
    parser.add_argument("--base", required=True)
    parser.add_argument("--base-iteration", type=int, required=True)
    parser.add_argument("--head", required=True)
    parser.add_argument("--companion", action="append", default=[], metavar="INTEGRATION:COMMIT",
                        help="exclude one explicitly pinned unnumbered commit from a numbered lot")
    parser.add_argument("--reviewed-lot", action="append", default=[],
                        metavar="INTEGRATION:PR:FIRST:LAST:MODULE:KIND",
                        help="attribute one independently reviewed exact numbered merge")
    parser.add_argument("--with-scopes", action="store_true",
                        help="count audited intervals by declared module; unknown labels stay unclassified")
    parser.add_argument("--with-plan", action="store_true",
                        help="include the pinned criteria counts separately from numbered iteration counts")
    args = parser.parse_args()
    try:
        answer = audit(args.repo, args.base, args.base_iteration, args.head, companions=args.companion,
                       with_scopes=args.with_scopes, with_plan=args.with_plan,
                       reviewed_lots=args.reviewed_lot)
    except (OSError, ValueError) as error:
        parser.exit(1, f"Iteration audit refused: {error}\n")
    print(json.dumps(answer, sort_keys=True, separators=(",", ":"), allow_nan=False))


if __name__ == "__main__":
    main()
