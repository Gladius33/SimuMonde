#!/usr/bin/env python3
"""Build a deterministic Linux recipient kit for a bounded neutral successor."""
import argparse
import json
import os
from pathlib import Path
import runpy
import sys
import tarfile

HERE = Path(__file__).resolve().parent
INSTALL = runpy.run_path(str(HERE / "install-native-neutral-successor.py"))
PUBLICATION = runpy.run_path(str(HERE / "pinned-native-publication.py"))
require, digest, read_regular, check_native = (
    INSTALL[key] for key in ("require", "digest", "read_regular", "check_native")
)
MAX, BINARIES, SCRIPTS, LAYOUT, canonical_archive = (
    INSTALL[key] for key in ("MAX", "BINARIES", "SCRIPTS", "LAYOUT", "canonical_archive")
)


def build(target, binaries, pins, *, capacity_fork=False, pair_receipt=False):
    require(set(binaries) == set(pins) == set(BINARIES), "missing exact executable")
    files = {}
    for role, name in BINARIES.items():
        raw = read_regular(Path(binaries[role]), LAYOUT[name][1])
        require(digest(raw) == pins[role], "executable pin mismatch")
        check_native(raw, target)
        files[name] = raw
    require(len(set(pins.values())) == 3, "the native kit needs three distinct operators")
    files.update({f"scripts/{name}": read_regular(HERE / name, LAYOUT[f"scripts/{name}"][1])
                  for name in SCRIPTS})
    guide = "native-neutral-successor-kit.md"
    if capacity_fork or pair_receipt:
        capacity_script = INSTALL["CAPACITY_FORK"]
        files[capacity_script] = read_regular(HERE / Path(capacity_script).name,
                                              LAYOUT[capacity_script][1])
        guide = "native-neutral-capacity-kit.md"
    files["QUICKSTART.md"] = read_regular(HERE.parent / "docs" / guide, LAYOUT["QUICKSTART.md"][1])
    if pair_receipt:
        operator = INSTALL["PAIR_RECEIPT"]
        files[operator] = read_regular(HERE / Path(operator).name, LAYOUT[operator][1])
        appendix = read_regular(HERE.parent / "docs" / "native-successor-pair-proof.md", 8 * 1024)
        files["QUICKSTART.md"] = files["QUICKSTART.md"].rstrip() + b"\n\n" + appendix
    return canonical_archive(files)


def checked_output_plan(outputs):
    """Check all same-machine destinations before writing any package bytes."""
    destinations = []
    observed = set()
    for path, body in outputs:
        path = Path(path)
        # Resolve only the parent: a destination symlink, including a broken
        # one, is itself an occupied pathname, not permission to follow it.
        final = path.parent.resolve(strict=True) / path.name
        require(final.parent.is_dir() and not os.path.lexists(final), "output occupied")
        key = os.path.normcase(os.fspath(final))
        require(key not in observed, "duplicate output")
        observed.add(key)
        destinations.append((final, body))
    require(bool(destinations), "no outputs")
    return destinations


class PackagePublicationUncertain(OSError):
    """One or more final names exist or may exist; no cleanup or blind retry."""

    def __init__(self, confirmed):
        super().__init__("package publication not fully confirmed")
        self.confirmed = confirmed


def publish_outputs(outputs, *, publish=PUBLICATION["publish_exact_neutral_file"]):
    """Never expose partial bytes at a final name or delete a linked name."""
    destinations = checked_output_plan(outputs)
    confirmed = 0
    for path, body in destinations:
        try:
            publish(path, body, staging_prefix=".simumonde-kit-")
        except PUBLICATION["PublicationUncertain"] as error:
            raise PackagePublicationUncertain(confirmed) from error
        except (OSError, ValueError) as error:
            if confirmed:
                raise PackagePublicationUncertain(confirmed) from error
            raise
        confirmed += 1


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--target", required=True)
    parser.add_argument("--out", required=True, type=Path)
    parser.add_argument("--capacity-fork", action="store_true",
                        help="include the neutral East paired-capacity operator (kit v5)")
    parser.add_argument("--pair-receipt", action="store_true",
                        help="include the previous kit operators and the typed pair verifier (kit v6)")
    parser.add_argument("--recipient-installer", type=Path, help="copy the independent installer beside the kit")
    for role in BINARIES:
        parser.add_argument(f"--{role}-bin", type=Path, required=True)
        parser.add_argument(f"--{role}-sha256", required=True)
    args = parser.parse_args()
    binaries = {role: getattr(args, f"{role}_bin") for role in BINARIES}
    pins = {role: getattr(args, f"{role}_sha256") for role in BINARIES}
    try:
        raw = build(args.target, binaries, pins, capacity_fork=args.capacity_fork,
                    pair_receipt=args.pair_receipt)
        installer = None if args.recipient_installer is None else read_regular(
            HERE / "install-native-neutral-successor.py", 32 * 1024)
        outputs = [(args.out, raw)]
        if installer is not None:
            outputs.append((args.recipient_installer, installer))
        publish_outputs(outputs)
    except PackagePublicationUncertain as error:
        installer_pin = "not-requested" if installer is None else digest(installer)
        parser.exit(3, f"neutral successor packaging not fully confirmed; "
                       f"confirmed={error.confirmed} archive-sha256={digest(raw)} "
                       f"installer-sha256={installer_pin}\n")
    except (OSError, ValueError, tarfile.TarError):
        parser.exit(2, "neutral successor packaging refused\n")
    print(json.dumps({"sha256": digest(raw), "operators": pins, "contains_reference_data": False,
                      "installer_sha256": None if installer is None else digest(installer)},
                     sort_keys=True))


if __name__ == "__main__":
    main()
