#!/usr/bin/env python3
"""Verify a pinned neutral World cut and optionally receive just one member."""
import argparse
import hmac
import json
import os
from pathlib import Path
import runpy
import struct
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
TOOLS = runpy.run_path(str(HERE / "review-neutral-world-cut.py"))
sha, wire, require = (TOOLS[k] for k in ("sha", "wire", "require"))


def decode(raw, expected_bundle, expected_review):
    require(hmac.compare_digest(sha(raw), expected_bundle))
    prefix = len(TOOLS["MAGIC"])
    offset = prefix + 12
    require(offset <= len(raw) <= TOOLS["MAX_BUNDLE"] and raw.startswith(TOOLS["MAGIC"]))
    hlen, nlen, alen = struct.unpack_from("<III", raw, prefix)
    require(0 < hlen <= TOOLS["MAX_HEADER"] and all(0 < n <= TOOLS["MAX_PART"] for n in (nlen,alen))
            and offset + hlen + nlen + alen == len(raw))
    raw_header = raw[offset:offset+hlen]
    header = json.loads(raw_header.decode("ascii"))
    review = header["review"]
    require(wire(header) == raw_header and set(header) == {"schema","review","review_sha256","members"}
            and header["schema"] == "simumonde-neutral-world-cut-bundle-v1"
            and header["review_sha256"] == expected_review == sha(wire(review))
            and review["schema"] == TOOLS["SCHEMA"] and review["world_state_migrated"] is False
            and review["shared_live_state"] is False and review["published"] is False
            and type(review["population"]) is int and 0 < review["population"] <= TOOLS["MAX_NAVIGATION_POPULATION"])
    TOOLS["require_cut_source"](review)
    TOOLS["require_cut_layout"](review)
    offset += hlen
    bodies = {"navigation":raw[offset:offset+nlen], "admission":raw[offset+nlen:]}
    expected = {name:{"size_bytes":len(body),"sha256":sha(body)} for name,body in bodies.items()}
    require(header["members"] == expected)
    return review, bodies


def verify_member(review, body, component, native_bin, native_sha):
    """Use a private working copy to validate the typed member without publication."""
    _, places = TOOLS["require_cut_layout"](review)
    require(review[component]["native_sha256"] == native_sha)
    native = runpy.run_path(str(HERE / "pinned-native-publication.py"))
    with native["verified_linux_runner"](native_bin,native_sha) as run, tempfile.TemporaryDirectory(
            prefix="simumonde-neutral-cut-receiver-") as work:
        stage = Path(work)/"component"
        stage.write_bytes(body)
        status = run("status" if component=="navigation" else "bundle-catalogue-json",stage)
        require(not status.returncode and not status.stderr and 0 < len(status.stdout) <= 1024*1024
                and stage.read_bytes()==body)
        TOOLS["initial_component_clock"](run, stage, component, review, Path(work), status)
        require(stage.read_bytes() == body)
        if component == "admission":
            catalogue=json.loads(status.stdout)
            require(type(catalogue) is dict and catalogue.get("revision")==0 and catalogue.get("ticks")==0
                    and catalogue["schema"]=="simumonde-neutral-clocked-place-catalogue-json-v1"
                    and [row["id"] for row in catalogue["places"]] == sorted((*places, "park")))


def receive(args):
    reader = runpy.run_path(str(HERE / "legacy-source-reader.py"))
    for value in (args.bundle_sha256,args.expect_review_sha256,args.native_sha256):
        require(reader["digest"](value))
    raw,_ = reader["regular_input"](args.bundle,"received neutral cut",limit=TOOLS["MAX_BUNDLE"])
    review,bodies = decode(raw,args.bundle_sha256,args.expect_review_sha256)
    body = bodies[args.component]
    verify_path = getattr(args, "verify_existing", None)
    if verify_path is not None:
        require(reader["regular_input"](verify_path, "received component", limit=TOOLS["MAX_PART"])[0] == body)
    verify_member(review, body, args.component, args.native_bin, args.native_sha256)
    if verify_path is not None:
        require(reader["regular_input"](verify_path, "received component", limit=TOOLS["MAX_PART"])[0] == body)
    if args.publish is not None:
        destination=args.publish.absolute()
        require(not os.path.lexists(destination))
        TOOLS["publish_new"](destination,body)
    receipt = {"schema":"simumonde-neutral-world-cut-receipt-v1", "component":args.component,
            "source_sha256":review["source_sha256"],"bundle_sha256":args.bundle_sha256,
            "component_sha256":sha(body),"typed_readback_verified":True,
            "published":args.publish is not None,"shared_live_state":False,
            "world_state_migrated":False}
    if verify_path is not None:
        receipt["existing_component_verified"] = True
    return receipt


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("bundle",type=Path)
    parser.add_argument("--bundle-sha256",required=True)
    parser.add_argument("--expect-review-sha256",required=True)
    parser.add_argument("--component",choices=TOOLS["MEMBERS"],required=True)
    parser.add_argument("--native-bin",type=Path,required=True)
    parser.add_argument("--native-sha256",required=True)
    destination = parser.add_mutually_exclusive_group()
    destination.add_argument("--publish", type=Path)
    destination.add_argument("--verify-existing", type=Path,
                             help="verify the exact existing member without publishing")
    args=parser.parse_args()
    try:
        reply=receive(args)
    except TOOLS["NATIVE"]["PublicationUncertain"]:
        parser.exit(3, f"neutral member acknowledgement uncertain; component={args.component} "
                       f"bundle-sha256={args.bundle_sha256} review-sha256={args.expect_review_sha256}\n")
    except (OSError,ValueError,TypeError,KeyError,RecursionError,subprocess.SubprocessError):
        parser.exit(2,"neutral cut receipt refused\n")
    sys.stdout.buffer.write(wire(reply))


if __name__=="__main__":
    main()
