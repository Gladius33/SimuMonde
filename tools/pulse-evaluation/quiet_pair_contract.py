"""Validate authored, fictional quiet pair transport without merging engine samples."""
import math
import re

from study_inputs import DECIMAL, REVISION, require

PLAN = b"simumonde-fictional-experiment-v1"
QUIET = b"model\tquiet-respiratory-grid-v1"
POSTURE = b"posture\tunspecified"
PAIR = b"simumonde-independent-local-http-v1\t2\tnot-combined"
READY = b"simumonde-independent-local-study-readiness-v1\t2\tno-model-executed"
PROVIDERS = (b"pulse-4.4.0", b"biogears-8.2.0")
COLUMNS = b"sample_ms\tnative_s\trate_per_min\ttidal_ml\tnative_derived_ventilation_l_per_min"
REQUEST_CAP = 1024
RESULT_CAP = 16384
FRAME_CAP = 4096
INTEGER = re.compile(rb"0|[1-9][0-9]{0,5}")


def rows(body, limit):
    require(type(body) is bytes and 0 < len(body) <= limit and body.isascii() and body.endswith(b"\n"),
            "invalid bounded ASCII document")
    return body[:-1].split(b"\n")


def real(raw, lower=0.0, upper=math.inf):
    require(len(raw) <= 64 and DECIMAL.fullmatch(raw) is not None, "invalid scalar representation")
    x = float(raw)
    require(math.isfinite(x) and lower <= x <= upper, "scalar not finite or outside bound")
    return x


def plan_offsets(body):
    fields = rows(body, REQUEST_CAP)
    require(7 <= len(fields) <= 17 and fields[0] == PLAN and fields[2:4] == [QUIET, POSTURE],
            "unsupported quiet paired request")
    profile = fields[1].split(b"\t")
    require(len(profile) == 5 and profile[0] == b"profile" and profile[1] in (b"male", b"female"),
            "expected one bounded fictional profile")
    for value, (lower, upper) in zip(profile[2:], ((18,65),(1,2.5),(30,200)), strict=True):
        real(value, lower, upper)
    grid = []
    for line in fields[4:]:
        block = line.split(b"\t")
        require(len(block) == 2 and block[0] == b"sample-ms" and INTEGER.fullmatch(block[1]),
                "invalid quiet requested offset")
        at = int(block[1])
        require(at <= 120000 and at % 20 == 0 and (at > grid[-1] if grid else at == 0),
                "quiet requested grid is not on the supported clock")
        grid.append(at)
    return tuple(grid)


def split_pair(body, envelope, frame_cap=FRAME_CAP):
    rows(body, RESULT_CAP)
    lead, _, tail = body.partition(b"\n")
    require(lead == envelope, "incorrect independent pair envelope")
    out = {}
    for provider in PROVIDERS:
        header, sep, remainder = tail.partition(b"\n")
        fields = header.split(b"\t")
        require(sep and len(fields) == 3 and fields[:2] == [b"provider",provider]
                and INTEGER.fullmatch(fields[2]), "invalid provider order or paired frame")
        count = int(fields[2])
        require(0 < count <= frame_cap and count <= len(remainder), "unbounded or incomplete provider frame")
        out[provider], tail = remainder[:count], remainder[count:]
    require(not tail, "unexpected trailing paired output")
    return out


def check_ready(body):
    frames = split_pair(body, READY)
    for provider in PROVIDERS:
        require(frames[provider] == (b"simumonde-native-study-readiness-v1\t" + provider +
                b"\tquiet-respiratory-grid\tquiet-respiratory-grid\tnative-contract-verified\tno-model-executed\n"),
                "both independent optional quiet drivers must be verified")


def expected_revision(provider, raw):
    require(provider in PROVIDERS, "unknown native provider")
    revision = raw.decode("ascii")
    require((7 <= len(revision) <= 40 and REVISION.startswith(revision))
            if provider == PROVIDERS[0] else revision == "4195c28b", "unexpected deployed probe revision")
    return revision


def check_trace(result, grid, provider):
    lines = rows(result, FRAME_CAP)
    head = lines[0].split(b"\t")
    require(provider in PROVIDERS and len(head) == 6 and
            head[:2] == [b"simumonde-api-quiet-respiratory-grid-v1",provider] and
            head[3:] == [b"posture-unspecified",b"instantaneous-modeled-values",b"clinical-use-unsupported"],
            "invalid separate provider identity or scope")
    revision = expected_revision(provider, head[2])
    require(len(lines) == len(grid)+3 and lines[1] == COLUMNS and
            lines[-1] == f"complete\t{grid[-1]}".encode(), "partial quiet result or changed units")
    origin = None
    for at, row in zip(grid, lines[2:-1], strict=True):
        values = row.split(b"\t")
        require(len(values) == 5 and values[0] == str(at).encode(), "unbound quiet observation offset")
        now, rate, volume, ventilation = (real(raw) for raw in values[1:])
        if origin is None:
            origin = now
        require(abs((now-origin)-at/1000.0) <= 1e-8 and
                abs(rate * (volume/1000.0) - ventilation) <= 1e-10,
                "provider clock or derived quantity differs")
    return revision


def check_pair(request, body):
    grid = plan_offsets(request)
    frames = split_pair(body, PAIR)
    return {"sample_pairs": len(grid),
            "provider_revisions": {p.decode(): check_trace(frames[p], grid, p) for p in PROVIDERS}}
