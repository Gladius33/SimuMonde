#!/usr/bin/env python3
"""Compare numbered Git integrations with the static iteration register."""

import argparse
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


def audit(repo, base, base_iteration, head, *, companions=()):
    base, head = revision(repo, base), revision(repo, head)
    if base_iteration <= 0 or base_iteration > 999999999:
        raise AuditError("base iteration outside supported bounds")
    first = git(repo, "log", "--first-parent", "--format=%H%x09%P%x09%s",
                "-n", str(MAX_INTEGRATIONS + 1), base + ".." + head).splitlines()
    if len(first) > MAX_INTEGRATIONS:
        raise AuditError("integration window too long")
    unused = companion_pins(repo, companions)
    previous, expected, lots = base, base_iteration + 1, []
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
        lots.append(lot)
        expected += 3
    if previous != head:
        raise AuditError("audited path does not reach the requested head")
    if unused:
        raise AuditError("companion pin not used in a numbered integration")
    register = json.loads(git(repo, "show", head + ":ETAT_ITERATION.json"))
    static = register.get("iteration") if isinstance(register, dict) else None
    if type(static) is not int or static <= 0 or static > expected - 1:
        raise AuditError("static register is missing or ahead of the audited history")
    return {"schema": "simumonde-merged-iteration-audit-v1", "baseline": base,
            "baseline_iteration": base_iteration, "head": head, "integrated_iteration": expected - 1,
            "integrated_numbered_iterations": expected - base_iteration - 1,
            "registered_iteration": static, "register_lag": expected - 1 - static, "lots": lots,
            "scope": "numbered-git-history-not-functional-or-release-qualification"}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repo", type=Path, default=Path("."))
    parser.add_argument("--base", required=True)
    parser.add_argument("--base-iteration", type=int, required=True)
    parser.add_argument("--head", required=True)
    parser.add_argument("--companion", action="append", default=[], metavar="INTEGRATION:COMMIT",
                        help="exclude one explicitly pinned unnumbered commit from a numbered lot")
    args = parser.parse_args()
    try:
        answer = audit(args.repo, args.base, args.base_iteration, args.head, companions=args.companion)
    except (OSError, ValueError) as error:
        parser.exit(1, f"Iteration audit refused: {error}\n")
    print(json.dumps(answer, sort_keys=True, separators=(",", ":"), allow_nan=False))


if __name__ == "__main__":
    main()
