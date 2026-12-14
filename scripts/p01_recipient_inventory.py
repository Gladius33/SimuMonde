"""One exact inventory of verified standalone P01 kit bytes, without installation."""

from pathlib import Path
import runpy

from p01_native_header import verify_header


SCRIPTS = Path(__file__).resolve().parent


def inspect(path, pin, revision, target, *, native_header=False):
    """Match both archive layers before using any metadata; never run members."""
    outer = runpy.run_path(str(SCRIPTS / "unpack-p01-recipient-kit.py"))
    manifest, files = outer["verify_kit"](path, pin, revision, inventory_target=target)
    return inspect_capture(manifest, files, pin, revision, target, native_header=native_header)


def inspect_capture(manifest, files, pin, revision, target, *, native_header=False):
    """Reuse the kit capture already bound by verify_kit, never reopen its path."""
    inner = runpy.run_path(str(SCRIPTS / "install-p01-runtime.py"))
    inner["require"](manifest["revision"] == revision and manifest["target"] == target,
                     "captured kit revision or target differs")
    program = "simumonde-medical.exe" if target.endswith("-windows-msvc") else "simumonde-medical"
    runtime = files["runtime.tar"]
    members = inner["archive_members"](runtime, program)
    runtime_manifest = inner["validate"](members, revision, target, program)
    inner["require"](inner["canonical_archive"](members, program) == runtime,
                     "standalone runtime does not have the canonical USTAR layout")
    outer_rows = {name: {"sha256": inner["sha256"](data), "size_bytes": len(data)}
                  for name, data in sorted(files.items())}
    inner_rows = {name: {"sha256": inner["sha256"](data), "size_bytes": len(data)}
                  for name, data in sorted(members.items())}
    report = {"schema": "simumonde-p01-kit-byte-inventory-v1", "kit_sha256": pin,
            "target": manifest["target"], "revision": revision, "compiler": runtime_manifest["compiler"],
            "kit_members": outer_rows, "runtime_members": inner_rows, "runtime_program": program,
            "did_execute_packaged_content": False}
    if native_header:
        report["native_header"] = verify_header(members[program], target)
    return report
