#!/usr/bin/env python3
"""Package only the reduced-feature native household social CLI for Linux."""
import argparse
import hashlib
import io
from pathlib import Path
import re
import runpy
import tarfile

HERE = Path(__file__).resolve().parent
NAME = "simumonde-social"
REFERENCE = "ordered-social-contact-v0.4.126.tsv"


REVIEW_SCRIPTS = (
    "inspect-neutral-legacy-source.py",
    "legacy-source-reader.py",
    "migrate-pinned-legacy-social.py",
    "pinned-native-publication.py",
    "verify-pinned-social-review.py",
)


def recipient_layout(legacy_review):
    layout = {
        f"bin/{NAME}": (0o755, 64 * 1024**2),
        "QUICKSTART.md": (0o644, 32 * 1024),
        f"samples/{REFERENCE}": (0o644, 128 * 1024),
    }
    if legacy_review:
        layout |= {f"review/{name}": (0o644, 128 * 1024) for name in REVIEW_SCRIPTS}
        layout["LEGACY-REVIEW.md"] = (0o644, 64 * 1024)
    return layout


def canonical_recipient_archive(files, layout):
    if set(files) != set(layout):
        raise ValueError("unexpected household kit members")
    member = runpy.run_path(str(HERE / "package-native-clock.py"))["member"]
    manifest = b"".join(
        f"{hashlib.sha256(files[name]).hexdigest()}  {name}\n".encode("ascii")
        for name in sorted(files)
    )
    output = io.BytesIO()
    with tarfile.open(fileobj=output, mode="w", format=tarfile.USTAR_FORMAT) as archive:
        for name, body in sorted(files.items()):
            mode, limit = layout[name]
            if not 0 < len(body) <= limit:
                raise ValueError("household kit member outside its size bound")
            archive.addfile(member(name, len(body), mode), io.BytesIO(body))
        archive.addfile(member("SHA256SUMS", len(manifest), 0o644), io.BytesIO(manifest))
    return output.getvalue()


def package(bin_dir, output_dir, target, *, legacy_review=False):
    if not re.fullmatch(r"[a-z0-9_]+-unknown-linux-(?:gnu|musl)", target) or len(target) > 63:
        raise ValueError("use the actual Linux target, for example x86_64-unknown-linux-gnu")
    files = [
        (f"bin/{NAME}", bin_dir / NAME, 0o755),
        ("QUICKSTART.md", HERE.parent / "docs/native-social-bundle.md", 0o644),
        (f"samples/{REFERENCE}", HERE.parent / "fixtures" / REFERENCE, 0o644),
    ]
    write_archive = runpy.run_path(str(HERE / "package-native-clock.py"))["write_archive"]
    profile = "social"
    if legacy_review:
        profile = "social-legacy-review"
        files += [(f"review/{name}", HERE / name, 0o644) for name in REVIEW_SCRIPTS]
        files.append(("LEGACY-REVIEW.md", HERE.parent / "docs/native-social-legacy-kit.md", 0o644))
    return write_archive(files, output_dir, profile, target)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin-dir", required=True, type=Path)
    parser.add_argument("--output-dir", required=True, type=Path)
    parser.add_argument("--target", required=True)
    parser.add_argument("--legacy-review", action="store_true",
                        help="include the pinned bare v3 review tools in a separate archive")
    args = parser.parse_args()
    try:
        archive = package(args.bin_dir, args.output_dir, args.target, legacy_review=args.legacy_review)
    except (OSError, ValueError, tarfile.TarError) as error:
        parser.exit(1, f"cannot package reduced native social scenario: {error}\n")
    print(archive)


if __name__ == "__main__":
    main()
